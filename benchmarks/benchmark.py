#!/usr/bin/env python3
"""Compare the existing Go and Rust Jack compiler CLIs without changing inputs.

Run from any directory: python3 benchmarks/benchmark.py --runs 21 --warmups 3
Build time is excluded. Wall time includes process startup, compilation and VM I/O.
RSS is per-process peak resident memory from wait4, not heap allocation volume.
"""
import argparse
from go_variant import prepare_go
import csv
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from datetime import datetime, timezone


def command(args, cwd=None):
    result = subprocess.run(args, cwd=cwd, capture_output=True, text=True)
    if result.returncode:
        raise RuntimeError(f"{args}:\n{result.stdout}\n{result.stderr}")
    return result.stdout.strip()


def measure(binary, input_path):
    # wait4 returns resource usage for this child only, not cumulative child usage.
    with tempfile.TemporaryFile() as errors:
        start = time.perf_counter_ns()
        child = subprocess.Popen([str(binary), str(input_path)],
                                 stdout=subprocess.DEVNULL, stderr=errors)
        _, status, usage = os.wait4(child.pid, 0)
        elapsed = (time.perf_counter_ns() - start) / 1_000_000
        child.returncode = os.WEXITSTATUS(status) if os.WIFEXITED(status) else -os.WTERMSIG(status)
        if child.returncode:
            errors.seek(0)
            raise RuntimeError(errors.read().decode(errors="replace"))
    # Darwin reports bytes; Linux reports KiB.
    rss_bytes = usage.ru_maxrss if sys.platform == "darwin" else usage.ru_maxrss * 1024
    return {
        "wall_ms": elapsed,
        "user_ms": usage.ru_utime * 1000,
        "system_ms": usage.ru_stime * 1000,
        "cpu_ms": (usage.ru_utime + usage.ru_stime) * 1000,
        "max_rss_mib": rss_bytes / (1024 * 1024),
    }


def percentile(values, fraction):
    values = sorted(values)
    position = (len(values) - 1) * fraction
    left = int(position)
    right = min(left + 1, len(values) - 1)
    return values[left] + (values[right] - values[left]) * (position - left)


def vm_outputs(folder):
    return {p.name: p.read_bytes() for p in sorted(folder.glob("*.vm"))}


def synthetic(statements):
    return ("class Bench {\nfunction void main() {\nvar int x;\nlet x = 0;\n"
            + "let x = x + 1;\n" * statements + "return;\n}\n}\n").encode()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runs", type=int, default=21)
    parser.add_argument("--warmups", type=int, default=3)
    parser.add_argument("--go-mode", choices=["original", "no-xml", "no-xml-buffered"], default="original")
    parser.add_argument("--output-prefix", default="results")
    args = parser.parse_args()
    if args.runs < 3 or args.warmups < 1:
        parser.error("runs >= 3 and warmups >= 1 are required")
    if sys.platform not in ("darwin", "linux"):
        parser.error("wait4/RSS reporting is implemented for macOS and Linux")

    root = Path(__file__).resolve().parents[1]
    go_root = root.parent / "compiler"
    result_path = root / "benchmarks" / (args.output_prefix + ".json")
    csv_path = root / "benchmarks" / ("samples.csv" if args.output_prefix == "results" else args.output_prefix + "_samples.csv")
    metadata = {
        "measured_at_utc": datetime.now(timezone.utc).isoformat(),
        "platform": platform.platform(), "machine": platform.machine(),
        "rustc": command(["rustc", "--version"]),
        "cargo": command(["cargo", "--version"]),
        "go": command(["go", "version"]),
        "go_build": ["go", "build"], "rust_build": ["cargo", "build", "--release"],
        "runs": args.runs, "warmups": args.warmups, "go_mode": args.go_mode,
        "environment": {key: os.environ.get(key, "<unset>") for key in
                        ("RUSTFLAGS", "GOFLAGS", "GOGC", "GOMEMLIMIT", "GOMAXPROCS")},
        "notes": [
            ("Go mode: " + args.go_mode + "; Rust always uses BufWriter and omits discarded XML. "
             + ("Go uses the current source tree without benchmark-only transformations." if args.go_mode == "original" else
                "XML encoding and XML-only metadata work removed in an isolated Go source copy. "
                + ("Go uses an 8192-byte output buffer." if args.go_mode == "no-xml-buffered" else "Go VM output remains unbuffered."))),
            "Warm filesystem cache, sequential fresh process per sample, alternating Go/Rust order.",
            "Wall time includes startup and file I/O; build time excluded. No explicit fsync.",
            "Peak RSS includes runtime, stacks, executable/shared pages and heap; it is not heap allocation volume.",
            "Synthetic inputs contain one function, one local variable, and repeated assignments; they do not stress growing symbol tables.",
            "Small-input wall times include Python process-launch/wait overhead; sub-millisecond differences are not interpreted as compiler throughput.",
        ],
    }
    if sys.platform == "darwin":
        metadata["macos_version"] = command(["sw_vers", "-productVersion"])
        metadata["cpu"] = command(["sysctl", "-n", "machdep.cpu.brand_string"])
        metadata["logical_cpus"] = command(["sysctl", "-n", "hw.logicalcpu"])
        metadata["physical_memory_bytes"] = command(["sysctl", "-n", "hw.memsize"])
    metadata["source_sha256"] = {
        str(p.relative_to(root.parent)): hashlib.sha256(p.read_bytes()).hexdigest()
        for base, suffix in [(root / "src", ".rs"), (go_root, ".go")]
        for p in sorted(base.rglob("*")) if p.is_file() and p.suffix == suffix
    }
    metadata["go_source_features"] = {
        "xml_encoding": "xml.NewEncoder" in (go_root / "compilation_engine/compilation_engine.go").read_text(),
        "buffered_vm_output": "bufio.NewWriter" in (go_root / "main.go").read_text(),
    }
    samples = []
    summaries = []
    with tempfile.TemporaryDirectory(prefix="rcompiler-benchmark-") as directory:
        work = Path(directory)
        print("Building release Rust and Go executables (excluded from measurements)...", flush=True)
        build = command(["cargo", "build", "--release", "--message-format=json"], root)
        artifacts = [json.loads(line) for line in build.splitlines() if line.startswith("{")]
        rust_binary = Path(next(item["executable"] for item in reversed(artifacts)
                                if item.get("executable")))
        go_binary = work / "go-compiler"
        build_go_root = go_root
        if args.go_mode != "original":
            build_go_root = prepare_go(go_root, work / "go-source", args.go_mode == "no-xml-buffered")
            command(["gofmt", "-w", "main.go", "compilation_engine/compilation_engine.go"], build_go_root)
            metadata["go_variant_engine_sha256"] = hashlib.sha256(
                (build_go_root / "compilation_engine/compilation_engine.go").read_bytes()).hexdigest()
            metadata["go_variant_main_sha256"] = hashlib.sha256(
                (build_go_root / "main.go").read_bytes()).hexdigest()
            # Validate every supplied Jack program, in addition to the timed workloads below.
        command(["go", "build", "-o", str(go_binary), "."], build_go_root)
        if args.go_mode != "original":
            metadata["validation_files"] = []
            for project in sorted(root.parent.iterdir()):
                if not project.is_dir() or project.name in ("compiler", "rcompiler"):
                    continue
                for source in sorted(project.glob("*.jack")):
                    validation = work / "validation" / project.name / source.stem
                    validation.mkdir(parents=True)
                    outputs = []
                    for language, binary in [("go", go_binary), ("rust", rust_binary)]:
                        copied = validation / (language + ".jack")
                        copied.write_bytes(source.read_bytes())
                        command([str(binary), str(copied)])
                        outputs.append(copied.with_suffix(".vm").read_bytes())
                    if outputs[0] != outputs[1]:
                        raise RuntimeError("VM mismatch: " + str(source))
                    metadata["validation_files"].append(str(source.relative_to(root.parent)))
            print(f"Validated {len(metadata['validation_files'])} Jack programs: Go/Rust VM output identical.", flush=True)
        binaries = {"go": go_binary, "rust": rust_binary}
        metadata["binary_bytes"] = {name: path.stat().st_size for name, path in binaries.items()}
        workloads = {
            "Seven": {"Main.jack": (root.parent / "Seven/Main.jack").read_bytes()},
            "Pong": {p.name: p.read_bytes() for p in sorted((root.parent / "Pong").glob("*.jack"))},
            "Synthetic_1000": {"Bench.jack": synthetic(1000)},
            "Synthetic_50000": {"Bench.jack": synthetic(50000)},
        }
        for workload_index, (name, inputs) in enumerate(workloads.items()):
            input_bytes = sum(map(len, inputs.values()))
            folders = {}
            for language in binaries:
                folder = work / name / language
                folder.mkdir(parents=True)
                for filename, data in inputs.items():
                    (folder / filename).write_bytes(data)
                folders[language] = folder
            print(f"{name}: {len(inputs)} files, {input_bytes:,} bytes; warming up...", flush=True)
            for _ in range(args.warmups):
                for language, binary in binaries.items():
                    measure(binary, folders[language])
            reference = vm_outputs(folders["go"])
            assert reference and reference == vm_outputs(folders["rust"]), f"VM mismatch: {name}"
            for iteration in range(args.runs):
                order = ["go", "rust"] if (iteration + workload_index) % 2 == 0 else ["rust", "go"]
                for language in order:
                    sample = measure(binaries[language], folders[language])
                    sample.update(workload=name, language=language, iteration=iteration + 1)
                    samples.append(sample)
                if (iteration + 1) % 5 == 0:
                    print(f"  {name}: {iteration + 1}/{args.runs} pairs measured", flush=True)
            assert reference == vm_outputs(folders["go"]) == vm_outputs(folders["rust"]), f"VM mismatch: {name}"
            for language in binaries:
                subset = [row for row in samples if row["workload"] == name and row["language"] == language]
                summary = {"workload": name, "language": language, "input_files": len(inputs),
                           "input_bytes": input_bytes, "output_bytes": sum(map(len, reference.values())),
                           "vm_exact_match": True}
                for metric in ("wall_ms", "user_ms", "system_ms", "cpu_ms", "max_rss_mib"):
                    values = [row[metric] for row in subset]
                    summary[metric] = {"median": statistics.median(values),
                                       "p25": percentile(values, .25), "p75": percentile(values, .75),
                                       "min": min(values), "max": max(values)}
                summary["input_mib_per_second"] = input_bytes / 1048576 / (summary["wall_ms"]["median"] / 1000)
                summaries.append(summary)
                print(f"  {language}: wall median={summary['wall_ms']['median']:.3f} ms; "
                      f"CPU={summary['cpu_ms']['median']:.3f} ms; RSS={summary['max_rss_mib']['median']:.3f} MiB", flush=True)
    result_path.write_text(json.dumps({"metadata": metadata, "summary": summaries, "samples": samples}, indent=2) + "\n")
    with csv_path.open("w", newline="") as destination:
        writer = csv.DictWriter(destination, fieldnames=list(samples[0]))
        writer.writeheader()
        writer.writerows(samples)
    print(f"Saved {len(samples)} samples to {csv_path} and {result_path}", flush=True)


if __name__ == "__main__":
    main()

mod compiler;
mod tokenizer;
mod vm_writer;

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use compiler::Compiler;
use tokenizer::Tokenizer;

fn main() -> ExitCode {
    match run(env::args_os().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

fn run(mut args: impl Iterator<Item = OsString>) -> io::Result<()> {
    let input_path = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    if args.next().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "使い方: rcompiler [ファイルまたはディレクトリ]",
        ));
    }
    let metadata = fs::metadata(&input_path)?;
    let mut input_paths = Vec::new();
    if metadata.is_dir() {
        for entry in fs::read_dir(&input_path)? {
            let entry = entry?;
            let path = entry.path();
            if !entry.file_type()?.is_dir() && path.extension() == Some(OsStr::new("jack")) {
                input_paths.push(path);
            }
        }
        input_paths.sort();
    } else {
        if input_path.extension() != Some(OsStr::new("jack")) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                ".jackファイルを指定してください",
            ));
        }
        input_paths.push(input_path);
    }
    for path in input_paths {
        compile_file(&path)?;
    }
    Ok(())
}

fn compile_file(input_path: &Path) -> io::Result<()> {
    let input = File::open(input_path).map_err(|err| {
        io::Error::new(
            err.kind(),
            format!("入力ファイルを開けません ({}): {err}", input_path.display()),
        )
    })?;
    let output_path = input_path.with_extension("vm");
    let output = File::create(&output_path).map_err(|err| {
        io::Error::new(
            err.kind(),
            format!(
                "出力ファイルを作成できません ({}): {err}",
                output_path.display()
            ),
        )
    })?;
    let tokenizer = Tokenizer::new(input);
    let mut compiler = Compiler::new(BufWriter::new(output), tokenizer);
    compiler.compile_class().map_err(|err| {
        io::Error::new(
            err.kind(),
            format!("VM出力に失敗しました ({}): {err}", output_path.display()),
        )
    })
}

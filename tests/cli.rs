use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Workspace(PathBuf);

impl Workspace {
    fn new() -> Self {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
        loop {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("rcompiler-cli-{}-{id}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => panic!("cannot create workspace: {err}"),
            }
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rcompiler"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }

    fn write_class(&self, name: &str) {
        fs::write(
            self.0.join(format!("{name}.jack")),
            format!("class {name} {{ function void main() {{ return; }} }}"),
        )
        .unwrap();
    }

    fn assert_vm(&self, name: &str) {
        assert_eq!(
            fs::read_to_string(self.0.join(format!("{name}.vm"))).unwrap(),
            format!("function {name}.main 0\npush constant 0\nreturn\n")
        );
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn compiles_single_file_next_to_input_and_replaces_existing_output() {
    let workspace = Workspace::new();
    workspace.write_class("Main");
    fs::write(
        workspace.0.join("Main.vm"),
        "old output that must not remain",
    )
    .unwrap();
    let output = workspace.run(&["Main.jack"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    workspace.assert_vm("Main");
}

#[test]
fn directory_mode_compiles_only_direct_jack_files() {
    let workspace = Workspace::new();
    workspace.write_class("Main");
    workspace.write_class("Other");
    fs::write(workspace.0.join("ignore.txt"), "not Jack").unwrap();
    let nested = workspace.0.join("nested.jack");
    fs::create_dir(&nested).unwrap();
    fs::write(nested.join("Child.jack"), "class Child {}").unwrap();
    let output = workspace.run(&["."]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    workspace.assert_vm("Main");
    workspace.assert_vm("Other");
    assert!(!workspace.0.join("ignore.vm").exists());
    assert!(!nested.join("Child.vm").exists());
}

#[test]
fn no_arguments_uses_current_directory() {
    let workspace = Workspace::new();
    workspace.write_class("Main");
    assert!(workspace.run(&[]).status.success());
    workspace.assert_vm("Main");
}

#[test]
fn empty_directory_is_successful() {
    let workspace = Workspace::new();
    assert!(workspace.run(&[]).status.success());
    assert_eq!(fs::read_dir(&workspace.0).unwrap().count(), 0);
}

#[test]
fn invalid_arguments_fail_without_creating_output() {
    let workspace = Workspace::new();
    workspace.write_class("Main");
    fs::write(workspace.0.join("input.txt"), "text").unwrap();
    for (args, message) in [
        (vec!["Main.jack", "Other.jack"], "使い方"),
        (vec!["input.txt"], ".jackファイルを指定してください"),
    ] {
        let output = workspace.run(&args);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains(message));
    }
    assert!(!workspace.0.join("Main.vm").exists());
    assert!(!workspace.0.join("input.vm").exists());
}

#[test]
fn missing_input_and_unwritable_output_are_reported() {
    let workspace = Workspace::new();
    assert!(!workspace.run(&["missing.jack"]).status.success());
    workspace.write_class("Main");
    fs::create_dir(workspace.0.join("Main.vm")).unwrap();
    let output = workspace.run(&["Main.jack"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("出力ファイルを作成できません"));
}

#[test]
fn malformed_jack_exits_with_failure() {
    let workspace = Workspace::new();
    fs::write(workspace.0.join("Main.jack"), "class Main {").unwrap();
    assert!(!workspace.run(&["Main.jack"]).status.success());
}

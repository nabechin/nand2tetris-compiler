use super::*;
use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

struct TestInput {
    file: File,
    path: PathBuf,
}

impl TestInput {
    fn new(source: &str) -> Self {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
        loop {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "rcompiler-compiler-{}-{id}.jack",
                std::process::id()
            ));
            match OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(file) => {
                    let mut input = Self { file, path };
                    input.file.write_all(source.as_bytes()).unwrap();
                    input.file.seek(SeekFrom::Start(0)).unwrap();
                    return input;
                }
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => panic!("cannot create input: {err}"),
            }
        }
    }

    fn tokenizer(&self) -> Tokenizer {
        Tokenizer::new(self.file.try_clone().unwrap())
    }
}

impl Drop for TestInput {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn compile(source: &str) -> String {
    let input = TestInput::new(source);
    let mut output = Vec::new();
    Compiler::new(&mut output, input.tokenizer())
        .compile_class()
        .unwrap();
    String::from_utf8(output).unwrap()
}

#[test]
fn compiles_parenthesized_arithmetic() {
    let output =
        compile("class Main { function void main() { do Output.printInt(1+(2*3)); return; } }");
    assert_eq!(
        output,
        "function Main.main 0\npush constant 1\npush constant 2\npush constant 3\ncall Math.multiply 2\nadd\ncall Output.printInt 1\npop temp 0\npush constant 0\nreturn\n"
    );
}

#[test]
fn compiles_while_with_assignment_and_exit_label() {
    let output = compile(
        "class Main { function void run() { var int x; let x=0; while(x<2) {let x=x+1;} return; } }",
    );
    assert_eq!(
        output,
        "function Main.run 1\npush constant 0\npop local 0\nlabel WHILE_START1\npush local 0\npush constant 2\nlt\nnot\nif-goto WHILE_END2\npush local 0\npush constant 1\nadd\npop local 0\ngoto WHILE_START1\nlabel WHILE_END2\npush constant 0\nreturn\n"
    );
}

#[test]
fn compiles_class_calls_and_local_object_receivers() {
    let output = compile(
        "class Main { function void main() { var Game game; let game=Game.new(); do game.run(); do game.dispose(); return; } }",
    );
    assert_eq!(
        output,
        "function Main.main 1\ncall Game.new 0\npop local 0\npush local 0\ncall Game.run 1\npop temp 0\npush local 0\ncall Game.dispose 1\npop temp 0\npush constant 0\nreturn\n"
    );
}

#[test]
fn counts_local_declarations_and_resets_between_functions() {
    let output = compile(
        "class Main { function void first(int arg) { var int x,y; var boolean enabled; return; } function void second() { return; } }",
    );
    assert_eq!(
        output,
        "function Main.first 3\npush constant 0\nreturn\nfunction Main.second 0\npush constant 0\nreturn\n"
    );
}

#[test]
fn constructor_allocates_only_fields_and_method_reserves_receiver_argument() {
    let output = compile(
        "class Point { static int count; field int x,y; constructor Point new(int a) { let x=a; return this; } method int get(int offset) { return x+offset; } }",
    );
    assert_eq!(
        output,
        "function Point.new 0\npush constant 2\ncall Memory.alloc 1\npop pointer 0\npush argument 0\npop this 0\npush pointer 0\nreturn\nfunction Point.get 0\npush argument 0\npop pointer 0\npush this 0\npush argument 1\nadd\nreturn\n"
    );
}

#[test]
fn local_symbols_shadow_fields_and_reset_between_subroutines() {
    let output = compile(
        "class Main { field int x; function void one(int x) { var int y,z; let y=x; return; } method int two() { return x; } }",
    );
    assert_eq!(
        output,
        "function Main.one 2\npush argument 0\npop local 0\npush constant 0\nreturn\nfunction Main.two 0\npush argument 0\npop pointer 0\npush this 0\nreturn\n"
    );
}

#[test]
fn receiver_lookup_prefers_local_over_field() {
    let output = compile(
        "class Main { field Other obj; method void run(Square arg) { var Square obj; do obj.draw(1); do arg.draw(); do draw(); return; } }",
    );
    assert_eq!(
        output,
        "function Main.run 1\npush argument 0\npop pointer 0\npush local 0\npush constant 1\ncall Square.draw 2\npop temp 0\npush argument 1\ncall Square.draw 1\npop temp 0\npush pointer 0\ncall Main.draw 1\npop temp 0\npush constant 0\nreturn\n"
    );
}

#[test]
fn static_receivers_and_nested_calls_preserve_argument_counts() {
    let output = compile(
        "class Main { static Square obj; function void run() { do obj.draw(Math.abs(2)); do Math.multiply(Math.abs(2),Math.abs(3)); return; } }",
    );
    assert_eq!(
        output,
        "function Main.run 0\npush static 0\npush constant 2\ncall Math.abs 1\ncall Square.draw 2\npop temp 0\npush constant 2\ncall Math.abs 1\npush constant 3\ncall Math.abs 1\ncall Math.multiply 2\npop temp 0\npush constant 0\nreturn\n"
    );
}

#[test]
fn array_assignment_preserves_destination_across_rhs_reads_and_calls() {
    let output = compile(
        "class Main { function void run(Array a,Array b,Array c) { let a[b[1]]=c[2]+Main.value(); return; } }",
    );
    assert_eq!(
        output,
        "function Main.run 0\npush argument 0\npush argument 1\npush constant 1\nadd\npop pointer 1\npush that 0\nadd\npush argument 2\npush constant 2\nadd\npop pointer 1\npush that 0\ncall Main.value 0\nadd\npop temp 0\npop pointer 1\npush temp 0\npop that 0\npush constant 0\nreturn\n"
    );
}

#[test]
fn nested_if_uses_go_label_numbering() {
    let output = compile(
        "class Main { function void run() { if (true) { if (false) { return; } } return; } }",
    );
    assert_eq!(
        output,
        "function Main.run 0\npush constant 0\nnot\nnot\nif-goto IF_FALSE1\npush constant 0\nnot\nif-goto IF_FALSE3\npush constant 0\nreturn\nlabel IF_FALSE3\nlabel IF_FALSE1\npush constant 0\nreturn\n"
    );
}

#[test]
fn every_operator_and_keyword_constant_is_compiled() {
    for (expression, expected) in [
        ("9+2", "push constant 9\npush constant 2\nadd\n"),
        ("9-2", "push constant 9\npush constant 2\nsub\n"),
        (
            "9*2",
            "push constant 9\npush constant 2\ncall Math.multiply 2\n",
        ),
        (
            "9/2",
            "push constant 9\npush constant 2\ncall Math.divide 2\n",
        ),
        ("9>2", "push constant 9\npush constant 2\ngt\n"),
        ("9<2", "push constant 9\npush constant 2\nlt\n"),
        ("9=2", "push constant 9\npush constant 2\neq\n"),
        ("9&2", "push constant 9\npush constant 2\nand\n"),
        ("9|2", "push constant 9\npush constant 2\nor\n"),
        ("-(1+2)", "push constant 1\npush constant 2\nadd\nneg\n"),
        ("~false", "push constant 0\nnot\n"),
        ("true", "push constant 0\nnot\n"),
        ("null", "push constant 0\n"),
        ("this", "push pointer 0\n"),
        (
            "1+2*3",
            "push constant 1\npush constant 2\nadd\npush constant 3\ncall Math.multiply 2\n",
        ),
    ] {
        assert_eq!(
            compile(&format!(
                "class Main {{ function int run() {{ return {expression}; }} }}"
            )),
            format!("function Main.run 0\n{expected}return\n"),
            "{expression}"
        );
    }
}

#[test]
fn strings_use_unicode_characters_not_utf8_byte_count() {
    let output = compile(
        "class Main { function void run() { do Output.printString(\"A あ\"); do Output.printString(\"\"); return; } }",
    );
    assert_eq!(
        output,
        "function Main.run 0\npush constant 3\ncall String.new 1\npush constant 65\ncall String.appendChar 2\npush constant 32\ncall String.appendChar 2\npush constant 12354\ncall String.appendChar 2\ncall Output.printString 1\npop temp 0\npush constant 0\ncall String.new 1\ncall Output.printString 1\npop temp 0\npush constant 0\nreturn\n"
    );
}

#[test]
fn rejects_invalid_syntax_and_undefined_variables() {
    for source in [
        "",
        "class Main {",
        "class Main {} class Other {}",
        "class Main { function void run() { let missing=1; return; } }",
        "class Main { function int run() { return missing; } }",
        "class Main { function void run() { var int x,x; return; } }",
        "class Main { field void x; }",
        "class Main { function void run() { return } }",
    ] {
        assert!(
            std::panic::catch_unwind(|| compile(source)).is_err(),
            "accepted: {source}"
        );
    }
}

struct FailingWriter {
    fail_flush: bool,
}
impl Write for FailingWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.fail_flush {
            Ok(bytes.len())
        } else {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Err(io::ErrorKind::Other.into())
    }
}

#[test]
fn propagates_write_and_flush_errors() {
    for fail_flush in [false, true] {
        let input = TestInput::new("class Main { function void run() { return; } }");
        let error = Compiler::new(FailingWriter { fail_flush }, input.tokenizer())
            .compile_class()
            .unwrap_err();
        assert_eq!(
            error.kind(),
            if fail_flush {
                io::ErrorKind::Other
            } else {
                io::ErrorKind::BrokenPipe
            }
        );
    }
}

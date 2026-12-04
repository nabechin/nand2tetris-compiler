use super::*;

#[test]
fn writes_push_for_every_segment() {
    let mut bytes = Vec::new();
    let mut writer = VmWriter::new(&mut bytes);
    for segment in [Segment::Constant, Segment::Argument, Segment::Local, Segment::Static,
                    Segment::This, Segment::That, Segment::Pointer, Segment::Temp] {
        writer.write_push(segment, 0).unwrap();
    }
    assert_eq!(bytes, b"push constant 0\npush argument 0\npush local 0\npush static 0\npush this 0\npush that 0\npush pointer 0\npush temp 0\n");
}

#[test]
fn writes_pop_for_every_writable_segment() {
    let mut bytes = Vec::new();
    let mut writer = VmWriter::new(&mut bytes);
    for segment in [Segment::Argument, Segment::Local, Segment::Static,
                    Segment::This, Segment::That, Segment::Pointer, Segment::Temp] {
        writer.write_pop(segment, 1).unwrap();
    }
    assert_eq!(bytes, b"pop argument 1\npop local 1\npop static 1\npop this 1\npop that 1\npop pointer 1\npop temp 1\n");
}

#[test]
fn rejects_pop_constant_without_writing() {
    let mut bytes = Vec::new();
    let mut writer = VmWriter::new(&mut bytes);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        writer.write_pop(Segment::Constant, 0).unwrap();
    }));
    assert!(result.is_err());
    assert!(bytes.is_empty());
}

#[test]
fn writes_every_arithmetic_command() {
    let mut bytes = Vec::new();
    let mut writer = VmWriter::new(&mut bytes);
    for command in [Command::Add, Command::Sub, Command::Neg, Command::Eq, Command::Gt,
                    Command::Lt, Command::And, Command::Or, Command::Not] {
        writer.write_arithmetic(command).unwrap();
    }
    assert_eq!(bytes, b"add\nsub\nneg\neq\ngt\nlt\nand\nor\nnot\n");
}

#[test]
fn writes_a_function_with_control_flow_and_a_call() {
    let mut bytes = Vec::new();
    let mut writer = VmWriter::new(&mut bytes);
    writer.write_function("Main", "run", 2).unwrap();
    writer.write_label("LOOP.0").unwrap();
    writer.write_push(Segment::Constant, 42).unwrap();
    writer.write_pop(Segment::Local, 1).unwrap();
    writer.write_call("Output.printInt", 1).unwrap();
    writer.write_if("END.0").unwrap();
    writer.write_goto("LOOP.0").unwrap();
    writer.write_label("END.0").unwrap();
    writer.write_return().unwrap();
    writer.flush().unwrap();
    assert_eq!(bytes, b"function Main.run 2\nlabel LOOP.0\npush constant 42\npop local 1\ncall Output.printInt 1\nif-goto END.0\ngoto LOOP.0\nlabel END.0\nreturn\n");
}

#[test]
fn writes_zero_argument_calls_and_zero_local_functions() {
    let mut bytes = Vec::new();
    let mut writer = VmWriter::new(&mut bytes);
    writer.write_function("Main", "main", 0).unwrap();
    writer.write_call("Sys.init", 0).unwrap();
    assert_eq!(bytes, b"function Main.main 0\ncall Sys.init 0\n");
}

struct FailingWriter;

impl Write for FailingWriter {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::from(io::ErrorKind::BrokenPipe))
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::Other))
    }
}

#[test]
fn propagates_errors_from_every_write_method() {
    let mut writer = VmWriter::new(FailingWriter);
    let results = [
        writer.write_push(Segment::Constant, 0),
        writer.write_pop(Segment::Local, 0),
        writer.write_return(),
        writer.write_arithmetic(Command::Add),
        writer.write_label("L"),
        writer.write_goto("L"),
        writer.write_if("L"),
        writer.write_call("Main.main", 0),
        writer.write_function("Main", "main", 0),
    ];
    for result in results {
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::BrokenPipe);
    }
    assert_eq!(writer.flush().unwrap_err().kind(), io::ErrorKind::Other);
}

#[test]
fn flushes_buffered_output_to_the_destination() {
    let mut bytes = Vec::new();
    {
        let buffer = io::BufWriter::new(&mut bytes);
        let mut writer = VmWriter::new(buffer);
        writer.write_return().unwrap();
        writer.flush().unwrap();
    }
    assert_eq!(bytes, b"return\n");
}

use std::io::{self, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Segment {
    Constant,
    Argument,
    Local,
    Static,
    This,
    That,
    Pointer,
    Temp,
}

impl Segment {
    fn as_str(self) -> &'static str {
        match self {
            Self::Constant => "constant",
            Self::Argument => "argument",
            Self::Local => "local",
            Self::Static => "static",
            Self::This => "this",
            Self::That => "that",
            Self::Pointer => "pointer",
            Self::Temp => "temp",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Add,
    Sub,
    Neg,
    Eq,
    Gt,
    Lt,
    And,
    Or,
    Not,
}

impl Command {
    fn as_str(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Sub => "sub",
            Self::Neg => "neg",
            Self::Eq => "eq",
            Self::Gt => "gt",
            Self::Lt => "lt",
            Self::And => "and",
            Self::Or => "or",
            Self::Not => "not",
        }
    }
}

pub(crate) struct VmWriter<W: Write> {
    writer: W,
}

impl<W: Write> VmWriter<W> {
    pub fn new(writer: W) -> Self {
        Self { writer }
    }

    pub fn write_push(&mut self, segment: Segment, index: usize) -> io::Result<()> {
        writeln!(self.writer, "push {} {}", segment.as_str(), index)
    }

    pub fn write_pop(&mut self, segment: Segment, index: usize) -> io::Result<()> {
        assert!(segment != Segment::Constant, "constantにはpopできません");
        writeln!(self.writer, "pop {} {}", segment.as_str(), index)
    }

    pub fn write_return(&mut self) -> io::Result<()> {
        writeln!(self.writer, "return")
    }

    pub fn write_arithmetic(&mut self, command: Command) -> io::Result<()> {
        writeln!(self.writer, "{}", command.as_str())
    }

    pub fn write_label(&mut self, label: &str) -> io::Result<()> {
        writeln!(self.writer, "label {}", label)
    }

    pub fn write_goto(&mut self, label: &str) -> io::Result<()> {
        writeln!(self.writer, "goto {}", label)
    }

    pub fn write_if(&mut self, label: &str) -> io::Result<()> {
        writeln!(self.writer, "if-goto {}", label)
    }

    pub fn write_call(&mut self, function_name: &str, n_args: usize) -> io::Result<()> {
        writeln!(self.writer, "call {} {}", function_name, n_args)
    }

    pub fn write_function(
        &mut self,
        class_name: &str,
        function_name: &str,
        n_vars: usize,
    ) -> io::Result<()> {
        writeln!(self.writer, "function {}.{} {}", class_name, function_name, n_vars)
    }

    // Explicitly flush so callers can handle buffered output errors.
    pub fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

#[cfg(test)]
#[path = "vm_writer_tests.rs"]
mod tests;

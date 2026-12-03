use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufWriter, Write};

use crate::tokenizer::{Keyword, Symbol, TokenType, Tokenizer};
use crate::vm_writer::{Command, Segment, VmWriter};

// Cloneは明示的な複製。Copyは暗黙的な複製。
// let a = 10u8
// b = a  aも使える
// let c = String::from("hello")
// let d = c.clone();
// Stringはコピーではないので、単純な代入では所有権が移る
// CopyトレイトはCloneトレイトも実装されていることを条件にしている
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Static,
    Field,
    Argument,
    Local,
}

impl Kind {
    fn segment(self) -> Segment {
        match self {
            Self::Static => Segment::Static,
            Self::Field => Segment::This,
            Self::Argument => Segment::Argument,
            Self::Local => Segment::Local,
        }
    }
}

#[derive(Clone)]
struct Entry {
    type_name: String,
    kind: Kind,
    index: usize,
}

// SymbolTable::defaultで空のハッシュマップを作れる
// isize: 0, bool: boolean, String: "", Vec: 空 
#[derive(Default)]
struct SymbolTable {
    entries: HashMap<String, Entry>,
}

impl SymbolTable {
    fn count(&self, kind: Kind) -> usize {
        self.entries
            .values()
            .filter(|entry| entry.kind == kind)
            .count()
    }

    fn define(&mut self, name: String, type_name: String, kind: Kind) {
        assert!(
            !self.entries.contains_key(&name),
            "変数が重複しています: {name}"
        );
        let index = self.count(kind);
        self.entries.insert(
            name,
            Entry {
                type_name,
                kind,
                index,
            },
        );
    }
}

pub(crate) struct Compiler<W: Write = BufWriter<File>> {
    tokenizer: Tokenizer,
    vm_writer: VmWriter<W>,
    class_name: String,
    function_name: String,
    subroutine_kind: Option<Keyword>,
    class_symbols: SymbolTable,
    subroutine_symbols: SymbolTable,
    has_token: bool,
    label_count: usize,
}

impl<W: Write> Compiler<W> {
    pub fn new(output: W, tokenizer: Tokenizer) -> Self {
        let mut compiler = Self {
            tokenizer,
            vm_writer: VmWriter::new(output),
            class_name: String::new(),
            function_name: String::new(),
            subroutine_kind: None,
            class_symbols: SymbolTable::default(),
            subroutine_symbols: SymbolTable::default(),
            has_token: false,
            label_count: 0,
        };
        compiler.advance();
        compiler
    }

    fn advance(&mut self) {
        self.has_token = self.tokenizer.advance();
    }

    fn is_keyword(&self, keyword: Keyword) -> bool {
        self.is_token_type(TokenType::KEYWORD) && self.tokenizer.keyword() == keyword
    }

    fn is_symbol(&self, symbol: Symbol) -> bool {
        self.is_token_type(TokenType::SYMBOL) && self.tokenizer.symbol() == symbol
    }

    fn is_token_type(&self, kind: TokenType) -> bool {
        self.has_token && self.tokenizer.token_type() == Some(kind)
    }

    fn eat_keyword(&mut self, keyword: Keyword) {
        assert!(
            self.is_keyword(keyword),
            "期待したキーワードではありません: {keyword:?}"
        );
        self.advance();
    }

    fn eat_symbol(&mut self, symbol: Symbol) {
        assert!(
            self.is_symbol(symbol),
            "期待したシンボルではありません: {symbol:?}"
        );
        self.advance();
    }

    fn eat_identifier(&mut self) -> String {
        assert!(
            self.is_token_type(TokenType::IDENTIFIER),
            "識別子が必要です"
        );
        let name = self.tokenizer.identifier().to_owned();
        self.advance();
        name
    }

    fn compile_type(&mut self) -> String {
        if self.is_token_type(TokenType::IDENTIFIER) {
            return self.eat_identifier();
        }
        if self.is_keyword(Keyword::Int)
            || self.is_keyword(Keyword::Char)
            || self.is_keyword(Keyword::Boolean)
        {
            let name = self.tokenizer.keyword().as_ref().to_owned();
            self.advance();
            return name;
        }
        panic!("int、char、boolean、またはクラス名が必要です");
    }

    /// Compile one class and flush its VM output. Syntax errors panic;
    /// destination write/flush errors are returned to the caller.
    pub fn compile_class(&mut self) -> io::Result<()> {
        self.eat_keyword(Keyword::Class);
        self.class_name = self.eat_identifier();
        self.eat_symbol(Symbol::LeftBrace);
        while self.is_keyword(Keyword::Static) || self.is_keyword(Keyword::Field) {
            self.compile_class_var_dec();
        }
        while self.is_keyword(Keyword::Constructor)
            || self.is_keyword(Keyword::Function)
            || self.is_keyword(Keyword::Method)
        {
            self.compile_subroutine()?;
        }
        self.eat_symbol(Symbol::RightBrace);
        assert!(!self.has_token, "classの後に余分なトークンがあります");
        self.vm_writer.flush()
    }

    fn compile_class_var_dec(&mut self) {
        let kind = if self.is_keyword(Keyword::Static) {
            Kind::Static
        } else {
            Kind::Field
        };
        self.advance();
        let type_name = self.compile_type();
        loop {
            let name = self.eat_identifier();
            self.class_symbols.define(name, type_name.clone(), kind);
            if !self.is_symbol(Symbol::Comma) {
                break;
            }
            self.advance();
        }
        self.eat_symbol(Symbol::Semicolon);
    }

    fn compile_subroutine(&mut self) -> io::Result<()> {
        let kind = self.tokenizer.keyword();
        self.subroutine_kind = Some(kind);
        self.subroutine_symbols = SymbolTable::default();
        if kind == Keyword::Method {
            self.subroutine_symbols.define(
                "this".to_owned(),
                self.class_name.clone(),
                Kind::Argument,
            );
        }
        self.advance();
        if self.is_keyword(Keyword::Void) {
            self.advance();
        } else {
            self.compile_type();
        }
        self.function_name = self.eat_identifier();
        self.eat_symbol(Symbol::LeftParen);
        self.compile_parameter_list();
        self.eat_symbol(Symbol::RightParen);
        self.eat_symbol(Symbol::LeftBrace);
        while self.is_keyword(Keyword::Var) {
            self.compile_var_dec();
        }
        self.vm_writer.write_function(
            &self.class_name,
            &self.function_name,
            self.subroutine_symbols.count(Kind::Local),
        )?;
        match self.subroutine_kind {
            Some(Keyword::Constructor) => {
                self.vm_writer
                    .write_push(Segment::Constant, self.class_symbols.count(Kind::Field))?;
                self.vm_writer.write_call("Memory.alloc", 1)?;
                self.vm_writer.write_pop(Segment::Pointer, 0)?;
            }
            Some(Keyword::Method) => {
                self.vm_writer.write_push(Segment::Argument, 0)?;
                self.vm_writer.write_pop(Segment::Pointer, 0)?;
            }
            _ => {}
        }
        self.compile_statements()?;
        self.eat_symbol(Symbol::RightBrace);
        Ok(())
    }

    fn compile_parameter_list(&mut self) {
        if self.is_symbol(Symbol::RightParen) {
            return;
        }
        loop {
            let type_name = self.compile_type();
            let name = self.eat_identifier();
            self.subroutine_symbols
                .define(name, type_name, Kind::Argument);
            if !self.is_symbol(Symbol::Comma) {
                break;
            }
            self.advance();
        }
    }

    fn compile_var_dec(&mut self) {
        self.eat_keyword(Keyword::Var);
        let type_name = self.compile_type();
        loop {
            let name = self.eat_identifier();
            self.subroutine_symbols
                .define(name, type_name.clone(), Kind::Local);
            if !self.is_symbol(Symbol::Comma) {
                break;
            }
            self.advance();
        }
        self.eat_symbol(Symbol::Semicolon);
    }

    fn lookup_symbol(&self, name: &str) -> Option<Entry> {
        self.subroutine_symbols
            .entries
            .get(name)
            .or_else(|| self.class_symbols.entries.get(name))
            .cloned()
    }

    fn require_symbol(&self, name: &str) -> Entry {
        self.lookup_symbol(name)
            .unwrap_or_else(|| panic!("未定義の変数です: {name}"))
    }

    fn compile_statements(&mut self) -> io::Result<()> {
        while self.is_token_type(TokenType::KEYWORD) {
            match self.tokenizer.keyword() {
                Keyword::Let => self.compile_let()?,
                Keyword::If => self.compile_if()?,
                Keyword::While => self.compile_while()?,
                Keyword::Do => self.compile_do()?,
                Keyword::Return => self.compile_return()?,
                _ => break,
            }
        }
        Ok(())
    }

    fn compile_let(&mut self) -> io::Result<()> {
        self.eat_keyword(Keyword::Let);
        let name = self.eat_identifier();
        let entry = self.require_symbol(&name);
        let is_array = self.is_symbol(Symbol::LeftBracket);
        if is_array {
            self.vm_writer
                .write_push(entry.kind.segment(), entry.index)?;
            self.eat_symbol(Symbol::LeftBracket);
            self.compile_expression()?;
            self.eat_symbol(Symbol::RightBracket);
            self.vm_writer.write_arithmetic(Command::Add)?;
        }
        self.eat_symbol(Symbol::Equal);
        self.compile_expression()?;
        self.eat_symbol(Symbol::Semicolon);
        if is_array {
            // Keep the destination on the stack across RHS array reads and calls.
            self.vm_writer.write_pop(Segment::Temp, 0)?;
            self.vm_writer.write_pop(Segment::Pointer, 1)?;
            self.vm_writer.write_push(Segment::Temp, 0)?;
            self.vm_writer.write_pop(Segment::That, 0)?;
        } else {
            self.vm_writer
                .write_pop(entry.kind.segment(), entry.index)?;
        }
        Ok(())
    }

    fn new_label(&mut self, prefix: &str) -> String {
        self.label_count += 1;
        format!("{prefix}{}", self.label_count)
    }

    fn compile_if(&mut self) -> io::Result<()> {
        let false_label = self.new_label("IF_FALSE");
        let end_label = self.new_label("IF_END");
        self.eat_keyword(Keyword::If);
        self.eat_symbol(Symbol::LeftParen);
        self.compile_expression()?;
        self.eat_symbol(Symbol::RightParen);
        self.vm_writer.write_arithmetic(Command::Not)?;
        self.vm_writer.write_if(&false_label)?;
        self.eat_symbol(Symbol::LeftBrace);
        self.compile_statements()?;
        self.eat_symbol(Symbol::RightBrace);
        if self.is_keyword(Keyword::Else) {
            self.vm_writer.write_goto(&end_label)?;
            self.vm_writer.write_label(&false_label)?;
            self.advance();
            self.eat_symbol(Symbol::LeftBrace);
            self.compile_statements()?;
            self.eat_symbol(Symbol::RightBrace);
            self.vm_writer.write_label(&end_label)?;
        } else {
            self.vm_writer.write_label(&false_label)?;
        }
        Ok(())
    }

    fn compile_while(&mut self) -> io::Result<()> {
        let start_label = self.new_label("WHILE_START");
        let end_label = self.new_label("WHILE_END");
        self.eat_keyword(Keyword::While);
        self.vm_writer.write_label(&start_label)?;
        self.eat_symbol(Symbol::LeftParen);
        self.compile_expression()?;
        self.eat_symbol(Symbol::RightParen);
        self.vm_writer.write_arithmetic(Command::Not)?;
        self.vm_writer.write_if(&end_label)?;
        self.eat_symbol(Symbol::LeftBrace);
        self.compile_statements()?;
        self.eat_symbol(Symbol::RightBrace);
        self.vm_writer.write_goto(&start_label)?;
        self.vm_writer.write_label(&end_label)?;
        Ok(())
    }

    fn compile_do(&mut self) -> io::Result<()> {
        self.eat_keyword(Keyword::Do);
        let name = self.eat_identifier();
        self.compile_call(name)?;
        self.vm_writer.write_pop(Segment::Temp, 0)?;
        self.eat_symbol(Symbol::Semicolon);
        Ok(())
    }

    fn compile_return(&mut self) -> io::Result<()> {
        self.eat_keyword(Keyword::Return);
        if self.is_symbol(Symbol::Semicolon) {
            self.vm_writer.write_push(Segment::Constant, 0)?;
        } else {
            self.compile_expression()?;
        }
        self.eat_symbol(Symbol::Semicolon);
        self.vm_writer.write_return()
    }

    // The first identifier is already consumed; leave the token after ')' current.
    fn compile_call(&mut self, mut name: String) -> io::Result<()> {
        let mut n_args = 0;
        if self.is_symbol(Symbol::Dot) {
            self.advance();
            let subroutine = self.eat_identifier();
            if let Some(entry) = self.lookup_symbol(&name) {
                self.vm_writer
                    .write_push(entry.kind.segment(), entry.index)?;
                name = format!("{}.{subroutine}", entry.type_name);
                n_args += 1;
            } else {
                name = format!("{name}.{subroutine}");
            }
        } else {
            self.vm_writer.write_push(Segment::Pointer, 0)?;
            name = format!("{}.{name}", self.class_name);
            n_args += 1;
        }
        self.eat_symbol(Symbol::LeftParen);
        n_args += self.compile_expression_list()?;
        self.eat_symbol(Symbol::RightParen);
        self.vm_writer.write_call(&name, n_args)
    }

    fn compile_expression_list(&mut self) -> io::Result<usize> {
        let mut count = 0;
        if !self.is_symbol(Symbol::RightParen) {
            loop {
                self.compile_expression()?;
                count += 1;
                if !self.is_symbol(Symbol::Comma) {
                    break;
                }
                self.advance();
            }
        }
        assert!(
            self.is_symbol(Symbol::RightParen),
            "式リストの後には)が必要です"
        );
        Ok(count)
    }

    fn is_binary_op(&self) -> bool {
        self.is_token_type(TokenType::SYMBOL)
            && matches!(
                self.tokenizer.symbol(),
                Symbol::Plus
                    | Symbol::Minus
                    | Symbol::Asterisk
                    | Symbol::Slash
                    | Symbol::Ampersand
                    | Symbol::Pipe
                    | Symbol::LessThan
                    | Symbol::GreaterThan
                    | Symbol::Equal
            )
    }

    // Jack operators share precedence and are evaluated from left to right.
    fn compile_expression(&mut self) -> io::Result<()> {
        self.compile_term()?;
        while self.is_binary_op() {
            let operator = self.tokenizer.symbol();
            self.advance();
            self.compile_term()?;
            match operator {
                Symbol::Plus => self.vm_writer.write_arithmetic(Command::Add)?,
                Symbol::Minus => self.vm_writer.write_arithmetic(Command::Sub)?,
                Symbol::GreaterThan => self.vm_writer.write_arithmetic(Command::Gt)?,
                Symbol::LessThan => self.vm_writer.write_arithmetic(Command::Lt)?,
                Symbol::Equal => self.vm_writer.write_arithmetic(Command::Eq)?,
                Symbol::Ampersand => self.vm_writer.write_arithmetic(Command::And)?,
                Symbol::Pipe => self.vm_writer.write_arithmetic(Command::Or)?,
                Symbol::Asterisk => self.vm_writer.write_call("Math.multiply", 2)?,
                Symbol::Slash => self.vm_writer.write_call("Math.divide", 2)?,
                _ => unreachable!(),
            }
        }
        Ok(())
    }

    fn compile_term(&mut self) -> io::Result<()> {
        assert!(self.has_token, "項が必要です");
        match self.tokenizer.token_type().unwrap() {
            TokenType::IntConst => {
                let value = usize::try_from(self.tokenizer.int_val()).expect("不正な整数です");
                self.vm_writer.write_push(Segment::Constant, value)?;
                self.advance();
            }
            TokenType::StringConst => {
                let value = self.tokenizer.string_val().to_owned();
                self.advance();
                self.vm_writer
                    .write_push(Segment::Constant, value.chars().count())?;
                self.vm_writer.write_call("String.new", 1)?;
                for ch in value.chars() {
                    self.vm_writer.write_push(Segment::Constant, ch as usize)?;
                    self.vm_writer.write_call("String.appendChar", 2)?;
                }
            }
            TokenType::KEYWORD => {
                let keyword = self.tokenizer.keyword();
                match keyword {
                    Keyword::True => {
                        self.vm_writer.write_push(Segment::Constant, 0)?;
                        self.vm_writer.write_arithmetic(Command::Not)?;
                    }
                    Keyword::False | Keyword::Null => {
                        self.vm_writer.write_push(Segment::Constant, 0)?
                    }
                    Keyword::This => self.vm_writer.write_push(Segment::Pointer, 0)?,
                    _ => panic!("項が必要です"),
                }
                self.advance();
            }
            TokenType::SYMBOL if self.is_symbol(Symbol::LeftParen) => {
                self.advance();
                self.compile_expression()?;
                self.eat_symbol(Symbol::RightParen);
            }
            TokenType::SYMBOL if self.is_symbol(Symbol::Minus) || self.is_symbol(Symbol::Tilde) => {
                let operator = self.tokenizer.symbol();
                self.advance();
                self.compile_term()?;
                self.vm_writer
                    .write_arithmetic(if operator == Symbol::Minus {
                        Command::Neg
                    } else {
                        Command::Not
                    })?;
            }
            TokenType::IDENTIFIER => {
                let name = self.eat_identifier();
                if self.is_symbol(Symbol::LeftParen) || self.is_symbol(Symbol::Dot) {
                    self.compile_call(name)?;
                } else {
                    let entry = self.require_symbol(&name);
                    self.vm_writer
                        .write_push(entry.kind.segment(), entry.index)?;
                    if self.is_symbol(Symbol::LeftBracket) {
                        self.advance();
                        self.compile_expression()?;
                        self.eat_symbol(Symbol::RightBracket);
                        self.vm_writer.write_arithmetic(Command::Add)?;
                        self.vm_writer.write_pop(Segment::Pointer, 1)?;
                        self.vm_writer.write_push(Segment::That, 0)?;
                    }
                }
            }
            _ => panic!("項が必要です"),
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "compiler_tests.rs"]
mod tests;

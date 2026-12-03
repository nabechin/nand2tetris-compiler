use super::*;
use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

// Tokenizer currently accepts File, so use an isolated temporary input per case.
struct Input {
    tokenizer: Option<Tokenizer>,
    path: PathBuf,
}

// jack言語をsourceとして、テストようのjackファイルを生成する
impl Input {
    fn new(source: &[u8]) -> Self {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
        let (path, mut file) = loop {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            // temp_dirとは？.PathBufとは？
            // 一時ファイルのディレクトリをtemp_dirで作り、そのディレクトリのpathの型がPathBuf
            let path = std::env::temp_dir().join(format!(
                "rcompiler-tokenizer-{}-{id}.jack",
                std::process::id()
            ));
            // ファイルはOpenOptionsと使って開くの？
            // 細かい条件を指定するときに使う
            match OpenOptions::new().read(true).write(true).create_new(true).open(&path) {
                Ok(file) => break (path, file),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => panic!("cannot create test input: {err}"),
            }
        };
        let mut input = Self { tokenizer: None, path };
        file.write_all(source).unwrap();
        // seekする理由は？
        // 書き込んだ後のファイルの読み書き位置が末尾になるため、先頭に戻すために必要
        file.seek(SeekFrom::Start(0)).unwrap();
        input.tokenizer = Some(Tokenizer::new(file));
        input
    }

    // これは内部で呼び出されるメソッド？
    fn tokenizer(&mut self) -> &mut Tokenizer {
        // tokenizerの所有権をinputから呼び出し元に移動している？
        // 可変参照を渡している
        self.tokenizer.as_mut().unwrap()
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        // tokenizerの所有権をinputから解放する？
        // 値を取り出し、その値を破棄する
        // 値を破棄する:メモリを再利用可能にしたり、ファイルヲ閉じたする
        // メモリの解放とは、その領域を使っていないと宣言すること
        drop(self.tokenizer.take());
        let _ = fs::remove_file(&self.path);
    }
}

fn assert_token(tokenizer: &mut Tokenizer, value: &[u8], kind: TokenType) {
    assert!(tokenizer.advance(), "expected token {value:?}");
    assert!(tokenizer.token_type() == Some(kind), "wrong type for token {value:?}");
    match kind {
        TokenType::KEYWORD => {
            // keywordで得た値の所有権はどうなる？
            let word: &[u8] = match tokenizer.keyword() {
                Keyword::Class => b"class",
                Keyword::Constructor => b"constructor",
                Keyword::Function => b"function",
                Keyword::Method => b"method",
                Keyword::Field => b"field",
                Keyword::Static => b"static",
                Keyword::Var => b"var",
                Keyword::Int => b"int",
                Keyword::Char => b"char",
                Keyword::Boolean => b"boolean",
                Keyword::Void => b"void",
                Keyword::True => b"true",
                Keyword::False => b"false",
                Keyword::Null => b"null",
                Keyword::This => b"this",
                Keyword::Let => b"let",
                Keyword::Do => b"do",
                Keyword::If => b"if",
                Keyword::Else => b"else",
                Keyword::While => b"while",
                Keyword::Return => b"return",
            };
            assert_eq!(word, value);
        }
        TokenType::SYMBOL => assert_eq!(&[tokenizer.symbol() as u8], value),
        TokenType::IDENTIFIER => assert_eq!(tokenizer.identifier().as_bytes(), value),
        TokenType::IntConst => {
            // int_valは整数をかえすけど、その型はisize？
            // .parseのジェネリクスFはいつisizeに決まったの？
            let expected: isize = std::str::from_utf8(value).unwrap().parse().unwrap();
            assert_eq!(tokenizer.int_val(), expected);
        }
        TokenType::StringConst => assert_eq!(tokenizer.string_val().as_bytes(), value),
    }
}

#[test]
fn advance_reads_all_keywords() {
    let words = "class constructor function method field static var int char boolean void true false null this let do if else while return";
    // ここのwordsは共有参照？なので、参照されている間はデータは変更できない？
    let mut input = Input::new(words.as_bytes());
    for word in words.split_whitespace() {
        assert_token(input.tokenizer(), word.as_bytes(), TokenType::KEYWORD);
    }
    assert!(!input.tokenizer().advance());
}

#[test]
fn advance_reads_all_symbols() {
    // Whitespace separates slash and asterisk so they do not start a comment.
    let symbols = b"{ } ( ) [ ] . , ; + - * / & | < > = ~";
    let mut input = Input::new(symbols);
    for byte in symbols.iter().copied().filter(|byte| *byte != b' ') {
        assert_token(input.tokenizer(), &[byte], TokenType::SYMBOL);
    }
    assert!(!input.tokenizer().advance());
}

// Rustはテストの関数に#[test]がいるの？
#[test]
fn skips_whitespace_and_both_comment_styles() {
    let mut input = Input::new(b" \t\r\n\x0c\x0b// line\r\n/* stars ** and / text */x");
    assert_token(input.tokenizer(), b"x", TokenType::IDENTIFIER);
    assert!(!input.tokenizer().advance());
}

#[test]
fn slash_before_another_token_is_preserved() {
    let mut input = Input::new(b"/x");
    assert_token(input.tokenizer(), b"/", TokenType::SYMBOL);
    assert_token(input.tokenizer(), b"x", TokenType::IDENTIFIER);
    assert!(!input.tokenizer().advance());
}

#[test]
fn slash_at_eof_is_a_token() {
    let mut input = Input::new(b"/");
    assert_token(input.tokenizer(), b"/", TokenType::SYMBOL);
}

#[test]
fn keywords_are_classified_as_keywords() {
    let mut input = Input::new(b"class return ");
    assert_token(input.tokenizer(), b"class", TokenType::KEYWORD);
    assert_token(input.tokenizer(), b"return", TokenType::KEYWORD);
}

#[test]
fn reads_identifiers_integers_and_adjacent_symbols() {
    let mut input = Input::new(b"foo_12=123;bar");
    assert_token(input.tokenizer(), b"foo_12", TokenType::IDENTIFIER);
    assert_token(input.tokenizer(), b"=", TokenType::SYMBOL);
    assert_token(input.tokenizer(), b"123", TokenType::IntConst);
    assert_token(input.tokenizer(), b";", TokenType::SYMBOL);
    assert_token(input.tokenizer(), b"bar", TokenType::IDENTIFIER);
    assert!(!input.tokenizer().advance());
}

#[test]
fn strings_preserve_utf8_whitespace_and_comment_markers() {
    let mut input = Input::new("\"あ // /* x */\"\"\";".as_bytes());
    assert_token(input.tokenizer(), "あ // /* x */".as_bytes(), TokenType::StringConst);
    assert_token(input.tokenizer(), b"", TokenType::StringConst);
    assert_token(input.tokenizer(), b";", TokenType::SYMBOL);
}

#[test]
fn empty_input_has_no_tokens() {
    let mut input = Input::new(b"");
    assert!(!input.tokenizer().advance());
}

#[test]
fn trailing_whitespace_and_comments_end_normally() {
    let mut input = Input::new(b"; \t/* done */\n");
    assert_token(input.tokenizer(), b";", TokenType::SYMBOL);
    assert!(!input.tokenizer().advance());
}

#[test]
fn line_comment_can_end_at_eof() {
    let mut input = Input::new(b"// no final newline");
    assert!(!input.tokenizer().advance());
}

#[test]
fn identifier_can_end_at_eof() {
    let mut input = Input::new(b"foo_12");
    assert_token(input.tokenizer(), b"foo_12", TokenType::IDENTIFIER);
}

#[test]
fn integer_can_end_at_eof() {
    let mut input = Input::new(b"123");
    assert_token(input.tokenizer(), b"123", TokenType::IntConst);
}

#[test]
#[should_panic(expected = "UnexpectedEof")]
fn advance_rejects_unterminated_block_comment() {
    let mut input = Input::new(b"/* unfinished");
    input.tokenizer().advance();
}

#[test]
#[should_panic(expected = "文字列がダブルクオテーションで閉じられていません")]
fn unterminated_string_is_rejected() {
    let mut input = Input::new(b"\"unfinished");
    input.tokenizer().advance();
}


#[test]
fn getters_return_current_token_without_advancing() {
    let mut input = Input::new("class { name_1 32767 \"あ // x\" \"\" }".as_bytes());
    let tokenizer = input.tokenizer();
    assert!(tokenizer.advance());
    assert!(matches!(tokenizer.keyword(), Keyword::Class));
    assert!(matches!(tokenizer.keyword(), Keyword::Class));
    assert!(tokenizer.advance());
    assert!(matches!(tokenizer.symbol(), Symbol::LeftBrace));
    assert!(tokenizer.advance());
    assert_eq!(tokenizer.identifier(), "name_1");
    assert!(tokenizer.advance());
    assert_eq!(tokenizer.int_val(), 32767);
    assert!(tokenizer.advance());
    assert_eq!(tokenizer.string_val(), "あ // x");
    assert!(tokenizer.advance());
    assert_eq!(tokenizer.string_val(), "");
    assert!(tokenizer.advance());
    assert!(matches!(tokenizer.symbol(), Symbol::RightBrace));
    assert!(!tokenizer.advance());
}

#[test]
fn getters_reject_wrong_token_types_and_missing_tokens() {
    // Use actual tokenization to check the public getters, including empty state.
    for source in [b"".as_slice(), b"class ", b"+", b"name ", b"12", b"\"x\""] {
        let mut input = Input::new(source);
        let tokenizer = input.tokenizer();
        if !source.is_empty() {
            assert!(tokenizer.advance());
        }
        let checks: [(TokenType, fn(&Tokenizer)); 5] = [
            (TokenType::KEYWORD, |t| { t.keyword(); }),
            (TokenType::SYMBOL, |t| { t.symbol(); }),
            (TokenType::IDENTIFIER, |t| { t.identifier(); }),
            (TokenType::IntConst, |t| { t.int_val(); }),
            (TokenType::StringConst, |t| { t.string_val(); }),
        ];
        for (expected, getter) in checks {
            let result = std::panic::catch_unwind(|| getter(tokenizer));
            assert_eq!(result.is_ok(), tokenizer.token_type() == Some(expected));
        }
    }
}

#[test]
fn int_val_rejects_overflow() {
    let mut input = Input::new(b"9999999999999999999999999999999999999999");
    let tokenizer = input.tokenizer();
    assert!(tokenizer.advance());
    assert!(std::panic::catch_unwind(|| tokenizer.int_val()).is_err());
}


#[test]
fn initial_state_and_repeated_eof_are_stable() {
    let mut input = Input::new(b"");
    let tokenizer = input.tokenizer();
    assert!(tokenizer.token_type().is_none());
    for _ in 0..3 {
        assert!(!tokenizer.advance());
        assert!(tokenizer.token_type().is_none());
    }
}

#[test]
fn keyword_prefixes_and_case_variants_are_identifiers() {
    let words = "Class CLASS className returnValue if_else _name x0";
    let mut input = Input::new(words.as_bytes());
    for word in words.split_whitespace() {
        assert_token(input.tokenizer(), word.as_bytes(), TokenType::IDENTIFIER);
    }
    assert!(!input.tokenizer().advance());
}

#[test]
fn comments_separate_tokens_without_whitespace() {
    let mut input = Input::new(b"foo/**/bar/* stars **/123// end\n+/*done*/");
    for (value, kind) in [
        (b"foo".as_slice(), TokenType::IDENTIFIER),
        (b"bar", TokenType::IDENTIFIER),
        (b"123", TokenType::IntConst),
        (b"+", TokenType::SYMBOL),
    ] {
        assert_token(input.tokenizer(), value, kind);
    }
    assert!(!input.tokenizer().advance());
}

#[test]
fn line_comments_end_at_each_line_ending() {
    for ending in [b"\n".as_slice(), b"\r", b"\r\n"] {
        let mut source = b"// ignore".to_vec();
        source.extend_from_slice(ending);
        source.extend_from_slice(b"return;");
        let mut input = Input::new(&source);
        assert_token(input.tokenizer(), b"return", TokenType::KEYWORD);
        assert_token(input.tokenizer(), b";", TokenType::SYMBOL);
        assert!(!input.tokenizer().advance());
    }
}

#[test]
fn integers_preserve_following_tokens() {
    let mut input = Input::new(b"0 00042 32767-12;123abc");
    for (value, kind) in [
        (b"0".as_slice(), TokenType::IntConst),
        (b"00042", TokenType::IntConst),
        (b"32767", TokenType::IntConst),
        (b"-", TokenType::SYMBOL),
        (b"12", TokenType::IntConst),
        (b";", TokenType::SYMBOL),
        (b"123", TokenType::IntConst),
        (b"abc", TokenType::IDENTIFIER),
    ] {
        assert_token(input.tokenizer(), value, kind);
    }
    assert!(!input.tokenizer().advance());
}

#[test]
fn tokenizes_a_complete_jack_program() {
    let mut input = Input::new(b"class Main { function void main() { var int n; let n=42; do Output.printString(\"hi\"); return; } }");
    let expected = [
        ("class", TokenType::KEYWORD), ("Main", TokenType::IDENTIFIER),
        ("{", TokenType::SYMBOL), ("function", TokenType::KEYWORD),
        ("void", TokenType::KEYWORD), ("main", TokenType::IDENTIFIER),
        ("(", TokenType::SYMBOL), (")", TokenType::SYMBOL), ("{", TokenType::SYMBOL),
        ("var", TokenType::KEYWORD), ("int", TokenType::KEYWORD),
        ("n", TokenType::IDENTIFIER), (";", TokenType::SYMBOL),
        ("let", TokenType::KEYWORD), ("n", TokenType::IDENTIFIER),
        ("=", TokenType::SYMBOL), ("42", TokenType::IntConst), (";", TokenType::SYMBOL),
        ("do", TokenType::KEYWORD), ("Output", TokenType::IDENTIFIER),
        (".", TokenType::SYMBOL), ("printString", TokenType::IDENTIFIER),
        ("(", TokenType::SYMBOL), ("hi", TokenType::StringConst),
        (")", TokenType::SYMBOL), (";", TokenType::SYMBOL),
        ("return", TokenType::KEYWORD), (";", TokenType::SYMBOL),
        ("}", TokenType::SYMBOL), ("}", TokenType::SYMBOL),
    ];
    for (value, kind) in expected {
        assert_token(input.tokenizer(), value.as_bytes(), kind);
    }
    for _ in 0..3 {
        assert!(!input.tokenizer().advance());
    }
}

#[test]
fn tokens_and_comments_can_cross_reader_buffer_boundaries() {
    let identifier = "a".repeat(20_000);
    let text = "あ".repeat(10_000);
    let comment = "*x/".repeat(10_000);
    let source = format!("/*{comment}*/{identifier}\"{text}\";");
    let mut input = Input::new(source.as_bytes());
    assert_token(input.tokenizer(), identifier.as_bytes(), TokenType::IDENTIFIER);
    assert_token(input.tokenizer(), text.as_bytes(), TokenType::StringConst);
    assert_token(input.tokenizer(), b";", TokenType::SYMBOL);
    assert!(!input.tokenizer().advance());
}

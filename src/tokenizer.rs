use std::{fs::File, io::{self, BufRead, BufReader, Read}};
use strum::{AsRefStr, EnumString, FromRepr};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokenType {
    KEYWORD,
    SYMBOL,
    IDENTIFIER,
    IntConst,
    StringConst,
}

// derive: トレイトの実装を自動生成する
#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumString, AsRefStr)]
#[strum(serialize_all = "lowercase")]
pub(crate) enum Keyword {
    Class,
    Constructor,
    Function,
    Method,
    Field,
    Static,
    Var,
    Int,
    Char,
    Boolean,
    Void,
    True,
    False,
    Null,
    This,
    Let,
    Do,
    If,
    Else,
    While,
    Return,
}

impl Keyword {
    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        std::str::from_utf8(bytes).ok()?.parse().ok()
    }

    fn contains(bytes: &[u8]) -> bool {
        Self::from_bytes(bytes).is_some()
    }

    fn as_bytes(&self) -> &[u8] {
        self.as_ref().as_bytes()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, FromRepr)]
#[repr(u8)]
pub(crate) enum Symbol {
    LeftBrace = b'{',
    RightBrace = b'}',
    LeftParen = b'(',
    RightParen = b')',
    LeftBracket = b'[',
    RightBracket = b']',
    Dot = b'.',
    Comma = b',',
    Semicolon = b';',
    Plus = b'+',
    Minus = b'-',
    Asterisk = b'*',
    Slash = b'/',
    Ampersand = b'&',
    Pipe = b'|',
    LessThan = b'<',
    GreaterThan = b'>',
    Equal = b'=',
    Tilde = b'~',
}

// impl Symbolとはどういう構文?
// Symbol型にメソッドを生やせる。Symbol型とは？
// クレートとは？
// Rustのコンパイルの単位.実行プログラムやライブラリを構成
// 入り口のRustソースファイル(クレートルート)が必要で、modで読み込まれるコードをまとめた単位
// Selfとは何を示している？
// Self: 型。selfの場合、インスタンスを指す。
// packageはCargoで管理する単位。モジュールはコードを整理する単位。

impl Symbol {
    fn contains(ch: u8) -> bool {
        Self::from_repr(ch).is_some()
    }
}
struct Token {
    value: Vec<u8>,
    token_type: TokenType
}

// R: Read = R extends Read
pub(crate) struct Tokenizer {
    reader: BufReader<File>,
    current_token: Option<Token>,
    next_token: Option<Token>,
}

impl Tokenizer {
    pub fn new(file: File) -> Self {
        Self {
            reader: BufReader::new(file),
            current_token: None,
            next_token: None
        }
    }

    pub fn advance(&mut self) -> bool {
        self.has_more_token()
    }

    fn has_more_token(&mut self) -> bool {
        let r: Result<Option<u8>, io::Error> = self.read_token_start();

        if r.is_err() {
            panic!("エラー発生{:?}", r.unwrap_err());
        }

        let ch: Option<u8> = r.unwrap();

        let Some(ch) = ch else {
            return false
        };

        if ch == b'"' {
            self.current_token = Some(Token {
                value: self.read_string(),
                token_type: TokenType::StringConst
            });
            return true
        }

        if ch.is_ascii_digit() {
            self.current_token = Some(Token {
                value: self.read_digit(ch),
                token_type: TokenType::IntConst
            });
            return true
        }

        if self.is_symbol(ch) {
            self.current_token = Some(Token {
                value: vec!(ch),
                token_type: TokenType::SYMBOL
            });
            return true
        }

        let word: Vec<u8> = self.read_word(ch);
        
        // 参照外し型強制
        // VecがDerefトレイトを実装しており、&Vec<u8> -> &[u8]が起きている
        // Vec<u8>は配列データへのポインタ. &Vec<u8>は前述の配列データを管理するデータへのポインタ
        // &[u8]は配列データへのポインタ。参照。
        if Keyword::contains(&word) {
            self.current_token = Some(Token {
                value: word,
                token_type: TokenType::KEYWORD
            });
            return true
        }

        self.current_token = Some(Token {
            value: word,
            token_type: TokenType::IDENTIFIER
        });
        return true
    }

    // &selfはインスタンス自身. &selfで読むために借りる. &mut selfは変更するために借りる
    // selfは所有権を受け取る
    fn read_token_start(&mut self) -> io::Result<Option<u8>> {
        // mutは可変にするという意味
        let mut buf: [u8; 1] = [0u8; 1];
        loop {
            // bufへの参照を渡す
            if let Err(err) = self.reader.read_exact(&mut buf) {
                if err.kind() == io::ErrorKind::UnexpectedEof {
                    return Ok(None);
                }
                return Err(err);
            }
            let byte: u8 = buf[0];
            match byte {
                // \x: 16進数. 0C: 12
                b' ' | b'\t' | b'\r' | b'\n' | b'\x0C' | b'\x0B' => { continue; }
                b'/' =>  {}
                _ => {return Ok(Some(byte))}
            }
            // .first: Option<&u8>, .copied: Option<u8>
            let next: Option<u8> = self.reader.fill_buf()?.first().copied();
            
            if next.is_none() {
                return Ok(Some(byte))
            }
            if next != Some(b'/') && next != Some(b'*') {
                return Ok(Some(byte))
            }

            self.reader.read_exact(&mut buf)?;
            let kind: u8 = buf[0];

            let mut previous: u8 = 0;

            loop {
                if let Err(err) = self.reader.read_exact(&mut buf) {
                    if kind == b'/' && err.kind() == io::ErrorKind::UnexpectedEof {
                        return Ok(None);
                    }
                    return Err(err);
                }

                let ch: u8 = buf[0];
                if kind == b'/' && (ch == b'\n' || ch == b'\r') {
                    break;
                } 
                if kind == b'*' && previous == b'*' && ch == b'/' {
                    break;
                } 
                
                previous = ch
            }
        }
    }

    fn read_string(&mut self) -> Vec<u8> {
        let mut bytes: Vec<u8> = Vec::new();
        let mut buf: [u8; 1] = [0u8; 1]; 

        loop {
            let r: Result<(), io::Error> = self.reader.read_exact(&mut buf);

            if r.is_err() {
                let err = r.unwrap_err();
                if err.kind() == io::ErrorKind::UnexpectedEof {
                    panic!("文字列がダブルクオテーションで閉じられていません");
                }
                panic!("エラー発生{:?}", err)
            }
            let ch: u8 = buf[0];

            if ch == b'"' {
                return bytes;
            }

            bytes.push(ch);
        }
    }

    fn read_digit(&mut self, first: u8) -> Vec<u8> {
        let mut token: Vec<u8> = Vec::new();
        token.push(first);
        let mut buf: [u8; 1] = [0u8; 1];

        loop {
            let r: Result<&[u8], io::Error> = self.reader.fill_buf();
            if let Err(err) = &r {
                if err.kind() == io::ErrorKind::UnexpectedEof {
                    break;
                }
            }
            let next: Option<u8> = r.unwrap().first().copied();
            let Some(next) = next else {
                break;
            };
            if !next.is_ascii_digit() {
                break;
            }
            let result: Result<(), io::Error> = self.reader.read_exact(&mut buf);
            
            if let Err(err) = result {
                panic!("digitを読み込めませんんでした。{:?}", err);
            };
            token.push(buf[0]);
        }
        return token;
    }

    fn is_symbol(&self, ch: u8) -> bool {
        return Symbol::contains(ch);
    }

    fn read_word(&mut self, first: u8) -> Vec<u8> {
        let mut token = Vec::new();
        token.push(first);
        let mut buf: [u8; 1] = [0u8; 1];

        loop {
            let result = self.reader.fill_buf();

            if let Err(err) = &result {
                if err.kind() == io::ErrorKind::UnexpectedEof {
                    panic!("予期しないEOFです")
                }
            }
            
            let Some(next) = result.unwrap().first().copied() else {
                break;
            };

            if !self.is_identifier_char(next) {
                break;
            }

            let result = self.reader.read_exact(&mut buf);

            if let Err(err) = result {
                panic!("エラーが発生しました{:?}", err)
            }

            token.push(buf[0]);
        }

        return token;
    }

    fn is_identifier_char(&self, ch: u8) -> bool {
        (ch >= b'a' && ch <= b'z')
            || (ch >= b'A' && ch <= b'Z')
            || (ch >= b'0' && ch <= b'9')
            || ch == b'_'
    }

    // Option<&TokenType>にすると、呼び出し元で借りている間(共有参照)、可変借用できない(変数を変更できない)。tokenを前に進めれない。
    // 可変借用=所有権を渡さずに、値を変更できる参照を渡す。
    // token_typeを呼び出し元で参照している間は、has_more_tokenは呼び出せない。

    fn current_token_as(&self, expected: TokenType, message: &str) -> &Token {
        self.current_token
            .as_ref()
            .filter(|token| token.token_type == expected)
            .expect(message)
    }

    pub fn keyword(&self) -> Keyword {
        let token = self.current_token_as(TokenType::KEYWORD, "現在のトークンはkeywordではありません");
        Keyword::from_bytes(&token.value).expect("不正なキーワードです")
    }

    pub fn symbol(&self) -> Symbol {
        let token = self.current_token_as(TokenType::SYMBOL, "現在のトークンはシンボルではありません");
        let [byte] = token.value.as_slice() else {
            panic!("不正なシンボルです");
        };
        Symbol::from_repr(*byte).expect("不正なシンボルです")
    }

    pub fn identifier(&self) -> &str {
        let token = self.current_token_as(TokenType::IDENTIFIER, "現在のトークンは識別子ではありません");
        std::str::from_utf8(&token.value).expect("不正なUTF-8です")
    }

    pub fn int_val(&self) -> isize {
        let token = self.current_token_as(TokenType::IntConst, "現在のトークンは整数定数ではありません");
        std::str::from_utf8(&token.value)
            .expect("不正なUTF-8です")
            .parse()
            .expect("整数に変換できません")
    }

    pub fn string_val(&self) -> &str {
        let token = self.current_token_as(TokenType::StringConst, "現在のトークンは文字列定数ではありません");
        std::str::from_utf8(&token.value).expect("不正なUTF-8です")
    }

    pub fn token_type(&self) -> Option<TokenType> {
        let Some(token) = &self.current_token else {
            return None
        };
        return Some(token.token_type)
    }
}

#[cfg(test)]
#[path = "tokenizer_tests.rs"]
mod tests;

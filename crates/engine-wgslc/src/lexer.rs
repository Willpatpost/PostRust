//! The WGSL lexer for the measured subset.
//!
//! It recognizes the corpus's tokens and nothing silently: an
//! unsupported character, number form, or unterminated comment is a
//! typed refusal with a source location. Comments (including nested
//! block comments) and the `// @core:` composition anchors are consumed
//! as trivia — composition stays byte-level in build.rs, so the
//! frontend only ever sees composed text.

use crate::error::{CompileError, Span, rule};
use crate::ir::IntKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyword {
    Fn,
    Struct,
    Var,
    Let,
    Return,
    If,
    Else,
    Loop,
    For,
    While,
    Break,
    Continue,
    Switch,
    Case,
    Default,
    Fallthrough,
    Discard,
    Const,
    Override,
    Enable,
    Diagnostic,
    ConstAssert,
    Alias,
    Continuing,
    True,
    False,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    Ident(String),
    Int { value: u64, kind: IntKind },
    Float(f32),
    Keyword(Keyword),
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
    EqualEqual,
    NotEqual,
    AndAnd,
    OrOr,
    Amp,
    Pipe,
    Caret,
    Tilde,
    Bang,
    Plus,
    Minus,
    PlusPlus,
    MinusMinus,
    Star,
    Slash,
    Percent,
    ShiftLeft,
    ShiftRight,
    Assign,
    PlusAssign,
    MinusAssign,
    StarAssign,
    SlashAssign,
    PercentAssign,
    AmpAssign,
    PipeAssign,
    CaretAssign,
    ShiftLeftAssign,
    ShiftRightAssign,
    Arrow,
    Colon,
    Semicolon,
    Comma,
    Dot,
    At,
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    #[must_use]
    pub fn is_keyword(&self, keyword: Keyword) -> bool {
        self.kind == TokenKind::Keyword(keyword)
    }
}

pub struct Lexer<'a> {
    file: &'a str,
    chars: std::iter::Peekable<std::str::CharIndices<'a>>,
    offset: u32,
    line: u32,
    column: u32,
}

impl<'a> Lexer<'a> {
    #[must_use]
    pub fn new(file: &'a str, source: &'a str) -> Self {
        Self {
            file,
            chars: source.char_indices().peekable(),
            offset: 0,
            line: 1,
            column: 1,
        }
    }

    pub fn tokenize(mut self) -> Result<Vec<Token>, CompileError> {
        let mut tokens = Vec::new();
        loop {
            let token = self.next_token()?;
            let done = token.kind == TokenKind::Eof;
            tokens.push(token);
            if done {
                return Ok(tokens);
            }
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.chars.peek().map(|(_, ch)| *ch)
    }

    fn peek_at(&self, distance: usize) -> Option<char> {
        self.chars.clone().nth(distance).map(|(_, ch)| ch)
    }

    fn bump(&mut self) -> Option<char> {
        let (_, ch) = self.chars.next()?;
        self.offset += ch.len_utf8() as u32;
        if ch == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(ch)
    }

    fn error(&self, line: u32, column: u32, rule: &'static str, message: String) -> CompileError {
        CompileError::new(self.file, line, column, rule, message)
    }

    fn skip_trivia(&mut self) -> Result<(), CompileError> {
        loop {
            match self.peek() {
                Some(ch) if ch.is_whitespace() => {
                    self.bump();
                }
                Some('/') if self.peek_at(1) == Some('/') => {
                    self.bump();
                    self.bump();
                    while let Some(ch) = self.peek() {
                        if ch == '\n' {
                            break;
                        }
                        self.bump();
                    }
                }
                Some('/') if self.peek_at(1) == Some('*') => {
                    let line = self.line;
                    let column = self.column;
                    self.bump();
                    self.bump();
                    let mut depth = 1u32;
                    while depth > 0 {
                        match self.bump() {
                            None => {
                                return Err(self.error(
                                    line,
                                    column,
                                    rule::LEX_UNTERMINATED_COMMENT,
                                    "unterminated block comment".to_string(),
                                ));
                            }
                            Some('/') if self.peek() == Some('*') => {
                                self.bump();
                                depth += 1;
                            }
                            Some('*') if self.peek() == Some('/') => {
                                self.bump();
                                depth -= 1;
                            }
                            Some(_) => {}
                        }
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    fn next_token(&mut self) -> Result<Token, CompileError> {
        self.skip_trivia()?;
        let start = self.offset;
        let line = self.line;
        let column = self.column;
        let Some(ch) = self.bump() else {
            return Ok(Token {
                kind: TokenKind::Eof,
                span: Span::empty(start),
            });
        };
        let kind = match ch {
            '(' => TokenKind::LParen,
            ')' => TokenKind::RParen,
            '{' => TokenKind::LBrace,
            '}' => TokenKind::RBrace,
            '[' => TokenKind::LBracket,
            ']' => TokenKind::RBracket,
            ',' => TokenKind::Comma,
            ';' => TokenKind::Semicolon,
            ':' => TokenKind::Colon,
            '.' => TokenKind::Dot,
            '@' => TokenKind::At,
            '~' => TokenKind::Tilde,
            '+' => match self.peek() {
                Some('=') => {
                    self.bump();
                    TokenKind::PlusAssign
                }
                Some('+') => {
                    self.bump();
                    TokenKind::PlusPlus
                }
                _ => TokenKind::Plus,
            },
            '-' => match self.peek() {
                Some('>') => {
                    self.bump();
                    TokenKind::Arrow
                }
                Some('=') => {
                    self.bump();
                    TokenKind::MinusAssign
                }
                Some('-') => {
                    self.bump();
                    TokenKind::MinusMinus
                }
                _ => TokenKind::Minus,
            },
            '*' => match self.peek() {
                Some('=') => {
                    self.bump();
                    TokenKind::StarAssign
                }
                _ => TokenKind::Star,
            },
            '/' => match self.peek() {
                Some('=') => {
                    self.bump();
                    TokenKind::SlashAssign
                }
                _ => TokenKind::Slash,
            },
            '%' => match self.peek() {
                Some('=') => {
                    self.bump();
                    TokenKind::PercentAssign
                }
                _ => TokenKind::Percent,
            },
            '=' => match self.peek() {
                Some('=') => {
                    self.bump();
                    TokenKind::EqualEqual
                }
                _ => TokenKind::Assign,
            },
            '!' => match self.peek() {
                Some('=') => {
                    self.bump();
                    TokenKind::NotEqual
                }
                _ => TokenKind::Bang,
            },
            '<' => match self.peek() {
                Some('=') => {
                    self.bump();
                    TokenKind::LessEqual
                }
                Some('<') => {
                    self.bump();
                    if self.peek() == Some('=') {
                        self.bump();
                        TokenKind::ShiftLeftAssign
                    } else {
                        TokenKind::ShiftLeft
                    }
                }
                _ => TokenKind::Less,
            },
            '>' => match self.peek() {
                Some('=') => {
                    self.bump();
                    TokenKind::GreaterEqual
                }
                Some('>') => {
                    self.bump();
                    if self.peek() == Some('=') {
                        self.bump();
                        TokenKind::ShiftRightAssign
                    } else {
                        TokenKind::ShiftRight
                    }
                }
                _ => TokenKind::Greater,
            },
            '&' => match self.peek() {
                Some('&') => {
                    self.bump();
                    TokenKind::AndAnd
                }
                Some('=') => {
                    self.bump();
                    TokenKind::AmpAssign
                }
                _ => TokenKind::Amp,
            },
            '|' => match self.peek() {
                Some('|') => {
                    self.bump();
                    TokenKind::OrOr
                }
                Some('=') => {
                    self.bump();
                    TokenKind::PipeAssign
                }
                _ => TokenKind::Pipe,
            },
            '^' => match self.peek() {
                Some('=') => {
                    self.bump();
                    TokenKind::CaretAssign
                }
                _ => TokenKind::Caret,
            },
            '0'..='9' => self.number(start, line, column, ch)?,
            'a'..='z' | 'A'..='Z' | '_' => self.identifier(ch),
            _ => {
                return Err(self.error(
                    line,
                    column,
                    rule::LEX_UNEXPECTED_CHAR,
                    format!("unexpected character {ch:?}"),
                ));
            }
        };
        Ok(Token {
            kind,
            span: Span::new(start, self.offset),
        })
    }

    fn identifier(&mut self, first: char) -> TokenKind {
        let mut text = String::new();
        text.push(first);
        while let Some(ch) = self.peek() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                text.push(ch);
                self.bump();
            } else {
                break;
            }
        }
        TokenKind::Keyword(match text.as_str() {
            "fn" => Keyword::Fn,
            "struct" => Keyword::Struct,
            "var" => Keyword::Var,
            "let" => Keyword::Let,
            "return" => Keyword::Return,
            "if" => Keyword::If,
            "else" => Keyword::Else,
            "loop" => Keyword::Loop,
            "for" => Keyword::For,
            "while" => Keyword::While,
            "break" => Keyword::Break,
            "continue" => Keyword::Continue,
            "switch" => Keyword::Switch,
            "case" => Keyword::Case,
            "default" => Keyword::Default,
            "fallthrough" => Keyword::Fallthrough,
            "discard" => Keyword::Discard,
            "const" => Keyword::Const,
            "override" => Keyword::Override,
            "enable" => Keyword::Enable,
            "diagnostic" => Keyword::Diagnostic,
            "const_assert" => Keyword::ConstAssert,
            "alias" => Keyword::Alias,
            "continuing" => Keyword::Continuing,
            "true" => Keyword::True,
            "false" => Keyword::False,
            _ => return TokenKind::Ident(text),
        })
    }

    fn number(
        &mut self,
        start: u32,
        line: u32,
        column: u32,
        first: char,
    ) -> Result<TokenKind, CompileError> {
        let mut text = String::new();
        text.push(first);
        if first == '0' && matches!(self.peek(), Some('x' | 'X')) {
            text.push('x');
            self.bump();
            let mut digits = 0u32;
            let mut value = 0u64;
            while let Some(ch) = self.peek() {
                let digit = match ch {
                    '0'..='9' => ch as u32 - '0' as u32,
                    'a'..='f' => ch as u32 - 'a' as u32 + 10,
                    'A'..='F' => ch as u32 - 'A' as u32 + 10,
                    '_' => {
                        self.bump();
                        continue;
                    }
                    _ => break,
                };
                self.bump();
                digits += 1;
                value = value
                    .checked_mul(16)
                    .and_then(|v| v.checked_add(u64::from(digit)))
                    .ok_or_else(|| {
                        self.error(
                            line,
                            column,
                            rule::LEX_NUMBER_RANGE,
                            "hexadecimal integer literal is too large".to_string(),
                        )
                    })?;
            }
            if digits == 0 {
                return Err(self.error(
                    line,
                    column,
                    rule::LEX_INVALID_NUMBER,
                    "hexadecimal literal has no digits".to_string(),
                ));
            }
            let kind = self.integer_suffix(line, column)?;
            if let Some(ch) = self.peek()
                && (ch == '.' || ch == 'p' || ch == 'P')
            {
                return Err(self.error(
                    line,
                    column,
                    rule::LEX_INVALID_NUMBER,
                    "hexadecimal floating-point literals are outside the measured subset"
                        .to_string(),
                ));
            }
            return Ok(TokenKind::Int { value, kind });
        }

        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() || ch == '_' {
                if ch != '_' {
                    text.push(ch);
                }
                self.bump();
            } else {
                break;
            }
        }
        let mut is_float = false;
        if self.peek() == Some('.') {
            is_float = true;
            text.push('.');
            self.bump();
            while let Some(ch) = self.peek() {
                if ch.is_ascii_digit() || ch == '_' {
                    if ch != '_' {
                        text.push(ch);
                    }
                    self.bump();
                } else {
                    break;
                }
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            is_float = true;
            text.push('e');
            self.bump();
            if matches!(self.peek(), Some('+' | '-')) {
                let sign = self.bump().unwrap();
                text.push(sign);
            }
            let exponent_start = text.len();
            while let Some(ch) = self.peek() {
                if ch.is_ascii_digit() || ch == '_' {
                    if ch != '_' {
                        text.push(ch);
                    }
                    self.bump();
                } else {
                    break;
                }
            }
            if text.len() == exponent_start {
                return Err(self.error(
                    line,
                    column,
                    rule::LEX_INVALID_NUMBER,
                    "exponent has no digits".to_string(),
                ));
            }
        }

        let suffix = match self.peek() {
            Some('f') => {
                self.bump();
                Some('f')
            }
            Some('u') => {
                self.bump();
                Some('u')
            }
            Some('i') => {
                self.bump();
                Some('i')
            }
            Some('h') => {
                self.bump();
                return Err(self.error(
                    line,
                    column,
                    rule::LEX_INVALID_NUMBER,
                    "f16 literals are outside the measured subset".to_string(),
                ));
            }
            _ => None,
        };
        if let Some(ch) = self.peek()
            && (ch.is_ascii_alphanumeric() || ch == '_')
        {
            return Err(self.error(
                line,
                column,
                rule::LEX_INVALID_NUMBER,
                format!("malformed numeric literal {text}{suffix:?}{ch}"),
            ));
        }

        if is_float || suffix == Some('f') {
            if matches!(suffix, Some('u' | 'i')) {
                return Err(self.error(
                    line,
                    column,
                    rule::LEX_INVALID_NUMBER,
                    "an integer suffix cannot follow a floating-point literal".to_string(),
                ));
            }
            let mut normalized = text;
            if normalized.ends_with('.') {
                normalized.push('0');
            }
            if let Some(exponent) = normalized.find('e') {
                let mantissa = &normalized[..exponent];
                if mantissa.ends_with('.') {
                    normalized.insert(exponent, '0');
                }
            }
            let value = normalized.parse::<f32>().map_err(|_| {
                self.error(
                    line,
                    column,
                    rule::LEX_INVALID_NUMBER,
                    format!("malformed floating-point literal {normalized}"),
                )
            })?;
            if !value.is_finite() {
                return Err(self.error(
                    line,
                    column,
                    rule::LEX_NUMBER_RANGE,
                    "floating-point literal is not finite".to_string(),
                ));
            }
            return Ok(TokenKind::Float(value));
        }

        let value = text.parse::<u64>().map_err(|_| {
            self.error(
                line,
                column,
                rule::LEX_NUMBER_RANGE,
                format!("integer literal {text} is out of range"),
            )
        })?;
        let kind = match suffix {
            Some('u') => IntKind::U32,
            Some('i') => IntKind::I32,
            _ => IntKind::Abstract,
        };
        let _ = start;
        Ok(TokenKind::Int { value, kind })
    }

    fn integer_suffix(&mut self, line: u32, column: u32) -> Result<IntKind, CompileError> {
        match self.peek() {
            Some('u') => {
                self.bump();
                Ok(IntKind::U32)
            }
            Some('i') => {
                self.bump();
                Ok(IntKind::I32)
            }
            Some('f' | 'h') => Err(self.error(
                line,
                column,
                rule::LEX_INVALID_NUMBER,
                "this suffix is not valid on an integer literal".to_string(),
            )),
            _ => Ok(IntKind::Abstract),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<TokenKind> {
        Lexer::new("test", source)
            .tokenize()
            .unwrap()
            .into_iter()
            .map(|token| token.kind)
            .collect()
    }

    #[test]
    fn lexes_the_corpus_number_forms() {
        assert_eq!(
            kinds("0 0u 11u 0.0 0.0f 1.5 1.0e-3 0xffu"),
            vec![
                TokenKind::Int {
                    value: 0,
                    kind: IntKind::Abstract
                },
                TokenKind::Int {
                    value: 0,
                    kind: IntKind::U32
                },
                TokenKind::Int {
                    value: 11,
                    kind: IntKind::U32
                },
                TokenKind::Float(0.0),
                TokenKind::Float(0.0),
                TokenKind::Float(1.5),
                TokenKind::Float(1.0e-3),
                TokenKind::Int {
                    value: 255,
                    kind: IntKind::U32
                },
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn nested_block_comments_are_trivia() {
        assert_eq!(
            kinds("a /* outer /* inner */ still outer */ b"),
            vec![
                TokenKind::Ident("a".to_string()),
                TokenKind::Ident("b".to_string()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn core_anchors_are_line_comments() {
        assert_eq!(
            kinds("// @core:frame_params\n@group(0)"),
            vec![
                TokenKind::At,
                TokenKind::Ident("group".to_string()),
                TokenKind::LParen,
                TokenKind::Int {
                    value: 0,
                    kind: IntKind::Abstract
                },
                TokenKind::RParen,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn errors_carry_line_and_column() {
        let error = Lexer::new("t.wgsl", "let x = 1;\n  $")
            .tokenize()
            .unwrap_err();
        assert_eq!((error.line, error.column), (2, 3));
        assert_eq!(error.rule, rule::LEX_UNEXPECTED_CHAR);
    }

    #[test]
    fn unterminated_block_comment_refuses() {
        let error = Lexer::new("t.wgsl", "/* open").tokenize().unwrap_err();
        assert_eq!(error.rule, rule::LEX_UNTERMINATED_COMMENT);
    }
}

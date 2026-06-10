pub mod token;

use std::iter::Peekable;
use std::str::CharIndices;

use token::{Token, TokenKind, Span};

#[derive(Clone)]
pub struct Lexer<'a> {
    source: &'a SourceFile,
    chars: Peekable<CharIndices<'a>>,
    pub line_offsets: Vec<usize>
}

impl<'a> Lexer<'a> {
    pub fn new(source: &'a SourceFile) -> Self {
        Self {
            chars: source.contents.char_indices().peekable(),
            source,
            line_offsets: vec![0]
        }
    }

    fn peek_char(&mut self) -> Option<char> {
        self.chars.peek().map(|(_, c)| *c)
    }

    fn valid_atom_char(&self, ch: char) -> bool {
        ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'
    }
}

impl<'a> Iterator for Lexer<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let (start, ch) = self.chars.next()?;

            // skip whitespace
            if ch == '\n' {
                self.line_offsets.push(start + 1);
                continue;
            } else if ch.is_ascii_whitespace() {
                continue;
            }

            let (kind, end) = match ch {
                '(' => (TokenKind::LParen, start + 1),
                ')' => (TokenKind::RParen, start + 1),
                '[' => (TokenKind::LBrack, start + 1),
                ']' => (TokenKind::RBrack, start + 1),
                '{' => (TokenKind::LBrace, start + 1),
                '}' => (TokenKind::RBrace, start + 1),
                '+' => (TokenKind::Add, start + 1),
                '*' => (TokenKind::Mul, start + 1),
                '.' => {
                    if self.peek_char() == Some('.') {
                        self.chars.next();
                        (TokenKind::Rest, start + 2)
                    } else {
                        panic!("Unexpected character '.', did you mean '..'?")
                    }
                },
                '/' => {
                    if self.peek_char() == Some('*') {
                        self.chars.next();
                        let mut end = start + 1;

                        if self.peek_char() == Some('*') {  // Doc-Block comment
                            self.chars.next();
                            while let Some((i, c)) = self.chars.next() {
                                if c == '\n' {
                                    self.line_offsets.push(i + 1);
                                    continue;
                                }
                                if c == '*' && self.peek_char() == Some('/') {
                                    self.chars.next();
                                    end = i + 2;
                                    break;
                                }
                            }
                            (TokenKind::DocBlock(Lexer::clean_docblock(&self.source.contents[start+3..end-2])), end)
                        } else {                            // Multi-line comment
                            while let Some((i, c)) = self.chars.next() {
                                if c == '\n' {
                                    self.line_offsets.push(i + 1);
                                    continue;
                                }
                                if c == '*' && self.peek_char() == Some('/') {
                                    self.chars.next();
                                    end = i + 2;
                                    break;
                                }
                            }
                            (TokenKind::Comment, end)
                        }
                    } else {
                        (TokenKind::Div, start + 1)
                    }
                },
                '|' => (TokenKind::Concat, start + 1),
                '=' => (TokenKind::Equal, start + 1),
                '!' => (TokenKind::Not, start + 1),
                '?' => (TokenKind::Inspect, start + 1),
                ';' => (TokenKind::Semicolon, start + 1),
                '-' => {
                    if self.peek_char() == Some('>') {
                        self.chars.next();
                        (TokenKind::Arrow, start + 2)
                    } else {
                        (TokenKind::Sub, start + 1)
                    }
                },
                '<' => {
                    if self.peek_char() == Some('=') {
                        self.chars.next();
                        (TokenKind::LessEq, start + 2)
                    } else {
                        (TokenKind::Less, start + 1)
                    }
                },
                '>' => {
                    if self.peek_char() == Some('=') {
                        self.chars.next();
                        (TokenKind::GreaterEq, start + 2)
                    } else {
                        (TokenKind::Greater, start + 1)
                    }
                },
                '~' => {
                    if self.peek_char() == Some('>') {
                        self.chars.next();
                        (TokenKind::Pipeline, start + 2)
                    } else {
                        panic!("Invalid '~' (did you mean '~>')")
                    }
                },
                ':' => {
                    let next_char = self.peek_char();

                    if let Some(c) = next_char {
                        if c == '=' {
                            self.chars.next();
                            (TokenKind::Assignment, start + 2)
                        } else if self.valid_atom_char(c) {
                            let mut end = start + 1;

                            while let Some((i, c)) = self.chars.peek().copied() {
                                if self.valid_atom_char(c) {
                                    self.chars.next();
                                    end = i + 1;
                                } else {
                                    break;
                                }
                            }

                            (TokenKind::Symbol(&self.source.contents[start+1..end]), end)
                        } else {
                            panic!("Unexpected character '{}'", ch)
                        }
                    } else {
                        panic!("Unexpected end of input");
                    }
                },
                '"' => {
                    let mut end = start + 1;

                    while let Some((i, c)) = self.chars.peek().copied() {
                        if c == '"' {
                            self.chars.next();
                            break;
                        } else {
                            self.chars.next();
                            end = i + 1;
                        }
                    }

                    (TokenKind::StringLiteral(&self.source.contents[start+1..end]), end)
                },
                '\'' => {
                    let mut end = start + 1;

                    while let Some((i, c)) = self.chars.peek().copied() {
                        if c == '\'' {
                            self.chars.next();
                            break;
                        } else {
                            self.chars.next();
                            end = i + 1;
                        }
                    }

                    (TokenKind::StringLiteral(&self.source.contents[start+1..end]), end)
                },
                c if c.is_ascii_digit() => {
                    let mut end = start + 1;
                    let mut is_float = false;

                    while let Some((i, c)) = self.chars.peek().copied() {
                        if c.is_ascii_digit() {
                            self.chars.next();
                            end = i + 1;
                        } else if c == '.' {
                            if is_float {
                                panic!("Can't have multiple decimal points in a float literal");
                            }
                            self.chars.next();
                            end = i + 1;
                            is_float = true;
                        } else {
                            break;
                        }
                    }

                    let slice = &self.source.contents[start..end];

                    if is_float {
                        (TokenKind::FloatLiteral(slice), end)
                    } else {
                        (TokenKind::IntLiteral(slice), end)
                    }
                },
                c if c.is_ascii_alphabetic() || c == '_' => {
                    let mut end = start + 1;

                    while let Some((i, c)) = self.chars.peek().copied() {
                        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                            self.chars.next();
                            end = i + 1;
                        } else {
                            break;
                        }
                    }

                    let slice = &self.source.contents[start..end];

                    if slice == "true"
                        || slice == "false" {
                        (TokenKind::BoolLiteral(slice), end)
                    } else {
                        (TokenKind::Atom(slice), end)
                    }
                },
                _ => panic!("Unexpected character '{}'", ch),
            };

            return Some(Token {
                kind,
                span: Span { start, end },
            });
        }
    }


}

impl<'a> Lexer<'a> {
    fn clean_docblock(raw: &'a str) -> String {
        raw.lines()
            .map(|line| line.trim())
            .map(|line| line.strip_prefix('*').unwrap_or(line))
            .map(|line| line.trim())
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub struct SourceFile {
    pub path: String,
    pub contents: String,
}
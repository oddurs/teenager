use crate::error::TeenagerError;
use crate::span::Span;
use crate::token::{Token, TokenKind};

pub fn tokenize(source: &str) -> Result<Vec<Token>, TeenagerError> {
    Lexer::new(source).tokenize_all()
}

pub fn boomer_roast(word: &str, span: Span) -> TeenagerError {
    let (message, suggestion) = match word {
        "let" | "var" | "const" => (
            format!("`{word}`? what are you, forty?"),
            "write `ugh name = ...` (or `fine name = ...` if you're gonna change it later)"
                .to_string(),
        ),
        "fn" | "func" | "function" | "def" => (
            format!("nobody calls it `{word}`. it's literally a chore."),
            "write `chore name(args) { ... }`".to_string(),
        ),
        "return" => (
            "`return` sounds like filing taxes.".to_string(),
            "shove the answer back with `here expr`, or quit early with `bail`".to_string(),
        ),
        "true" => (
            "ok boomer, nobody says `true` anymore.".to_string(),
            "write `fr` (for real)".to_string(),
        ),
        "false" => (
            "ok boomer, nobody says `false` anymore.".to_string(),
            "write `cap` (that's a lie)".to_string(),
        ),
        "null" | "nil" | "None" | "undefined" => (
            format!("`{word}` is prehistoric. they left you on read."),
            "write `ghosted`".to_string(),
        ),
        "else" => (
            "`else`? cringe.".to_string(),
            "write `whatever { ... }` for the fallback, or `as_if cond { ... }`".to_string(),
        ),
        "elif" | "elseif" => (
            format!("`{word}`? as if."),
            "write `as_if cond { ... }`".to_string(),
        ),
        "for" => (
            "`for` loops feel like homework.".to_string(),
            "write `drag item in list { ... }`".to_string(),
        ),
        "while" => (
            "`while`? stop hovering.".to_string(),
            "write `nag_until done_condition { ... }`".to_string(),
        ),
        "break" => (
            "nobody politely `break`s.".to_string(),
            "write `ragequit`".to_string(),
        ),
        "continue" => (
            "`continue`? i wasn't even listening.".to_string(),
            "write `zone_out` to skip to the next turn".to_string(),
        ),
        "try" => (
            "`try`? oh, try me.".to_string(),
            "write `try_me { ... } blame reason { ... }`".to_string(),
        ),
        "catch" | "except" => (
            format!("`{word}`? take zero accountability instead."),
            "write `blame reason { ... }` after `try_me`".to_string(),
        ),
        "throw" | "raise" => (
            format!("`{word}`? just start drama like a normal person."),
            "write `dramatic \"your excuse\"`".to_string(),
        ),
        "print" | "println" | "console" | "echo" => (
            format!("`{word}`? do i look like an office printer?"),
            "tell me to `say expr` (or `please say expr`, or `yell expr`)".to_string(),
        ),
        _ => (
            format!("`{word}` is banned in this bedroom."),
            "check the Teenager syntax table".to_string(),
        ),
    };

    TeenagerError::BoomerSyntax {
        span,
        found: word.to_string(),
        message,
        suggestion,
    }
}

struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    line: usize,
    col: usize,
    had_newline: bool,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            line: 1,
            col: 1,
            had_newline: false,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_next(&self) -> Option<u8> {
        self.bytes.get(self.pos + 1).copied()
    }

    fn advance_byte(&mut self) -> Option<u8> {
        let b = self.bytes.get(self.pos).copied()?;
        self.pos += 1;
        if b == b'\n' {
            self.line += 1;
            self.col = 1;
            self.had_newline = true;
        } else {
            self.col += 1;
        }
        Some(b)
    }

    fn advance_char(&mut self) -> Option<char> {
        let tail = self.src.get(self.pos..)?;
        let ch = tail.chars().next()?;
        self.pos += ch.len_utf8();
        if ch == '\n' {
            self.line += 1;
            self.col = 1;
            self.had_newline = true;
        } else {
            self.col += 1;
        }
        Some(ch)
    }

    fn skip_to_eol(&mut self) {
        while let Some(b) = self.peek() {
            if b == b'\n' {
                break;
            }
            self.advance_char();
        }
    }

    fn skip_trivia(&mut self) {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\r' | b'\n') => {
                    self.advance_byte();
                }
                Some(b'#') => {
                    self.skip_to_eol();
                }
                Some(b'/') if self.peek_next() == Some(b'/') => {
                    self.skip_to_eol();
                }
                _ => break,
            }
        }
    }

    fn tokenize_all(mut self) -> Result<Vec<Token>, TeenagerError> {
        let mut tokens = Vec::new();

        loop {
            self.skip_trivia();
            let newline_before = self.had_newline;
            let start = self.pos;
            let line = self.line;
            let col = self.col;

            let Some(b) = self.peek() else {
                tokens.push(Token {
                    kind: TokenKind::Eof,
                    span: Span::new(start, start, line, col),
                    had_newline_before: newline_before,
                });
                break;
            };

            if b.is_ascii_alphabetic() || b == b'_' {
                let word = self.scan_ident();
                if word == "btw" {
                    // `btw ...` is an inline teenager comment; keep any prior newline flag.
                    self.skip_to_eol();
                    self.had_newline = newline_before;
                    continue;
                }
                self.had_newline = false;
                let span = Span::new(start, self.pos, line, col);
                let kind = classify_word(&word);
                tokens.push(Token {
                    kind,
                    span,
                    had_newline_before: newline_before,
                });
                continue;
            }

            self.had_newline = false;

            if b.is_ascii_digit() {
                let num = self.scan_number(start, line, col)?;
                tokens.push(Token {
                    kind: TokenKind::Number(num),
                    span: Span::new(start, self.pos, line, col),
                    had_newline_before: newline_before,
                });
                continue;
            }

            if b == b'"' {
                let text = self.scan_string(start, line, col)?;
                tokens.push(Token {
                    kind: TokenKind::Text(text),
                    span: Span::new(start, self.pos, line, col),
                    had_newline_before: newline_before,
                });
                continue;
            }

            let kind = self.scan_punct(start, line, col)?;
            tokens.push(Token {
                kind,
                span: Span::new(start, self.pos, line, col),
                had_newline_before: newline_before,
            });
        }

        Ok(tokens)
    }

    fn scan_ident(&mut self) -> String {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || b == b'_' {
                self.advance_byte();
            } else {
                break;
            }
        }
        self.src[start..self.pos].to_string()
    }

    fn scan_number(&mut self, start: usize, line: usize, col: usize) -> Result<f64, TeenagerError> {
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.advance_byte();
            } else {
                break;
            }
        }
        if self.peek() == Some(b'.') && self.peek_next().is_some_and(|next| next.is_ascii_digit()) {
            self.advance_byte();
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    self.advance_byte();
                } else {
                    break;
                }
            }
        }
        let slice = &self.src[start..self.pos];
        slice.parse::<f64>().map_err(|_| TeenagerError::Syntax {
            span: Span::new(start, self.pos, line, col),
            message: format!("`{slice}` isn't even a real number"),
            snark: "i failed math once and even i know that's wrong.".to_string(),
        })
    }

    fn scan_string(
        &mut self,
        start: usize,
        line: usize,
        col: usize,
    ) -> Result<String, TeenagerError> {
        self.advance_byte(); // opening quote
        let mut out = String::new();
        while let Some(ch) = self.advance_char() {
            match ch {
                '"' => return Ok(out),
                '\\' => {
                    let Some(esc) = self.advance_char() else {
                        break;
                    };
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        'r' => out.push('\r'),
                        other => {
                            return Err(TeenagerError::Syntax {
                                span: Span::new(start, self.pos, line, col),
                                message: format!("weird escape `\\{other}` in string"),
                                snark: "stick to `\\n`, `\\t`, `\\\"`, or `\\\\`.".to_string(),
                            });
                        }
                    }
                }
                other => out.push(other),
            }
        }
        Err(TeenagerError::Syntax {
            span: Span::new(start, self.pos, line, col),
            message: "unclosed string literal".to_string(),
            snark: "you started yapping with `\"` and literally never closed it.".to_string(),
        })
    }

    fn scan_punct(
        &mut self,
        start: usize,
        line: usize,
        col: usize,
    ) -> Result<TokenKind, TeenagerError> {
        let Some(ch) = self.advance_char() else {
            return Ok(TokenKind::Eof);
        };
        let kind = match ch {
            '+' => {
                if self.peek() == Some(b'=') {
                    self.advance_byte();
                    TokenKind::PlusEq
                } else {
                    TokenKind::Plus
                }
            }
            '-' => {
                if self.peek() == Some(b'=') {
                    self.advance_byte();
                    TokenKind::MinusEq
                } else {
                    TokenKind::Minus
                }
            }
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            '%' => TokenKind::Percent,
            '.' => {
                if self.peek() == Some(b'.') {
                    self.advance_byte();
                    if self.peek() == Some(b'=') {
                        self.advance_byte();
                        TokenKind::DotDotEq
                    } else {
                        TokenKind::DotDot
                    }
                } else {
                    TokenKind::Dot
                }
            }
            '=' => {
                if self.peek() == Some(b'=') {
                    self.advance_byte();
                    TokenKind::EqEq
                } else {
                    TokenKind::Eq
                }
            }
            '!' => {
                if self.peek() == Some(b'=') {
                    self.advance_byte();
                    TokenKind::BangEq
                } else {
                    return Err(TeenagerError::BoomerSyntax {
                        span: Span::new(start, self.pos, line, col),
                        found: "!".to_string(),
                        message: "stop screaming exclamation marks at me.".to_string(),
                        suggestion: "write `not expr` instead of `!expr`".to_string(),
                    });
                }
            }
            '&' if self.peek() == Some(b'&') => {
                self.advance_byte();
                return Err(TeenagerError::BoomerSyntax {
                    span: Span::new(start, self.pos, line, col),
                    found: "&&".to_string(),
                    message: "`&&`? this isn't a 1978 C textbook.".to_string(),
                    suggestion: "write `and`".to_string(),
                });
            }
            '|' if self.peek() == Some(b'|') => {
                self.advance_byte();
                return Err(TeenagerError::BoomerSyntax {
                    span: Span::new(start, self.pos, line, col),
                    found: "||".to_string(),
                    message: "`||`? nobody types pipes for logic.".to_string(),
                    suggestion: "write `or`".to_string(),
                });
            }
            '<' => {
                if self.peek() == Some(b'=') {
                    self.advance_byte();
                    TokenKind::LtEq
                } else {
                    TokenKind::Lt
                }
            }
            '>' => {
                if self.peek() == Some(b'=') {
                    self.advance_byte();
                    TokenKind::GtEq
                } else {
                    TokenKind::Gt
                }
            }
            '@' if self.peek() == Some(b'{') => {
                self.advance_byte();
                TokenKind::AtBrace
            }
            '{' => TokenKind::LBrace,
            '}' => TokenKind::RBrace,
            '(' => TokenKind::LParen,
            ')' => TokenKind::RParen,
            '[' => TokenKind::LBracket,
            ']' => TokenKind::RBracket,
            ',' => TokenKind::Comma,
            ':' => TokenKind::Colon,
            ';' => TokenKind::Semi,
            other => {
                return Err(TeenagerError::Syntax {
                    span: Span::new(start, self.pos, line, col),
                    message: format!("what am i supposed to do with `{other}`?"),
                    snark: "don't mash random keys on my keyboard.".to_string(),
                });
            }
        };
        Ok(kind)
    }
}

fn classify_word(word: &str) -> TokenKind {
    match word {
        "ugh" => TokenKind::Ugh,
        "fine" => TokenKind::Fine,
        "please" => TokenKind::Please,
        "chore" => TokenKind::Chore,
        "here" => TokenKind::Here,
        "bail" => TokenKind::Bail,
        "say" => TokenKind::Say,
        "yell" => TokenKind::Yell,
        "nag" => TokenKind::Nag,
        "snooze" => TokenKind::Snooze,
        "cram" => TokenKind::Cram,
        "later" => TokenKind::Later,
        "someday" => TokenKind::Someday,
        "bribe" => TokenKind::Bribe,
        "scroll" => TokenKind::Scroll,
        "if" => TokenKind::If,
        "as_if" => TokenKind::AsIf,
        "whatever" => TokenKind::Whatever,
        "drag" => TokenKind::Drag,
        "in" => TokenKind::In,
        "nag_until" => TokenKind::NagUntil,
        "ragequit" => TokenKind::Ragequit,
        "zone_out" => TokenKind::ZoneOut,
        "try_me" => TokenKind::TryMe,
        "blame" => TokenKind::Blame,
        "dramatic" => TokenKind::Dramatic,
        "fr" => TokenKind::Fr,
        "cap" => TokenKind::Cap,
        "ghosted" => TokenKind::Ghosted,
        "and" => TokenKind::And,
        "or" => TokenKind::Or,
        "not" => TokenKind::Not,
        "let" | "var" | "const" | "fn" | "func" | "function" | "def" | "return" | "true"
        | "false" | "null" | "nil" | "None" | "undefined" | "else" | "elif" | "elseif" | "for"
        | "while" | "break" | "continue" | "try" | "catch" | "except" | "throw" | "raise"
        | "print" | "println" | "console" | "echo" => TokenKind::Boomer(word.to_string()),
        _ => TokenKind::Ident(word.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexes_ranges_and_btw_comments() {
        let toks = tokenize("drag i in 1..=5 { btw skip me\nsay i }").expect("valid tokens");
        assert!(matches!(toks[0].kind, TokenKind::Drag));
        assert!(matches!(toks[3].kind, TokenKind::Number(n) if (n - 1.0).abs() < f64::EPSILON));
        assert!(matches!(toks[4].kind, TokenKind::DotDotEq));
        assert!(matches!(toks[5].kind, TokenKind::Number(n) if (n - 5.0).abs() < f64::EPSILON));
        assert!(toks[7].had_newline_before);
    }

    #[test]
    fn rejects_boomer_punctuation() {
        let err = tokenize("if !cap { say 1 }").expect_err("must reject !");
        assert!(matches!(err, TeenagerError::BoomerSyntax { .. }));
    }
}

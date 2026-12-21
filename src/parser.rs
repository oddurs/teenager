use crate::ast::{
    AssignOp, AssignTarget, BinaryOp, Expr, ExprKind, Program, Stmt, StmtKind, UnaryOp,
};
use crate::error::TeenagerError;
use crate::lexer::{boomer_roast, tokenize};
use crate::span::Span;
use crate::token::{Token, TokenKind};

pub fn parse_program(source: &str) -> Result<Program, TeenagerError> {
    let tokens = tokenize(source)?;
    let mut parser = Parser { tokens, cursor: 0 };
    let mut stmts = Vec::new();
    parser.skip_semis();
    while !matches!(parser.peek().kind, TokenKind::Eof) {
        stmts.push(parser.parse_stmt()?);
        parser.skip_semis();
    }
    Ok(Program { stmts })
}

struct Parser {
    tokens: Vec<Token>,
    cursor: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        // Invariant: `tokenize` always appends an `Eof` token at the end.
        &self.tokens[self.cursor.min(self.tokens.len().saturating_sub(1))]
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.cursor + 1 < self.tokens.len() {
            self.cursor += 1;
        }
        tok
    }

    fn skip_semis(&mut self) {
        while matches!(self.peek().kind, TokenKind::Semi) {
            self.advance();
        }
    }

    fn expect(&mut self, expected: &TokenKind, context: &str) -> Result<Token, TeenagerError> {
        let tok = self.peek().clone();
        if let TokenKind::Boomer(word) = &tok.kind {
            return Err(boomer_roast(word, tok.span));
        }
        if std::mem::discriminant(&tok.kind) == std::mem::discriminant(expected) {
            Ok(self.advance())
        } else {
            Err(TeenagerError::Syntax {
                span: tok.span,
                message: format!(
                    "expected {} {context}, got {}",
                    expected.describe(),
                    tok.kind.describe()
                ),
                snark: "pay attention to what you're typing, please.".to_string(),
            })
        }
    }

    fn expect_ident(&mut self, context: &str) -> Result<(String, Span), TeenagerError> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Ident(name) => {
                self.advance();
                Ok((name, tok.span))
            }
            TokenKind::Boomer(word) => Err(boomer_roast(&word, tok.span)),
            other => Err(TeenagerError::Syntax {
                span: tok.span,
                message: format!("expected a name {context}, got {}", other.describe()),
                snark: "things need actual names, i'm not a mind reader.".to_string(),
            }),
        }
    }

    fn expect_field_name(&mut self) -> Result<(String, Span), TeenagerError> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Ident(name) | TokenKind::Boomer(name) => {
                self.advance();
                Ok((name, tok.span))
            }
            other => Err(TeenagerError::Syntax {
                span: tok.span,
                message: format!("expected a field name, got {}", other.describe()),
                snark: "put a real key name there.".to_string(),
            }),
        }
    }

    fn parse_block(&mut self) -> Result<(Vec<Stmt>, Span), TeenagerError> {
        let open = self.expect(&TokenKind::LBrace, "to open block")?;
        let mut stmts = Vec::new();
        self.skip_semis();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            stmts.push(self.parse_stmt()?);
            self.skip_semis();
        }
        let close = self.expect(&TokenKind::RBrace, "to close block")?;
        Ok((stmts, open.span.merge(close.span)))
    }

    fn parse_stmt(&mut self) -> Result<Stmt, TeenagerError> {
        let tok = self.peek().clone();
        match &tok.kind {
            TokenKind::Boomer(word) => Err(boomer_roast(word, tok.span)),
            TokenKind::Ugh => self.parse_bind(false),
            TokenKind::Fine => self.parse_bind(true),
            TokenKind::Please => self.parse_please_stmt(),
            TokenKind::Chore => {
                if self.tokens.get(self.cursor + 1).is_some_and(|next| {
                    matches!(next.kind, TokenKind::Ident(_) | TokenKind::Boomer(_))
                }) {
                    self.parse_chore_def()
                } else {
                    self.parse_expr_or_assign_stmt()
                }
            }
            TokenKind::Say => self.parse_say(false, false),
            TokenKind::Yell => self.parse_say(false, true),
            TokenKind::Here => self.parse_here(),
            TokenKind::Bail => self.parse_bail(),
            TokenKind::Cram => {
                let t = self.advance();
                Ok(Stmt {
                    kind: StmtKind::Cram { polite: false },
                    span: t.span,
                })
            }
            TokenKind::Later => {
                let start = self.advance().span;
                let (body, end) = self.parse_block()?;
                Ok(Stmt {
                    kind: StmtKind::Later { body },
                    span: start.merge(end),
                })
            }
            TokenKind::Someday => {
                let start = self.advance().span;
                let (body, end) = self.parse_block()?;
                Ok(Stmt {
                    kind: StmtKind::Someday { body },
                    span: start.merge(end),
                })
            }
            TokenKind::Bribe => {
                let start = self.advance().span;
                let expr = self.parse_expr()?;
                let span = start.merge(expr.span);
                Ok(Stmt {
                    kind: StmtKind::Bribe(expr),
                    span,
                })
            }
            TokenKind::Scroll => {
                let start = self.advance().span;
                let expr = self.parse_expr()?;
                let span = start.merge(expr.span);
                Ok(Stmt {
                    kind: StmtKind::Scroll(expr),
                    span,
                })
            }
            TokenKind::Whatever => {
                let t = self.advance();
                if matches!(self.peek().kind, TokenKind::LBrace) {
                    return Err(TeenagerError::Syntax {
                        span: t.span,
                        message: "`whatever { ... }` only goes right after an `if` block"
                            .to_string(),
                        snark: "use bare `whatever` if you just want to shrug and do nothing."
                            .to_string(),
                    });
                }
                Ok(Stmt {
                    kind: StmtKind::Whatever,
                    span: t.span,
                })
            }
            TokenKind::If => self.parse_if(),
            TokenKind::AsIf => Err(TeenagerError::Syntax {
                span: tok.span,
                message: "`as_if` without an `if` before it".to_string(),
                snark: "you can't start an argument halfway through.".to_string(),
            }),
            TokenKind::Drag => self.parse_drag(),
            TokenKind::NagUntil => self.parse_nag_until(),
            TokenKind::Ragequit => {
                let t = self.advance();
                Ok(Stmt {
                    kind: StmtKind::Ragequit,
                    span: t.span,
                })
            }
            TokenKind::ZoneOut => {
                let t = self.advance();
                Ok(Stmt {
                    kind: StmtKind::ZoneOut,
                    span: t.span,
                })
            }
            TokenKind::TryMe => self.parse_try_me(),
            TokenKind::Dramatic => {
                let start = self.advance().span;
                let expr = self.parse_expr()?;
                let span = start.merge(expr.span);
                Ok(Stmt {
                    kind: StmtKind::Dramatic(expr),
                    span,
                })
            }
            _ => self.parse_expr_or_assign_stmt(),
        }
    }

    fn parse_bind(&mut self, mutable: bool) -> Result<Stmt, TeenagerError> {
        let start = self.advance().span;
        let (name, _) = self.expect_ident("after binding keyword")?;
        self.expect(&TokenKind::Eq, "after variable name")?;
        let value = self.parse_expr()?;
        let span = start.merge(value.span);
        Ok(Stmt {
            kind: StmtKind::Bind {
                mutable,
                name,
                value,
            },
            span,
        })
    }

    fn parse_please_stmt(&mut self) -> Result<Stmt, TeenagerError> {
        let start = self.advance().span;
        match &self.peek().kind {
            TokenKind::Say => {
                let mut stmt = self.parse_say(true, false)?;
                stmt.span = start.merge(stmt.span);
                Ok(stmt)
            }
            TokenKind::Yell => {
                let mut stmt = self.parse_say(true, true)?;
                stmt.span = start.merge(stmt.span);
                Ok(stmt)
            }
            TokenKind::Cram => {
                let end = self.advance().span;
                Ok(Stmt {
                    kind: StmtKind::Cram { polite: true },
                    span: start.merge(end),
                })
            }
            TokenKind::Nag => {
                let nag_span = self.advance().span;
                let inner = self.parse_unary()?;
                let span = start.merge(inner.span).merge(nag_span);
                Ok(Stmt {
                    kind: StmtKind::Expr(Expr {
                        kind: ExprKind::Nag {
                            polite: true,
                            expr: Box::new(inner),
                        },
                        span,
                    }),
                    span,
                })
            }
            other => Err(TeenagerError::Syntax {
                span: self.peek().span,
                message: format!(
                    "`please` goes before `say`, `yell`, `nag`, or `cram` — not {}",
                    other.describe()
                ),
                snark: "appreciate the manners, though.".to_string(),
            }),
        }
    }

    fn parse_chore_def(&mut self) -> Result<Stmt, TeenagerError> {
        let start = self.advance().span;
        let (name, _) = self.expect_ident("for chore")?;
        let params = self.parse_param_list()?;
        let (body, end) = self.parse_block()?;
        Ok(Stmt {
            kind: StmtKind::ChoreDef { name, params, body },
            span: start.merge(end),
        })
    }

    fn parse_param_list(&mut self) -> Result<Vec<String>, TeenagerError> {
        self.expect(&TokenKind::LParen, "for chore parameters")?;
        let mut params = Vec::new();
        if !matches!(self.peek().kind, TokenKind::RParen) {
            loop {
                let (param, _) = self.expect_ident("in parameter list")?;
                params.push(param);
                if matches!(self.peek().kind, TokenKind::Comma) {
                    self.advance();
                    if matches!(self.peek().kind, TokenKind::RParen) {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        self.expect(&TokenKind::RParen, "after chore parameters")?;
        Ok(params)
    }

    fn parse_say(&mut self, polite: bool, loud: bool) -> Result<Stmt, TeenagerError> {
        let start = self.advance().span;
        let expr = self.parse_expr()?;
        let span = start.merge(expr.span);
        Ok(Stmt {
            kind: StmtKind::Say { polite, loud, expr },
            span,
        })
    }

    fn has_same_line_expr(&self) -> bool {
        let next = self.peek();
        !next.had_newline_before
            && !matches!(
                next.kind,
                TokenKind::RBrace | TokenKind::Semi | TokenKind::Eof
            )
    }

    fn parse_here(&mut self) -> Result<Stmt, TeenagerError> {
        let start = self.advance().span;
        if self.has_same_line_expr() {
            let expr = self.parse_expr()?;
            let span = start.merge(expr.span);
            Ok(Stmt {
                kind: StmtKind::Here(Some(expr)),
                span,
            })
        } else {
            Ok(Stmt {
                kind: StmtKind::Here(None),
                span: start,
            })
        }
    }

    fn parse_bail(&mut self) -> Result<Stmt, TeenagerError> {
        let start = self.advance().span;
        if self.has_same_line_expr() {
            let expr = self.parse_expr()?;
            let span = start.merge(expr.span);
            Ok(Stmt {
                kind: StmtKind::Bail(Some(expr)),
                span,
            })
        } else {
            Ok(Stmt {
                kind: StmtKind::Bail(None),
                span: start,
            })
        }
    }

    fn parse_if(&mut self) -> Result<Stmt, TeenagerError> {
        let start = self.advance().span;
        let first_cond = self.parse_expr()?;
        let (first_body, mut end_span) = self.parse_block()?;
        let mut branches = vec![(first_cond, first_body)];
        let mut fallback = None;

        while matches!(self.peek().kind, TokenKind::AsIf) {
            self.advance();
            let cond = self.parse_expr()?;
            let (body, block_span) = self.parse_block()?;
            end_span = block_span;
            branches.push((cond, body));
        }

        if matches!(self.peek().kind, TokenKind::Whatever)
            && self
                .tokens
                .get(self.cursor + 1)
                .is_some_and(|next| matches!(next.kind, TokenKind::LBrace))
        {
            self.advance();
            let (body, block_span) = self.parse_block()?;
            end_span = block_span;
            fallback = Some(body);
        } else if let TokenKind::Boomer(word) = &self.peek().kind
            && matches!(word.as_str(), "else" | "elif" | "elseif")
        {
            return Err(boomer_roast(word, self.peek().span));
        }

        Ok(Stmt {
            kind: StmtKind::If { branches, fallback },
            span: start.merge(end_span),
        })
    }

    fn parse_drag(&mut self) -> Result<Stmt, TeenagerError> {
        let start = self.advance().span;
        let (var, _) = self.expect_ident("after `drag`")?;
        self.expect(&TokenKind::In, "after loop variable")?;
        let iter = self.parse_expr()?;
        let (body, end) = self.parse_block()?;
        Ok(Stmt {
            kind: StmtKind::Drag { var, iter, body },
            span: start.merge(end),
        })
    }

    fn parse_nag_until(&mut self) -> Result<Stmt, TeenagerError> {
        let start = self.advance().span;
        let cond = self.parse_expr()?;
        let (body, end) = self.parse_block()?;
        Ok(Stmt {
            kind: StmtKind::NagUntil { cond, body },
            span: start.merge(end),
        })
    }

    fn parse_try_me(&mut self) -> Result<Stmt, TeenagerError> {
        let start = self.advance().span;
        let (try_body, _) = self.parse_block()?;
        if let TokenKind::Boomer(word) = &self.peek().kind
            && matches!(word.as_str(), "catch" | "except")
        {
            return Err(boomer_roast(word, self.peek().span));
        }
        self.expect(&TokenKind::Blame, "after `try_me` block")?;
        let (blame_var, _) = self.expect_ident("after `blame`")?;
        let (blame_body, end) = self.parse_block()?;
        Ok(Stmt {
            kind: StmtKind::TryMe {
                try_body,
                blame_var,
                blame_body,
            },
            span: start.merge(end),
        })
    }

    fn parse_expr_or_assign_stmt(&mut self) -> Result<Stmt, TeenagerError> {
        let expr = self.parse_expr()?;
        let assign_op = match self.peek().kind {
            TokenKind::Eq => Some(AssignOp::Set),
            TokenKind::PlusEq => Some(AssignOp::AddAssign),
            TokenKind::MinusEq => Some(AssignOp::SubAssign),
            _ => None,
        };

        if let Some(op) = assign_op {
            let op_tok = self.advance();
            let target = match expr.kind {
                ExprKind::Var(name) => AssignTarget::Var(name),
                ExprKind::Index { object, index } => AssignTarget::Index {
                    object: *object,
                    index: *index,
                },
                ExprKind::Field { object, field } => AssignTarget::Field {
                    object: *object,
                    field,
                },
                _ => {
                    return Err(TeenagerError::Syntax {
                        span: expr.span.merge(op_tok.span),
                        message: "you can't assign to that expression".to_string(),
                        snark: "assign to a `fine` variable, a list slot, or a vibe field."
                            .to_string(),
                    });
                }
            };
            let value = self.parse_expr()?;
            let span = expr.span.merge(value.span);
            return Ok(Stmt {
                kind: StmtKind::Assign { target, op, value },
                span,
            });
        }

        let span = expr.span;
        Ok(Stmt {
            kind: StmtKind::Expr(expr),
            span,
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, TeenagerError> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, TeenagerError> {
        let mut left = self.parse_and()?;
        while matches!(self.peek().kind, TokenKind::Or) {
            self.advance();
            let right = self.parse_and()?;
            let span = left.span.merge(right.span);
            left = Expr {
                kind: ExprKind::Binary {
                    op: BinaryOp::Or,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, TeenagerError> {
        let mut left = self.parse_equality()?;
        while matches!(self.peek().kind, TokenKind::And) {
            self.advance();
            let right = self.parse_equality()?;
            let span = left.span.merge(right.span);
            left = Expr {
                kind: ExprKind::Binary {
                    op: BinaryOp::And,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            };
        }
        Ok(left)
    }

    fn parse_equality(&mut self) -> Result<Expr, TeenagerError> {
        let mut left = self.parse_comparison()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::EqEq => BinaryOp::Eq,
                TokenKind::BangEq => BinaryOp::NotEq,
                _ => break,
            };
            self.advance();
            let right = self.parse_comparison()?;
            let span = left.span.merge(right.span);
            left = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            };
        }
        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<Expr, TeenagerError> {
        let mut left = self.parse_range()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Lt => BinaryOp::Lt,
                TokenKind::LtEq => BinaryOp::LtEq,
                TokenKind::Gt => BinaryOp::Gt,
                TokenKind::GtEq => BinaryOp::GtEq,
                _ => break,
            };
            self.advance();
            let right = self.parse_range()?;
            let span = left.span.merge(right.span);
            left = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            };
        }
        Ok(left)
    }

    fn parse_range(&mut self) -> Result<Expr, TeenagerError> {
        let left = self.parse_term()?;
        let op = match self.peek().kind {
            TokenKind::DotDot => Some(BinaryOp::Range),
            TokenKind::DotDotEq => Some(BinaryOp::RangeInclusive),
            _ => None,
        };
        if let Some(op) = op {
            self.advance();
            let right = self.parse_term()?;
            let span = left.span.merge(right.span);
            Ok(Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            })
        } else {
            Ok(left)
        }
    }

    fn parse_term(&mut self) -> Result<Expr, TeenagerError> {
        let mut left = self.parse_factor()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                _ => break,
            };
            self.advance();
            let right = self.parse_factor()?;
            let span = left.span.merge(right.span);
            left = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            };
        }
        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<Expr, TeenagerError> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Star => BinaryOp::Mul,
                TokenKind::Slash => BinaryOp::Div,
                TokenKind::Percent => BinaryOp::Rem,
                _ => break,
            };
            self.advance();
            let right = self.parse_unary()?;
            let span = left.span.merge(right.span);
            left = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, TeenagerError> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Minus => {
                self.advance();
                let inner = self.parse_unary()?;
                let span = tok.span.merge(inner.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Neg,
                        expr: Box::new(inner),
                    },
                    span,
                })
            }
            TokenKind::Not => {
                self.advance();
                let inner = self.parse_unary()?;
                let span = tok.span.merge(inner.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(inner),
                    },
                    span,
                })
            }
            TokenKind::Nag => {
                self.advance();
                let inner = self.parse_unary()?;
                let span = tok.span.merge(inner.span);
                Ok(Expr {
                    kind: ExprKind::Nag {
                        polite: false,
                        expr: Box::new(inner),
                    },
                    span,
                })
            }
            TokenKind::Please => {
                self.advance();
                self.expect(&TokenKind::Nag, "after `please` inside an expression")?;
                let inner = self.parse_unary()?;
                let span = tok.span.merge(inner.span);
                Ok(Expr {
                    kind: ExprKind::Nag {
                        polite: true,
                        expr: Box::new(inner),
                    },
                    span,
                })
            }
            TokenKind::Snooze => {
                self.advance();
                let inner = self.parse_unary()?;
                let span = tok.span.merge(inner.span);
                Ok(Expr {
                    kind: ExprKind::Snooze(Box::new(inner)),
                    span,
                })
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, TeenagerError> {
        let mut expr = self.parse_primary()?;
        loop {
            let next = self.peek().clone();
            match next.kind {
                TokenKind::LParen if !next.had_newline_before => {
                    self.advance();
                    let mut args = Vec::new();
                    if !matches!(self.peek().kind, TokenKind::RParen) {
                        loop {
                            args.push(self.parse_expr()?);
                            if matches!(self.peek().kind, TokenKind::Comma) {
                                self.advance();
                                if matches!(self.peek().kind, TokenKind::RParen) {
                                    break;
                                }
                            } else {
                                break;
                            }
                        }
                    }
                    let close = self.expect(&TokenKind::RParen, "after call arguments")?;
                    let span = expr.span.merge(close.span);
                    expr = Expr {
                        kind: ExprKind::Call {
                            callee: Box::new(expr),
                            args,
                        },
                        span,
                    };
                }
                TokenKind::LBracket if !next.had_newline_before => {
                    self.advance();
                    let index = self.parse_expr()?;
                    let close = self.expect(&TokenKind::RBracket, "after index")?;
                    let span = expr.span.merge(close.span);
                    expr = Expr {
                        kind: ExprKind::Index {
                            object: Box::new(expr),
                            index: Box::new(index),
                        },
                        span,
                    };
                }
                TokenKind::Dot => {
                    self.advance();
                    let (field, field_span) = self.expect_field_name()?;
                    let span = expr.span.merge(field_span);
                    expr = Expr {
                        kind: ExprKind::Field {
                            object: Box::new(expr),
                            field,
                        },
                        span,
                    };
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, TeenagerError> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Boomer(word) => Err(boomer_roast(&word, tok.span)),
            TokenKind::Number(n) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Number(n),
                    span: tok.span,
                })
            }
            TokenKind::Text(s) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Text(s),
                    span: tok.span,
                })
            }
            TokenKind::Fr => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Bool(true),
                    span: tok.span,
                })
            }
            TokenKind::Cap => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Bool(false),
                    span: tok.span,
                })
            }
            TokenKind::Ghosted => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Ghosted,
                    span: tok.span,
                })
            }
            TokenKind::Ident(name) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Var(name),
                    span: tok.span,
                })
            }
            TokenKind::LParen => {
                let open = self.advance();
                let inner = self.parse_expr()?;
                let close = self.expect(&TokenKind::RParen, "to close `(`")?;
                Ok(Expr {
                    kind: inner.kind,
                    span: open.span.merge(close.span),
                })
            }
            TokenKind::LBracket => {
                let open = self.advance();
                let mut items = Vec::new();
                if !matches!(self.peek().kind, TokenKind::RBracket) {
                    loop {
                        items.push(self.parse_expr()?);
                        if matches!(self.peek().kind, TokenKind::Comma) {
                            self.advance();
                            if matches!(self.peek().kind, TokenKind::RBracket) {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                let close = self.expect(&TokenKind::RBracket, "to close list")?;
                Ok(Expr {
                    kind: ExprKind::List(items),
                    span: open.span.merge(close.span),
                })
            }
            TokenKind::AtBrace => {
                let open = self.advance();
                let mut entries = Vec::new();
                if !matches!(self.peek().kind, TokenKind::RBrace) {
                    loop {
                        let key = match &self.peek().kind {
                            TokenKind::Text(s) => {
                                let s = s.clone();
                                self.advance();
                                s
                            }
                            _ => self.expect_field_name()?.0,
                        };
                        self.expect(&TokenKind::Colon, "after vibe field name")?;
                        let val = self.parse_expr()?;
                        entries.push((key, val));
                        if matches!(self.peek().kind, TokenKind::Comma) {
                            self.advance();
                            if matches!(self.peek().kind, TokenKind::RBrace) {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                let close = self.expect(&TokenKind::RBrace, "to close `@{` vibe")?;
                Ok(Expr {
                    kind: ExprKind::Vibe(entries),
                    span: open.span.merge(close.span),
                })
            }
            TokenKind::Chore => {
                let start = self.advance().span;
                let params = self.parse_param_list()?;
                let (body, end) = self.parse_block()?;
                Ok(Expr {
                    kind: ExprKind::AnonChore { params, body },
                    span: start.merge(end),
                })
            }
            other => Err(TeenagerError::Syntax {
                span: tok.span,
                message: format!("expected an expression, got {}", other.describe()),
                snark: "that sentence literally doesn't make sense.".to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_if_as_if_whatever_and_standalone_whatever() {
        let src = r#"
            if x > 10 {
                say "big"
            } as_if x > 5 {
                whatever
            } whatever {
                say "tiny"
            }
        "#;
        let prog = parse_program(src).expect("valid program");
        assert_eq!(prog.stmts.len(), 1);
        let StmtKind::If { branches, fallback } = &prog.stmts[0].kind else {
            panic!("expected If");
        };
        assert_eq!(branches.len(), 2);
        assert!(fallback.is_some());
    }

    #[test]
    fn roasts_boomer_keywords_with_exact_hint() {
        let err = parse_program("let x = true").expect_err("must roast let");
        let diag = err.format_diagnostic("test.teen", "let x = true");
        assert!(diag.contains("boomer alert"));
        assert!(diag.contains("ugh name ="));
    }
}

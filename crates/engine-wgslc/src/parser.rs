//! Recursive-descent parser for the measured WGSL subset.
//!
//! The grammar is the corpus's grammar: structs, global resource
//! variables, functions, the measured statement forms, and expressions
//! with the corpus's operator set. Constructs outside that surface
//! (switch, break/continue, const/override/enable/diagnostic, compute)
//! are refused here or by the type checker with a named rule.

use crate::ast::*;
use crate::error::{CompileError, Span, rule};
use crate::ir::{BinaryOp, IntKind, UnaryOp};
use crate::lexer::{Keyword, Token, TokenKind};

pub struct Parser<'a> {
    file: &'a str,
    source: &'a str,
    tokens: Vec<Token>,
    pos: usize,
}

impl<'a> Parser<'a> {
    #[must_use]
    pub fn new(file: &'a str, source: &'a str, tokens: Vec<Token>) -> Self {
        Self {
            file,
            source,
            tokens,
            pos: 0,
        }
    }

    pub fn parse_module(mut self) -> Result<AstModule, CompileError> {
        let mut decls = Vec::new();
        loop {
            while self.eat(&TokenKind::Semicolon) {}
            if self.at(&TokenKind::Eof) {
                break;
            }
            let attrs = self.parse_attributes()?;
            let decl = if self.at_keyword(Keyword::Struct) {
                if let Some(attr) = attrs.first() {
                    return Err(self.error_at(
                        attr.span,
                        rule::REFUSE_ATTRIBUTE,
                        "a struct declaration cannot carry attributes".to_string(),
                    ));
                }
                AstDecl::Struct(self.parse_struct()?)
            } else if self.at_keyword(Keyword::Fn) {
                AstDecl::Function(self.parse_function(attrs)?)
            } else if self.at_keyword(Keyword::Var) {
                AstDecl::Global(self.parse_global(attrs)?)
            } else if !attrs.is_empty() {
                return Err(self.error_current(
                    rule::PARSE_EXPECTED_DECLARATION,
                    "expected `fn`, `struct`, or `var` after the attributes".to_string(),
                ));
            } else {
                self.refuse_declaration_keyword()?
            };
            decls.push(decl);
        }
        Ok(AstModule { decls })
    }

    fn refuse_declaration_keyword(&mut self) -> Result<AstDecl, CompileError> {
        let token = self.current().clone();
        let refusal = match &token.kind {
            TokenKind::Keyword(Keyword::Const) => Some((rule::REFUSE_CONST, "const")),
            TokenKind::Keyword(Keyword::Override) => Some((rule::REFUSE_OVERRIDE, "override")),
            TokenKind::Keyword(Keyword::Enable) => Some((rule::REFUSE_ENABLE, "enable")),
            TokenKind::Keyword(Keyword::Diagnostic) => {
                Some((rule::REFUSE_DIAGNOSTIC, "diagnostic"))
            }
            TokenKind::Keyword(Keyword::ConstAssert) => {
                Some((rule::REFUSE_CONST_ASSERT, "const_assert"))
            }
            TokenKind::Keyword(Keyword::Alias) => Some((rule::REFUSE_ALIAS, "alias")),
            _ => None,
        };
        if let Some((rule_name, spelling)) = refusal {
            return Err(self.error_at(
                token.span,
                rule_name,
                format!("`{spelling}` is outside the measured WGSL subset"),
            ));
        }
        Err(self.error_at(
            token.span,
            rule::PARSE_EXPECTED_DECLARATION,
            format!("expected a declaration, found {:?}", token.kind),
        ))
    }

    fn parse_struct(&mut self) -> Result<AstStruct, CompileError> {
        let start = self.expect_keyword(Keyword::Struct)?.span.start;
        let name = self.expect_ident()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut members = Vec::new();
        while !self.at(&TokenKind::RBrace) {
            let attrs = self.parse_attributes()?;
            let member_start = attrs.first().map_or(self.current().span, |attr| attr.span);
            let member_name = self.expect_ident()?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let ty = self.parse_type()?;
            let span = member_start.join(ty.span());
            members.push(AstStructMember {
                attrs,
                name: member_name,
                ty,
                span,
            });
            if self.eat(&TokenKind::Comma) {
                continue;
            }
            if !self.at(&TokenKind::RBrace) {
                return Err(self.error_current(
                    rule::PARSE_EXPECTED_TOKEN,
                    "expected `,` or `}` in the struct".to_string(),
                ));
            }
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?.span.end;
        self.eat(&TokenKind::Semicolon);
        Ok(AstStruct {
            name,
            members,
            span: Span::new(start, end),
        })
    }

    fn parse_global(&mut self, attrs: Vec<AstAttribute>) -> Result<AstGlobal, CompileError> {
        let start = attrs
            .first()
            .map_or_else(|| self.current().span, |attr| attr.span)
            .start;
        self.expect_keyword(Keyword::Var)?;
        let address_space = if self.eat(&TokenKind::Less) {
            let space_token = self.expect_ident()?;
            let space_span = self.previous_span();
            let access = if self.eat(&TokenKind::Comma) {
                Some(self.expect_ident()?)
            } else {
                None
            };
            let end = self.expect(&TokenKind::Greater, "`>`")?.span.end;
            Some(AstAddressSpace {
                name: space_token,
                access,
                span: space_span.join(Span::new(end, end)),
            })
        } else {
            None
        };
        let name = self.expect_ident()?;
        self.expect(&TokenKind::Colon, "`:`")?;
        let ty = self.parse_type()?;
        let end = self.expect(&TokenKind::Semicolon, "`;`")?.span.end;
        Ok(AstGlobal {
            attrs,
            address_space,
            name,
            ty,
            span: Span::new(start, end),
        })
    }

    fn parse_function(&mut self, attrs: Vec<AstAttribute>) -> Result<AstFunction, CompileError> {
        let start = attrs
            .first()
            .map_or_else(|| self.current().span, |attr| attr.span)
            .start;
        self.expect_keyword(Keyword::Fn)?;
        let name = self.expect_ident()?;
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut params = Vec::new();
        while !self.at(&TokenKind::RParen) {
            let attrs = self.parse_attributes()?;
            let param_start = attrs.first().map_or(self.current().span, |attr| attr.span);
            let param_name = self.expect_ident()?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let ty = self.parse_type()?;
            let span = param_start.join(ty.span());
            params.push(AstParam {
                attrs,
                name: param_name,
                ty,
                span,
            });
            if self.eat(&TokenKind::Comma) {
                continue;
            }
            if !self.at(&TokenKind::RParen) {
                return Err(self.error_current(
                    rule::PARSE_EXPECTED_TOKEN,
                    "expected `,` or `)` in the parameter list".to_string(),
                ));
            }
        }
        self.expect(&TokenKind::RParen, "`)`")?;
        let (return_attrs, return_type) = if self.eat(&TokenKind::Arrow) {
            let attrs = self.parse_attributes()?;
            let ty = self.parse_type()?;
            (attrs, Some(ty))
        } else {
            (Vec::new(), None)
        };
        let (body, body_span) = self.parse_block()?;
        Ok(AstFunction {
            attrs,
            name,
            params,
            return_attrs,
            return_type,
            body,
            span: Span::new(start, body_span.end),
        })
    }

    fn parse_attributes(&mut self) -> Result<Vec<AstAttribute>, CompileError> {
        let mut attrs = Vec::new();
        while self.eat(&TokenKind::At) {
            let start = self.previous_span().start;
            let name = self.expect_ident()?;
            let mut args = Vec::new();
            if self.eat(&TokenKind::LParen) {
                while !self.at(&TokenKind::RParen) {
                    let token = self.current().clone();
                    let arg = match token.kind {
                        TokenKind::Int {
                            value,
                            kind: IntKind::Abstract,
                        } => {
                            self.bump();
                            AstAttributeArg::Int(value)
                        }
                        TokenKind::Ident(name) => {
                            self.bump();
                            AstAttributeArg::Ident(name)
                        }
                        _ => {
                            return Err(self.error_at(
                                token.span,
                                rule::PARSE_EXPECTED_ATTRIBUTE_ARGUMENT,
                                "expected an integer or identifier attribute argument".to_string(),
                            ));
                        }
                    };
                    args.push(arg);
                    if self.eat(&TokenKind::Comma) {
                        continue;
                    }
                    break;
                }
                self.expect(&TokenKind::RParen, "`)`")?;
            }
            let end = self.previous_span().end;
            attrs.push(AstAttribute {
                name,
                args,
                span: Span::new(start, end),
            });
        }
        Ok(attrs)
    }

    fn parse_block(&mut self) -> Result<(Vec<AstStmt>, Span), CompileError> {
        let start = self.expect(&TokenKind::LBrace, "`{`")?.span.start;
        let mut body = Vec::new();
        while !self.at(&TokenKind::RBrace) {
            if self.at(&TokenKind::Eof) {
                return Err(self.error_current(
                    rule::PARSE_EXPECTED_TOKEN,
                    "expected `}` to close the block".to_string(),
                ));
            }
            if self.eat(&TokenKind::Semicolon) {
                continue;
            }
            body.push(self.parse_statement()?);
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?.span.end;
        Ok((body, Span::new(start, end)))
    }

    fn parse_statement(&mut self) -> Result<AstStmt, CompileError> {
        let token = self.current().clone();
        match &token.kind {
            TokenKind::Keyword(Keyword::Let) => {
                let stmt = self.parse_var_decl(true)?;
                self.expect(&TokenKind::Semicolon, "`;`")?;
                Ok(stmt)
            }
            TokenKind::Keyword(Keyword::Var) => {
                let stmt = self.parse_var_decl(false)?;
                self.expect(&TokenKind::Semicolon, "`;`")?;
                Ok(stmt)
            }
            TokenKind::Keyword(Keyword::Return) => {
                self.bump();
                let value = if self.at(&TokenKind::Semicolon) {
                    None
                } else {
                    Some(self.parse_expression()?)
                };
                let end = self.expect(&TokenKind::Semicolon, "`;`")?.span.end;
                Ok(AstStmt::Return {
                    value,
                    span: Span::new(token.span.start, end),
                })
            }
            TokenKind::Keyword(Keyword::If) => self.parse_if(),
            TokenKind::Keyword(Keyword::Loop) => {
                self.bump();
                let (body, body_span) = self.parse_block()?;
                if self.at_ident("continuing") {
                    return Err(self.error_current(
                        rule::REFUSE_CONTINUING,
                        "`continuing` blocks are outside the measured WGSL subset".to_string(),
                    ));
                }
                Ok(AstStmt::Loop {
                    body,
                    span: token.span.join(body_span),
                })
            }
            TokenKind::Keyword(Keyword::While) => {
                self.bump();
                let condition = self.parse_expression()?;
                let (body, body_span) = self.parse_block()?;
                Ok(AstStmt::While {
                    condition,
                    body,
                    span: token.span.join(body_span),
                })
            }
            TokenKind::Keyword(Keyword::For) => self.parse_for(),
            TokenKind::Keyword(Keyword::Discard) => {
                self.bump();
                let end = self.expect(&TokenKind::Semicolon, "`;`")?.span.end;
                Ok(AstStmt::Discard {
                    span: Span::new(token.span.start, end),
                })
            }
            TokenKind::Keyword(Keyword::Break) => Err(self.error_at(
                token.span,
                rule::REFUSE_BREAK,
                "`break` is outside the measured WGSL subset".to_string(),
            )),
            TokenKind::Keyword(Keyword::Continue) => Err(self.error_at(
                token.span,
                rule::REFUSE_CONTINUE,
                "`continue` is outside the measured WGSL subset".to_string(),
            )),
            TokenKind::Keyword(Keyword::Switch) => Err(self.error_at(
                token.span,
                rule::REFUSE_SWITCH,
                "`switch` is outside the measured WGSL subset".to_string(),
            )),
            TokenKind::Keyword(Keyword::Const) => Err(self.error_at(
                token.span,
                rule::REFUSE_CONST,
                "`const` is outside the measured WGSL subset".to_string(),
            )),
            TokenKind::Keyword(Keyword::Override) => Err(self.error_at(
                token.span,
                rule::REFUSE_OVERRIDE,
                "`override` is outside the measured WGSL subset".to_string(),
            )),
            TokenKind::Keyword(Keyword::Enable) => Err(self.error_at(
                token.span,
                rule::REFUSE_ENABLE,
                "`enable` is outside the measured WGSL subset".to_string(),
            )),
            TokenKind::Keyword(Keyword::Diagnostic) => Err(self.error_at(
                token.span,
                rule::REFUSE_DIAGNOSTIC,
                "`diagnostic` is outside the measured WGSL subset".to_string(),
            )),
            TokenKind::Keyword(Keyword::Alias) => Err(self.error_at(
                token.span,
                rule::REFUSE_ALIAS,
                "`alias` is outside the measured WGSL subset".to_string(),
            )),
            TokenKind::Keyword(Keyword::ConstAssert) => Err(self.error_at(
                token.span,
                rule::REFUSE_CONST_ASSERT,
                "`const_assert` is outside the measured WGSL subset".to_string(),
            )),
            TokenKind::Keyword(Keyword::Continuing) => Err(self.error_at(
                token.span,
                rule::REFUSE_CONTINUING,
                "`continuing` blocks are outside the measured WGSL subset".to_string(),
            )),
            TokenKind::Keyword(Keyword::Case | Keyword::Default | Keyword::Fallthrough) => {
                Err(self.error_at(
                    token.span,
                    rule::REFUSE_SWITCH,
                    "switch clauses are outside the measured WGSL subset".to_string(),
                ))
            }
            TokenKind::LBrace => {
                let (body, span) = self.parse_block()?;
                Ok(AstStmt::Block { body, span })
            }
            _ => self.parse_expression_statement(),
        }
    }

    fn parse_var_decl(&mut self, is_let: bool) -> Result<AstStmt, CompileError> {
        let keyword = if is_let { Keyword::Let } else { Keyword::Var };
        let start = self.expect_keyword(keyword)?.span.start;
        let name = self.expect_ident()?;
        let ty = if self.eat(&TokenKind::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };
        let init = if self.eat(&TokenKind::Assign) {
            Some(self.parse_expression()?)
        } else {
            None
        };
        let end = self.previous_span().end;
        let span = Span::new(start, end);
        if is_let {
            let init = init.ok_or_else(|| {
                self.error_at(
                    span,
                    rule::PARSE_EXPECTED_TOKEN,
                    "a `let` declaration requires an initializer".to_string(),
                )
            })?;
            Ok(AstStmt::Let {
                name,
                ty,
                init,
                span,
            })
        } else {
            if ty.is_none() && init.is_none() {
                return Err(self.error_at(
                    span,
                    rule::TYPE_VAR_DECLARATION,
                    "a `var` declaration needs a type or an initializer".to_string(),
                ));
            }
            Ok(AstStmt::Var {
                name,
                ty,
                init,
                span,
            })
        }
    }

    fn parse_if(&mut self) -> Result<AstStmt, CompileError> {
        let start = self.expect_keyword(Keyword::If)?.span.start;
        let condition = self.parse_expression()?;
        let (accept, accept_span) = self.parse_block()?;
        let mut end = accept_span.end;
        let reject = if self.eat_keyword(Keyword::Else) {
            if self.at_keyword(Keyword::If) {
                let nested = self.parse_if()?;
                end = nested.span().end;
                Some(vec![nested])
            } else {
                let (body, body_span) = self.parse_block()?;
                end = body_span.end;
                Some(body)
            }
        } else {
            None
        };
        Ok(AstStmt::If {
            condition,
            accept,
            reject,
            span: Span::new(start, end),
        })
    }

    fn parse_for(&mut self) -> Result<AstStmt, CompileError> {
        let start = self.expect_keyword(Keyword::For)?.span.start;
        self.expect(&TokenKind::LParen, "`(`")?;
        let init = if self.at(&TokenKind::Semicolon) {
            None
        } else {
            Some(Box::new(self.parse_simple_statement(true)?))
        };
        self.expect(&TokenKind::Semicolon, "`;`")?;
        let condition = if self.at(&TokenKind::Semicolon) {
            None
        } else {
            Some(self.parse_expression()?)
        };
        self.expect(&TokenKind::Semicolon, "`;`")?;
        let continuing = if self.at(&TokenKind::RParen) {
            None
        } else {
            Some(Box::new(self.parse_simple_statement(false)?))
        };
        self.expect(&TokenKind::RParen, "`)`")?;
        let (body, body_span) = self.parse_block()?;
        Ok(AstStmt::For {
            init,
            condition,
            continuing,
            body,
            span: Span::new(start, body_span.end),
        })
    }

    fn parse_simple_statement(&mut self, allow_declaration: bool) -> Result<AstStmt, CompileError> {
        match self.current().kind {
            TokenKind::Keyword(Keyword::Var) if allow_declaration => self.parse_var_decl(false),
            TokenKind::Keyword(Keyword::Let) if allow_declaration => self.parse_var_decl(true),
            _ => {
                let expr = self.parse_expression()?;
                if self.at(&TokenKind::Assign) {
                    self.bump();
                    let value = self.parse_expression()?;
                    let span = expr.span.join(value.span);
                    Ok(AstStmt::Assign {
                        target: expr,
                        value,
                        span,
                    })
                } else if matches!(
                    self.current().kind,
                    TokenKind::PlusAssign
                        | TokenKind::MinusAssign
                        | TokenKind::StarAssign
                        | TokenKind::SlashAssign
                        | TokenKind::PercentAssign
                        | TokenKind::AmpAssign
                        | TokenKind::PipeAssign
                        | TokenKind::CaretAssign
                        | TokenKind::ShiftLeftAssign
                        | TokenKind::ShiftRightAssign
                ) {
                    Err(self.error_current(
                        rule::REFUSE_COMPOUND_ASSIGNMENT,
                        "compound assignment is outside the measured WGSL subset".to_string(),
                    ))
                } else if matches!(
                    self.current().kind,
                    TokenKind::PlusPlus | TokenKind::MinusMinus
                ) {
                    Err(self.error_current(
                        rule::REFUSE_INCREMENT,
                        "increment/decrement is outside the measured WGSL subset".to_string(),
                    ))
                } else {
                    match expr.kind {
                        AstExprKind::Call { .. } => {
                            let span = expr.span;
                            Ok(AstStmt::Call { expr, span })
                        }
                        _ => Err(self.error_at(
                            expr.span,
                            rule::PARSE_EXPRESSION_STATEMENT,
                            "only a call or assignment is a statement".to_string(),
                        )),
                    }
                }
            }
        }
    }

    fn parse_expression_statement(&mut self) -> Result<AstStmt, CompileError> {
        let expr = self.parse_expression()?;
        if self.eat(&TokenKind::Assign) {
            let value = self.parse_expression()?;
            self.expect(&TokenKind::Semicolon, "`;`")?;
            let span = expr.span.join(value.span);
            Ok(AstStmt::Assign {
                target: expr,
                value,
                span,
            })
        } else if matches!(
            self.current().kind,
            TokenKind::PlusAssign
                | TokenKind::MinusAssign
                | TokenKind::StarAssign
                | TokenKind::SlashAssign
                | TokenKind::PercentAssign
                | TokenKind::AmpAssign
                | TokenKind::PipeAssign
                | TokenKind::CaretAssign
                | TokenKind::ShiftLeftAssign
                | TokenKind::ShiftRightAssign
        ) {
            Err(self.error_current(
                rule::REFUSE_COMPOUND_ASSIGNMENT,
                "compound assignment is outside the measured WGSL subset".to_string(),
            ))
        } else if matches!(
            self.current().kind,
            TokenKind::PlusPlus | TokenKind::MinusMinus
        ) {
            Err(self.error_current(
                rule::REFUSE_INCREMENT,
                "increment/decrement is outside the measured WGSL subset".to_string(),
            ))
        } else {
            self.expect(&TokenKind::Semicolon, "`;`")?;
            match expr.kind {
                AstExprKind::Call { .. } => {
                    let span = expr.span;
                    Ok(AstStmt::Call { expr, span })
                }
                _ => Err(self.error_at(
                    expr.span,
                    rule::PARSE_EXPRESSION_STATEMENT,
                    "only a call or assignment is a statement".to_string(),
                )),
            }
        }
    }

    fn parse_expression(&mut self) -> Result<AstExpr, CompileError> {
        self.parse_binary(1)
    }

    fn parse_binary(&mut self, min_precedence: u8) -> Result<AstExpr, CompileError> {
        let mut left = self.parse_unary()?;
        while let Some((op, precedence)) = self.current_binary_op() {
            if precedence < min_precedence {
                break;
            }
            self.bump();
            let right = self.parse_binary(precedence + 1)?;
            let span = left.span.join(right.span);
            left = AstExpr {
                kind: AstExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            };
        }
        Ok(left)
    }

    fn current_binary_op(&self) -> Option<(BinaryOp, u8)> {
        let op = match self.current().kind {
            TokenKind::OrOr => (BinaryOp::LogicalOr, 1),
            TokenKind::Pipe => (BinaryOp::BitOr, 2),
            TokenKind::Caret => (BinaryOp::BitXor, 3),
            TokenKind::Amp => (BinaryOp::BitAnd, 4),
            TokenKind::AndAnd => (BinaryOp::LogicalAnd, 5),
            TokenKind::EqualEqual => (BinaryOp::Equal, 6),
            TokenKind::NotEqual => (BinaryOp::NotEqual, 6),
            TokenKind::Less => (BinaryOp::Less, 7),
            TokenKind::LessEqual => (BinaryOp::LessEqual, 7),
            TokenKind::Greater => (BinaryOp::Greater, 7),
            TokenKind::GreaterEqual => (BinaryOp::GreaterEqual, 7),
            TokenKind::ShiftLeft => (BinaryOp::Shl, 8),
            TokenKind::ShiftRight => (BinaryOp::Shr, 8),
            TokenKind::Plus => (BinaryOp::Add, 9),
            TokenKind::Minus => (BinaryOp::Sub, 9),
            TokenKind::Star => (BinaryOp::Mul, 10),
            TokenKind::Slash => (BinaryOp::Div, 10),
            TokenKind::Percent => (BinaryOp::Rem, 10),
            _ => return None,
        };
        Some(op)
    }

    fn parse_unary(&mut self) -> Result<AstExpr, CompileError> {
        let token = self.current().clone();
        let op = match token.kind {
            TokenKind::Minus => Some(UnaryOp::Neg),
            TokenKind::Bang => Some(UnaryOp::Not),
            TokenKind::Tilde => Some(UnaryOp::BitNot),
            TokenKind::Plus => {
                return Err(self.error_at(
                    token.span,
                    rule::PARSE_EXPECTED_EXPRESSION,
                    "unary `+` is not part of WGSL".to_string(),
                ));
            }
            _ => None,
        };
        if let Some(op) = op {
            self.bump();
            let expr = self.parse_unary()?;
            let span = token.span.join(expr.span);
            return Ok(AstExpr {
                kind: AstExprKind::Unary {
                    op,
                    expr: Box::new(expr),
                },
                span,
            });
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<AstExpr, CompileError> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.eat(&TokenKind::LParen) {
                let name = match &expr.kind {
                    AstExprKind::Ident(name) => name.clone(),
                    _ => {
                        return Err(self.error_at(
                            expr.span,
                            rule::PARSE_CALL_TARGET,
                            "only a named function or constructor can be called".to_string(),
                        ));
                    }
                };
                let args = self.parse_arguments()?;
                let end = self.previous_span().end;
                expr = AstExpr {
                    kind: AstExprKind::Call {
                        name,
                        type_args: None,
                        args,
                    },
                    span: Span::new(expr.span.start, end),
                };
            } else if self.eat(&TokenKind::LBracket) {
                let index = self.parse_expression()?;
                let end = self.expect(&TokenKind::RBracket, "`]`")?.span.end;
                expr = AstExpr {
                    span: Span::new(expr.span.start, end),
                    kind: AstExprKind::Index {
                        base: Box::new(expr),
                        index: Box::new(index),
                    },
                };
            } else if self.eat(&TokenKind::Dot) {
                let member_token = self.current().clone();
                let name = self.expect_ident()?;
                expr = AstExpr {
                    span: expr.span.join(member_token.span),
                    kind: AstExprKind::Member {
                        base: Box::new(expr),
                        name,
                    },
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<AstExpr, CompileError> {
        let token = self.current().clone();
        match token.kind {
            TokenKind::Int { value, kind } => {
                self.bump();
                Ok(AstExpr {
                    kind: AstExprKind::Int { value, kind },
                    span: token.span,
                })
            }
            TokenKind::Float(value) => {
                self.bump();
                Ok(AstExpr {
                    kind: AstExprKind::Float(value),
                    span: token.span,
                })
            }
            TokenKind::Keyword(Keyword::True) => {
                self.bump();
                Ok(AstExpr {
                    kind: AstExprKind::Bool(true),
                    span: token.span,
                })
            }
            TokenKind::Keyword(Keyword::False) => {
                self.bump();
                Ok(AstExpr {
                    kind: AstExprKind::Bool(false),
                    span: token.span,
                })
            }
            TokenKind::Ident(name) => {
                self.bump();
                if self.at(&TokenKind::Less) && is_constructor_name(&name) {
                    let ty = self.parse_type_from_name(name.clone(), token.span)?;
                    self.expect(&TokenKind::LParen, "`(`")?;
                    let args = self.parse_arguments()?;
                    let end = self.previous_span().end;
                    return Ok(AstExpr {
                        kind: AstExprKind::Call {
                            name,
                            type_args: Some(ty),
                            args,
                        },
                        span: Span::new(token.span.start, end),
                    });
                }
                Ok(AstExpr {
                    kind: AstExprKind::Ident(name),
                    span: token.span,
                })
            }
            TokenKind::LParen => {
                self.bump();
                let mut expr = self.parse_expression()?;
                let end = self.expect(&TokenKind::RParen, "`)`")?.span.end;
                expr.span = Span::new(token.span.start, end);
                Ok(expr)
            }
            _ => Err(self.error_at(
                token.span,
                rule::PARSE_EXPECTED_EXPRESSION,
                format!("expected an expression, found {:?}", token.kind),
            )),
        }
    }

    fn parse_arguments(&mut self) -> Result<Vec<AstExpr>, CompileError> {
        let mut args = Vec::new();
        while !self.at(&TokenKind::RParen) {
            args.push(self.parse_expression()?);
            if self.eat(&TokenKind::Comma) {
                continue;
            }
            break;
        }
        self.expect(&TokenKind::RParen, "`)`")?;
        Ok(args)
    }

    fn parse_type(&mut self) -> Result<AstType, CompileError> {
        let token = self.current().clone();
        let name = match token.kind {
            TokenKind::Ident(name) => {
                self.bump();
                name
            }
            _ => {
                return Err(self.error_at(
                    token.span,
                    rule::PARSE_EXPECTED_TYPE,
                    format!("expected a type, found {:?}", token.kind),
                ));
            }
        };
        self.parse_type_from_name(name, token.span)
    }

    fn parse_type_from_name(
        &mut self,
        name: String,
        name_span: Span,
    ) -> Result<AstType, CompileError> {
        let ty = match name.as_str() {
            "bool" => AstType::Scalar(AstScalar::Bool, name_span),
            "i32" => AstType::Scalar(AstScalar::I32, name_span),
            "u32" => AstType::Scalar(AstScalar::U32, name_span),
            "f32" => AstType::Scalar(AstScalar::F32, name_span),
            "vec2" | "vec3" | "vec4" => {
                let size = name.as_bytes()[3] - b'0';
                self.expect(&TokenKind::Less, "`<`")?;
                let scalar = self.parse_scalar()?;
                let end = self.expect_type_greater()?;
                AstType::Vector {
                    size,
                    scalar,
                    span: name_span.join(Span::new(end, end)),
                }
            }
            "mat2x2" | "mat2x3" | "mat2x4" | "mat3x2" | "mat3x3" | "mat3x4" | "mat4x2"
            | "mat4x3" | "mat4x4" => {
                let columns = name.as_bytes()[3] - b'0';
                let rows = name.as_bytes()[5] - b'0';
                self.expect(&TokenKind::Less, "`<`")?;
                let scalar = self.parse_scalar()?;
                let end = self.expect_type_greater()?;
                AstType::Matrix {
                    columns,
                    rows,
                    scalar,
                    span: name_span.join(Span::new(end, end)),
                }
            }
            "array" => {
                self.expect(&TokenKind::Less, "`<`")?;
                let element = Box::new(self.parse_type()?);
                let count = if self.eat(&TokenKind::Comma) {
                    let token = self.current().clone();
                    match token.kind {
                        TokenKind::Int {
                            value,
                            kind: IntKind::Abstract,
                        } if value > 0 && value <= u64::from(u32::MAX) => {
                            self.bump();
                            Some(value as u32)
                        }
                        _ => {
                            return Err(self.error_at(
                                token.span,
                                rule::PARSE_ARRAY_COUNT,
                                "an array count must be a positive integer literal".to_string(),
                            ));
                        }
                    }
                } else {
                    None
                };
                let end = self.expect_type_greater()?;
                AstType::Array {
                    element,
                    count,
                    span: name_span.join(Span::new(end, end)),
                }
            }
            "texture_2d" => {
                self.expect(&TokenKind::Less, "`<`")?;
                let scalar = self.parse_scalar()?;
                let end = self.expect_type_greater()?;
                AstType::Texture2D {
                    scalar,
                    span: name_span.join(Span::new(end, end)),
                }
            }
            "texture_depth_2d" => AstType::TextureDepth2D(name_span),
            "sampler" => AstType::Sampler(name_span),
            "sampler_comparison" => AstType::SamplerComparison(name_span),
            "ptr" => {
                return Err(self.error_at(
                    name_span,
                    rule::REFUSE_POINTER,
                    "pointer types are outside the measured WGSL subset".to_string(),
                ));
            }
            _ if name.starts_with("texture_") => {
                return Err(self.error_at(
                    name_span,
                    rule::REFUSE_TEXTURE_TYPE,
                    format!("texture type `{name}` is outside the measured WGSL subset"),
                ));
            }
            "atomic" | "binding_array" | "acceleration_structure" | "ray_query" => {
                return Err(self.error_at(
                    name_span,
                    rule::REFUSE_TYPE,
                    format!("type `{name}` is outside the measured WGSL subset"),
                ));
            }
            _ => AstType::Named(name, name_span),
        };
        Ok(ty)
    }

    fn parse_scalar(&mut self) -> Result<AstScalar, CompileError> {
        let token = self.current().clone();
        let name = match token.kind {
            TokenKind::Ident(name) => {
                self.bump();
                name
            }
            _ => {
                return Err(self.error_at(
                    token.span,
                    rule::PARSE_EXPECTED_TYPE,
                    "expected a scalar type".to_string(),
                ));
            }
        };
        match name.as_str() {
            "bool" => Ok(AstScalar::Bool),
            "i32" => Ok(AstScalar::I32),
            "u32" => Ok(AstScalar::U32),
            "f32" => Ok(AstScalar::F32),
            _ => Err(self.error_at(
                token.span,
                rule::PARSE_EXPECTED_TYPE,
                format!("expected `bool`, `i32`, `u32`, or `f32`, found `{name}`"),
            )),
        }
    }

    fn expect_type_greater(&mut self) -> Result<u32, CompileError> {
        if self.at(&TokenKind::Greater) {
            return Ok(self.bump().span.end);
        }
        if self.at(&TokenKind::ShiftRight) {
            // Split `>>` into the two generic-argument closers. This only
            // matters for nested generic syntax, which the corpus does
            // not use, but it keeps the type grammar total.
            let end = self.current().span.end;
            self.tokens[self.pos].kind = TokenKind::Greater;
            self.tokens[self.pos].span.start += 1;
            return Ok(end);
        }
        Err(self.error_current(
            rule::PARSE_EXPECTED_TOKEN,
            "expected `>` to close the type arguments".to_string(),
        ))
    }

    fn current(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn at(&self, kind: &TokenKind) -> bool {
        &self.current().kind == kind
    }

    fn at_keyword(&self, keyword: Keyword) -> bool {
        self.current().is_keyword(keyword)
    }

    fn eat_keyword(&mut self, keyword: Keyword) -> bool {
        if self.at_keyword(keyword) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn at_ident(&self, name: &str) -> bool {
        matches!(&self.current().kind, TokenKind::Ident(ident) if ident == name)
    }

    fn bump(&mut self) -> Token {
        let token = self.tokens[self.pos].clone();
        if token.kind != TokenKind::Eof {
            self.pos += 1;
        }
        token
    }

    fn eat(&mut self, kind: &TokenKind) -> bool {
        if self.at(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, kind: &TokenKind, spelling: &str) -> Result<Token, CompileError> {
        if self.at(kind) {
            Ok(self.bump())
        } else {
            Err(self.error_current(
                rule::PARSE_EXPECTED_TOKEN,
                format!("expected {spelling}, found {:?}", self.current().kind),
            ))
        }
    }

    fn expect_keyword(&mut self, keyword: Keyword) -> Result<Token, CompileError> {
        if self.at_keyword(keyword) {
            Ok(self.bump())
        } else {
            Err(self.error_current(
                rule::PARSE_EXPECTED_TOKEN,
                format!("expected {keyword:?}, found {:?}", self.current().kind),
            ))
        }
    }

    fn expect_ident(&mut self) -> Result<String, CompileError> {
        let token = self.current().clone();
        match token.kind {
            TokenKind::Ident(name) => {
                self.bump();
                Ok(name)
            }
            _ => Err(self.error_at(
                token.span,
                rule::PARSE_EXPECTED_IDENTIFIER,
                format!("expected an identifier, found {:?}", token.kind),
            )),
        }
    }

    fn previous_span(&self) -> Span {
        self.tokens[self.pos.saturating_sub(1)].span
    }

    fn error_at(&self, span: Span, rule_name: &'static str, message: String) -> CompileError {
        CompileError::at(self.file, self.source, span, rule_name, message)
    }

    fn error_current(&self, rule_name: &'static str, message: String) -> CompileError {
        self.error_at(self.current().span, rule_name, message)
    }
}

fn is_constructor_name(name: &str) -> bool {
    matches!(
        name,
        "vec2"
            | "vec3"
            | "vec4"
            | "mat2x2"
            | "mat2x3"
            | "mat2x4"
            | "mat3x2"
            | "mat3x3"
            | "mat3x4"
            | "mat4x2"
            | "mat4x3"
            | "mat4x4"
            | "array"
    )
}

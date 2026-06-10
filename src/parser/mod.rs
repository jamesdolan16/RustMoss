use std::{collections::HashSet};

use crate::lexer::{token::{Span, Token, TokenKind}};

pub struct Parser<'a> {
    tokens: Vec<Token<'a>>,
    index: usize,
    expr_depth: u8,
}

impl<'a> Parser<'a> {
    pub fn new(tokens: Vec<Token<'a>>) -> Self {
        Self {
            tokens,
            index: 0,
            expr_depth: 0
        }
    }

    fn peek(&self) -> Option<&Token<'a>> {
        self.tokens.get(self.index)
    }

    fn peek_kind(&self) -> Option<TokenKind<'a>> {
        self.peek().map(|t| t.kind.clone())
    }

    fn bump(&mut self) -> Option<Token<'a>> {
        let tok = self.tokens.get(self.index).cloned();
        if tok.is_some() {
            self.index += 1;
        }
        tok
    }

    pub fn check(&self, kind: TokenKind<'a>) -> bool {
        self.peek_kind() == Some(kind)
    }

    pub fn consume(&mut self, kind: TokenKind<'a>) -> bool {
        if self.check(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    pub fn expect(&mut self, kind: TokenKind<'a>, expected: &'static str) -> ParseResult<Token<'a>> {
        if let Some(tok) = self.bump() {
            if tok.kind == kind {
                Ok(tok)
            } else {
                Err(ParseError::UnexpectedToken { 
                    expected, 
                    found: FoundToken { description: tok.kind.describe(), span: tok.span }
                })
            }
        } else {
            Err(ParseError::UnexpectedEof { index: self.index })
        }
    }

    pub fn program(&mut self) -> Result<Program, Vec<ParseError>> {
        let mut body = Vec::new();
        let mut errors = Vec::new();
        
        while self.peek().is_some() {
            let start = self.index;

            match self.statement() {
                Ok(stmt) => body.push(stmt),
                Err(ParseError::UnexpectedEof { index: _ } ) => break,
                Err(e) => {
                    errors.push(e);

                    if self.index == start {
                        self.bump();
                    }

                    while self.consume(TokenKind::Semicolon) {}
                }
            }
        }

        if errors.iter().count() > 0 {
            return Err(errors);
        }

        Ok(Program { body, errors, bindings: HashSet::new() })
    }

    pub fn statement(&mut self) -> ParseResult<StmtNode> {
        if matches!(self.peek_kind(), Some(TokenKind::DocBlock(_))) && !self.looks_like_binding() {
            let found = self.peek().cloned().ok_or(ParseError::UnexpectedEof { index: self.index })?;
            return Err(ParseError::FloatingAnnotation { index: found.span.start });
        }

        let stmt = if self.looks_like_binding() {
            self.try_bind_stmt()?
        } else {
            Some(self.parse_expr_stmt()?)
        };

        while self.consume(TokenKind::Semicolon) {}

        stmt.ok_or(ParseError::InvalidStatement { index: self.index })
    }

    pub fn looks_like_binding(&self) -> bool {
        let mut i = self.index;
        
        if matches!(
            self.tokens.get(i).map(|t| t.kind.clone()),
            Some(TokenKind::DocBlock(_))
        ) {
            i += 1;
        }
        

        i = match self.tokens.get(i).map(|t| t.kind.clone()) {
            Some(TokenKind::LBrace) => {
                let Some(next) = self.skip_pattern_at(i) else {
                    return false;
                };
                next
            }
            Some(TokenKind::Atom(_))
            | Some(TokenKind::Rest) => i + 1,
            _ => return false,
        };
        
        matches!(
            self.tokens.get(i).map(|t| t.kind.clone()),
            Some(TokenKind::Assignment)
        )
    }

    fn skip_pattern_at(&self, mut i: usize) -> Option<usize> {
        if self.tokens.get(i).map(|t| t.kind.clone()) != Some(TokenKind::LBrace) {
            return None;
        }

        let mut depth = 0usize;

        while let Some(tok) = self.tokens.get(i) {
            match tok.kind {
                TokenKind::LBrace => depth += 1,
                TokenKind::RBrace => {
                    depth -= 1;
                    i += 1;

                    if depth == 0 {
                        return Some(i);
                    }

                    continue;
                }

                // Allowed pattern atoms/elements.
                TokenKind::Atom(_)
                | TokenKind::Symbol(_)
                | TokenKind::IntLiteral(_)
                | TokenKind::FloatLiteral(_)
                | TokenKind::StringLiteral(_)
                | TokenKind::BoolLiteral(_)
                | TokenKind::Rest => {}

                _ => return None,
            }

            i += 1;
        }

        None
    }

    pub fn try_bind_stmt(&mut self) -> ParseResult<Option<StmtNode>> {
        let annotation = self.try_annotation();

        let assignable = self.assignable()?;
        
        if !self.consume(TokenKind::Assignment) {
            return Ok(None);
        }

        let expr = self.expression()?; // assuming this returns ParseResult

        Ok(Some(StmtNode {
            stmt: Stmt::BindStmt {
                annotation,
                assignable,
                expr,
            },
            span: Span { start: 0, end: 0 }, // placeholder
        }))
    }

    pub fn try_annotation(&mut self) -> Option<ExprNode> {
        let Token { 
            kind: TokenKind::DocBlock(annotation),
            span 
        } = self.peek().cloned()? else {
            return None
        };

        self.bump();

        Some(ExprNode {
            expr: Expr::Annotation(annotation.into()),
            span
        })
    }

    pub fn assignable(&mut self) -> ParseResult<Assignable> {
        if self.check(TokenKind::LBrace) {
            let pattern = self.pattern()?;
            Ok(Assignable::Pattern(pattern))
        } else {
            Ok(Assignable::Identifier(self.identifier()?))
        }
    }

    pub fn pattern(&mut self) -> ParseResult<ExprNode> {
        let open = self.expect(TokenKind::LBrace, "{")?;

        let mut elements = Vec::new();

        while !self.check(TokenKind::RBrace) {
            let Some(e) = self.try_pattern_element() else {
                return Err(ParseError::InvalidPattern { index: self.index });
            };

            elements.push(e);
        }

        let close = self.expect(TokenKind::RBrace, "}")?;

        if elements.is_empty() {
            return Err(ParseError::InvalidPattern { index: self.index })
        }

        Ok(ExprNode { 
            expr: Expr::Pattern(Pattern { elements }), 
            span: Span { start: open.span.start, end: close.span.end }
        })
    }

    pub fn try_pattern_element(&mut self) -> Option<ExprNode> {
        self.try_pattern_rest()
            .or_else(|| self.try_pattern_identifier())
            .or_else(|| self.try_symbol())
            .or_else(|| self.try_literal())
            .or_else(|| self.pattern().ok())
    }

    fn try_pattern_rest(&mut self) -> Option<ExprNode> {
        let tok = self.peek().cloned()?;
        
        let TokenKind::Rest = tok.kind else {
            return None;
        };

        self.bump();
        
        match self.try_pattern_identifier() {
            Some(e) => Some(ExprNode {
                expr: Expr::Rest { identifier: Box::new(e.clone()) },
                span: Span { start: tok.span.start, end: e.span.end }
            }),
            None => panic!("Expected identifier after '...'")
        }
    }

    fn try_pattern_identifier(&mut self) -> Option<ExprNode> {
        let tok = self.peek().cloned()?;
        
        let TokenKind::Atom(name) = tok.kind else {
            return None;
        };

        self.bump();

        if name == "_" {
            Some(ExprNode {
                expr: Expr::Wildcard,
                span: tok.span,
            })
        } else {
            Some(ExprNode {
                expr: Expr::Identifier(name.into()),
                span: tok.span,
            })
        }
    }

    pub fn identifier(&mut self) -> ExprResult {
        if let Some(expr) = self.try_identifier() {
            return Ok(expr);
        }

        let found = self.peek().ok_or(ParseError::UnexpectedEof { index: self.index })?.clone();

        Err(ParseError::UnexpectedToken {
            expected: "identifier",
            found: FoundToken { description: found.kind.describe(), span: found.span }
        })
    }

    pub fn try_identifier(&mut self) -> Option<ExprNode> {
        let Some(tok) = self.peek().cloned() else {
            return None
        };

        let TokenKind::Atom(name) = tok.kind else {
            return None
        };

        self.bump();

        Some(ExprNode { expr: Expr::Identifier(name.into()), span: tok.span })
    }

    pub fn parse_expr_stmt(&mut self) -> ParseResult<StmtNode> {
        let expr = self.expression()?;
        let span = expr.span;
        Ok(StmtNode {
            stmt: Stmt::ExprStmt { expr }, 
            span
        })
    }

    pub fn expression(&mut self) -> ExprResult {
        self.expr_depth += 1;
        if self.expr_depth > 200 {
            panic!("Parser recursion explosion at token {}", self.index);
        }

        let result = self.conditional();
        self.expr_depth -= 1;
        result
    }

    pub fn conditional(&mut self) -> ExprResult {
        if !self.consume(TokenKind::Atom("if")) {
            return self.pipeline();
        }

        let mut span = Span { start: 0, end: 0 };

        let cond = Box::new(self.pipeline()?);
        span.start = cond.span.start;

        if !self.consume(TokenKind::Atom("then")) {
            let tok = self.peek().unwrap().clone();
            return Err(ParseError::UnexpectedToken { 
                expected: "atom", 
                found: FoundToken { description: tok.kind.describe(), span: tok.span }
            });    // Unwrap is okay here as we know with almost certainty that peek will return a token, otherwise how did we even get here...
        }

        let then = Box::new(self.expression()?);
        span.end = then.span.end;

        let mut do_else = None;
        if self.consume(TokenKind::Atom("else")) {
            let expr = self.expression()?;
            span.end = expr.span.end;
            do_else = Some(Box::new(expr));
        }

        let expr = Expr::Conditional {
            cond,
            then,
            do_else 
        };

        Ok(ExprNode {
            expr,
            span
        })
    }

    pub fn pipeline(&mut self) -> ExprResult {
        let lhs = self.concatenation()?;

        if !self.consume(TokenKind::Pipeline) {
            return Ok(lhs);
        }

        let mut stages = Vec::new();
        stages.push(self.reducer_stage()?);

        while self.consume(TokenKind::Pipeline) {
            stages.push(self.reducer_stage()?);
        }

        let span = Span {
            start: lhs.span.start,
            end: stages.last().map(|s| s.span.end).unwrap_or(lhs.span.end),
        };

        Ok(ExprNode {
            expr: Expr::Pipeline {
                input: Box::new(lhs),
                stages,
            },
            span,
        })
    }

    pub fn reducer_stage(&mut self) -> ExprResult {
        let init = Box::new(self.expression()?);

        if let Some(body) = self.try_identifier().or_else(|| self.try_application()) {
            let span = Span { start: init.span.start, end: body.span.end };
            let expr = Expr::ReducerStage { 
                init,
                body: Box::new(body)
            };

            Ok(ExprNode { expr, span })
        } else {
            Err(ParseError::InvalidReducerStage { index: self.index })
        }
    }

    pub fn concatenation(&mut self) -> ExprResult {
        let mut lhs = self.comparison()?;

        while self.consume(TokenKind::Concat) {
            let rhs = self.expression()?;
            let span = Span { start: lhs.span.start, end: rhs.span.end };
            lhs = ExprNode { 
                expr: Expr::Concatenation {
                    left: Box::new(lhs),
                    right: Box::new(rhs)
                },
                span 
            };
        }

        Ok(lhs)
    }

    pub fn comparison(&mut self) -> ExprResult {
        let mut lhs = self.arithmetic()?;

        let Some(tok) = self.peek().cloned() else {
            return Ok(lhs);
        };

        let Some(op) = tok.kind.as_comparison_op() else {
            return Ok(lhs);
        };

        self.bump();

        let rhs = self.arithmetic()?;
        let span = Span { start: lhs.span.start, end: rhs.span.end };

        lhs = ExprNode {
            expr: Expr::Comparison {
                left: Box::new(lhs),
                op,
                right: Box::new(rhs),
            },
            span,
        };

        Ok(lhs)
    }

    pub fn arithmetic(&mut self) -> ExprResult {
        let mut lhs = self.term()?;

        while let Some(tok) = self.peek().cloned() {
            let Some(op) = tok.kind.as_arithmetic_op() else {
                break;
            };

            self.bump();

            let rhs = self.term()?;
            let span = Span { start: lhs.span.start, end: rhs.span.end };

            lhs = ExprNode {
                expr: Expr::Arithmetic {
                    left: Box::new(lhs),
                    op,
                    right: Box::new(rhs),
                },
                span,
            };
        }

        Ok(lhs)
    }

    pub fn term(&mut self) -> ExprResult {
        let mut lhs = self.unary()?;

        while let Some(tok) = self.peek().cloned() {
            let Some(op) = tok.kind.as_term_op() else {
                break;
            };

            self.bump();

            let rhs = self.unary()?;
            let span = Span { start: lhs.span.start, end: rhs.span.end };

            lhs = ExprNode {
                expr: Expr::Term {
                    left: Box::new(lhs),
                    op,
                    right: Box::new(rhs),
                },
                span,
            };
        }

        Ok(lhs)
    }

    pub fn unary(&mut self) -> ExprResult {
        let Some(tok) = self.peek().cloned() else {
            return Err(ParseError::UnexpectedEof { index: self.index })
        };

        let Some(op) = tok.kind.as_unary_op() else {
            return self.primary();
        };

        self.bump();

        let expr = Box::new(self.unary()?);
        let span = Span { start: tok.span.start, end: expr.span.end };

        Ok(ExprNode { 
            expr: Expr::Unary {
                op, 
                expr
            }, 
            span
        })
    }

    pub fn primary(&mut self) -> ExprResult {
        let Some(tok) = self.peek().cloned() else {
            return Err(ParseError::UnexpectedEof { index: self.index });
        };

        let Some(expr) = self.try_application()
            .or_else(|| self.try_parenthesised_expression())
            .or_else(|| self.try_construction())
            .or_else(|| self.try_identifier())
            .or_else(|| self.try_symbol())
            .or_else(|| self.try_literal()) else {
                return Err(ParseError::UnexpectedToken { 
                    expected: "start of an expression",
                    found: FoundToken { description: tok.kind.describe(), span: tok.span }
                });
        };

        Ok(expr)
    }

    pub fn try_application(&mut self) -> Option<ExprNode> {
        let start = self.index;

        let tok = self.peek().cloned()?;

        if tok.kind != TokenKind::LBrack {
            return None;
        }

        self.bump();

        let expr = match self.try_lambda().or_else(|| self.call().ok()) {
            Some(expr) => expr,
            None => {
                self.index = start;
                return None;
            }
        };

        if !self.consume(TokenKind::RBrack) {
            self.index = start;
            return None;
        }

        Some(expr)
    }

    pub fn call(&mut self) -> ExprResult {
        let tok = self.peek().cloned().ok_or(ParseError::UnexpectedEof { index: self.index })?;

        let callee = self.expression()?;

        let mut args = Vec::new();

        while !self.check(TokenKind::RBrack) {
            args.push(self.expression()?);
        }

        let span = Span {
            start: tok.span.start,
            end: args.last().map(|s| s.span.end).unwrap_or(callee.span.end),
        };

        Ok(ExprNode {
            expr: Expr::Call {
                callee: Box::new(callee),
                args,
            },
            span,
        })
    }

    pub fn try_lambda(&mut self) -> Option<ExprNode> {
        let start = self.index;

        let tok = self.peek().cloned()?;

        let Some(params) = self.lambda_params() else {
            self.index = start;
            return None;
        };

        if !self.consume(TokenKind::Arrow) {
            self.index = start;
            return None;
        }

        let mut body = Vec::new();

        while !self.check(TokenKind::RBrack) {
            let Ok(stmt) = self.statement() else {
                self.index = start;
                return None;
            };

            body.push(stmt);
        }

        let span = Span {
            start: tok.span.start,
            end: body.last().map(|s| s.span.end).unwrap_or(tok.span.end),
        };

        Some(ExprNode {
            expr: Expr::Lambda {
                params,
                bindings: HashSet::new(),
                body,
            },
            span,
        })
    }

    pub fn lambda_params(&mut self) -> Option<Vec<Assignable>> {
        let mut assignables = Vec::new();

        while !self.check(TokenKind::Arrow) {
            match self.peek_kind()? {
                TokenKind::Atom(_) | TokenKind::LBrace => {
                    assignables.push(self.assignable().ok()?);
                }
                _ => return None,
            }
        }

        Some(assignables)
    }

    pub fn try_parenthesised_expression(&mut self) -> Option<ExprNode> {
        if !self.consume(TokenKind::LParen) {
            return None;
        }

        let Some(expr) = self.expression().ok() else {
            return None;
        };

        if !self.consume(TokenKind::RParen) {
            return None;
        }

        Some(expr)
    }

    pub fn try_construction(&mut self) -> Option<ExprNode> {
        let start = self.index;
        let tok = self.peek().cloned()?;

        if !self.consume(TokenKind::LBrace) {
            return None;
        }

        let mut elements = Vec::new();

        while !self.consume(TokenKind::RBrace) {
            match self.expression() {
                Ok(element) => elements.push(element),
                Err(_) => {
                    self.index = start;
                    return None;
                }
            }
        }

        let span = Span { 
            start: tok.span.start, 
            end: elements.last().map(|s| s.span.end).unwrap_or(tok.span.end)
        };

        Some(ExprNode {
            expr: Expr::Construction { elements },
            span,
        })
    }
    
    pub fn try_symbol(&mut self) -> Option<ExprNode> {
        let Some(Token {
            kind: TokenKind::Symbol(name),
            span
        }) = self.peek().cloned() else {
            return None;
        };

        let expr = Expr::Symbol(name.into());

        self.bump();
        
        Some(ExprNode { expr, span })
    }

    pub fn try_literal(&mut self) -> Option<ExprNode> {
        let tok = self.peek().cloned()?;

        let expr = match tok.kind {
            TokenKind::IntLiteral(value) => Expr::Int(value.into()),
            TokenKind::FloatLiteral(value) => Expr::Float(value.into()),
            TokenKind::StringLiteral(value) => Expr::String(Self::unescape_string(value)),
            TokenKind::BoolLiteral(value) => Expr::Bool(value.into()),
            _ => return None,
        };
        
        self.bump();

        Some(ExprNode {
            expr,
            span: tok.span,
        })
    }

    fn unescape_string(input: &str) -> String {
        let mut out = String::new();
        let mut chars = input.chars();

        while let Some(ch) = chars.next() {
            if ch != '\\' {
                out.push(ch);
                continue;
            }

            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('\'') => out.push('\''),
                Some('x') => {
                    let hi = chars.next().and_then(|c| c.to_digit(16));
                    let lo = chars.next().and_then(|c| c.to_digit(16));

                    match (hi, lo) {
                        (Some(hi), Some(lo)) => {
                            let byte = ((hi << 4) | lo) as u8;
                            out.push(byte as char);
                        }
                        _ => {
                            out.push('\\');
                            out.push('x');
                        }
                    }
                }
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        }

        out
    }

    fn hex_digit(c: char) -> Option<u8> {
        c.to_digit(16).map(|d| d as u8)
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Program {
    pub body: Vec<StmtNode>,
    pub errors: Vec<ParseError>,
    pub bindings: HashSet<String>,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct StmtNode {
    pub stmt: Stmt,
    pub span: Span
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Stmt {
    BindStmt {
        annotation: Option<ExprNode>,
        assignable: Assignable,
        expr: ExprNode
    },
    ExprStmt {
        expr: ExprNode
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Assignable {
    Identifier(ExprNode),
    Pattern(ExprNode)
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Pattern {
    pub elements: Vec<ExprNode>
}

impl std::fmt::Display for Pattern {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let parts = self.elements
            .iter()
            .filter_map(|element| match &element.expr {
                Expr::Identifier(i) => Some(i.as_str()),
                _ => None
            })
            .collect::<Vec<_>>()
            .join(" ");

        write!(f, "{{{parts}}}")
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ExprNode {
    pub expr: Expr,
    pub span: Span
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Expr {
    Identifier(String),
    Symbol(String),
    Int(String),
    Float(String),
    Bool(String),
    String(String),
    Annotation(String),
    Pattern(Pattern),
    Wildcard,
    Conditional {
        cond: Box<ExprNode>,
        then: Box<ExprNode>,
        do_else: Option<Box<ExprNode>>
    },
    Pipeline {
        input: Box<ExprNode>,
        stages: Vec<ExprNode>
    },
    Concatenation {
        left: Box<ExprNode>,
        right: Box<ExprNode>
    },
    Comparison {
        left: Box<ExprNode>,
        op: ComparisonOp,
        right: Box<ExprNode>
    },
    Arithmetic {
        left: Box<ExprNode>,
        op: ArithmeticOp,
        right: Box<ExprNode>
    },
    Term {
        left: Box<ExprNode>,
        op: TermOp,
        right: Box<ExprNode>
    },
    Unary {
        op: UnaryOp,
        expr: Box<ExprNode>
    },
    Call {
        callee: Box<ExprNode>,
        args: Vec<ExprNode>,
    },
    Lambda {
        params: Vec<Assignable>,
        bindings: HashSet<String>,
        body: Vec<StmtNode>
    },
    ReducerStage {
        init: Box<ExprNode>,
        body: Box<ExprNode>
    },
    Construction {
        elements: Vec<ExprNode>
    },
    Rest {
        identifier: Box<ExprNode>
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum UnaryOp {
    Not,
    Negate,
    Inspect,
    Rest
}

impl std::fmt::Display for UnaryOp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            UnaryOp::Inspect => "?",
            UnaryOp::Negate => "-",
            UnaryOp::Not => "!",
            UnaryOp::Rest => "..",
        };
        write!(f, "{s}")
    }
}

impl<'a> TryFrom<TokenKind<'a>> for UnaryOp {
    type Error = ();

    fn try_from(kind: TokenKind<'a>) -> Result<Self, Self::Error> {
        match kind {
            TokenKind::Not => Ok(UnaryOp::Not),
            TokenKind::Sub => Ok(UnaryOp::Negate),
            TokenKind::Inspect => Ok(UnaryOp::Inspect),
            TokenKind::Rest => Ok(UnaryOp::Rest),
            _ => Err(()),
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum ArithmeticOp {
    Add,
    Sub
}

impl std::fmt::Display for ArithmeticOp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            ArithmeticOp::Add => "+",
            ArithmeticOp::Sub => "-",
        };
        write!(f, "{s}")
    }
}

impl<'a> TryFrom<TokenKind<'a>> for ArithmeticOp {
    type Error = ();

    fn try_from(kind: TokenKind<'a>) -> Result<Self, Self::Error> {
        match kind {
            TokenKind::Add => Ok(ArithmeticOp::Add),
            TokenKind::Sub => Ok(ArithmeticOp::Sub),
            _ => Err(()),
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum TermOp {
    Mul,
    Div
}

impl std::fmt::Display for TermOp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            TermOp::Div => "/",
            TermOp::Mul => "*",
        };
        write!(f, "{s}")
    }
}

impl<'a> TryFrom<TokenKind<'a>> for TermOp {
    type Error = ();

    fn try_from(kind: TokenKind<'a>) -> Result<Self, Self::Error> {
        match kind {
            TokenKind::Mul => Ok(TermOp::Mul),
            TokenKind::Div => Ok(TermOp::Div),
            _ => Err(()),
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum ComparisonOp {
    Equal,
    Greater,
    Less,
    GreaterEq,
    LessEq
}

impl std::fmt::Display for ComparisonOp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            ComparisonOp::Equal => "=",
            ComparisonOp::Greater => ">",
            ComparisonOp::GreaterEq => ">=",
            ComparisonOp::Less => "<",
            ComparisonOp::LessEq => "<="
        };
        write!(f, "{s}")
    }
}



impl<'a> TryFrom<TokenKind<'a>> for ComparisonOp {
    type Error = ();

    fn try_from(kind: TokenKind<'a>) -> Result<Self, Self::Error> {
        match kind {
            TokenKind::Equal => Ok(ComparisonOp::Equal),
            TokenKind::Greater => Ok(ComparisonOp::Greater),
            TokenKind::Less => Ok(ComparisonOp::Less),
            TokenKind::GreaterEq => Ok(ComparisonOp::GreaterEq),
            TokenKind::LessEq => Ok(ComparisonOp::LessEq),
            _ => Err(()),
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum ParseError {
    UnexpectedToken {
        expected: &'static str,
        found: FoundToken
    },
    UnexpectedEof {
        index: usize,
    },
    FloatingAnnotation {
        index: usize
    },
    InvalidPattern {
        index: usize,
    },
    InvalidStatement {
        index: usize,
    },
    InvalidReducerStage {
        index: usize,
    },
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct FoundToken {
    pub description: String,
    pub span: Span,
}

fn line_col(line_starts: Vec<usize>, pos: usize) -> (usize, usize) {
    let line_idx = match line_starts.binary_search(&pos) {
        Ok(i) => i,
        Err(i) => i.saturating_sub(1),
    };

    let line_start = line_starts.get(line_idx).copied().unwrap_or(0);

    let line = line_idx + 1;
    let col = pos - line_start + 1;

    (line, col)
}

fn line_text<'a>(source: &'a str, line_starts: Vec<usize>, line: usize) -> &'a str {
    let start = line_starts[line - 1];
    let end = if line < line_starts.len() {
        line_starts[line] - 1
    } else {
        source.len()
    };

    source[start..end].trim_end_matches('\n').trim_end_matches('\r')
}

impl<'a> ParseError {
    pub fn format_with_source(&self, source: &str, line_starts: Vec<usize>, file_name: &str) -> String {
        match self {
            ParseError::UnexpectedToken { expected, found } => {
                let (line, col) = line_col(line_starts.clone(), found.span.start);
                let text = line_text(source, line_starts.clone(), line);
                let caret_pad = " ".repeat(col.saturating_sub(1));

                format!(
                    "{} Parse error at line {}, column {}: expected {}, found {}\n\n{} | {}\n{} | {}^",
                    file_name,
                    line,
                    col,
                    expected,
                    found.description,
                    line,
                    text,
                    " ".repeat(line.to_string().len()),
                    caret_pad,
                )
            }
            _ => self.format_with_offsets(line_starts, file_name),
        }
    }

    pub fn format_with_offsets(&self, line_starts: Vec<usize>, file_name: &str) -> String {
        match self {
            ParseError::UnexpectedToken { expected, found } => {
                let (line, col) = line_col(line_starts, found.span.start);
                format!(
                    "{} Parse error at line {}, column {}: unexpected {} here, expected {}\n",
                    file_name,
                    line,
                    col,
                    found.description,
                    expected
                )
            }
            ParseError::UnexpectedEof { index } => {
                let (line, col) = line_col(line_starts, *index);
                format!("{} Parse error at line {}, column {}: unexpected end of file", file_name, line, col)
            },
            ParseError::FloatingAnnotation { index } => {
                let (line, col) = line_col(line_starts, *index);
                format!("{} Parse error at line {}, column {}: floating annotation not succeeded by assignment", file_name, line, col)
            },
            ParseError::InvalidPattern { index } => {
                let (line, col) = line_col(line_starts, *index);
                format!("{} Parse error at line {}, column {}: invalid pattern", file_name, line, col)
            }
            ParseError::InvalidStatement { index } => {
                let (line, col) = line_col(line_starts, *index);
                format!("{} Parse error at line {}, column {}: invalid statement", file_name, line, col)
            }
            ParseError::InvalidReducerStage { index } => {
                let (line, col) = line_col(line_starts, *index);
                format!("{} Parse error at line {}, column {}: invalid reducer stage", file_name, line, col)
            }
        }
    }
}

type ParseResult<T> = Result<T, ParseError>;

type ExprResult = ParseResult<ExprNode>;
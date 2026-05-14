use crate::parser::{ArithmeticOp, ComparisonOp, TermOp, UnaryOp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token<'a> {
    pub kind: TokenKind<'a>,
    pub span: Span,
}

impl<'a> Token<'a> {

}

#[derive(Debug, Clone, PartialEq, Eq, Copy, Hash)]
pub enum TokenKind<'a> {
    Atom(&'a str),
    Symbol(&'a str),
    StringLiteral(&'a str),
    IntLiteral(&'a str),
    FloatLiteral(&'a str),
    BoolLiteral(&'a str),
    DocBlock(&'a str),
    Not,
    Inspect,
    Add,
    Sub,
    Mul,
    Div,
    LParen,
    RParen,
    LBrack,
    RBrack,
    LBrace,
    RBrace,
    Concat,
    Semicolon,
    Arrow,
    Pipeline,
    Assignment,
    Equal,
    Greater,
    Less,
    GreaterEq,
    LessEq,
    Comment,
    Rest
}

impl<'a> TokenKind<'a> {
    pub fn as_arithmetic_op(self) -> Option<ArithmeticOp> {
        match self {
            TokenKind::Add => Some(ArithmeticOp::Add),
            TokenKind::Sub => Some(ArithmeticOp::Sub),
            _ => None,
        }
    }

    pub fn as_term_op(self) -> Option<TermOp> {
        match self {
            TokenKind::Mul => Some(TermOp::Mul),
            TokenKind::Div => Some(TermOp::Div),
            _ => None,
        }
    }

    pub fn as_comparison_op(self) -> Option<ComparisonOp> {
        match self {
            TokenKind::Equal => Some(ComparisonOp::Equal),
            TokenKind::Greater => Some(ComparisonOp::Greater),
            TokenKind::Less => Some(ComparisonOp::Less),
            TokenKind::GreaterEq => Some(ComparisonOp::GreaterEq),
            TokenKind::LessEq => Some(ComparisonOp::LessEq),
            _ => None,
        }
    }

    pub fn as_unary_op(self) -> Option<UnaryOp> {
        match self {
            TokenKind::Not => Some(UnaryOp::Not),
            TokenKind::Sub => Some(UnaryOp::Negate),
            TokenKind::Inspect => Some(UnaryOp::Inspect),
            TokenKind::Rest => Some(UnaryOp::Rest),
            _ => None,
        }
    }

    pub fn describe(self) -> String {
        match self {
            TokenKind::Atom(name) => format!("identifier `{}`", name),
            TokenKind::Symbol(name) => format!("symbol `:{}`", name),
            TokenKind::IntLiteral(v) => format!("integer literal `{}`", v),
            TokenKind::FloatLiteral(v) => format!("float literal `{}`", v),
            TokenKind::StringLiteral(_) => "string literal".to_string(),
            TokenKind::BoolLiteral(v) => format!("boolean literal `{}`", v),
            TokenKind::DocBlock(_) => "documentation block".to_string(),
            TokenKind::Assignment => "assignment operator `:=`".to_string(),
            TokenKind::LParen => "`(`".to_string(),
            TokenKind::RParen => "`)`".to_string(),
            TokenKind::LBrace => "`{`".to_string(),
            TokenKind::RBrace => "`}`".to_string(),
            TokenKind::LBrack => "`[`".to_string(),
            TokenKind::RBrack => "`]`".to_string(),
            TokenKind::Arrow => "arrow `->`".to_string(),
            TokenKind::Semicolon => "semicolon `;`".to_string(),
            TokenKind::Pipeline => "pipeline operator".to_string(),
            TokenKind::Concat => "concatenation operator".to_string(),
            TokenKind::Add => "`+`".to_string(),
            TokenKind::Sub => "`-`".to_string(),
            TokenKind::Mul => "`*`".to_string(),
            TokenKind::Div => "`/`".to_string(),
            TokenKind::Equal => "`=`".to_string(),
            TokenKind::Greater => "`>`".to_string(),
            TokenKind::Less => "`<`".to_string(),
            TokenKind::GreaterEq => "`>=`".to_string(),
            TokenKind::LessEq => "`<=`".to_string(),
            TokenKind::Not => "`!`".to_string(),
            TokenKind::Inspect => "inspect operator".to_string(),
            TokenKind::Rest => "rest operator".to_string(),
            _ => "<invalid>".to_string()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize
}

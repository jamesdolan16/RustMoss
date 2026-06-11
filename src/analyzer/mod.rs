use std::io::{Cursor, Seek};

use crate::lexer::{Lexer, SourceFile, token::{Span, TokenKind}};

#[derive(Debug)]
pub struct AnalysisResult {
    pub symbols: Vec<SymbolInfo>,
    pub errors: Vec<String>,
    pub line_offsets: Vec<usize>
}

#[derive(Debug)]
pub struct SymbolInfo {
    pub name: String,
    pub name_span: Span,
    pub annotation: Option<String>,
}

pub fn analyze_source(source: &SourceFile) -> AnalysisResult {
    let mut lexer = Lexer::new(source);
    let tokens: Vec<_> = lexer
        .by_ref()
        .filter(|t| !matches!(t.kind, TokenKind::Comment))
        .collect();

    let mut symbols = Vec::new();
    let mut pending_doc: Option<String> = None;

    let mut i = 0;
    while i < tokens.len() {
        match &tokens[i].kind {
            TokenKind::DocBlock(doc) => {
                pending_doc = Some(doc.clone());
                i += 1;
            }

            TokenKind::Atom(name)
                if tokens.get(i + 1).map(|t| &t.kind) == Some(&TokenKind::Assignment) =>
            {
                symbols.push(SymbolInfo {
                    name: name.to_string(),
                    name_span: tokens[i].span,
                    annotation: pending_doc.take(),
                });

                i += 1;
            }

            _ => {
                pending_doc = None;
                i += 1;
            }
        }
    }

    AnalysisResult {
        symbols,
        errors: Vec::new(),
        line_offsets: lexer.line_offsets
    }
}

pub fn hover_at(source: &SourceFile, line: usize, col: usize) -> Option<String> {
    let result = analyze_source(source);

    let pos = result.line_offsets.get(line)? + col;

    for SymbolInfo { name, name_span, annotation } in result.symbols {
        if pos >= name_span.start && pos < name_span.end {
            return annotation;
        }
    }

    None
}
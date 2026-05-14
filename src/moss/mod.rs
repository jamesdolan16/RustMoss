use std::{cell::RefCell, rc::Rc};

use crate::{evaluator::{Env, Evaluator}, lexer::{Lexer, SourceFile, token::TokenKind}, parser::Parser, resolver::Resolver};

pub fn run_program(source: &SourceFile) -> (Option<Rc<RefCell<Env>>>, Vec<String>) {
    let mut lexer = Lexer::new(&source);
    let tokens: Vec<_> = lexer
        .by_ref()
        .filter(|e| !matches!(e.kind, TokenKind::Comment))
        .collect();

    let mut parser = Parser::new(tokens);
    let parse_result = parser.program();
    //dbg!(parse_result.clone());

    let mut formatted_errors: Vec<String> = Vec::new();
    let mut evaluator = Evaluator::new();
    
    match parse_result {
        Ok(mut ast) => {
            let mut resolver = Resolver::new();
            resolver.resolve(&mut ast).unwrap();

            evaluator = Evaluator::new();
            let eval_result = evaluator.eval(ast);

            if let Err(errors) = eval_result {
                errors.iter().for_each(|e| formatted_errors.push(e.format_with_source(
                    &source.contents,
                    lexer.line_offsets.clone(),
                    &source.path
                )));
            }
        },
        Err(errors) => {
            errors.iter().for_each(|e| formatted_errors.push(e.format_with_source(
                &source.contents,
                lexer.line_offsets.clone(),
                &source.path
            )));
        }
    }

    match evaluator.export_env() {
        Ok(env) => (Some(env), formatted_errors),
        Err(e) => {
            formatted_errors.push(e.format_with_source(
                &source.contents,
                lexer.line_offsets.clone(),
                &source.path
            ));
            (None, formatted_errors)
        }
    }
}
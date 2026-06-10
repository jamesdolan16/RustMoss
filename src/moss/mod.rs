use std::{cell::RefCell, collections::HashMap, io::{self, Write}, path::Path, rc::Rc};

use rustyline::DefaultEditor;

use crate::{evaluator::{self, Env, Evaluator}, lexer::{Lexer, SourceFile, token::TokenKind}, parser::Parser, resolver::Resolver};

pub struct RunOutput {
    pub env: Option<Rc<RefCell<Env>>>,
    pub annotations: HashMap<String, String>,
    pub errors: Vec<String>
}

pub fn run_program(source: &SourceFile) -> RunOutput {
    let mut lexer = Lexer::new(&source);
    let tokens: Vec<_> = lexer
        .by_ref()
        .filter(|e| !matches!(e.kind, TokenKind::Comment))
        .collect();

    let mut parser = Parser::new(tokens);
    let parse_result = parser.program();
    //dbg!(parse_result.clone());

    let mut formatted_errors: Vec<String> = Vec::new();

    let current_dir = Path::new(&source.path)
        .parent()
        .unwrap_or(Path::new("."))
        .to_path_buf();
    let mut evaluator = Evaluator::new(false, current_dir);
    
    match parse_result {
        Ok(mut ast) => {
            let mut resolver = Resolver::new();
            resolver.resolve(&mut ast).unwrap();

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
        Ok(env) => RunOutput {env: Some(env), annotations: evaluator.export_annotations(), errors: formatted_errors},
        Err(e) => {
            formatted_errors.push(e.format_with_source(
                &source.contents,
                lexer.line_offsets.clone(),
                &source.path
            ));
            RunOutput {env: None, annotations: HashMap::new(), errors: formatted_errors}
        }
    }
}

pub fn run_repl() {
    let mut resolver = Resolver::new();
    let mut evaluator = Evaluator::new(true, std::env::current_dir().unwrap());

    let mut rl = DefaultEditor::new().unwrap();

    loop {
        let line = rl.readline("> ");

        let Ok(input) = line else {
            break;
        };

        rl.add_history_entry(input.as_str()).ok();

        let sf = SourceFile { path: "<repl>".into(), contents: input.clone() };

        let mut lexer = Lexer::new(&sf);
        let tokens: Vec<_> = lexer
            .by_ref()
            .filter(|e| !matches!(e.kind, TokenKind::Comment))
            .collect();
        
        let mut parser = Parser::new(tokens);
        let parse_result = parser.program();

        let mut formatted_errors = Vec::new();
        match parse_result {
            Ok(mut ast) => {
                resolver.resolve(&mut ast).unwrap();
                let eval_result = evaluator.eval(ast);

                if let Err(errors) = eval_result {
                    errors.iter().for_each(|e| formatted_errors.push(e.format_with_source(
                        &sf.contents,
                        lexer.line_offsets.clone(),
                        &sf.path
                    )));
                }
            },
            Err(errors) => {
                errors.iter().for_each(|e| formatted_errors.push(e.format_with_source(
                    &sf.contents,
                    lexer.line_offsets.clone(),
                    &sf.path
                )));
            }
        }

        formatted_errors.iter().for_each(|e| println!("{}", e));
    }
}
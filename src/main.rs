use std::fs;

use clap::Parser as ClapParser;

mod lexer;
mod parser;
mod resolver;
mod evaluator;
mod intrinsics;
mod moss;
mod analyzer;
mod effects;

use lexer::{SourceFile};
use std::error::Error;

use crate::moss::{RunOutput};

#[derive(ClapParser)]
struct Args {
    #[arg(short, long)]
    repl: bool,

    #[arg(short, long)]
    file: Option<String>,

    #[arg(short, long)]
    debug: bool,

    #[arg(long)]
    line: Option<usize>,

    #[arg(long)]
    col: Option<usize>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let args = Args::parse();

    if args.repl {
        println!("Moss Repl Mode");
        moss::run_repl();
    } else if args.debug {
        let path = args.file.unwrap();
        let contents = fs::read_to_string(path.clone())?;

        let source = SourceFile{
            path: path.clone(),
            contents: contents.clone()
        };

        if let (Some(line), Some(col)) = (args.line, args.col) {
           let annotation = analyzer::hover_at(&source, line - 1, col - 1).unwrap_or(("".into(), "".into()));
           print!("{} {}", annotation.0, annotation.1);
        } else {
            let result = analyzer::analyze_source(&source);
            dbg!(result);
        }
    } else {
        let path = args.file.unwrap();
        let contents = fs::read_to_string(path.clone())?;

        let input = SourceFile{
            path: path.clone(),
            contents: contents.clone()
        };

        let RunOutput {env: _, annotations: _, errors} = moss::run_program(&input);

        errors.iter().for_each(|e| println!("{}", e));
    }
    Ok(())
}

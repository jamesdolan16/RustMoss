use std::fs;

use clap::Parser as ClapParser;

mod lexer;
mod parser;
mod resolver;
mod evaluator;
mod intrinsics;
mod moss;

use lexer::{SourceFile};
use std::error::Error;

#[derive(ClapParser)]
struct Args {
    #[arg(short, long)]
    repl: bool,

    #[arg(short, long)]
    file: Option<String>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let args = Args::parse();

    if args.repl {
        println!("Repl Mode");
    }

    let path = args.file.unwrap_or(String::from("<repl>"));
    let contents = fs::read_to_string(path.clone())?;

    let input = SourceFile{
        path: path.clone(),
        contents: contents.clone()
    };

    let (_, errors) = moss::run_program(&input);

    errors.iter().for_each(|e| println!("{}", e));

    Ok(())
}

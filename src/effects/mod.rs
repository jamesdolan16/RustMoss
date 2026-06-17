use crate::{evaluator::Evaluator};

mod core;
mod io;

pub fn install(evaluator: &mut Evaluator) {
    evaluator.effects.insert("rand".into(), core::e_rand);
    evaluator.effects.insert("time".into(), core::e_time);
    evaluator.effects.insert("raise".into(), core::e_raise);

    evaluator.effects.insert("load_module".into(), io::e_load_module);
    evaluator.effects.insert("print".into(), io::e_print);
    evaluator.effects.insert("println".into(), io::e_println);
    evaluator.effects.insert("readln".into(), io::e_readln);
    evaluator.effects.insert("fopen".into(), io::e_fopen);
    evaluator.effects.insert("fread".into(), io::e_fread);
    evaluator.effects.insert("fwrite".into(), io::e_fwrite);
}
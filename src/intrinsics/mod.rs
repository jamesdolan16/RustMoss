use crate::{evaluator::{Evaluator}};

mod core;
mod string;

pub fn install(evaluator: &mut Evaluator) {
    evaluator.intrinsics.insert("try".into(), core::i_try);
    evaluator.intrinsics.insert("loadm".into(), core::i_loadm);
    evaluator.intrinsics.insert("annotate".into(), core::i_annotate);
    evaluator.intrinsics.insert("raise".into(), core::i_raise);

    evaluator.intrinsics.insert("chars".into(), string::i_chars);
}
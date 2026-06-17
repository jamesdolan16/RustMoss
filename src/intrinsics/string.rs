use crate::{evaluator::{EvalError, EvalErrorKind, Evaluator, ExprResult, Value}};

pub fn i_chars(_: &mut Evaluator, args: Vec<Value>) -> ExprResult {
    let [arg]: [Value; 1] = args
        .clone()
        .try_into()
        .map_err(|_| EvalError::global(EvalErrorKind::ArityMismatch { expected: 1, found: args.len() }))?;

    let Value::String(s) = arg else {
        return Err(EvalError::global(EvalErrorKind::InvalidArguments));
    };

    return Ok(Value::Construction(s.chars().map(|c| Value::String(c.to_string())).collect()))
}
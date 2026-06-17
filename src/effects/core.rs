use std::{collections::HashMap, time::{SystemTime, UNIX_EPOCH}};

use rand::Rng;

use crate::evaluator::{EvalError, EvalErrorKind, Evaluator, ExprResult, Value};

pub fn e_rand(_e: &mut Evaluator, opts: HashMap<&str, &Value>) -> ExprResult {
    let (Some(Value::Int(low)), Some(Value::Int(high)))
        = (opts.get("low"), opts.get("high")) else {
        return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
    };

    return Ok(Value::Int(rand::thread_rng().gen_range(*low..=*high)))
}

pub fn e_time(_e: &mut Evaluator, _opts: HashMap<&str, &Value>) -> ExprResult {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap();
    
    return Ok(Value::Int(i64::try_from(now.as_secs()).unwrap()))   
}

pub fn e_raise(_e: &mut Evaluator, opts: HashMap<&str, &Value>) -> ExprResult {
    let Some(Value::Symbol(error_string)) = opts.get("error") else {
        return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
    };

    return Err(EvalError::global(EvalErrorKind::Raised(error_string.into())))
}
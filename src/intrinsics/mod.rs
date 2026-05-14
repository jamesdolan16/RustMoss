use crate::{evaluator::{EvalError, EvalErrorKind, Evaluator, ExprResult, LambdaValue, Value}};

pub fn i_try(evaluator: &mut Evaluator, args: Vec<Value>) -> ExprResult {
    let [arg]: [Value; 1] = args.try_into().map_err(|_| EvalError::global(EvalErrorKind::ArityMismatch))?;

    let Value::Lambda(LambdaValue {
        params, 
        body, 
        bindings, 
        captures, 
        env
    }) = arg else {
        return Err(EvalError::global(EvalErrorKind::IncompatibleOperands));
    };

    match evaluator.call_lambda(params, body, bindings, captures, env, Vec::new()) {
        Ok(v) => Ok(v),
        Err(e) => Ok(e.into_value())
    }
}

pub fn i_chars(_: &mut Evaluator, args: Vec<Value>) -> ExprResult {
    let [arg]: [Value; 1] = args.try_into().map_err(|_| EvalError::global(EvalErrorKind::ArityMismatch))?;

    let Value::String(s) = arg else {
        return Err(EvalError::global(EvalErrorKind::IncompatibleOperands));
    };

    return Ok(Value::Construction(s.chars().map(|c| Value::String(c.to_string())).collect()))
}

pub fn i_loadm(_: &mut Evaluator, args: Vec<Value>) -> ExprResult {
    let [path_v, namespace_v]: [Value; 2] =
        args.try_into().map_err(|_| EvalError::global(EvalErrorKind::ArityMismatch))?;

    let (Value::String(path), Value::String(namespace)) = (path_v, namespace_v) else {
        return Err(EvalError::global(EvalErrorKind::IncompatibleOperands));
    };

    return Ok(Value::Construction(vec![
        Value::Symbol("effect".into()),
        Value::Construction(vec![
            Value::Construction(vec![Value::Symbol("kind".into()), Value::String("load_module".into())]),
            Value::Construction(vec![Value::Symbol("path".into()), Value::String(path)]),
            Value::Construction(vec![Value::Symbol("namespace".into()), Value::String(namespace)]),
        ])
    ]))
}
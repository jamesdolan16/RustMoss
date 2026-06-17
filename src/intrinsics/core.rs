use crate::{evaluator::{EvalError, EvalErrorKind, Evaluator, ExprResult, Value}};

pub fn i_try(evaluator: &mut Evaluator, args: Vec<Value>) -> ExprResult {
    let [arg]: [Value; 1] = args
        .clone()
        .try_into()
        .map_err(|_| EvalError::global(EvalErrorKind::ArityMismatch { expected: 1, found: args.len() }))?;

    let Value::Lambda(l) = arg else {
        return Err(EvalError::global(EvalErrorKind::InvalidArguments));
    };

    match evaluator.call_lambda(l, Vec::new()) {
        Ok(v) => Ok(v),
        Err(e) => Ok(e.into_value())
    }
}

pub fn i_loadm(_: &mut Evaluator, args: Vec<Value>) -> ExprResult {
    let [path_v, namespace_v]: [Value; 2] = args
        .clone()
        .try_into()
        .map_err(|_| EvalError::global(EvalErrorKind::ArityMismatch { expected: 2, found: args.len() }))?;

    let (Value::String(path), Value::String(namespace)) = (path_v, namespace_v) else {
        return Err(EvalError::global(EvalErrorKind::InvalidArguments));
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

pub fn i_annotate(evaluator: &mut Evaluator, args: Vec<Value>) -> ExprResult {
    let [arg]: [Value; 1] = args
        .clone()
        .try_into()
        .map_err(|_| EvalError::global(EvalErrorKind::ArityMismatch { expected: 1, found: args.len() }))?;

    let Value::String(s) = arg else {
        return Err(EvalError::global(EvalErrorKind::InvalidArguments));
    };

    let annotation = evaluator.fetch_annotation(s);
    return Ok(Value::String(annotation))
}

pub fn i_raise(_e: &mut Evaluator, args: Vec<Value>) -> ExprResult {
    let [arg]: [Value; 1] = args
        .clone()
        .try_into()
        .map_err(|_| EvalError::global(EvalErrorKind::ArityMismatch { expected: 1, found: args.len() }))?;

    let Value::Symbol(_) = arg else {
        return Err(EvalError::global(EvalErrorKind::InvalidArguments));
    };

    return Ok(Value::Construction(vec![
        Value::Symbol("effect".into()),
        Value::Construction(vec![
            Value::Construction(vec![Value::Symbol("kind".into()), Value::String("raise".into())]),
            Value::Construction(vec![Value::Symbol("error".into()), arg]),
        ])
    ]))
}
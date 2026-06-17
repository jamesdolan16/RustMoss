use std::{collections::HashMap, fs::OpenOptions, io::{self, Read, Write}};

use crate::evaluator::{EvalError, EvalErrorKind, Evaluator, ExprResult, Value};

pub fn e_load_module(evaluator: &mut Evaluator, opts: HashMap<&str, &Value>) -> ExprResult {
    let (Some(Value::String(path)), Some(Value::String(namespace)))
        = (opts.get("path"), opts.get("namespace")) else {
        return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
    };

    evaluator.load_module(path.into(), namespace.into())?;

    return Ok(Value::Null)
}

pub fn e_print(_e: &mut Evaluator, opts: HashMap<&str, &Value>) -> ExprResult {
    let Some(message) = opts.get("message") else {
        return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
    };

    print!("{}", message.to_string());
    
    return Ok(Value::Null)
}

pub fn e_println(_e: &mut Evaluator, opts: HashMap<&str, &Value>) -> ExprResult {
    let Some(message) = opts.get("message") else {
        return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
    };

    println!("{}", message.to_string());

    return Ok(Value::Null)
}

pub fn e_readln(_e: &mut Evaluator, _o: HashMap<&str, &Value>) -> ExprResult {
    let mut input = String::new();
    
    io::stdout().flush().unwrap();
    io::stdin().read_line(&mut input).unwrap();

    return Ok(Value::String(input.trim_end().to_string()));
}

pub fn e_fopen(evaluator: &mut Evaluator, opts: HashMap<&str, &Value>) -> ExprResult {
    let (Some(Value::String(path)), Some(Value::String(mode)))
        = (opts.get("path"), opts.get("mode")) else {
        return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
    };

    let mut options = OpenOptions::new();
    if mode.contains("r") {
        options.read(true);
    }
    
    if mode.contains("w") {
        options.write(true);
    }
    
    if mode.contains("+") {
        options.create(true);
    }

    let Ok(handle) = options.open(evaluator.resolve_path(&path)) else {
        return Err(EvalError::global(EvalErrorKind::FailedToOpenFile));
    };

    evaluator.file_handles.push(handle);

    return Ok(Value::Construction(vec![
        Value::Symbol("file_handle".into()),
        Value::Construction(vec![
            Value::Construction(vec![
                Value::Symbol("id".into()),
                Value::Int((evaluator.file_handles.len() - 1) as i64)
            ]),
            Value::Construction(vec![
                Value::Symbol("path".into()),
                Value::String(path.to_string())
            ]),
            Value::Construction(vec![
                Value::Symbol("mode".into()),
                Value::String(mode.to_string())
            ])
        ])
    ]));
}

pub fn e_fread(evaluator: &mut Evaluator, opts: HashMap<&str, &Value>) -> ExprResult {
    let Some(rt_handle) = opts.get("handle") else {
        return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
    };
    
    let Some(("file_handle", body)) = rt_handle.as_tagged_pair() else {
        return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
    };

    let Some(fields) = body.as_kv_list() else {
        return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
    };

    let Some(Value::Int(handle_id)) = fields.get("id") else {
        return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
    };

    let Some(handle) = evaluator.file_handles.get_mut(*handle_id as usize) else {
        return Err(EvalError::global(EvalErrorKind::InvalidHandle))
    };

    let mut buf = String::new();
    let _ = handle.read_to_string(&mut buf);
    return Ok(Value::String(buf));
}

pub fn e_fwrite(evaluator: &mut Evaluator, opts: HashMap<&str, &Value>) -> ExprResult {
    let Some(rt_handle) = opts.get("handle") else {
        return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
    };
    
    let Some(("file_handle", body)) = rt_handle.as_tagged_pair() else {
        return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
    };

    let Some(fields) = body.as_kv_list() else {
        return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
    };

    let Some(Value::Int(handle_id)) = fields.get("id") else {
        return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
    };

    let Some(handle) = evaluator.file_handles.get_mut(*handle_id as usize) else {
        return Err(EvalError::global(EvalErrorKind::InvalidHandle))
    };

    let Some(Value::String(payload)) = opts.get("payload") else {
        return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
    };

    let Ok(bytes_writen) = handle.write(payload.as_bytes()) else {
        return Err(EvalError::global(EvalErrorKind::FileWriteError));
    };

    return Ok(Value::Int(bytes_writen as i64));
}
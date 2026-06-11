use std::{cell::RefCell, collections::{HashMap, HashSet}, fs::{self, File, OpenOptions}, io::{self, Read, Write}, path::{Path, PathBuf}, rc::Rc, time::{SystemTime, UNIX_EPOCH}};

use rand::Rng;

use crate::{lexer::{SourceFile, token::Span}, moss::{RunOutput, run_program}, parser::{ArithmeticOp, Assignable, ComparisonOp, Expr, ExprNode, Pattern, Program, Stmt, StmtNode, TermOp, UnaryOp}};
use crate::intrinsics;

pub struct Evaluator {
    env_stack: Vec<Rc<RefCell<Env>>>,
    _call_stack: Vec<String>,
    intrinsics: HashMap<String, IntrinsicFn>,
    file_handles: Vec<File>,
    repl_mode: bool,
    annotations: HashMap<String, String>,
    current_dir: PathBuf,
    lib_dir: PathBuf
}

impl Evaluator {
    pub fn new(repl_mode: bool, current_dir: PathBuf) -> Self {
        let cwd = std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."));

        Self {
            env_stack: Vec::new(),
            _call_stack: Vec::new(),
            intrinsics: HashMap::new(),
            file_handles: Vec::new(),
            repl_mode,
            annotations: HashMap::new(),
            current_dir,
            lib_dir: cwd.join("lib"),
        }
    }

    pub fn fetch_annotation(&self, id: String) -> String {
        return self.annotations.get(&id).unwrap_or(&String::from("")).clone()
    }

    pub fn export_env(&mut self) -> Result<Rc<RefCell<Env>>, EvalError> {
        self.env_stack.first().cloned().ok_or(EvalError::global(EvalErrorKind::MissingEnv)) 
    }
    
    pub fn export_annotations(&self) -> HashMap<String, String> {
        self.annotations.clone()
    }

    fn resolve_path(&self, path: &str) -> PathBuf {
        let p = Path::new(path);

        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.current_dir.join(p)
        }
    }

    fn resolve_module_path(&self, requested: &str) -> Option<PathBuf> {
        let p = Path::new(requested);

        if p.is_absolute() && p.exists() {
            return Some(p.to_path_buf());
        }

        let local = self.current_dir.join(p);
        if local.exists() {
            return Some(local);
        }

        let lib_mod = self.lib_dir.join(requested).join("mod.mos");
        if lib_mod.exists() {
            return Some(lib_mod);
        }

        let lib_path = self.lib_dir.join(p);
        if lib_path.exists() {
            return Some(lib_path);
        }

        None
    }

    pub fn load_module(&mut self, path: String, namespace: String) -> Result<(), EvalError> {
        let Some(resolved_path) = self.resolve_module_path(&path) else {
            return Err(EvalError::global(EvalErrorKind::FailedToOpenFile));
        };

        let Ok(contents) = fs::read_to_string(&resolved_path) else {
            return Err(EvalError::global(EvalErrorKind::FailedToOpenFile));
        };

        let source = SourceFile {
            path: resolved_path.to_string_lossy().to_string(),
            contents: contents
        };

        let RunOutput {env: env_option, annotations, mut errors} = run_program(&source);
        match env_option {
            Some(env) => {
                let mod_env = env.borrow();

                let Some(Binding::Initialised(Value::Construction(exports))) = mod_env.values.get("exports") else {
                    errors.push(format!("Failed to load module from {}, couldnt find construction 'exports'", source.path));
                    return Err(EvalError::global(EvalErrorKind::FailedToLoadModule(errors)))
                };

                for export in exports {
                    if let Value::String(fn_id) = export {
                        let Some(Binding::Initialised(value)) = mod_env.values.get(fn_id) else {
                            errors.push(format!("Failed to load module from {}, couldnt find export {}", source.path, fn_id));
                            return Err(EvalError::global(EvalErrorKind::FailedToLoadModule(errors)))
                        };
                        let ns_id = format!("{}_{}", namespace, fn_id);
                        self.get_current_env()
                            .borrow_mut()
                            .values
                            .insert(ns_id.clone(), Binding::Initialised(value.clone()));
                        self.annotations.insert(ns_id.clone(), annotations.get(fn_id).unwrap_or(&String::from("")).clone());
                    }
                }
                Ok(())
            },
            None => {
                errors.push(format!("Failed to load module from {}", source.path));
                Err(EvalError::global(EvalErrorKind::FailedToLoadModule(errors)))
            }
        }
    }

    fn install_intrinsics(&mut self) {
        self.intrinsics.insert("try".into(), intrinsics::i_try);
        self.intrinsics.insert("chars".into(), intrinsics::i_chars);
        self.intrinsics.insert("loadm".into(), intrinsics::i_loadm);
        self.intrinsics.insert("annotate".into(), intrinsics::i_annotate);

        let env = self.get_current_env();
        let mut env = env.borrow_mut();

        for name in self.intrinsics.keys() {
            env.values.insert(
                name.clone(),
                Binding::Initialised(Value::Intrinsic(name.clone())),
            );
        }
    }

    fn get_current_env(&self) -> Rc<RefCell<Env>> {
        self.env_stack.last().unwrap().clone()
    }

    pub fn setup(&mut self, bindings: HashSet<String>) {
        if self.env_stack.is_empty() {
            self.env_stack
                .push(Rc::new(RefCell::new(Env::new(bindings, None))));

            self.install_intrinsics();
        } else {
            let env = self.get_current_env();
            let mut env = env.borrow_mut();

            for name in bindings {
                env.values
                    .entry(name)
                    .or_insert(Binding::Uninitialised);
            }
        }
    }

    pub fn eval(&mut self, program: Program) -> Result<(), Vec<EvalError>> {
        let mut errors = Vec::new();

        self.setup(program.bindings);

        for stmt in program.body {
            if let Err(e) = self.eval_stmt(stmt) {
                errors.push(e);
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    fn eval_stmt(&mut self, node: StmtNode) -> StmtResult {
        match node.stmt {
            Stmt::BindStmt { assignable, expr, annotation } => self.eval_bind(assignable, expr, annotation),
            Stmt::ExprStmt { expr } => {
                let result = self.eval_expr(expr)?;
                if self.repl_mode {
                    print!("{}\n", result.to_debug_string())
                }
                Ok(())
            }
        }
    }

    fn eval_stmt_value(&mut self, node: StmtNode) -> ExprResult {
        match node.stmt {
            Stmt::BindStmt { assignable, expr, annotation } => {
                self.eval_bind(assignable, expr, annotation)?;
                Ok(Value::Null)
            }

            Stmt::ExprStmt { expr } => self.eval_expr(expr),
        }
    }

    fn bind(&mut self, id_node: ExprNode, value: Value, annotation: Option<ExprNode>) -> StmtResult {
        let id = self.extract_identifier(id_node)?;

        let env_ref = self.get_current_env();
        let mut env = env_ref.borrow_mut();

        match env.values.get_mut(&id) {
            Some(Binding::Uninitialised) => {
                *env.values.get_mut(&id).unwrap() = Binding::Initialised(value);
                if let Some(ExprNode {expr: Expr::Annotation(a), ..}) = annotation {
                    self.annotations.insert(id, a);
                }
                Ok(())
            }

            Some(Binding::Initialised(_)) => {
                if self.repl_mode {
                    *env.values.get_mut(&id).unwrap() = Binding::Initialised(value);
                    if let Some(ExprNode {expr: Expr::Annotation(a), ..}) = annotation {
                        self.annotations.insert(id, a);
                    }
                    Ok(())
                } else {
                    Err(EvalError::global(EvalErrorKind::Rebind))
                }
            },

            None => {
                env.values.insert(id.clone(), Binding::Initialised(value));
                if let Some(ExprNode {expr: Expr::Annotation(a), ..}) = annotation {
                    self.annotations.insert(id, a);
                }
                Ok(())
            }
        }
    }

    fn extract_identifier(&self, node: ExprNode) -> Result<String, EvalError> {
        let ExprNode { expr: Expr::Identifier(id), .. } = node else {
            return Err(EvalError::global(EvalErrorKind::InvalidIdentifier));
        };

        Ok(id.to_string())
    }

    fn eval_bind(&mut self, assignable: Assignable, expr_node: ExprNode, annotation: Option<ExprNode>) -> StmtResult {
        let value = self.eval_expr(expr_node)?;
        self.bind_assignable(assignable, value, annotation)
    }

    fn bind_assignable(&mut self, assignable: Assignable, value: Value, annotation: Option<ExprNode>) -> StmtResult {
        match assignable {
            Assignable::Identifier(id_node) => {
                self.bind(id_node, value, annotation)
            },
            Assignable::Pattern(ExprNode { expr: Expr::Pattern(p), .. }) => {
                self.bind_pattern(p, value)
            }
            _ => Err(EvalError::global(EvalErrorKind::InvalidAssignable)),
        }
    }

    fn bind_pattern(&mut self, pattern: Pattern, value: Value) -> StmtResult {
        let available = match value.clone() {
            Value::Construction(c) => c,
            other => vec![other],
        };

        let has_rest = matches!(
            pattern.elements.last().map(|e| &e.expr),
            Some(Expr::Rest { .. })
        );

        let pattern_len = pattern.elements.len();

        let required = if has_rest {
            pattern_len.saturating_sub(1)
        } else {
            pattern_len
        };

        if available.len() < required {
            return Err(EvalError::global(EvalErrorKind::PatternMismatch { 
                expected: format!("{pattern}"), 
                found: format!("{:?}", value) 
            }));
        }

        if !has_rest && available.len() != required {
            return Err(EvalError::global(EvalErrorKind::PatternMismatch {
                expected: format!("{pattern}"), 
                found: format!("{:?}", value) 
            }));
        }

        let rest = if has_rest {
            Value::Construction(available[required..].to_vec())
        } else {
            Value::Construction(Vec::new())
        };

        for (i, element) in pattern.elements.into_iter().enumerate() {
            let is_last = i + 1 == pattern_len;

            let value = if has_rest && is_last {
                rest.clone()
            } else {
                available[i].clone()
            };

            self.bind_pattern_element(element, value, is_last, &rest)?;
        }

        Ok(())
    }

    fn bind_pattern_element(&mut self, element: ExprNode, value: Value, is_last: bool, rest: &Value) -> StmtResult {
        match element.expr {
            Expr::Bool(b) => {
                let lhs = b.parse::<bool>().unwrap();
                match value {
                    Value::Bool(rhs) if lhs == rhs => Ok(()),
                    found => Err(EvalError::global(EvalErrorKind::PatternMismatch { 
                        expected: "Value of type bool".into(), 
                        found: found.to_debug_string()
                    }))
                }
            },
            Expr::Int(i) => {
                let lhs = i.parse::<i64>().unwrap();
                match value {
                    Value::Int(rhs) if lhs == rhs => Ok(()),
                    found => Err(EvalError::global(EvalErrorKind::PatternMismatch { 
                        expected: "Value of type int".into(), 
                        found: found.to_debug_string() 
                    }))
                }
            },
            Expr::Float(f) => {
                let lhs = f.parse::<f64>().unwrap();
                match value {
                    Value::Float(rhs) if lhs == rhs => Ok(()),
                    found => Err(EvalError::global(EvalErrorKind::PatternMismatch { 
                        expected: "Value of type float".into(), 
                        found: found.to_debug_string() 
                    }))
                }
            },
            Expr::String(s) => {
                match value {
                    Value::String(rhs) if s == rhs => Ok(()),
                    found => Err(EvalError::global(EvalErrorKind::PatternMismatch { 
                        expected: "Value of type string".into(), 
                        found: found.to_debug_string() 
                    }))
                }
            },
            Expr::Symbol(s) => {
                match value {
                    Value::Symbol(rhs) if s == rhs => Ok(()),
                    found => Err(EvalError::global(EvalErrorKind::PatternMismatch { 
                        expected: format!(":{s}"), 
                        found: found.to_debug_string() 
                    }))
                }
            },
            Expr::Pattern(p) => self.bind_pattern(p, value),
            Expr::Identifier(_) => self.bind(element, value, None),
            Expr::Wildcard => Ok(()),
            Expr::Rest { identifier } => {
                if is_last {
                    return self.bind(*identifier, rest.clone(), None);
                } else {
                    return Err(EvalError::global(EvalErrorKind::InvalidUseOfRest));
                }
            },
            _ => return Err(EvalError::global(EvalErrorKind::InvalidPattern))
        }
    }

    fn eval_expr(&mut self, expr_node: ExprNode) -> ExprResult {
        let span = expr_node.span;

        let result = match expr_node.expr {
            Expr::Lambda { params, bindings, body } =>
                self.eval_lambda(params, bindings, body),
            Expr::Call { callee, args } => self.eval_call(callee, args),
            Expr::Comparison { left, op, right } =>
                self.eval_comparison(left, op, right),
            Expr::Conditional { cond, then, do_else } =>
                self.eval_conditional(cond, then, do_else),
            Expr::Construction { elements } => self.eval_construction(elements),
            Expr::Concatenation { left, right } =>
                self.eval_concatenation(left, right),
            Expr::Unary { op, expr } => self.eval_unary(op, expr),
            Expr::Arithmetic { left, op, right } =>
                self.eval_arithmetic(left, op, right),
            Expr::Term { left, op, right } =>
                self.eval_term(left, op, right),
            Expr::Identifier(id) => self.eval_identifier(id),
            Expr::Int(i) => self.eval_int(i),
            Expr::Float(f) => self.eval_float(f),
            Expr::Bool(b) => self.eval_bool(b),
            Expr::String(s) => self.eval_string(s),
            Expr::Symbol(s) => self.eval_symbol(s),
            Expr::Annotation(_) => Ok(Value::Null),
            Expr::Pattern(_) => Ok(Value::Null),
            Expr::Wildcard => Ok(Value::Null),
            Expr::Rest { .. } => Err(EvalError::global(EvalErrorKind::InvalidUseOfRest))
        };

        let mut result = result.map_err(|e: EvalError| e.with_span_if_missing(span))?;

        if let Some((tag, payload)) = result.as_tagged_pair() {
            if tag == "effect" {
                result = self.handle_effect_payload(payload).map_err(|e| e.with_span_if_missing(span))?;
            }
        }

        Ok(result)
    }

    fn handle_effect_payload(&mut self, payload: &Value) -> ExprResult {
        let Value::Construction(c) = payload else {
            return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
        };

        let mut options = HashMap::new();
        for e in c {
            let Some((tag, payload)) = e.as_tagged_pair() else {
                return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
            };

            options.insert(tag, payload);
        };

        match options.get("kind") {
            Some(Value::String(kind)) if kind == "print" => {
                let Some(message) = options.get("message") else {
                    return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
                };

                print!("{}", message.to_string());
            },
            Some(Value::String(kind)) if kind == "println" => {
                let Some(message) = options.get("message") else {
                    return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
                };

                println!("{}", message.to_string());
            },
            Some(Value::String(kind)) if kind == "readline" => {
                let mut input = String::new();
                
                io::stdout().flush().unwrap();
                io::stdin().read_line(&mut input).unwrap();

                return Ok(Value::String(input.trim_end().to_string()));
            },
            Some(Value::String(kind)) if kind == "load_module" => {
                let (Some(Value::String(path)), Some(Value::String(namespace))) = (options.get("path"), options.get("namespace")) else {
                    return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
                };

                self.load_module(path.into(), namespace.into())?;
            },
            Some(Value::String(kind)) if kind == "rand" => {
                let (Some(Value::Int(low)), Some(Value::Int(high))) = (options.get("low"), options.get("high")) else {
                    return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
                };

                return Ok(Value::Int(rand::thread_rng().gen_range(*low..=*high)))
            },
            Some(Value::String(kind)) if kind == "time" => {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap();
                
                return Ok(Value::Int(i64::try_from(now.as_secs()).unwrap()))
            },
            Some(Value::String(kind)) if kind == "fopen" => {
                let (Some(Value::String(path)), Some(Value::String(mode))) = (options.get("path"), options.get("mode")) else {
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

                let Ok(handle) = options.open(self.resolve_path(path)) else {
                    return Err(EvalError::global(EvalErrorKind::FailedToOpenFile));
                };

                self.file_handles.push(handle);

                return Ok(Value::Construction(vec![
                    Value::Symbol("file_handle".into()),
                    Value::Construction(vec![
                        Value::Construction(vec![
                            Value::Symbol("id".into()),
                            Value::Int((self.file_handles.len() - 1) as i64)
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
            },
            Some(Value::String(kind)) if kind == "fread" => {
                let Some(rt_handle) = options.get("handle") else {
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

                let Some(handle) = self.file_handles.get_mut(*handle_id as usize) else {
                    return Err(EvalError::global(EvalErrorKind::InvalidHandle))
                };

                let mut buf = String::new();
                let _ = handle.read_to_string(&mut buf);
                return Ok(Value::String(buf));
            },
            Some(Value::String(kind)) if kind == "fwrite" => {
                let Some(rt_handle) = options.get("handle") else {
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

                let Some(handle) = self.file_handles.get_mut(*handle_id as usize) else {
                    return Err(EvalError::global(EvalErrorKind::InvalidHandle))
                };

                let Some(Value::String(payload)) = options.get("payload") else {
                    return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload));
                };

                let Ok(bytes_writen) = handle.write(payload.as_bytes()) else {
                    return Err(EvalError::global(EvalErrorKind::FileWriteError));
                };

                return Ok(Value::Int(bytes_writen as i64));
            },
            None => { return Err(EvalError::global(EvalErrorKind::MalformedEffectPayload)); },
            _ => todo!()
        };

        Ok(Value::Null)
    }

    fn eval_lambda(
        &mut self,
        params: Vec<Assignable>,
        bindings: HashSet<String>,
        body: Vec<StmtNode>) -> ExprResult 
    {
        Ok(
            Value::Lambda(
                LambdaValue { params, body, bindings, env: self.get_current_env() }
            )
        )
    }

    fn eval_call(&mut self, callee: Box<ExprNode>, args: Vec<ExprNode>) -> ExprResult {
        let callee_value = self.eval_expr(*callee)?;

        let mut arg_values = Vec::new();
        for arg in args {
            arg_values.push(self.eval_expr(arg)?);
        }

        self.call_value(callee_value, arg_values)
    }

    fn call_value(&mut self, callee: Value, args: Vec<Value>) -> ExprResult {
        match callee {
            Value::Lambda(lambda) => self.call_lambda(lambda, args),
            Value::Intrinsic(name) => self.call_intrinsic(name, args),
            _ => Err(EvalError::global(EvalErrorKind::CallUncallable)),
        }
    }

    pub fn call_intrinsic(&mut self, name: String, args: Vec<Value>) -> ExprResult {
        let Some(f) = self.intrinsics.get(&name) else {
            return Err(EvalError::global(EvalErrorKind::UnknownIntrinsic));
        };

        f(self, args)
    }

    pub fn call_lambda(
        &mut self, 
        mut lambda: LambdaValue,
        mut args: Vec<Value>
    ) -> ExprResult {
        loop {
            let LambdaValue {
                params,
                body,
                bindings,
                env,
            } = lambda.clone();

            if params.len() != args.len() {
                return Err(EvalError::global(EvalErrorKind::ArityMismatch { expected: params.len(), found: args.len() }));
            }

            let call_env = Rc::new(RefCell::new(Env::new(bindings, Some(env))));
            self.env_stack.push(call_env);

            let outcome: Result<TailOutcome, EvalError> = (|| {
                for (param, value) in params.into_iter().zip(args.into_iter()) {
                    self.bind_assignable(param, value, None)?;
                }

                let mut body = body.clone();

                let Some(tail) = body.pop() else {
                    return Ok(TailOutcome::Value(Value::Null));
                };

                for stmt in body {
                    self.eval_stmt_value(stmt)?;
                }

                match tail.stmt {
                    Stmt::BindStmt { .. } => {
                        let v = self.eval_stmt_value(tail)?;
                        Ok(TailOutcome::Value(v))
                    },
                    Stmt::ExprStmt { expr } => {
                        self.eval_tail_expr(expr)
                    }
                }
            })();

            self.env_stack.pop();

            match outcome? {
                TailOutcome::Value(v) => return Ok(v),

                TailOutcome::Call {
                    callee: Value::Lambda(next),
                    args: next_args,
                } => {
                    lambda = next;
                    args = next_args;
                    continue;
                }

                TailOutcome::Call { callee, args } => {
                    return self.call_value(callee, args);
                }
            }
        }
    }

    fn eval_tail_expr(&mut self, expr: ExprNode) -> Result<TailOutcome, EvalError> {
        match expr.expr {
            Expr::Call { callee, args } => {
                let callee = self.eval_expr(*callee)?;

                let mut values = Vec::new();
                for arg in args {
                    values.push(self.eval_expr(arg)?);
                }

                match callee {
                    Value::Lambda(lambda) => Ok(TailOutcome::Call {
                        callee: Value::Lambda(lambda),
                        args: values,
                    }),
                    other => {
                        // fallback: call normally if intrinsic, or error
                        self.call_value(other, values).map(TailOutcome::Value)
                    }
                }
            }

            Expr::Conditional { cond, then, do_else } => {
                let Value::Bool(b) = self.eval_expr(*cond)? else {
                    return Err(EvalError::global(EvalErrorKind::NonBooleanConditional));
                };

                if b {
                    self.eval_tail_expr(*then)
                } else if let Some(e) = do_else {
                    self.eval_tail_expr(*e)
                } else {
                    Ok(TailOutcome::Value(Value::Null))
                }
            }

            other => self.eval_expr(ExprNode { expr: other, span: expr.span }).map(TailOutcome::Value),
        }
    }

    fn eval_comparison(&mut self, left: Box<ExprNode>, op: ComparisonOp, right: Box<ExprNode>) -> ExprResult {
        let left_val = self.eval_expr(*left)?;
        let right_val = self.eval_expr(*right)?;
        
        let result = match op {
            ComparisonOp::Equal => left_val.equals(&right_val),

            ComparisonOp::Greater => match (&left_val, &right_val) {
                (Value::Int(l), Value::Int(r)) => l > r,
                (Value::Float(l), Value::Float(r)) => l > r,
                (Value::String(l), Value::String(r)) => l > r,
                _ => return Err(Self::incompatible(&op.to_string(), &left_val, Some(&right_val))),
            },

            ComparisonOp::Less => match (&left_val, &right_val) {
                (Value::Int(l), Value::Int(r)) => l < r,
                (Value::Float(l), Value::Float(r)) => l < r,
                (Value::String(l), Value::String(r)) => l < r,
                _ => return Err(Self::incompatible(&op.to_string(), &left_val, Some(&right_val))),
            },

            ComparisonOp::GreaterEq => match (&left_val, &right_val) {
                (Value::Int(l), Value::Int(r)) => l >= r,
                (Value::Float(l), Value::Float(r)) => l >= r,
                (Value::String(l), Value::String(r)) => l >= r,
                _ => return Err(Self::incompatible(&op.to_string(), &left_val, Some(&right_val))),
            },

            ComparisonOp::LessEq => match (&left_val, &right_val) {
                (Value::Int(l), Value::Int(r)) => l <= r,
                (Value::Float(l), Value::Float(r)) => l <= r,
                (Value::String(l), Value::String(r)) => l <= r,
                _ => return Err(Self::incompatible(&op.to_string(), &left_val, Some(&right_val))),
            },
        };

        Ok(Value::Bool(result))
    }

    fn eval_conditional(&mut self, cond: Box<ExprNode>, then: Box<ExprNode>, do_else: Option<Box<ExprNode>>)
        -> ExprResult 
    {
        let Value::Bool(cond_outcome) = self.eval_expr(*cond)? else {
            return Err(EvalError::global(EvalErrorKind::NonBooleanConditional));
        };

        match cond_outcome {
            true => self.eval_expr(*then),
            false => {
                if let Some(e) = do_else {
                    self.eval_expr(*e)
                } else {
                    Ok(Value::Null)
                }
            }
        }
    }

    fn eval_construction(&mut self, elements: Vec<ExprNode>) -> ExprResult {
        let mut values = Vec::new();

        for elem in elements {
            values.push(self.eval_expr(elem)?);
        }

        Ok(Value::Construction(values))
    }

    fn eval_concatenation(&mut self, left: Box<ExprNode>, right: Box<ExprNode>) -> ExprResult {
        let left_val = self.eval_expr(*left)?;
        let right_val = self.eval_expr(*right)?;

        let mut concat = Vec::new();

        left_val.append_into(&mut concat);
        right_val.append_into(&mut concat);

        Ok(Value::Construction(concat))
    }

    fn eval_unary(&mut self, op: UnaryOp, expr: Box<ExprNode>) -> ExprResult {
        let right_val = self.eval_expr(*expr)?;

        match op {
            UnaryOp::Inspect => Ok(Value::Symbol(right_val.inspect_type())),
            UnaryOp::Not => {
                return match right_val {
                    Value::Bool(b) => Ok(Value::Bool(!b)),
                    _ => Err(Self::incompatible(&op.to_string(), &right_val, None))
                }
            },
            UnaryOp::Negate => {
                return match right_val {
                    Value::Int(i) => Ok(Value::Int(-i)),
                    Value::Float(f) => Ok(Value::Float(-f)),
                    _ => Err(Self::incompatible(&op.to_string(), &right_val, None))
                }
            },
            UnaryOp::Rest => {
                Err(EvalError::global(EvalErrorKind::InvalidUseOfRest))
            }
        }
    }

    fn eval_arithmetic(&mut self, left: Box<ExprNode>, op: ArithmeticOp, right: Box<ExprNode>) -> ExprResult {
        let left_val = self.eval_expr(*left)?;
        let right_val = self.eval_expr(*right)?;
        
        match (&left_val, &right_val) {
            (Value::Int(lval), Value::Int(rval)) => match op {
                ArithmeticOp::Add => Ok(Value::Int(lval + rval)),
                ArithmeticOp::Sub => Ok(Value::Int(lval - rval))
            },
            (Value::Float(lval), Value::Float(rval)) => match op {
                ArithmeticOp::Add => Ok(Value::Float(lval + rval)),
                ArithmeticOp::Sub => Ok(Value::Float(lval - rval))
            },
            (Value::String(lval), Value::String(rval)) => match op {
                ArithmeticOp::Add => Ok(Value::String(lval.to_owned() + rval)),
                _ => Err(Self::incompatible(&op.to_string(), &left_val, Some(&right_val)))
            },
            _ => Err(Self::incompatible(&op.to_string(), &left_val, Some(&right_val)))
        }
    }

    fn eval_term(&mut self, left: Box<ExprNode>, op: TermOp, right: Box<ExprNode>) -> ExprResult {
        let left_val = self.eval_expr(*left)?;
        let right_val = self.eval_expr(*right)?;
        
        match left_val {
            Value::Int(lval) => {
                let Value::Int(rval) = right_val else {
                    return Err(Self::incompatible(&op.to_string(), &left_val, Some(&right_val)));
                };

                match op {
                    TermOp::Div => Ok(Value::Int(lval / rval)),
                    TermOp::Mul => Ok(Value::Int(lval * rval))
                }
                
            },
            Value::Float(lval) => {
                let Value::Float(rval) = right_val else {
                    return Err(Self::incompatible(&op.to_string(), &left_val, Some(&right_val)));
                };

                match op {
                    TermOp::Div => Ok(Value::Float(lval / rval)),
                    TermOp::Mul => Ok(Value::Float(lval * rval))
                }
            },
            _ => Err(Self::incompatible(&op.to_string(), &left_val, None))
        }
    }

    fn incompatible(op: &str, left: &Value, right: Option<&Value>) -> EvalError {
        EvalError::global(EvalErrorKind::IncompatibleOperands {
            op: op.into(),
            left: left.to_debug_string(),
            right: match right {
                Some(r) => Some(r.to_debug_string()),
                _ => None
            }
        })
    }

    fn lookup_in_env(env: Rc<RefCell<Env>>, id: String) -> ExprResult {
        let mut current = Some(env);

        while let Some(env_ref) = current {
            let env = env_ref.borrow();

            if let Some(binding) = env.values.get(&id) {
                return match binding {
                    Binding::Uninitialised => Err(EvalError::global(EvalErrorKind::UninitialisedBinding(id.into()))),
                    Binding::Initialised(v) => Ok(v.clone()),
                };
            }

            current = env.parent.clone();
        }

        Err(EvalError::global(EvalErrorKind::UnboundIdentifier(id.into())))
    }

    fn eval_identifier(&self, id: String) -> ExprResult {
        let Some(current) = self.env_stack.last() else {
            return Err(EvalError::global(EvalErrorKind::InvalidIdentifier));
        };

        Self::lookup_in_env(current.clone(), id)
    }

    fn eval_int(&self, val: String) -> ExprResult {
        Ok(Value::Int(val.parse::<i64>().unwrap()))
    }

    fn eval_float(&self, val: String) -> ExprResult {
        Ok(Value::Float(val.parse::<f64>().unwrap()))
    }

    fn eval_bool(&self, val: String) -> ExprResult {
        Ok(Value::Bool(val.parse::<bool>().unwrap()))
    }

    fn eval_string(&self, val: String) -> ExprResult {
        Ok(Value::String(String::from(val)))
    } 

    fn eval_symbol(&self, val: String) -> ExprResult {
        Ok(Value::Symbol(String::from(val)))
    }

}

#[derive(Debug, Clone)]
pub enum TailOutcome {
    Value(Value),
    Call {
        callee: Value,
        args: Vec<Value>
    }
}

#[derive(Debug, Clone)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
    Symbol(String),
    Construction(Vec<Value>),
    // TaggedPair {
    //     tag: Box<Value>,
    //     value: Box<Value>
    // },
    Lambda(LambdaValue),
    Intrinsic(String)
}

impl Value {
    fn inspect_type(&self) -> String {
        String::from(format!("type_{}", match self {
            Value::Null => "null",
            Value::Bool(_) => "bool",
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::String(_) => "string",
            Value::Symbol(_) => "symbol",
            Value::Construction(_) => "construction",
            Value::Lambda(_) => "lambda",
            Value::Intrinsic(_) => "intrinsic"
        }))
    }

    fn append_into(self, out: &mut Vec<Value>) {
        match self {
            Value::Construction(elements) => out.extend(elements),
            other => out.push(other),
        }
    }

    pub fn to_debug_string(&self) -> String {
        match self {
            Value::Null => "null".into(),
            Value::Bool(v) => v.to_string(),
            Value::Int(v) => v.to_string(),
            Value::Float(v) => v.to_string(),
            Value::String(v) => format!("{:?}", v),
            Value::Symbol(v) => format!(":{}", v),
            Value::Construction(values) => {
                let inner = values
                    .iter()
                    .map(|v| v.to_debug_string())
                    .collect::<Vec<_>>()
                    .join(" ");
                format!("{{{}}}", inner)
            }
            Value::Lambda(_) => "<lambda>".into(),
            Value::Intrinsic(name) => format!("<intrinsic {}>", name),
        }
    }

    pub fn to_string(&self) -> String {
        match self {
            Value::Null => "null".into(),
            Value::Bool(v) => v.to_string(),
            Value::Int(v) => v.to_string(),
            Value::Float(v) => v.to_string(),
            Value::String(v) => format!("{}", v),
            Value::Symbol(v) => format!(":{}", v),
            Value::Construction(values) => {
                let inner = values
                    .iter()
                    .map(|v| v.to_debug_string())
                    .collect::<Vec<_>>()
                    .join(" ");
                format!("{{{}}}", inner)
            }
            Value::Lambda(_) => "<lambda>".into(),
            Value::Intrinsic(name) => format!("<intrinsic {}>", name),
        }
    }

    pub fn as_tagged_pair(&self) -> Option<(&str, &Value)> {
        let Value::Construction(items) = self else {
            return None;
        };

        let [tag, payload] = items.as_slice() else {
            return None;
        };

        match tag {
            Value::Symbol(s) => Some((s, payload)),
            _ => None,
        }
    }

    pub fn as_kv_list(&self) -> Option<HashMap<String, Value>> {
        let Value::Construction(elements) = self else {
            return None;
        };

        let mut hash_map: HashMap<String, Value> = HashMap::new();

        for e in elements {
            let Some((tag, payload)) = e.as_tagged_pair() else {
                return None;
            };

            hash_map.insert(tag.into(), payload.clone());
        };

        Some(hash_map)
    }

    pub fn equals(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Null, Value::Null) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Symbol(a), Value::Symbol(b)) => a == b,

            (Value::Construction(a), Value::Construction(b)) => {
                a.len() == b.len()
                    && a.iter().zip(b.iter()).all(|(x, y)| x.equals(y))
            }

            // Lambdas usually should not be comparable by value.
            (Value::Lambda(_), Value::Lambda(_)) => false,

            _ => false,
        }
    }
}

#[derive(Debug, Clone)]

pub struct LambdaValue {
    pub params: Vec<Assignable>,
    pub body: Vec<StmtNode>,
    pub bindings: HashSet<String>,
    pub env: Rc<RefCell<Env>>,
}

#[derive(Debug, Clone)]

pub enum Binding {
    Uninitialised,
    Initialised(Value),
}

#[derive(Debug, Clone)]

pub struct Env {
    values: HashMap<String, Binding>,
    parent: Option<Rc<RefCell<Env>>>,
}

impl Env {
    pub fn new(bindings: HashSet<String>, parent: Option<Rc<RefCell<Env>>>) -> Self {
        let mut values = HashMap::new();
        for name in bindings {
            values.insert(name.to_string(), Binding::Uninitialised);
        }

        Self {
            values,
            parent
        }
    }
}

#[derive(Debug, Clone)]
pub struct EvalError{
    pub kind: EvalErrorKind,
    pub span: Option<Span>,
}

impl EvalError {
    pub fn into_value(&self) -> Value {
        self.kind.into_value()
    }

    pub fn _at(kind: EvalErrorKind, span: Span) -> Self {
        Self { kind, span: Some(span) }
    }

    pub fn global(kind: EvalErrorKind) -> Self {
        Self { kind, span: None }
    }

    pub fn with_span_if_missing(mut self, span: Span) -> Self {
        if self.span.is_none() {
            self.span = Some(span);
        }
        self
    }

    pub fn format_with_source(
        &self,
        source: &str,
        line_starts: Vec<usize>,
        file_name: &str,
    ) -> String {
        let message = self.message();

        let Some(span) = self.span else {
            return format!("{file_name} Runtime error: {message}");
        };

        let (line, col) = line_col(line_starts.clone(), span.start);
        let text = line_text(source, line_starts.clone(), line);
        let caret_pad = " ".repeat(col.saturating_sub(1));

        format!(
            "{file_name} Runtime error at line {line}, column {col}: {message}\n\n{line} | {text}\n{} | {caret_pad}^",
            " ".repeat(line.to_string().len()),
        )
    }

    fn message(&self) -> String {
        match &self.kind {
            EvalErrorKind::PatternMismatch { expected, found } => {
                format!("pattern mismatch: expected {expected}, found {found}")
            }
            EvalErrorKind::UnboundIdentifier(id) => {
                format!("unbound identifier `{id}`")
            }
            EvalErrorKind::UninitialisedBinding(id) => {
                format!("binding `{id}` used before initialisation")
            }
            EvalErrorKind::FailedToLoadModule(load_errors) => {
                format!("Failed to load module due to:\n {}", load_errors.join("\n"))
            }
            other => format!("{other:?}"),
        }
    }
}

fn line_col(line_starts: Vec<usize>, pos: usize) -> (usize, usize) {
    let line_idx = match line_starts.binary_search(&pos) {
        Ok(i) => i,
        Err(i) => i.saturating_sub(1),
    };

    let line_start = line_starts.get(line_idx).copied().unwrap_or(0);

    let line = line_idx + 1;
    let col = pos - line_start + 1;

    (line, col)
}

fn line_text(source: &str, line_starts: Vec<usize>, line: usize) -> String {
    let start = line_starts[line - 1];
    let end = if line < line_starts.len() {
        line_starts[line] - 1
    } else {
        source.len()
    };

    source[start..end].trim_end_matches('\n').trim_end_matches('\r').into()
}

#[derive(Debug, Clone)]
pub enum EvalErrorKind {
    PatternMismatch {
        expected: String,
        found: String,
    },
    FailedToLoadModule(Vec<String>),
    FailedToOpenFile,
    InvalidPattern,
    InvalidIdentifier,
    InvalidAssignable,
    Rebind,
    UnboundIdentifier(String),
    UninitialisedBinding(String),
    IncompatibleOperands {
        op: String,
        left: String,
        right: Option<String>
    },
    NonBooleanConditional,
    CallUncallable,
    ArityMismatch {
        expected: usize,
        found: usize
    },
    MalformedEffectPayload,
    InvalidUseOfRest,
    UnknownIntrinsic,
    MissingEnv,
    InvalidHandle,
    FileWriteError,
    InvalidArguments
}

impl EvalErrorKind {
    pub fn into_value(&self) -> Value {
        let variant = match self {
            EvalErrorKind::InvalidIdentifier => "InvalidIdentifier",
            EvalErrorKind::InvalidAssignable => "InvalidAssignable",
            EvalErrorKind::InvalidPattern => "InvalidPattern",
            EvalErrorKind::PatternMismatch { .. } => "PatternMismatch",
            EvalErrorKind::FailedToOpenFile => "FailedToOpenFile",
            EvalErrorKind::FailedToLoadModule(_) => "FailedToOpenModule",
            EvalErrorKind::Rebind => "Rebind",
            EvalErrorKind::UnboundIdentifier(_) => "UnboundIdentifier",
            EvalErrorKind::UninitialisedBinding(_) => "UninitialisedBinding",
            EvalErrorKind::IncompatibleOperands { .. } => "IncompatibleOperands",
            EvalErrorKind::NonBooleanConditional => "NonBooleanConditional",
            EvalErrorKind::CallUncallable => "CallUncallable",
            EvalErrorKind::ArityMismatch { .. } => "ArityMismatch",
            EvalErrorKind::MalformedEffectPayload => "MalformedEffectPayload",
            EvalErrorKind::InvalidUseOfRest => "InvalidUseOfRest",
            EvalErrorKind::UnknownIntrinsic => "UnknownIntrinsic",
            EvalErrorKind::MissingEnv => "MissingEnv",
            EvalErrorKind::InvalidHandle => "InvalidHandle",
            EvalErrorKind::FileWriteError => "FileWriteError",
            EvalErrorKind::InvalidArguments => "InvalidArguments",
        };

        Value::Construction(vec![
            Value::Symbol("error".into()),
            Value::Construction(vec![
                Value::Symbol("variant".into()),
                Value::Symbol(variant.into()),
            ]),
        ])
    }
}

type StmtResult = Result<(), EvalError>;
pub type ExprResult = Result<Value, EvalError>;
type IntrinsicFn = fn(&mut Evaluator, Vec<Value>) -> ExprResult;
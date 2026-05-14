use std::{collections::HashSet};

use crate::parser::{Assignable, Expr, ExprNode, Program, Stmt, StmtNode};

pub struct Resolver {
    pub scope_stack: Vec<Scope>
}

impl Resolver {

    pub fn new() -> Self {
        Self {
            scope_stack: Vec::new()
        }
    }

    pub fn resolve(&mut self, program: &mut Program) -> Result<(), Vec<ResolveError>> {
        let errors = self.resolve_program(program);

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    fn resolve_program(&mut self, program: &mut Program) -> Vec<ResolveError> {
        let mut errors = Vec::new();

        self.scope_stack.push(Scope {
            captures: HashSet::new(),
            bindings: HashSet::new(),
        });

        // Pass 1: predeclare top-level bindings
        for stmt_node in &mut program.body {
            if let Stmt::BindStmt { assignable, .. } = &mut stmt_node.stmt {
                if let Err(e) = self.resolve_assignable(assignable) {
                    errors.push(e);
                }
            }
        }

        // Pass 2: resolve expressions
        for stmt_node in &mut program.body {
            let result = match &mut stmt_node.stmt {
                Stmt::BindStmt { expr, .. } => self.resolve_expr(expr),
                Stmt::ExprStmt { expr } => self.resolve_expr(expr),
            };

            if let Err(e) = result {
                errors.push(e);
            }
        }

        let global_scope = self.scope_stack.pop().unwrap();
        program.bindings = global_scope.bindings;

        errors
    }

    fn resolve_stmt_node(&mut self, node: &mut StmtNode) -> Result<(), ResolveError> {
        match &mut node.stmt {
            Stmt::BindStmt { .. } => self.resolve_bind_stmt(&mut node.stmt),
            Stmt::ExprStmt { .. } => self.resolve_expr_stmt(&mut node.stmt),
        }
    }

    fn resolve_bind_stmt(&mut self, stmt: &mut Stmt) -> Result<(), ResolveError> {
        let Stmt::BindStmt { assignable, expr, .. } = stmt else {
            return Err(ResolveError::ExpectedBindStmt)
        };

        self.resolve_assignable(assignable)?;
        self.resolve_expr(expr)
    }

    fn resolve_assignable(&mut self, assignable: &mut Assignable) -> Result<(), ResolveError> {
        match assignable {
            Assignable::Identifier(i) => {
                self.bind_identifier(i)?
            },
            Assignable::Pattern(p) => {
                self.bind_pattern(p)?
            }
        }
        Ok(())
    }

    fn capture_identifer(&mut self, expr_node: &mut ExprNode) -> Result<(), ResolveError> {
        if let Some(current_scope) = self.scope_stack.last_mut() {
            if let ExprNode {expr: Expr::Identifier(id), ..} = expr_node {
                if !current_scope.bindings.contains(id) {
                    current_scope.captures.insert(id.to_string());
                }
            }
        }
        Ok(())
    }

    fn bind_identifier(&mut self, expr_node: &mut ExprNode) -> Result<(), ResolveError> {
        if let Some(current_scope) = self.scope_stack.last_mut() {
            if let ExprNode {expr: Expr::Identifier(id), ..} = expr_node {
                current_scope.bindings.insert(id.to_string());
            }
        }
        Ok(())
    }

    fn bind_pattern(&mut self, expr_node: &ExprNode) -> Result<(), ResolveError> {
        let Some(current_scope) = self.scope_stack.last_mut() else {
            return Ok(());
        };

        Self::bind_pattern_node(current_scope, expr_node);

        Ok(())
    }

    fn bind_pattern_node(scope: &mut Scope, node: &ExprNode) {
        match &node.expr {
            Expr::Identifier(id) => {
                scope.bindings.insert(id.to_string());
            }
            Expr::Pattern(pattern) => {
                for element in &pattern.elements {
                    Self::bind_pattern_node(scope, element);
                }
            },
            Expr::Rest { identifier } => {
                Self::bind_pattern_node(scope, identifier);
            }
            Expr::Wildcard => {}
            // These are structural constraints, not bindings.
            Expr::Symbol(_)
            | Expr::Int(_)
            | Expr::Float(_)
            | Expr::Bool(_)
            | Expr::String(_) => {}

            _ => {}
        }
    }

    fn resolve_lambda(
        &mut self,
        params: &mut Vec<Assignable>, 
        captures: &mut HashSet<String>,
        bindings: &mut HashSet<String>,
        body: &mut Vec<StmtNode>
    ) -> Result<(), ResolveError> {
        let new_scope = Scope { captures: HashSet::new(), bindings: HashSet::new() };

        self.scope_stack.push(new_scope);

        for assignable in params {
            self.resolve_assignable(assignable)?;
        }

        for node in body {
            self.resolve_stmt_node(node)?;
        }

        let scope = self.scope_stack.pop().unwrap();
        *captures = scope.captures;
        *bindings = scope.bindings;

        Ok(())
    }

    fn resolve_expr_stmt(&mut self, stmt: &mut Stmt) -> Result<(), ResolveError> {
        let Stmt::ExprStmt { expr } = stmt else {
            return Ok(())
        };

        self.resolve_expr(expr)?;
        Ok(())
    }

    fn resolve_expr(&mut self, node: &mut ExprNode) -> Result<(), ResolveError> {
        match &mut node.expr {
            Expr::Rest { .. } => {
                Ok(())
            },

            Expr::Identifier(_) => {
                self.capture_identifer(node)
            }

            Expr::Conditional { cond, then, do_else } => {
                self.resolve_expr(cond)?;
                self.resolve_expr(then)?;
                if let Some(do_else) = do_else {
                    self.resolve_expr(do_else)?;
                }
                Ok(())
            }

            Expr::Pipeline { input, stages } => {
                self.resolve_expr(input)?;
                for stage in stages {
                    self.resolve_expr(stage)?;
                }
                Ok(())
            }

            Expr::Concatenation { left, right }
            | Expr::Comparison { left, right, .. }
            | Expr::Arithmetic { left, right, .. }
            | Expr::Term { left, right, .. } => {
                self.resolve_expr(left)?;
                self.resolve_expr(right)
            }

            Expr::Unary { expr, .. } => {
                self.resolve_expr(expr)
            }

            Expr::Call { callee, args } => {
                self.resolve_expr(callee)?;
                for arg in args {
                    self.resolve_expr(arg)?;
                }
                Ok(())
            }

            Expr::Lambda { params, captures, bindings, body } => {
                self.resolve_lambda(params, captures, bindings, body)
            }

            Expr::ReducerStage { init, body } => {
                self.resolve_expr(init)?;
                self.resolve_expr(body)
            }

            Expr::Construction { elements } => {
                for element in elements {
                    self.resolve_expr(element)?;
                }
                Ok(())
            }

            // These do not reference bindings.
            Expr::Symbol(_)
            | Expr::Int(_)
            | Expr::Float(_)
            | Expr::Bool(_)
            | Expr::String(_)
            | Expr::Annotation(_)
            | Expr::Wildcard
            | Expr::Pattern(_) => Ok(()),
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum ResolveError {
    ExpectedBindStmt,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Scope {
    captures: HashSet<String>,
    bindings: HashSet<String>,
}
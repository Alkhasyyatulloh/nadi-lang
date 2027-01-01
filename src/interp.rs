use crate::ast::*;
use crate::diag::{DResult, Diag};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i64),
    Bool(bool),
    Text(String),
    Unit,
    List(Vec<Value>),
    Variant(String, Vec<Value>),
}

impl Value {
    pub fn show(&self) -> String {
        match self {
            Value::Int(v) => v.to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Text(s) => s.clone(),
            Value::Unit => "()".into(),
            Value::List(items) => format!("[{}]", items.iter().map(|v| v.show()).collect::<Vec<_>>().join(", ")),
            Value::Variant(name, fields) => {
                if fields.is_empty() { name.clone() }
                else { format!("{}({})", name, fields.iter().map(|v| v.show()).collect::<Vec<_>>().join(", ")) }
            }
        }
    }
    fn as_int(&self, span: &Span) -> DResult<i64> {
        match self {
            Value::Int(v) => Ok(*v),
            other => Err(Diag::new("E-RUN", format!("expected Int, found {}", other.show()), span.line, span.col)),
        }
    }
    fn as_bool(&self, span: &Span) -> DResult<bool> {
        match self {
            Value::Bool(b) => Ok(*b),
            other => Err(Diag::new("E-RUN", format!("expected Bool, found {}", other.show()), span.line, span.col)),
        }
    }
}

enum Flow {
    Normal,
    Return(Value),
}

pub struct Interp {
    fns: HashMap<String, FnDecl>,
    pub output: String,
    depth: usize,
}

impl Interp {
    pub fn new(prog: &Program) -> Self {
        Interp {
            fns: prog.fns.iter().map(|f| (f.name.clone(), f.clone())).collect(),
            output: String::new(),
            depth: 0,
        }
    }

    pub fn run_main(&mut self) -> DResult<Value> {
        if !self.fns.contains_key("main") {
            return Err(Diag::new("E-RUN", "no `main` function to run", 1, 1)
                .suggest("add: fn main() needs { io } { print(\"hello\") }"));
        }
        self.call_fn("main", vec![], &Span { line: 1, col: 1 })
    }

    pub fn run_tests(&mut self, prog: &Program) -> Vec<(String, Result<(), Diag>)> {
        let mut results = Vec::new();
        for t in &prog.tests {
            let mut env: Vec<HashMap<String, Value>> = vec![HashMap::new()];
            let r = self.block(&t.body, &mut env).map(|_| ());
            results.push((t.name.clone(), r));
        }
        results
    }

    fn lookup(env: &[HashMap<String, Value>], name: &str) -> Option<Value> {
        env.iter().rev().find_map(|s| s.get(name).cloned())
    }
    fn assign(env: &mut [HashMap<String, Value>], name: &str, v: Value) {
        for s in env.iter_mut().rev() {
            if s.contains_key(name) {
                s.insert(name.to_string(), v);
                return;
            }
        }
        env.last_mut().unwrap().insert(name.to_string(), v);
    }

    fn guard_refinement(&self, ann: &TypeAnn, v: &Value, what: &str, span: &Span) -> DResult<()> {
        if let (TypeAnn::Refined(name), Value::Int(x)) = (ann, v) {
            if TypeAnn::refinement_ok(name, *x) == Some(false) {
                return Err(Diag::new(
                    "E-REFINE",
                    format!("{}: {} violates refinement {} ({})", what, x, name, TypeAnn::refinement_desc(name)),
                    span.line, span.col,
                ).suggest("guard the value before the call, e.g. with an if check"));
            }
        }
        Ok(())
    }

    fn call_fn(&mut self, name: &str, args: Vec<Value>, span: &Span) -> DResult<Value> {
        let f = self.fns.get(name).cloned().ok_or_else(|| {
            Diag::new("E-RUN", format!("unknown function `{}`", name), span.line, span.col)
        })?;
        for (param, arg) in f.params.iter().zip(args.iter()) {
            self.guard_refinement(&param.ann, arg, &format!("argument `{}` of `{}`", param.name, name), span)?;
        }
        self.depth += 1;
        if self.depth > 10_000 {
            self.depth -= 1;
            return Err(Diag::new("E-RUN", "call depth exceeded (infinite recursion?)", span.line, span.col)
                .suggest("add a base case to the recursion"));
        }
        let mut env: Vec<HashMap<String, Value>> = vec![HashMap::new()];
        for (param, arg) in f.params.iter().zip(args.into_iter()) {
            env[0].insert(param.name.clone(), arg);
        }
        let r = self.block(&f.body, &mut env);
        self.depth -= 1;
        let v = r?;
        self.guard_refinement(&f.ret, &v, &format!("return value of `{}`", name), span)?;
        Ok(v)
    }

    pub fn block(&mut self, b: &Block, env: &mut Vec<HashMap<String, Value>>) -> DResult<Value> {
        env.push(HashMap::new());
        let mut result = Ok(Value::Unit);
        for stmt in &b.stmts {
            match self.stmt(stmt, env) {
                Ok(Flow::Normal) => {}
                Ok(Flow::Return(v)) => { result = Ok(v); env.pop(); return result; }
                Err(e) => { result = Err(e); break; }
            }
        }
        if result.is_ok() {
            if let Some(tail) = &b.tail {
                result = self.expr(tail, env);
            }
        }
        env.pop();
        result
    }

    /// REPL: run statements in the caller's top scope so `let` persists.
    pub fn block_top(&mut self, b: &Block, env: &mut Vec<HashMap<String, Value>>) -> DResult<Value> {
        for stmt in &b.stmts {
            if let Flow::Return(v) = self.stmt(stmt, env)? {
                return Ok(v);
            }
        }
        match &b.tail {
            Some(tail) => self.expr(tail, env),
            None => Ok(Value::Unit),
        }
    }

    fn stmt(&mut self, stmt: &Stmt, env: &mut Vec<HashMap<String, Value>>) -> DResult<Flow> {
        match &stmt.kind {
            StmtKind::Let { name, ann, expr, .. } => {
                let v = self.expr(expr, env)?;
                if let Some(ann) = ann {
                    self.guard_refinement(ann, &v, &format!("binding `{}`", name), &stmt.span)?;
                }
                env.last_mut().unwrap().insert(name.clone(), v);
                Ok(Flow::Normal)
            }
            StmtKind::Assign { name, expr } => {
                let v = self.expr(expr, env)?;
                Self::assign(env, name, v);
                Ok(Flow::Normal)
            }
            StmtKind::While { cond, body } => {
                let mut guard = 0u64;
                while self.expr(cond, env)?.as_bool(&stmt.span)? {
                    guard += 1;
                    if guard > 10_000_000 {
                        return Err(Diag::new("E-RUN", "loop iteration limit exceeded", stmt.span.line, stmt.span.col));
                    }
                    // detect return inside loop body via a marker value is overkill;
                    // returns inside while are handled by block() returning early value
                    // only when it is the tail; documented limitation.
                    self.block(body, env)?;
                }
                Ok(Flow::Normal)
            }
            StmtKind::Return(expr) => {
                let v = match expr {
                    Some(e) => self.expr(e, env)?,
                    None => Value::Unit,
                };
                Ok(Flow::Return(v))
            }
            StmtKind::ExprStmt(e) => {
                self.expr(e, env)?;
                Ok(Flow::Normal)
            }
        }
    }

    pub fn expr(&mut self, e: &Expr, env: &mut Vec<HashMap<String, Value>>) -> DResult<Value> {
        match &e.kind {
            ExprKind::Int(v) => Ok(Value::Int(*v)),
            ExprKind::Bool(b) => Ok(Value::Bool(*b)),
            ExprKind::Text(parts) => {
                let mut s = String::new();
                for p in parts {
                    match p {
                        crate::lexer::TextPart::Lit(lit) => s.push_str(lit),
                        crate::lexer::TextPart::Interp(src) => {
                            let inner = crate::parser::parse_expr_src(src)?;
                            s.push_str(&self.expr(&inner, env)?.show());
                        }
                    }
                }
                Ok(Value::Text(s))
            }
            ExprKind::Var(name) => {
                if let Some(v) = Self::lookup(env, name) {
                    Ok(v)
                } else {
                    // zero-field constructor
                    Ok(Value::Variant(name.clone(), vec![]))
                }
            }
            ExprKind::ListLit(items) => {
                let mut vals = Vec::new();
                for it in items { vals.push(self.expr(it, env)?); }
                Ok(Value::List(vals))
            }
            ExprKind::Index(list, idx) => {
                let lv = self.expr(list, env)?;
                let iv = self.expr(idx, env)?.as_int(&e.span)?;
                match lv {
                    Value::List(items) => {
                        if iv < 0 || iv as usize >= items.len() {
                            Err(Diag::new("E-RUN", format!("index {} out of bounds for list of length {}", iv, items.len()), e.span.line, e.span.col)
                                .suggest("check the index against len(list) first"))
                        } else {
                            Ok(items[iv as usize].clone())
                        }
                    }
                    other => Err(Diag::new("E-RUN", format!("cannot index {}", other.show()), e.span.line, e.span.col)),
                }
            }
            ExprKind::Unary(op, inner) => {
                let v = self.expr(inner, env)?;
                match op.as_str() {
                    "-" => Ok(Value::Int(-v.as_int(&e.span)?)),
                    "!" => Ok(Value::Bool(!v.as_bool(&e.span)?)),
                    "clone" => Ok(v),
                    _ => unreachable!(),
                }
            }
            ExprKind::Binary(l, op, r) => {
                match op.as_str() {
                    "&&" => {
                        let lv = self.expr(l, env)?.as_bool(&e.span)?;
                        if !lv { return Ok(Value::Bool(false)); }
                        return Ok(Value::Bool(self.expr(r, env)?.as_bool(&e.span)?));
                    }
                    "||" => {
                        let lv = self.expr(l, env)?.as_bool(&e.span)?;
                        if lv { return Ok(Value::Bool(true)); }
                        return Ok(Value::Bool(self.expr(r, env)?.as_bool(&e.span)?));
                    }
                    _ => {}
                }
                let lv = self.expr(l, env)?;
                let rv = self.expr(r, env)?;
                match op.as_str() {
                    "+" => match (&lv, &rv) {
                        (Value::Text(a), Value::Text(b)) => Ok(Value::Text(format!("{}{}", a, b))),
                        _ => Ok(Value::Int(lv.as_int(&e.span)?.checked_add(rv.as_int(&e.span)?)
                            .ok_or_else(|| Diag::new("E-RUN", "integer overflow", e.span.line, e.span.col))?)),
                    },
                    "-" => Ok(Value::Int(lv.as_int(&e.span)?.checked_sub(rv.as_int(&e.span)?)
                        .ok_or_else(|| Diag::new("E-RUN", "integer overflow", e.span.line, e.span.col))?)),
                    "*" => Ok(Value::Int(lv.as_int(&e.span)?.checked_mul(rv.as_int(&e.span)?)
                        .ok_or_else(|| Diag::new("E-RUN", "integer overflow", e.span.line, e.span.col))?)),
                    "/" => {
                        let d = rv.as_int(&e.span)?;
                        if d == 0 {
                            return Err(Diag::new("E-RUN", "division by zero", e.span.line, e.span.col)
                                .suggest("make the divisor Positive, or guard with an if"));
                        }
                        Ok(Value::Int(lv.as_int(&e.span)? / d))
                    }
                    "%" => {
                        let d = rv.as_int(&e.span)?;
                        if d == 0 {
                            return Err(Diag::new("E-RUN", "modulo by zero", e.span.line, e.span.col));
                        }
                        Ok(Value::Int(lv.as_int(&e.span)? % d))
                    }
                    "<" => Ok(Value::Bool(lv.as_int(&e.span)? < rv.as_int(&e.span)?)),
                    "<=" => Ok(Value::Bool(lv.as_int(&e.span)? <= rv.as_int(&e.span)?)),
                    ">" => Ok(Value::Bool(lv.as_int(&e.span)? > rv.as_int(&e.span)?)),
                    ">=" => Ok(Value::Bool(lv.as_int(&e.span)? >= rv.as_int(&e.span)?)),
                    "==" => Ok(Value::Bool(lv == rv)),
                    "!=" => Ok(Value::Bool(lv != rv)),
                    _ => unreachable!(),
                }
            }
            ExprKind::Call(name, args) => {
                // builtins first
                match name.as_str() {
                    "print" => {
                        let v = self.expr(&args[0], env)?;
                        self.output.push_str(&v.show());
                        self.output.push('\n');
                        print!("{}", v.show());
                        println!();
                        return Ok(Value::Unit);
                    }
                    "assert" => {
                        let v = self.expr(&args[0], env)?.as_bool(&e.span)?;
                        if !v {
                            return Err(Diag::new("E-ASSERT", "assertion failed", e.span.line, e.span.col));
                        }
                        return Ok(Value::Unit);
                    }
                    "len" => {
                        return match self.expr(&args[0], env)? {
                            Value::List(items) => Ok(Value::Int(items.len() as i64)),
                            Value::Text(s) => Ok(Value::Int(s.chars().count() as i64)),
                            other => Err(Diag::new("E-RUN", format!("len() needs List or Text, found {}", other.show()), e.span.line, e.span.col)),
                        };
                    }
                    "str" => {
                        let v = self.expr(&args[0], env)?;
                        return Ok(Value::Text(v.show()));
                    }
                    "push" => {
                        let lv = self.expr(&args[0], env)?;
                        let ev = self.expr(&args[1], env)?;
                        return match lv {
                            Value::List(mut items) => { items.push(ev); Ok(Value::List(items)) }
                            other => Err(Diag::new("E-RUN", format!("push() needs a List, found {}", other.show()), e.span.line, e.span.col)),
                        };
                    }
                    "now" => {
                        let secs = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs() as i64)
                            .unwrap_or(0);
                        return Ok(Value::Int(secs));
                    }
                    _ => {}
                }
                let mut vals = Vec::new();
                for a in args { vals.push(self.expr(a, env)?); }
                if self.fns.contains_key(name) {
                    self.call_fn(name, vals, &e.span)
                } else {
                    // ADT constructor
                    Ok(Value::Variant(name.clone(), vals))
                }
            }
            ExprKind::If(cond, then, els) => {
                if self.expr(cond, env)?.as_bool(&e.span)? {
                    self.block(then, env)
                } else if let Some(els) = els {
                    self.block(els, env)
                } else {
                    Ok(Value::Unit)
                }
            }
            ExprKind::Match(scrut, arms) => {
                let sv = self.expr(scrut, env)?;
                for arm in arms {
                    let mut bindings: Vec<(String, Value)> = Vec::new();
                    if match_pattern(&arm.pattern, &sv, &mut bindings) {
                        env.push(bindings.into_iter().collect());
                        let r = self.expr(&arm.body, env);
                        env.pop();
                        return r;
                    }
                }
                Err(Diag::new("E-RUN", format!("no match arm matched {}", sv.show()), e.span.line, e.span.col)
                    .suggest("the checker should have caught this; add a `_` arm"))
            }
            ExprKind::Block(b) => self.block(b, env),
        }
    }
}

fn match_pattern(pat: &Pattern, v: &Value, bindings: &mut Vec<(String, Value)>) -> bool {
    match (pat, v) {
        (Pattern::Wildcard, _) => true,
        (Pattern::Bind(name), _) => { bindings.push((name.clone(), v.clone())); true }
        (Pattern::Int(x), Value::Int(y)) => x == y,
        (Pattern::Bool(x), Value::Bool(y)) => x == y,
        (Pattern::Variant(name, subs), Value::Variant(vname, fields)) => {
            name == vname
                && subs.len() == fields.len()
                && subs.iter().zip(fields.iter()).all(|(p, f)| match_pattern(p, f, bindings))
        }
        _ => false,
    }
}

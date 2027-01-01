//! Static checker: types, typed effects (`needs { io }`), refinement
//! types (Positive / NonNegative / Percent), ADT match exhaustiveness,
//! and ownership (move semantics for Text / List / ADT values).
//! Every failure carries a stable code + a concrete suggested fix.

use crate::ast::*;
use crate::diag::{did_you_mean, DResult, Diag};
use std::collections::{HashMap, HashSet};

#[derive(Clone)]
struct VarInfo {
    ty: TypeAnn,
    mutable: bool,
    moved: bool,
}

pub struct Checker {
    fns: HashMap<String, FnDecl>,
    adts: HashMap<String, AdtDecl>,
    ctors: HashMap<String, (String, Vec<TypeAnn>)>, // variant -> (adt, fields)
    scopes: Vec<HashMap<String, VarInfo>>,
    effects: Vec<String>,
    ret: TypeAnn,
    in_test: bool,
}

pub fn builtin_effects(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "print" => Some(&["io"]),
        "now" => Some(&["time"]),
        "assert" | "len" | "str" | "push" => Some(&[]),
        _ => None,
    }
}

impl Checker {
    pub fn new(prog: &Program) -> DResult<Self> {
        let mut fns = HashMap::new();
        for f in &prog.fns {
            if fns.insert(f.name.clone(), f.clone()).is_some() {
                return Err(Diag::new("E-DUP", format!("function `{}` is defined twice", f.name), f.span.line, f.span.col)
                    .suggest("rename one of them; Nadi has no overloading"));
            }
        }
        let mut adts = HashMap::new();
        let mut ctors = HashMap::new();
        for a in &prog.adts {
            adts.insert(a.name.clone(), a.clone());
            for (v, fields) in &a.variants {
                ctors.insert(v.clone(), (a.name.clone(), fields.clone()));
            }
        }
        Ok(Checker { fns, adts, ctors, scopes: vec![HashMap::new()], effects: vec![], ret: TypeAnn::Unit, in_test: false })
    }

    pub fn check_program(&mut self, prog: &Program) -> DResult<()> {
        for f in &prog.fns {
            self.effects = f.effects.clone();
            self.ret = f.ret.clone();
            self.in_test = false;
            self.scopes = vec![HashMap::new()];
            for p in &f.params {
                self.declare(&p.name, p.ann.clone(), false);
            }
            let got = self.block(&f.body)?;
            self.expect_type(&f.ret, &got, &f.span, &format!("return value of `{}`", f.name))?;
        }
        for t in &prog.tests {
            self.effects = vec!["io".into(), "time".into()];
            self.ret = TypeAnn::Unit;
            self.in_test = true;
            self.scopes = vec![HashMap::new()];
            self.block(&t.body)?;
        }
        Ok(())
    }

    fn declare(&mut self, name: &str, ty: TypeAnn, mutable: bool) {
        self.scopes.last_mut().unwrap().insert(name.to_string(), VarInfo { ty, mutable, moved: false });
    }
    fn lookup(&self, name: &str) -> Option<VarInfo> {
        self.scopes.iter().rev().find_map(|s| s.get(name).cloned())
    }
    fn mark_moved(&mut self, name: &str) {
        for s in self.scopes.iter_mut().rev() {
            if let Some(v) = s.get_mut(name) { v.moved = true; return; }
        }
    }

    fn base(ty: &TypeAnn) -> TypeAnn {
        match ty {
            TypeAnn::Refined(_) => TypeAnn::Int,
            other => other.clone(),
        }
    }
    fn expect_type(&self, want: &TypeAnn, got: &TypeAnn, span: &Span, what: &str) -> DResult<()> {
        if *want == TypeAnn::Unknown || *got == TypeAnn::Unknown { return Ok(()); }
        if Self::base(want) == Self::base(got) { return Ok(()); }
        // empty list literal is compatible with any List[T]
        if let (TypeAnn::List(_), TypeAnn::List(inner)) = (want, got) {
            if **inner == TypeAnn::Unknown { return Ok(()); }
        }
        Err(Diag::new("E-TYPE", format!("{}: expected {}, found {}", what, want.show(), got.show()), span.line, span.col)
            .suggest(format!("convert the value to {} or change the annotation", want.show())))
    }

    fn check_refinement_literal(&self, ann: &TypeAnn, expr: &Expr, what: &str) -> DResult<()> {
        if let (TypeAnn::Refined(name), ExprKind::Int(v)) = (ann, &expr.kind) {
            if TypeAnn::refinement_ok(name, *v) == Some(false) {
                return Err(Diag::new(
                    "E-REFINE",
                    format!("{}: {} violates refinement {} ({})", what, v, name, TypeAnn::refinement_desc(name)),
                    expr.span.line, expr.span.col,
                ).suggest(format!("pass a value that {} — checked statically for literals, guarded at runtime otherwise", TypeAnn::refinement_desc(name))));
            }
        }
        if let (TypeAnn::Refined(name), ExprKind::Unary(op, inner)) = (ann, &expr.kind) {
            if op == "-" {
                if let ExprKind::Int(v) = inner.kind {
                    if TypeAnn::refinement_ok(name, -v) == Some(false) {
                        return Err(Diag::new(
                            "E-REFINE",
                            format!("{}: {} violates refinement {} ({})", what, -v, name, TypeAnn::refinement_desc(name)),
                            expr.span.line, expr.span.col,
                        ).suggest("pass a value inside the refined range"));
                    }
                }
            }
        }
        Ok(())
    }

    /// If `expr` is a plain variable of non-Copy type, it moves.
    fn maybe_move(&mut self, expr: &Expr, ty: &TypeAnn) {
        if let ExprKind::Var(name) = &expr.kind {
            if !ty.is_copy() {
                self.mark_moved(name);
            }
        }
    }

    fn block(&mut self, b: &Block) -> DResult<TypeAnn> {
        self.scopes.push(HashMap::new());
        let mut result = Ok(TypeAnn::Unit);
        for stmt in &b.stmts {
            if let Err(e) = self.stmt(stmt) { result = Err(e); break; }
        }
        if result.is_ok() {
            if let Some(tail) = &b.tail {
                result = self.expr(tail);
            }
        }
        self.scopes.pop();
        result
    }

    fn stmt(&mut self, stmt: &Stmt) -> DResult<()> {
        match &stmt.kind {
            StmtKind::Let { name, mutable, ann, expr } => {
                let ty = self.expr(expr)?;
                if let Some(ann) = ann {
                    self.expect_type(ann, &ty, &stmt.span, &format!("binding `{}`", name))?;
                    self.check_refinement_literal(ann, expr, &format!("binding `{}`", name))?;
                }
                self.maybe_move(expr, &ty);
                self.declare(name, ann.clone().unwrap_or(ty), *mutable);
                Ok(())
            }
            StmtKind::Assign { name, expr } => {
                let info = self.lookup(name).ok_or_else(|| {
                    Diag::new("E-NAME", format!("cannot assign to unknown variable `{}`", name), stmt.span.line, stmt.span.col)
                        .suggest(format!("declare it first: let mut {} = ...", name))
                })?;
                if !info.mutable {
                    return Err(Diag::new("E-MUT", format!("`{}` is immutable", name), stmt.span.line, stmt.span.col)
                        .suggest(format!("declare it with `let mut {}` to allow assignment", name)));
                }
                let ty = self.expr(expr)?;
                self.expect_type(&info.ty, &ty, &stmt.span, &format!("assignment to `{}`", name))?;
                self.maybe_move(expr, &ty);
                // reassigning revives a moved variable
                for s in self.scopes.iter_mut().rev() {
                    if let Some(v) = s.get_mut(name) { v.moved = false; break; }
                }
                Ok(())
            }
            StmtKind::While { cond, body } => {
                let ty = self.expr(cond)?;
                self.expect_type(&TypeAnn::Bool, &ty, &stmt.span, "while condition")?;
                self.block(body)?;
                Ok(())
            }
            StmtKind::Return(expr) => {
                let ty = match expr {
                    Some(e) => self.expr(e)?,
                    None => TypeAnn::Unit,
                };
                self.expect_type(&self.ret.clone(), &ty, &stmt.span, "return value")
            }
            StmtKind::ExprStmt(e) => {
                self.expr(e)?;
                Ok(())
            }
        }
    }

    fn expr(&mut self, e: &Expr) -> DResult<TypeAnn> {
        match &e.kind {
            ExprKind::Int(_) => Ok(TypeAnn::Int),
            ExprKind::Bool(_) => Ok(TypeAnn::Bool),
            ExprKind::Text(parts) => {
                for p in parts {
                    if let crate::lexer::TextPart::Interp(src) = p {
                        let inner = crate::parser::parse_expr_src(src).map_err(|mut d| {
                            d.line = e.span.line; d.col = e.span.col; d
                        })?;
                        self.expr(&inner)?;
                    }
                }
                Ok(TypeAnn::Text)
            }
            ExprKind::Var(name) => {
                match self.lookup(name) {
                    Some(info) => {
                        if info.moved {
                            return Err(Diag::new("E-OWN", format!("use of moved value `{}`", name), e.span.line, e.span.col)
                                .suggest(format!("`{}` was moved earlier; write `clone {}` at the move site, or borrow it via a normal parameter", name, name)));
                        }
                        Ok(info.ty)
                    }
                    None => {
                        // zero-field constructor used as a value
                        if let Some((adt, fields)) = self.ctors.get(name).cloned() {
                            if fields.is_empty() {
                                return Ok(TypeAnn::Named(adt));
                            }
                        }
                        let mut cands: Vec<&str> = self.scopes.iter().flat_map(|s| s.keys().map(|k| k.as_str())).collect();
                        cands.extend(self.ctors.keys().map(|k| k.as_str()));
                        let mut d = Diag::new("E-NAME", format!("unknown name `{}`", name), e.span.line, e.span.col);
                        if let Some(s) = did_you_mean(name, cands.into_iter()) {
                            d = d.suggest(format!("did you mean `{}`?", s));
                        } else {
                            d = d.suggest(format!("declare it first: let {} = ...", name));
                        }
                        Err(d)
                    }
                }
            }
            ExprKind::ListLit(items) => {
                let mut elem = TypeAnn::Unknown;
                for it in items {
                    let t = self.expr(it)?;
                    if elem == TypeAnn::Unknown { elem = t; }
                    else { self.expect_type(&elem, &t, &it.span, "list element")?; }
                }
                Ok(TypeAnn::List(Box::new(elem)))
            }
            ExprKind::Index(list, idx) => {
                let lt = self.expr(list)?;
                let it = self.expr(idx)?;
                self.expect_type(&TypeAnn::Int, &it, &idx.span, "list index")?;
                match lt {
                    TypeAnn::List(inner) => Ok(*inner),
                    other => Err(Diag::new("E-TYPE", format!("cannot index {}", other.show()), e.span.line, e.span.col)
                        .suggest("indexing works on List[T] values")),
                }
            }
            ExprKind::Unary(op, inner) => {
                let t = self.expr(inner)?;
                match op.as_str() {
                    "-" => { self.expect_type(&TypeAnn::Int, &t, &e.span, "operand of `-`")?; Ok(TypeAnn::Int) }
                    "!" => { self.expect_type(&TypeAnn::Bool, &t, &e.span, "operand of `!`")?; Ok(TypeAnn::Bool) }
                    "clone" => Ok(t), // clone does not move
                    _ => unreachable!(),
                }
            }
            ExprKind::Binary(l, op, r) => {
                let lt = self.expr(l)?;
                let rt = self.expr(r)?;
                match op.as_str() {
                    "+" if lt == TypeAnn::Text && rt == TypeAnn::Text => Ok(TypeAnn::Text),
                    "+" | "-" | "*" | "/" | "%" => {
                        self.expect_type(&TypeAnn::Int, &lt, &l.span, "arithmetic operand")?;
                        self.expect_type(&TypeAnn::Int, &rt, &r.span, "arithmetic operand")?;
                        Ok(TypeAnn::Int)
                    }
                    "<" | "<=" | ">" | ">=" => {
                        self.expect_type(&TypeAnn::Int, &lt, &l.span, "comparison operand")?;
                        self.expect_type(&TypeAnn::Int, &rt, &r.span, "comparison operand")?;
                        Ok(TypeAnn::Bool)
                    }
                    "==" | "!=" => {
                        self.expect_type(&lt, &rt, &r.span, "equality operand")?;
                        Ok(TypeAnn::Bool)
                    }
                    "&&" | "||" => {
                        self.expect_type(&TypeAnn::Bool, &lt, &l.span, "logic operand")?;
                        self.expect_type(&TypeAnn::Bool, &rt, &r.span, "logic operand")?;
                        Ok(TypeAnn::Bool)
                    }
                    _ => unreachable!(),
                }
            }
            ExprKind::Call(name, args) => self.call(name, args, e),
            ExprKind::If(cond, then, els) => {
                let ct = self.expr(cond)?;
                self.expect_type(&TypeAnn::Bool, &ct, &cond.span, "if condition")?;
                let saved = self.snapshot_moved();
                let tt = self.block(then)?;
                let then_moved = self.snapshot_moved();
                self.restore_moved(&saved);
                match els {
                    Some(els) => {
                        let et = self.block(els)?;
                        self.merge_moved(&then_moved);
                        self.expect_type(&tt, &et, &e.span, "if/else branches")?;
                        Ok(tt)
                    }
                    None => Ok(TypeAnn::Unit),
                }
            }
            ExprKind::Match(scrut, arms) => {
                let st = self.expr(scrut)?;
                self.check_exhaustive(&st, arms, e)?;
                let saved = self.snapshot_moved();
                let mut result: Option<TypeAnn> = None;
                let mut moved_union: HashSet<String> = HashSet::new();
                for arm in arms {
                    self.restore_moved(&saved);
                    self.scopes.push(HashMap::new());
                    self.bind_pattern(&arm.pattern, &st)?;
                    let bt = self.expr(&arm.body);
                    self.scopes.pop();
                    let bt = bt?;
                    moved_union.extend(self.snapshot_moved());
                    match &result {
                        None => result = Some(bt),
                        Some(prev) => self.expect_type(prev, &bt, &arm.span, "match arm")?,
                    }
                }
                self.restore_moved(&saved);
                self.merge_moved(&moved_union);
                Ok(result.unwrap_or(TypeAnn::Unit))
            }
            ExprKind::Block(b) => self.block(b),
        }
    }

    fn snapshot_moved(&self) -> HashSet<String> {
        self.scopes.iter().flat_map(|s| s.iter().filter(|(_, v)| v.moved).map(|(k, _)| k.clone())).collect()
    }
    fn restore_moved(&mut self, moved: &HashSet<String>) {
        for s in self.scopes.iter_mut() {
            for (k, v) in s.iter_mut() {
                v.moved = moved.contains(k);
            }
        }
    }
    fn merge_moved(&mut self, moved: &HashSet<String>) {
        for s in self.scopes.iter_mut() {
            for (k, v) in s.iter_mut() {
                if moved.contains(k) { v.moved = true; }
            }
        }
    }

    fn bind_pattern(&mut self, pat: &Pattern, ty: &TypeAnn) -> DResult<()> {
        match pat {
            Pattern::Wildcard | Pattern::Int(_) | Pattern::Bool(_) => Ok(()),
            Pattern::Bind(name) => {
                self.declare(name, ty.clone(), false);
                Ok(())
            }
            Pattern::Variant(vname, subs) => {
                let (_, fields) = self.ctors.get(vname).cloned().ok_or_else(|| {
                    Diag::new("E-NAME", format!("unknown variant `{}`", vname), 1, 1)
                })?;
                for (sub, fty) in subs.iter().zip(fields.iter()) {
                    self.bind_pattern(sub, fty)?;
                }
                Ok(())
            }
        }
    }

    fn check_exhaustive(&self, ty: &TypeAnn, arms: &[Arm], e: &Expr) -> DResult<()> {
        let mut covered: HashSet<String> = HashSet::new();
        let mut has_wild = false;
        for arm in arms {
            match &arm.pattern {
                Pattern::Wildcard | Pattern::Bind(_) => has_wild = true,
                Pattern::Variant(v, _) => { covered.insert(v.clone()); }
                Pattern::Bool(b) => { covered.insert(b.to_string()); }
                Pattern::Int(_) => {}
            }
        }
        if has_wild { return Ok(()); }
        let missing: Vec<String> = match ty {
            TypeAnn::Named(name) => match self.adts.get(name) {
                Some(adt) => adt.variants.iter().map(|(v, _)| v.clone()).filter(|v| !covered.contains(v)).collect(),
                None => vec![],
            },
            TypeAnn::Bool => ["true", "false"].iter().filter(|b| !covered.contains(**b)).map(|b| b.to_string()).collect(),
            _ => vec!["_".to_string()],
        };
        if missing.is_empty() {
            Ok(())
        } else {
            Err(Diag::new(
                "E-MATCH",
                format!("non-exhaustive match on {}: missing {}", ty.show(), missing.join(", ")),
                e.span.line, e.span.col,
            ).suggest(format!("add arm(s): {}", missing.iter().map(|m| format!("{} => ...", m)).collect::<Vec<_>>().join(", "))))
        }
    }

    fn call(&mut self, name: &str, args: &[Expr], e: &Expr) -> DResult<TypeAnn> {
        // constructors
        if let Some((adt, fields)) = self.ctors.get(name).cloned() {
            if args.len() != fields.len() {
                return Err(Diag::new("E-ARITY", format!("variant `{}` takes {} field(s), got {}", name, fields.len(), args.len()), e.span.line, e.span.col)
                    .suggest(format!("{}({})", name, fields.iter().map(|f| f.show()).collect::<Vec<_>>().join(", "))));
            }
            for (arg, fty) in args.iter().zip(fields.iter()) {
                let t = self.expr(arg)?;
                self.expect_type(fty, &t, &arg.span, &format!("field of `{}`", name))?;
                self.maybe_move(arg, &t);
            }
            return Ok(TypeAnn::Named(adt));
        }
        // builtins
        if let Some(effs) = builtin_effects(name) {
            self.check_effects(name, effs, e)?;
            return self.builtin_type(name, args, e);
        }
        // user functions
        let f = self.fns.get(name).cloned().ok_or_else(|| {
            let mut d = Diag::new("E-NAME", format!("unknown function `{}`", name), e.span.line, e.span.col);
            let cands: Vec<&str> = self.fns.keys().map(|k| k.as_str())
                .chain(["print", "assert", "len", "str", "push", "now"].into_iter()).collect();
            if let Some(s) = did_you_mean(name, cands.into_iter()) {
                d = d.suggest(format!("did you mean `{}`?", s));
            }
            d
        })?;
        self.check_effects(name, &f.effects.iter().map(|s| s.as_str()).collect::<Vec<_>>(), e)?;
        if args.len() != f.params.len() {
            return Err(Diag::new("E-ARITY", format!("`{}` takes {} argument(s), got {}", name, f.params.len(), args.len()), e.span.line, e.span.col)
                .suggest(format!("signature: fn {}({}) -> {}", name,
                    f.params.iter().map(|p| format!("{}: {}", p.name, p.ann.show())).collect::<Vec<_>>().join(", "),
                    f.ret.show())));
        }
        for (arg, param) in args.iter().zip(f.params.iter()) {
            let t = self.expr(arg)?;
            self.expect_type(&param.ann, &t, &arg.span, &format!("argument `{}` of `{}`", param.name, name))?;
            self.check_refinement_literal(&param.ann, arg, &format!("argument `{}` of `{}`", param.name, name))?;
            if param.by_move {
                self.maybe_move(arg, &t);
            }
        }
        Ok(f.ret.clone())
    }

    fn check_effects(&self, callee: &str, needed: &[&str], e: &Expr) -> DResult<()> {
        if self.in_test { return Ok(()); }
        for eff in needed {
            if !self.effects.iter().any(|x| x == eff) {
                return Err(Diag::new(
                    "E-EFFECT",
                    format!("`{}` needs effect `{}`, which this function does not declare", callee, eff),
                    e.span.line, e.span.col,
                ).suggest(format!("declare it: fn ... needs {{ {} }} — effects are part of the signature, like Blood's `needs`", eff)));
            }
        }
        Ok(())
    }

    fn builtin_type(&mut self, name: &str, args: &[Expr], e: &Expr) -> DResult<TypeAnn> {
        let arity = |want: usize| -> DResult<()> {
            if args.len() == want { Ok(()) } else {
                Err(Diag::new("E-ARITY", format!("`{}` takes {} argument(s), got {}", name, want, args.len()), e.span.line, e.span.col))
            }
        };
        match name {
            "print" => { arity(1)?; self.expr(&args[0])?; Ok(TypeAnn::Unit) }
            "assert" => {
                arity(1)?;
                let t = self.expr(&args[0])?;
                self.expect_type(&TypeAnn::Bool, &t, &args[0].span, "assert condition")?;
                Ok(TypeAnn::Unit)
            }
            "len" => {
                arity(1)?;
                let t = self.expr(&args[0])?;
                match t {
                    TypeAnn::List(_) | TypeAnn::Text => Ok(TypeAnn::Int),
                    other => Err(Diag::new("E-TYPE", format!("len() needs List or Text, found {}", other.show()), e.span.line, e.span.col)),
                }
            }
            "str" => { arity(1)?; self.expr(&args[0])?; Ok(TypeAnn::Text) }
            "push" => {
                arity(2)?;
                let lt = self.expr(&args[0])?;
                let et = self.expr(&args[1])?;
                match lt {
                    TypeAnn::List(inner) => {
                        self.expect_type(&inner, &et, &args[1].span, "pushed element")?;
                        Ok(TypeAnn::List(inner))
                    }
                    other => Err(Diag::new("E-TYPE", format!("push() needs a List, found {}", other.show()), e.span.line, e.span.col)),
                }
            }
            "now" => { arity(0)?; Ok(TypeAnn::Int) }
            _ => unreachable!(),
        }
    }
}

pub fn check(prog: &Program) -> DResult<()> {
    Checker::new(prog)?.check_program(prog)
}

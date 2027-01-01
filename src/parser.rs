use crate::ast::*;
use crate::diag::{DResult, Diag};
use crate::lexer::{lex, Tok, Token};

pub struct Parser {
    toks: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(src: &str) -> DResult<Self> {
        Ok(Parser { toks: lex(src)?, pos: 0 })
    }
    fn peek(&self) -> &Tok { &self.toks[self.pos.min(self.toks.len() - 1)].tok }
    fn span(&self) -> Span {
        let t = &self.toks[self.pos.min(self.toks.len() - 1)];
        Span { line: t.line, col: t.col }
    }
    fn bump(&mut self) -> Tok {
        let t = self.toks[self.pos.min(self.toks.len() - 1)].tok.clone();
        if self.pos < self.toks.len() - 1 { self.pos += 1; }
        t
    }
    fn eat(&mut self, t: &Tok) -> bool {
        if self.peek() == t { self.bump(); true } else { false }
    }
    fn expect(&mut self, t: &Tok, what: &str) -> DResult<()> {
        if self.eat(t) { Ok(()) } else {
            let s = self.span();
            Err(Diag::new("E-PARSE", format!("expected {}, found {:?}", what, self.peek()), s.line, s.col)
                .suggest(format!("insert {} here", what)))
        }
    }
    fn ident(&mut self) -> DResult<(String, Span)> {
        let s = self.span();
        match self.bump() {
            Tok::Ident(n) => Ok((n, s)),
            other => Err(Diag::new("E-PARSE", format!("expected a name, found {:?}", other), s.line, s.col)),
        }
    }

    pub fn program(&mut self) -> DResult<Program> {
        let mut p = Program::default();
        while *self.peek() != Tok::Eof {
            match self.peek() {
                Tok::Fn => p.fns.push(self.fn_decl()?),
                Tok::Type => p.adts.push(self.adt_decl()?),
                Tok::Test => p.tests.push(self.test_decl()?),
                other => {
                    let s = self.span();
                    return Err(Diag::new("E-PARSE", format!("expected `fn`, `type` or `test`, found {:?}", other), s.line, s.col)
                        .suggest("top level holds only function, type and test declarations"));
                }
            }
        }
        Ok(p)
    }

    fn type_ann(&mut self) -> DResult<TypeAnn> {
        let (name, s) = self.ident()?;
        Ok(match name.as_str() {
            "Int" => TypeAnn::Int,
            "Bool" => TypeAnn::Bool,
            "Text" => TypeAnn::Text,
            "Unit" => TypeAnn::Unit,
            "Positive" | "NonNegative" | "Percent" => TypeAnn::Refined(name),
            "List" => {
                self.expect(&Tok::LBracket, "`[`")?;
                let inner = self.type_ann()?;
                self.expect(&Tok::RBracket, "`]`")?;
                TypeAnn::List(Box::new(inner))
            }
            _ if name.chars().next().map_or(false, |c| c.is_uppercase()) => TypeAnn::Named(name),
            _ => return Err(Diag::new("E-PARSE", format!("unknown type `{}`", name), s.line, s.col)
                .suggest("types start uppercase: Int, Bool, Text, Positive, NonNegative, Percent, List[T], or your ADT name")),
        })
    }

    fn fn_decl(&mut self) -> DResult<FnDecl> {
        let span = self.span();
        self.expect(&Tok::Fn, "`fn`")?;
        let (name, _) = self.ident()?;
        self.expect(&Tok::LParen, "`(`")?;
        let mut params = Vec::new();
        if *self.peek() != Tok::RParen {
            loop {
                let pspan = self.span();
                let by_move = self.eat(&Tok::Move);
                let (pname, _) = self.ident()?;
                self.expect(&Tok::Colon, "`:`")?;
                let ann = self.type_ann()?;
                params.push(Param { name: pname, ann, by_move, span: pspan });
                if !self.eat(&Tok::Comma) { break; }
            }
        }
        self.expect(&Tok::RParen, "`)`")?;
        let ret = if self.eat(&Tok::Arrow) { self.type_ann()? } else { TypeAnn::Unit };
        let mut effects = Vec::new();
        if self.eat(&Tok::Needs) {
            self.expect(&Tok::LBrace, "`{`")?;
            loop {
                let (e, _) = self.ident()?;
                effects.push(e);
                if !self.eat(&Tok::Comma) { break; }
            }
            self.expect(&Tok::RBrace, "`}`")?;
        }
        let body = self.block()?;
        Ok(FnDecl { name, params, ret, effects, body, span })
    }

    fn adt_decl(&mut self) -> DResult<AdtDecl> {
        let span = self.span();
        self.expect(&Tok::Type, "`type`")?;
        let (name, _) = self.ident()?;
        self.expect(&Tok::Eq, "`=`")?;
        let mut variants = Vec::new();
        loop {
            let (vname, _) = self.ident()?;
            let mut fields = Vec::new();
            if self.eat(&Tok::LParen) {
                loop {
                    fields.push(self.type_ann()?);
                    if !self.eat(&Tok::Comma) { break; }
                }
                self.expect(&Tok::RParen, "`)`")?;
            }
            variants.push((vname, fields));
            if !self.eat(&Tok::Pipe) { break; }
        }
        Ok(AdtDecl { name, variants, span })
    }

    fn test_decl(&mut self) -> DResult<TestDecl> {
        let span = self.span();
        self.expect(&Tok::Test, "`test`")?;
        let name = match self.bump() {
            Tok::Text(parts) => parts.iter().map(|p| match p {
                crate::lexer::TextPart::Lit(s) => s.clone(),
                crate::lexer::TextPart::Interp(s) => format!("${{{}}}", s),
            }).collect::<String>(),
            other => return Err(Diag::new("E-PARSE", format!("expected test name text, found {:?}", other), span.line, span.col)),
        };
        let body = self.block()?;
        Ok(TestDecl { name, body, span })
    }

    fn block(&mut self) -> DResult<Block> {
        self.expect(&Tok::LBrace, "`{`")?;
        let b = self.block_inner()?;
        self.expect(&Tok::RBrace, "`}`")?;
        Ok(b)
    }

    fn block_inner(&mut self) -> DResult<Block> {
        let mut stmts = Vec::new();
        loop {
            match self.peek() {
                Tok::RBrace | Tok::Eof => return Ok(Block { stmts, tail: None }),
                Tok::Let => {
                    let span = self.span();
                    self.bump();
                    let mutable = self.eat(&Tok::Mut);
                    let (name, _) = self.ident()?;
                    let ann = if self.eat(&Tok::Colon) { Some(self.type_ann()?) } else { None };
                    self.expect(&Tok::Eq, "`=`")?;
                    let expr = self.expr()?;
                    self.eat(&Tok::Semi);
                    stmts.push(Stmt { kind: StmtKind::Let { name, mutable, ann, expr }, span });
                }
                Tok::While => {
                    let span = self.span();
                    self.bump();
                    let cond = self.expr()?;
                    let body = self.block()?;
                    stmts.push(Stmt { kind: StmtKind::While { cond, body }, span });
                }
                Tok::Return => {
                    let span = self.span();
                    self.bump();
                    let expr = if matches!(self.peek(), Tok::RBrace | Tok::Semi) { None } else { Some(self.expr()?) };
                    self.eat(&Tok::Semi);
                    stmts.push(Stmt { kind: StmtKind::Return(expr), span });
                }
                _ => {
                    // assignment lookahead: Ident =
                    let save = self.pos;
                    if let Tok::Ident(name) = self.peek().clone() {
                        if self.toks.get(self.pos + 1).map(|t| &t.tok) == Some(&Tok::Eq) {
                            let span = self.span();
                            self.bump(); self.bump();
                            let expr = self.expr()?;
                            self.eat(&Tok::Semi);
                            stmts.push(Stmt { kind: StmtKind::Assign { name, expr }, span });
                            continue;
                        }
                    }
                    let _ = save;
                    let span = self.span();
                    let e = self.expr()?;
                    if *self.peek() == Tok::RBrace {
                        return Ok(Block { stmts, tail: Some(Box::new(e)) });
                    }
                    self.eat(&Tok::Semi);
                    stmts.push(Stmt { kind: StmtKind::ExprStmt(e), span });
                }
            }
        }
    }

    pub fn expr(&mut self) -> DResult<Expr> { self.or_expr() }

    fn binary(&mut self, next: fn(&mut Self) -> DResult<Expr>, ops: &[(&Tok, &str)]) -> DResult<Expr> {
        let mut lhs = next(self)?;
        loop {
            let found = ops.iter().find(|(t, _)| *t == self.peek()).map(|(_, s)| *s);
            match found {
                Some(op) => {
                    let span = self.span();
                    self.bump();
                    let rhs = next(self)?;
                    lhs = Expr { kind: ExprKind::Binary(Box::new(lhs), op.to_string(), Box::new(rhs)), span };
                }
                None => return Ok(lhs),
            }
        }
    }
    fn or_expr(&mut self) -> DResult<Expr> { self.binary(Self::and_expr, &[(&Tok::OrOr, "||")]) }
    fn and_expr(&mut self) -> DResult<Expr> { self.binary(Self::eq_expr, &[(&Tok::AndAnd, "&&")]) }
    fn eq_expr(&mut self) -> DResult<Expr> { self.binary(Self::cmp_expr, &[(&Tok::EqEq, "=="), (&Tok::NotEq, "!=")]) }
    fn cmp_expr(&mut self) -> DResult<Expr> {
        self.binary(Self::add_expr, &[(&Tok::Lt, "<"), (&Tok::LtEq, "<="), (&Tok::Gt, ">"), (&Tok::GtEq, ">=")])
    }
    fn add_expr(&mut self) -> DResult<Expr> { self.binary(Self::mul_expr, &[(&Tok::Plus, "+"), (&Tok::Minus, "-")]) }
    fn mul_expr(&mut self) -> DResult<Expr> {
        self.binary(Self::unary_expr, &[(&Tok::Star, "*"), (&Tok::Slash, "/"), (&Tok::Percent, "%")])
    }
    fn unary_expr(&mut self) -> DResult<Expr> {
        let span = self.span();
        match self.peek() {
            Tok::Minus => { self.bump(); Ok(Expr { kind: ExprKind::Unary("-".into(), Box::new(self.unary_expr()?)), span }) }
            Tok::Bang => { self.bump(); Ok(Expr { kind: ExprKind::Unary("!".into(), Box::new(self.unary_expr()?)), span }) }
            Tok::Clone => { self.bump(); Ok(Expr { kind: ExprKind::Unary("clone".into(), Box::new(self.unary_expr()?)), span }) }
            _ => self.postfix_expr(),
        }
    }
    fn postfix_expr(&mut self) -> DResult<Expr> {
        let mut e = self.primary()?;
        while *self.peek() == Tok::LBracket {
            let span = self.span();
            self.bump();
            let idx = self.expr()?;
            self.expect(&Tok::RBracket, "`]`")?;
            e = Expr { kind: ExprKind::Index(Box::new(e), Box::new(idx)), span };
        }
        Ok(e)
    }

    fn pattern(&mut self) -> DResult<Pattern> {
        let span = self.span();
        match self.bump() {
            Tok::Int(v) => Ok(Pattern::Int(v)),
            Tok::Minus => match self.bump() {
                Tok::Int(v) => Ok(Pattern::Int(-v)),
                other => Err(Diag::new("E-PARSE", format!("expected integer pattern, found {:?}", other), span.line, span.col)),
            },
            Tok::True => Ok(Pattern::Bool(true)),
            Tok::False => Ok(Pattern::Bool(false)),
            Tok::Ident(name) => {
                if name == "_" {
                    Ok(Pattern::Wildcard)
                } else if name.chars().next().map_or(false, |c| c.is_uppercase()) {
                    let mut subs = Vec::new();
                    if self.eat(&Tok::LParen) {
                        loop {
                            subs.push(self.pattern()?);
                            if !self.eat(&Tok::Comma) { break; }
                        }
                        self.expect(&Tok::RParen, "`)`")?;
                    }
                    Ok(Pattern::Variant(name, subs))
                } else {
                    Ok(Pattern::Bind(name))
                }
            }
            other => Err(Diag::new("E-PARSE", format!("expected a pattern, found {:?}", other), span.line, span.col)),
        }
    }

    fn primary(&mut self) -> DResult<Expr> {
        let span = self.span();
        match self.bump() {
            Tok::Int(v) => Ok(Expr { kind: ExprKind::Int(v), span }),
            Tok::True => Ok(Expr { kind: ExprKind::Bool(true), span }),
            Tok::False => Ok(Expr { kind: ExprKind::Bool(false), span }),
            Tok::Text(parts) => Ok(Expr { kind: ExprKind::Text(parts), span }),
            Tok::LParen => {
                let e = self.expr()?;
                self.expect(&Tok::RParen, "`)`")?;
                Ok(e)
            }
            Tok::LBracket => {
                let mut items = Vec::new();
                if *self.peek() != Tok::RBracket {
                    loop {
                        items.push(self.expr()?);
                        if !self.eat(&Tok::Comma) { break; }
                    }
                }
                self.expect(&Tok::RBracket, "`]`")?;
                Ok(Expr { kind: ExprKind::ListLit(items), span })
            }
            Tok::LBrace => {
                self.pos -= 1;
                let b = self.block()?;
                Ok(Expr { kind: ExprKind::Block(b), span })
            }
            Tok::If => {
                let cond = self.expr()?;
                let then = self.block()?;
                let els = if self.eat(&Tok::Else) {
                    if *self.peek() == Tok::If {
                        // else-if chains as a block holding the if expression
                        let inner = self.primary()?;
                        Some(Block { stmts: vec![], tail: Some(Box::new(inner)) })
                    } else {
                        Some(self.block()?)
                    }
                } else { None };
                Ok(Expr { kind: ExprKind::If(Box::new(cond), then, els), span })
            }
            Tok::Match => {
                let scrut = self.expr()?;
                self.expect(&Tok::LBrace, "`{`")?;
                let mut arms = Vec::new();
                while *self.peek() != Tok::RBrace {
                    let aspan = self.span();
                    let pattern = self.pattern()?;
                    self.expect(&Tok::FatArrow, "`=>`")?;
                    let body = self.expr()?;
                    self.eat(&Tok::Comma);
                    arms.push(Arm { pattern, body, span: aspan });
                }
                self.expect(&Tok::RBrace, "`}`")?;
                Ok(Expr { kind: ExprKind::Match(Box::new(scrut), arms), span })
            }
            Tok::Ident(name) => {
                if self.eat(&Tok::LParen) {
                    let mut args = Vec::new();
                    if *self.peek() != Tok::RParen {
                        loop {
                            args.push(self.expr()?);
                            if !self.eat(&Tok::Comma) { break; }
                        }
                    }
                    self.expect(&Tok::RParen, "`)`")?;
                    Ok(Expr { kind: ExprKind::Call(name, args), span })
                } else {
                    Ok(Expr { kind: ExprKind::Var(name), span })
                }
            }
            other => Err(Diag::new("E-PARSE", format!("expected an expression, found {:?}", other), span.line, span.col)),
        }
    }

    /// REPL entry: parse one statement-or-expression chunk.
    pub fn repl_chunk(&mut self) -> DResult<Block> {
        let mut b = self.block_inner()?;
        // a lone expression statement is the REPL value to print
        if b.tail.is_none() {
            if let Some(Stmt { kind: StmtKind::ExprStmt(e), .. }) = b.stmts.last().cloned() {
                b.stmts.pop();
                b.tail = Some(Box::new(e));
            }
        }
        Ok(b)
    }
}

pub fn parse(src: &str) -> DResult<Program> {
    Parser::new(src)?.program()
}

pub fn parse_expr_src(src: &str) -> DResult<Expr> {
    let mut p = Parser::new(src)?;
    p.expr()
}

use crate::lexer::TextPart;

#[derive(Debug, Clone, PartialEq)]
pub enum TypeAnn {
    Int,
    Bool,
    Text,
    Unit,
    Named(String),          // ADT name
    Refined(String),        // Positive | NonNegative | Percent (base Int)
    List(Box<TypeAnn>),
    Unknown,                // inferred let bindings
}

impl TypeAnn {
    pub fn show(&self) -> String {
        match self {
            TypeAnn::Int => "Int".into(),
            TypeAnn::Bool => "Bool".into(),
            TypeAnn::Text => "Text".into(),
            TypeAnn::Unit => "Unit".into(),
            TypeAnn::Named(n) => n.clone(),
            TypeAnn::Refined(n) => n.clone(),
            TypeAnn::List(t) => format!("List[{}]", t.show()),
            TypeAnn::Unknown => "?".into(),
        }
    }
    pub fn is_copy(&self) -> bool {
        matches!(self, TypeAnn::Int | TypeAnn::Bool | TypeAnn::Unit | TypeAnn::Refined(_) | TypeAnn::Unknown)
    }
    /// Refinement predicate for built-in refined Int types.
    pub fn refinement_ok(name: &str, v: i64) -> Option<bool> {
        match name {
            "Positive" => Some(v > 0),
            "NonNegative" => Some(v >= 0),
            "Percent" => Some((0..=100).contains(&v)),
            _ => None,
        }
    }
    pub fn refinement_desc(name: &str) -> &'static str {
        match name {
            "Positive" => "must be > 0",
            "NonNegative" => "must be >= 0",
            "Percent" => "must be between 0 and 100",
            _ => "",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Span {
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    Int(i64),
    Bool(bool),
    Text(Vec<TextPart>),
    Var(String),
    ListLit(Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    Unary(String, Box<Expr>),        // - ! clone
    Binary(Box<Expr>, String, Box<Expr>),
    Call(String, Vec<Expr>),
    If(Box<Expr>, Block, Option<Block>),
    Match(Box<Expr>, Vec<Arm>),
    Block(Block),
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Arm {
    pub pattern: Pattern,
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum Pattern {
    Wildcard,
    Bind(String),
    Int(i64),
    Bool(bool),
    Variant(String, Vec<Pattern>),
}

#[derive(Debug, Clone)]
pub enum StmtKind {
    Let { name: String, mutable: bool, ann: Option<TypeAnn>, expr: Expr },
    Assign { name: String, expr: Expr },
    While { cond: Expr, body: Block },
    Return(Option<Expr>),
    ExprStmt(Expr),
}

#[derive(Debug, Clone)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub ann: TypeAnn,
    pub by_move: bool,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct FnDecl {
    pub name: String,
    pub params: Vec<Param>,
    pub ret: TypeAnn,
    pub effects: Vec<String>,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct AdtDecl {
    pub name: String,
    pub variants: Vec<(String, Vec<TypeAnn>)>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct TestDecl {
    pub name: String,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, Default)]
pub struct Program {
    pub fns: Vec<FnDecl>,
    pub adts: Vec<AdtDecl>,
    pub tests: Vec<TestDecl>,
}

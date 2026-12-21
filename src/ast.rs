use crate::span::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub stmts: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    Bind {
        mutable: bool,
        name: String,
        value: Expr,
    },
    Assign {
        target: AssignTarget,
        op: AssignOp,
        value: Expr,
    },
    ChoreDef {
        name: String,
        params: Vec<String>,
        body: Vec<Stmt>,
    },
    Say {
        polite: bool,
        loud: bool,
        expr: Expr,
    },
    Here(Option<Expr>),
    Bail(Option<Expr>),
    Cram {
        polite: bool,
    },
    Later {
        body: Vec<Stmt>,
    },
    Someday {
        body: Vec<Stmt>,
    },
    Bribe(Expr),
    Scroll(Expr),
    Whatever,
    If {
        branches: Vec<(Expr, Vec<Stmt>)>,
        fallback: Option<Vec<Stmt>>,
    },
    Drag {
        var: String,
        iter: Expr,
        body: Vec<Stmt>,
    },
    NagUntil {
        cond: Expr,
        body: Vec<Stmt>,
    },
    Ragequit,
    ZoneOut,
    TryMe {
        try_body: Vec<Stmt>,
        blame_var: String,
        blame_body: Vec<Stmt>,
    },
    Dramatic(Expr),
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub enum AssignTarget {
    Var(String),
    Index { object: Expr, index: Expr },
    Field { object: Expr, field: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Set,
    AddAssign,
    SubAssign,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Number(f64),
    Text(String),
    Bool(bool),
    Ghosted,
    Var(String),
    List(Vec<Expr>),
    Vibe(Vec<(String, Expr)>),
    AnonChore {
        params: Vec<String>,
        body: Vec<Stmt>,
    },
    Nag {
        polite: bool,
        expr: Box<Expr>,
    },
    Snooze(Box<Expr>),
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    Index {
        object: Box<Expr>,
        index: Box<Expr>,
    },
    Field {
        object: Box<Expr>,
        field: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Range,
    RangeInclusive,
    Eq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    And,
    Or,
}

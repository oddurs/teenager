use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

use serde::Serialize;

use crate::ast::{Expr, Stmt};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mood {
    Unbothered,
    EyeRolling,
    Salty,
    FullMeltdown,
    LockedDoor,
}

impl Mood {
    pub fn from_patience(patience: i32) -> Self {
        match patience {
            80.. => Self::Unbothered,
            50..=79 => Self::EyeRolling,
            20..=49 => Self::Salty,
            1..=19 => Self::FullMeltdown,
            _ => Self::LockedDoor,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Unbothered => "unbothered",
            Self::EyeRolling => "eye-rolling",
            Self::Salty => "salty",
            Self::FullMeltdown => "full meltdown",
            Self::LockedDoor => "locked door",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChoreKind {
    Binding,
    Snooze,
    LaterBlock,
    SomedayBlock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChoreState {
    OnTheFloor,
    Forced,
    CrammedAtCurfew,
    Ghosted,
}

impl ChoreState {
    pub fn label(self) -> &'static str {
        match self {
            Self::OnTheFloor => "on the floor",
            Self::Forced => "forced",
            Self::CrammedAtCurfew => "crammed at 11:59 PM",
            Self::Ghosted => "ghosted",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FloorRecord {
    pub id: usize,
    pub label: String,
    pub kind: ChoreKind,
    pub line: usize,
    pub excuse: String,
    pub state: ChoreState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BacktalkEntry {
    pub step: usize,
    pub mood: Mood,
    pub patience: i32,
    pub message: String,
}

pub type Env = Rc<RefCell<EnvFrame>>;

#[derive(Debug, Default)]
pub struct EnvFrame {
    pub parent: Option<Env>,
    pub bindings: BTreeMap<String, Binding>,
}

impl EnvFrame {
    pub fn root() -> Env {
        Rc::new(RefCell::new(Self {
            parent: None,
            bindings: BTreeMap::new(),
        }))
    }

    pub fn child(parent: &Env) -> Env {
        Rc::new(RefCell::new(Self {
            parent: Some(Rc::clone(parent)),
            bindings: BTreeMap::new(),
        }))
    }
}

#[derive(Debug, Clone)]
pub struct Binding {
    pub mutable: bool,
    pub cell: LazyCell,
}

pub type LazyCell = Rc<RefCell<CellState>>;

#[derive(Debug, Clone)]
pub enum CellState {
    Pending {
        expr: Expr,
        env: Env,
        chore_id: Option<usize>,
        depth: usize,
        evaluating: bool,
    },
    Ready(Value),
}

#[derive(Debug, Clone)]
pub struct UserChore {
    pub id: usize,
    pub name: String,
    pub params: Vec<String>,
    pub body: Vec<Stmt>,
    pub env: Env,
}

#[derive(Debug, Clone)]
pub enum Value {
    Number(f64),
    Text(String),
    Bool(bool),
    Ghosted,
    List(Rc<RefCell<Vec<Value>>>),
    Vibe(Rc<RefCell<BTreeMap<String, Value>>>),
    Chore(Rc<UserChore>),
    Builtin(&'static str),
    Snoozed(LazyCell),
}

impl Value {
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Number(_) => "number",
            Self::Text(_) => "text",
            Self::Bool(_) => "vibecheck",
            Self::Ghosted => "ghosted",
            Self::List(_) => "list",
            Self::Vibe(_) => "vibe",
            Self::Chore(_) | Self::Builtin(_) => "chore",
            Self::Snoozed(_) => "snoozed",
        }
    }

    pub fn is_truthy(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Ghosted => false,
            Self::Number(n) => *n != 0.0 && !n.is_nan(),
            Self::Text(s) => !s.is_empty(),
            Self::List(items) => !items.borrow().is_empty(),
            Self::Vibe(map) => !map.borrow().is_empty(),
            Self::Chore(_) | Self::Builtin(_) | Self::Snoozed(_) => true,
        }
    }

    pub fn cache_key(&self) -> Option<CacheAtom> {
        match self {
            Self::Number(n) => Some(CacheAtom::Number(n.to_bits())),
            Self::Text(s) => Some(CacheAtom::Text(s.clone())),
            Self::Bool(b) => Some(CacheAtom::Bool(*b)),
            Self::Ghosted => Some(CacheAtom::Ghosted),
            _ => None,
        }
    }

    pub fn structural_eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a == b,
            (Self::Text(a), Self::Text(b)) => a == b,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Ghosted, Self::Ghosted) => true,
            (Self::List(a), Self::List(b)) => {
                let a_ref = a.borrow();
                let b_ref = b.borrow();
                a_ref.len() == b_ref.len()
                    && a_ref
                        .iter()
                        .zip(b_ref.iter())
                        .all(|(x, y)| x.structural_eq(y))
            }
            (Self::Vibe(a), Self::Vibe(b)) => {
                let a_ref = a.borrow();
                let b_ref = b.borrow();
                a_ref.len() == b_ref.len()
                    && a_ref
                        .iter()
                        .all(|(k, v)| b_ref.get(k).is_some_and(|ov| v.structural_eq(ov)))
            }
            (Self::Chore(a), Self::Chore(b)) => a.id == b.id,
            (Self::Builtin(a), Self::Builtin(b)) => a == b,
            _ => false,
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    write!(f, "{}", *n as i64)
                } else {
                    write!(f, "{n}")
                }
            }
            Self::Text(s) => write!(f, "{s}"),
            Self::Bool(true) => write!(f, "fr"),
            Self::Bool(false) => write!(f, "cap"),
            Self::Ghosted => write!(f, "ghosted"),
            Self::List(items) => {
                write!(f, "[")?;
                for (idx, item) in items.borrow().iter().enumerate() {
                    if idx > 0 {
                        write!(f, ", ")?;
                    }
                    format_quoted(item, f)?;
                }
                write!(f, "]")
            }
            Self::Vibe(entries) => {
                write!(f, "@{{")?;
                for (idx, (k, v)) in entries.borrow().iter().enumerate() {
                    if idx > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{k}: ")?;
                    format_quoted(v, f)?;
                }
                write!(f, "}}")
            }
            Self::Chore(c) => write!(f, "<chore {}>", c.name),
            Self::Builtin(name) => write!(f, "<builtin {name}>"),
            Self::Snoozed(_) => write!(f, "<snoozed chore>"),
        }
    }
}

fn format_quoted(val: &Value, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match val {
        Value::Text(s) => write!(f, "{s:?}"),
        other => write!(f, "{other}"),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CacheAtom {
    Number(u64),
    Text(String),
    Bool(bool),
    Ghosted,
}

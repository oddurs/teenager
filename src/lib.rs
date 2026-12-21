pub mod ast;
pub mod error;
pub mod examples;
pub mod lexer;
pub mod parser;
pub mod runtime;
pub mod span;
pub mod studio;
pub mod token;
pub mod value;

pub use error::TeenagerError;
pub use parser::parse_program;
pub use runtime::{InspectOutcome, Interpreter, RunConfig, RunReport, inspect_source, run_source};
pub use value::{BacktalkEntry, ChoreKind, ChoreState, FloorRecord, Mood, Value};

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

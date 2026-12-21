use serde::Serialize;
use thiserror::Error;

use crate::span::{Span, render_snippet};

#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TeenagerError {
    #[error("boomer syntax at line {}, col {}: {message} ({suggestion})", span.line, span.col)]
    BoomerSyntax {
        span: Span,
        found: String,
        message: String,
        suggestion: String,
    },

    #[error("syntax headache at line {}, col {}: {message}", span.line, span.col)]
    Syntax {
        span: Span,
        message: String,
        snark: String,
    },

    #[error("attitude problem at line {}, col {}: {message}", span.line, span.col)]
    Runtime {
        span: Span,
        message: String,
        snark: String,
    },

    #[error("DOOR SLAMMED at line {}, col {}: {snark}", span.line, span.col)]
    DoorSlammed {
        span: Span,
        chores_forced: usize,
        snark: String,
    },

    #[error("full drama at line {}, col {}: {excuse}", span.line, span.col)]
    Drama { span: Span, excuse: String },
}

impl TeenagerError {
    pub fn span(&self) -> Span {
        match self {
            Self::BoomerSyntax { span, .. }
            | Self::Syntax { span, .. }
            | Self::Runtime { span, .. }
            | Self::DoorSlammed { span, .. }
            | Self::Drama { span, .. } => *span,
        }
    }

    pub fn format_diagnostic(&self, source_name: &str, source: &str) -> String {
        let span = self.span();
        let snippet = render_snippet(source, span);
        let loc = if span.line > 0 {
            format!("{source_name}:{}:{}", span.line, span.col)
        } else {
            source_name.to_string()
        };

        let (headline, note) = match self {
            Self::BoomerSyntax {
                message,
                suggestion,
                ..
            } => (
                format!("boomer alert: {message}"),
                format!("try speaking my language: {suggestion}"),
            ),
            Self::Syntax { message, snark, .. } => {
                (format!("syntax headache: {message}"), snark.clone())
            }
            Self::Runtime { message, snark, .. } => {
                (format!("not doing that: {message}"), snark.clone())
            }
            Self::DoorSlammed {
                chores_forced,
                snark,
                ..
            } => (
                format!("*SLAMS BEDROOM DOOR* (after {chores_forced} demands)"),
                format!(
                    "{snark}\nhint: try `bribe \"iced matcha\"`, `scroll 10`, or at least say `please`."
                ),
            ),
            Self::Drama { excuse, .. } => (
                format!("unhandled drama: {excuse}"),
                "wrap risky chores in `try_me { ... } blame reason { ... }` if you care."
                    .to_string(),
            ),
        };

        if snippet.is_empty() {
            format!("{headline}\n --> {loc}\n = {note}")
        } else {
            format!("{headline}\n --> {loc}\n{snippet}\n = {note}")
        }
    }
}

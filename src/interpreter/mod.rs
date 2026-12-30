use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use fancy_regex::RegexBuilder;

use crate::ast::{
    Block, Expr, ExprKind, ForGenerator, ForSource, FunctionBody, FunctionDecl, MatchCase, NodeId,
    Parameter, Pattern, PatternKind, Program, Stmt, StmtKind, StringPart, TypeDecl,
};
use crate::environment::{Binding, Environment, EnvironmentRef};
use crate::value::{Callable, JerimumObject, ObjectValue, Value};
use crate::{
    ControlAction, DataType, Diagnostic, DiagnosticKind, ExecutionEvent, ExecutionOptions,
    InputPrompt, JerimumRequest, JerimumValue, PauseReason, RuntimeIo, SourceSpan, TypeInfo,
    ValueType, VariableSnapshot, check, parse_with_options,
};

mod bigint;
mod execution;
mod expressions;
mod formatting;
mod jerimum;
mod operators;
mod state;
mod text;

#[cfg(test)]
mod tests;

use bigint::*;
use formatting::*;
use jerimum::*;
use state::{Flow, Interpreter, JerimumDrawCommand, JerimumDrawItem, RuntimeResult, TailOutcome};
pub use state::{execute, execute_with_options};
use text::*;

/// The type and shape requested by a native input function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorInputKind {
    Scalar(DataType),
    List(DataType),
}

/// Returns the same input type used by execution.
pub fn editor_input_kind(name: &str) -> Option<EditorInputKind> {
    input_data_type(name)
        .map(EditorInputKind::Scalar)
        .or_else(|| input_list_data_type(name).map(EditorInputKind::List))
}

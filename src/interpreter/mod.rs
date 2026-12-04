use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use fancy_regex::RegexBuilder;

use crate::ast::{
    Block, Expr, ExprKind, ForGenerator, ForSource, FunctionBody, FunctionDecl, MatchCase, NodeId,
    Parameter, Pattern, PatternKind, Program, Stmt, StmtKind, StringPart, TypeDecl,
};
use crate::bigint;
use crate::environment::{Binding, Environment, EnvironmentRef};
use crate::jerimum;
use crate::value::{Callable, JerimumObject, ObjectValue, Value};
use crate::{
    ControlAction, DataType, Diagnostic, DiagnosticKind, ExecutionEvent, ExecutionOptions,
    InputPrompt, JerimumRequest, JerimumValue, PauseReason, RuntimeIo, SourceSpan, TypeInfo,
    ValueType, VariableSnapshot, check, parse_with_options,
};

include!("state.rs");
include!("execution.rs");
include!("expressions.rs");
include!("operators.rs");
include!("jerimum/runtime.rs");
include!("jerimum/values.rs");
include!("text.rs");
include!("bigint.rs");
include!("formatting.rs");
include!("tests.rs");

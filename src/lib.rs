#![doc = include_str!("../README.md")]

pub mod ast;
mod bigint;
mod call_arguments;
mod condition_analysis;
mod diagnostic_context;
mod editor_analysis;
mod editor_expression;
mod editor_identifiers;
mod editor_imports;
mod editor_regions;
mod editor_tokens;
mod environment;
mod interpreter;
mod jerimum;
mod language_info;
mod lexer;
mod parser;
mod source;
mod statement_range;
mod type_checker;
pub mod types;
mod value;

pub use call_arguments::call_arguments;
pub use condition_analysis::{ConstantCondition, constant_conditions};
pub use diagnostic_context::{
    EditorDiagnosticContext, editor_diagnostic_context, editor_output_command,
};
pub use editor_analysis::{
    EditorCall, EditorConstruct, EditorDimension, EditorLineAnalysis, EditorSymbol,
    editor_graphics_receiver_at_line, editor_jerimum_imported, editor_line,
    editor_missing_jerimum_import,
};
pub use editor_expression::{EditorExpression, editor_expression};
pub use editor_identifiers::editor_identifiers;
pub use editor_imports::{EditorImportContext, editor_import_context, editor_jerimum_members};
pub use editor_regions::{
    SourceRegion, SourceRegionKind, editor_regions, editor_unterminated_comment_on_line,
};
pub use editor_tokens::{EditorToken, EditorTokenKind, editor_tokens};
pub use interpreter::{EditorInputKind, editor_input_kind, execute, execute_with_options};
pub use language_info::{
    ASSIGNMENT_OPERATOR, BUILTINS, COMPLETION_KEYWORDS, GRAPHICS_METHODS, LANGUAGE_KEYWORDS,
    LIBRARIES, editor_output_line_break, jerimum_members,
};
pub use lexer::{Token, TokenKind, lex};
pub use parser::{complete_debug_prefix, parse, parse_with_options};
pub use source::{
    ControlAction, DataType, Diagnostic, DiagnosticKind, ExecutionEvent, ExecutionOptions,
    InputPrompt, JerimumRequest, JerimumValue, PauseReason, RuntimeIo, SourceLocation, SourceSpan,
    VariableSnapshot,
};
pub use statement_range::statement_range;
pub use type_checker::check;
pub use types::{ClassInfo, FieldInfo, FunctionSignature, TypeInfo, ValueType};

use super::*;

pub(super) type RuntimeResult<T> = Result<T, Vec<Diagnostic>>;

pub(super) enum Flow {
    Next(Value),
    Return(Value),
}

pub(super) enum TailOutcome {
    Value(Value),
    Call(Vec<Value>, SourceSpan),
}

#[derive(Clone)]
pub(super) struct JerimumDrawCommand {
    pub(super) color: Option<Value>,
    pub(super) function: String,
    pub(super) arguments: Vec<JerimumValue>,
}

#[derive(Clone)]
pub(super) enum JerimumDrawItem {
    Command(JerimumDrawCommand),
    Callback(Value),
}

pub(super) struct Interpreter<'a> {
    pub(super) io: &'a mut dyn RuntimeIo,
    pub(super) options: ExecutionOptions,
    pub(super) environment: EnvironmentRef,
    pub(super) classes: HashMap<String, TypeDecl>,
    pub(super) class_environments: HashMap<String, EnvironmentRef>,
    pub(super) steps: u64,
    pub(super) allocated_elements: usize,
    pub(super) allocated_collection_bytes: usize,
    pub(super) pending_input_tokens: VecDeque<String>,
    pub(super) output_bytes: usize,
    pub(super) waited: Duration,
    pub(super) call_depth: usize,
    pub(super) eof: bool,
    pub(super) debugging: bool,
    pub(super) stepping: bool,
    pub(super) pause_reason: PauseReason,
    pub(super) pending_return: Option<Value>,
    pub(super) placeholder_values: Vec<Vec<Value>>,
    pub(super) placeholder_indexes: Vec<usize>,
    pub(super) random_state: u64,
    pub(super) type_info: TypeInfo,
    pub(super) jerimum_enabled: bool,
    pub(super) jerimum_started: std::time::Instant,
    pub(super) jerimum_game_title: String,
    pub(super) jerimum_game_width: i32,
    pub(super) jerimum_game_height: i32,
    pub(super) jerimum_game_fps: i32,
    pub(super) jerimum_next_screen_id: u64,
    pub(super) jerimum_drawings: BTreeMap<i32, Vec<JerimumDrawItem>>,
    pub(super) jerimum_image_cache: HashMap<String, Value>,
}

pub fn execute(source: &str, io: &mut dyn RuntimeIo) -> RuntimeResult<()> {
    execute_with_options(source, io, ExecutionOptions::default())
}

pub fn execute_with_options(
    source: &str,
    io: &mut dyn RuntimeIo,
    options: ExecutionOptions,
) -> RuntimeResult<()> {
    let program = parse_with_options(source, options)?;
    let type_info = check(&program)?;
    Interpreter::new(io, options, &program, type_info).execute_program(&program)
}

type RuntimeResult<T> = Result<T, Vec<Diagnostic>>;

enum Flow {
    Next(Value),
    Return(Value),
}

enum TailOutcome {
    Value(Value),
    Call(Vec<Value>, SourceSpan),
}

#[derive(Clone)]
struct JerimumDrawCommand {
    color: Option<Value>,
    function: String,
    arguments: Vec<JerimumValue>,
}

#[derive(Clone)]
enum JerimumDrawItem {
    Command(JerimumDrawCommand),
    Callback(Value),
}

struct Interpreter<'a> {
    io: &'a mut dyn RuntimeIo,
    options: ExecutionOptions,
    environment: EnvironmentRef,
    classes: HashMap<String, TypeDecl>,
    class_environments: HashMap<String, EnvironmentRef>,
    steps: u64,
    allocated_elements: usize,
    allocated_collection_bytes: usize,
    pending_input_tokens: VecDeque<String>,
    output_bytes: usize,
    waited: Duration,
    call_depth: usize,
    eof: bool,
    debugging: bool,
    stepping: bool,
    pause_reason: PauseReason,
    pending_return: Option<Value>,
    placeholder_values: Vec<Vec<Value>>,
    placeholder_indexes: Vec<usize>,
    random_state: u64,
    type_info: TypeInfo,
    jerimum_enabled: bool,
    jerimum_started: std::time::Instant,
    jerimum_game_title: String,
    jerimum_game_width: i32,
    jerimum_game_height: i32,
    jerimum_game_fps: i32,
    jerimum_next_screen_id: u64,
    jerimum_drawings: BTreeMap<i32, Vec<JerimumDrawItem>>,
    jerimum_image_cache: HashMap<String, Value>,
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

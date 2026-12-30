use potoo_potigol_interpreter::editor_output_line_break;

#[test]
fn output_commands_report_native_line_break_behavior() {
    assert_eq!(editor_output_line_break("escreva"), Some(true));
    assert_eq!(editor_output_line_break("imprima"), Some(false));
    assert_eq!(editor_output_line_break("unknown"), None);
}

#[test]
fn input_commands_report_native_types_and_shape() {
    use potoo_potigol_interpreter::{DataType, EditorInputKind, editor_input_kind};
    assert_eq!(
        editor_input_kind("leia_inteiro"),
        Some(EditorInputKind::Scalar(DataType::Integer))
    );
    assert_eq!(
        editor_input_kind("leia_número"),
        Some(EditorInputKind::Scalar(DataType::Real))
    );
    assert_eq!(
        editor_input_kind("leia_inteiros"),
        Some(EditorInputKind::List(DataType::Integer))
    );
    assert_eq!(editor_input_kind("unknown"), None);
}

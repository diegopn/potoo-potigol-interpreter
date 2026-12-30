/// Libraries supported by the interpreter.
pub const LIBRARIES: &[&str] = &["jerimum"];

/// Canonical assignment operator used in editor explanations.
pub const ASSIGNMENT_OPERATOR: &str = ":=";

/// Potigol keywords recognized by the parser.
pub const LANGUAGE_KEYWORDS: &[&str] = &[
    "abstrato",
    "até",
    "ate",
    "caso",
    "de",
    "def",
    "div",
    "e",
    "em",
    "enquanto",
    "então",
    "entao",
    "escolha",
    "escreva",
    "faca",
    "faça",
    "falso",
    "fim",
    "formato",
    "gere",
    "imprima",
    "mod",
    "nao",
    "não",
    "ou",
    "para",
    "passo",
    "retorne",
    "se",
    "senao",
    "senaose",
    "senão",
    "senãose",
    "tipo",
    "isto",
    "use",
    "val",
    "var",
    "verdadeiro",
];

pub const COMPLETION_KEYWORDS: &[&str] = &[
    "def", "Nada", "Inteiro", "Real", "Texto", "Lógico", "Logico", "Lista", "Matriz", "Cubo",
    "faça", "até", "senãose", "abstrato",
];

pub const BUILTINS: &[&str] = &[
    "escreva",
    "imprima",
    "leia_texto",
    "leia_inteiro",
    "leia_real",
    "leia_logico",
    "leia_caractere",
    "abs",
    "sqrt",
    "sen",
    "cos",
    "tan",
    "tg",
    "arcsen",
    "arccos",
    "arctg",
    "raiz",
    "leia_numero",
    "leia_número",
    "leia_inteiros",
    "leia_reais",
    "leia_numeros",
    "leia_números",
    "leia_textos",
    "eof",
    "PI",
    "min",
    "menor",
    "max",
    "maior",
    "log",
    "log10",
    "aleatorio",
    "aleatório",
    "espera",
];

pub const GRAPHICS_METHODS: &[&str] = &[
    "setColor",
    "getColor",
    "drawLine",
    "drawRect",
    "fillRect",
    "drawOval",
    "fillOval",
    "drawString",
    "drawImage",
];

/// Members available on a named Jerimum module or type.
pub fn jerimum_members(owner: &str) -> &'static [&'static str] {
    match owner {
        "jogo" | "Jogo" => &[
            "titulo",
            "largura",
            "altura",
            "fps",
            "iniciar",
            "distância",
            "distancia",
            "projeção_X",
            "projeção_Y",
        ],
        "teclado" | "Teclado" => &[
            "TECLA_ESPACO",
            "TECLA_ENTER",
            "TECLA_PARA_CIMA",
            "TECLA_PARA_BAIXO",
            "TECLA_PARA_ESQUERDA",
            "TECLA_PARA_DIREITA",
            "TECLA_W",
            "TECLA_A",
            "TECLA_S",
            "TECLA_D",
        ],
        "mouse" | "Mouse" => &["BOTAO_ESQUERDO", "BOTAO_DIREITO", "x", "y"],
        "relógio" | "relogio" | "Relógio" | "Relogio" => &["agora", "milisegundos"],
        "Desenho" => &["incluir", "desenhe"],
        "Arquivo" => &["leia"],
        "Cor" | "cor" => &[
            "AMARELO",
            "AZUL",
            "BRANCO",
            "CIANO",
            "CINZA",
            "CINZA_CLARO",
            "CINZA_ESCURO",
            "LARANJA",
            "MAGENTA",
            "PRETO",
            "ROSA",
            "VERDE",
            "VERMELHO",
        ],
        "Imagem" => &["fatie"],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphics_methods_have_signatures() {
        for name in GRAPHICS_METHODS {
            assert!(crate::jerimum::max_arity("JerimumType:Graphics2D", name).is_some());
        }
    }

    #[test]
    fn keyword_catalog_has_no_duplicates() {
        let mut keywords = LANGUAGE_KEYWORDS.to_vec();
        keywords.sort_unstable();
        keywords.dedup();
        assert_eq!(keywords.len(), LANGUAGE_KEYWORDS.len());
    }
}

/// Whether an output command terminates the line, as used by the parser.
pub fn editor_output_line_break(name: &str) -> Option<bool> {
    match name {
        "escreva" => Some(true),
        "imprima" => Some(false),
        _ => None,
    }
}

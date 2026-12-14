use std::fs;

/// O build.rs não pode conter nenhum literal que pareça um token de API:
/// sequência longa (>= 32) de caracteres alfanuméricos/`-`/`_` dentro de
/// aspas, sem ponto nem barra (URLs e nomes de artefato têm `.` ou `/`).
#[test]
fn test_build_rs_sem_literal_de_token() {
    let content = fs::read_to_string("build.rs").expect("build.rs deve existir");
    for lit in extract_string_literals(&content) {
        let looks_like_token = lit.len() >= 32
            && lit
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        assert!(
            !looks_like_token,
            "build.rs contem literal suspeito de token ({} caracteres)",
            lit.len()
        );
    }
}

/// O download da staticlib deve funcionar sem token: o header de
/// autorizacao so pode ser montado condicionalmente.
#[test]
fn test_build_rs_token_opcional() {
    let content = fs::read_to_string("build.rs").expect("build.rs deve existir");
    assert!(
        content.contains("Option<&str>") || content.contains("Option<String>"),
        "build.rs deve tratar o token como opcional"
    );
    let idx = content
        .find("FORGEJO_TOKEN")
        .expect("build.rs deve consultar FORGEJO_TOKEN");
    let after = &content[idx..idx + 200.min(content.len() - idx)];
    assert!(
        !after.contains("unwrap_or_else(|_| \""),
        "build.rs nao pode ter fallback literal para o token"
    );
}

fn extract_string_literals(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let mut j = i + 1;
            let mut lit = String::new();
            while j < bytes.len() && bytes[j] != b'"' {
                if bytes[j] == b'\\' && j + 1 < bytes.len() {
                    j += 1;
                }
                lit.push(bytes[j] as char);
                j += 1;
            }
            out.push(lit);
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

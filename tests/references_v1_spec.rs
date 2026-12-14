use joaju::compiler::references_v1::{
    process_references_v1, ReferenceDiagnosticKind, ReferenceIndex, ReferenceOutputMode,
};
use joaju::{parse_reference_note_v1, ReferenceNoteV1};

const NOTA_SILVA: &str = r#"---
type: reference
referencia_contrato: 1
citekey: silvaEducacaoPopular2024
zotero_key: ABCD1234
zotero_version: 42
title: Educação popular e território
authors:
  - family: Silva
    given: João Pedro
year: 2024
item_type: book
publisher: Editora Exemplo
place: Florianópolis
isbn: 978-85-000-0000-0
modified: 2026-12-13T16:00:00Z
---

# Educação popular e território

<!-- gerado:tatupeba:inicio id=extratos -->
## Extratos

> [!quote]+ Extrato · p. 42 · [abrir no PDF](zotero://open-pdf/library/items/WXYZ9876?page=43)
> O território não é cenário da prática educativa, é parte dela.
>
> Ligar com o capítulo 2 da dissertação.
^extrato-EFGH5678
<!-- gerado:tatupeba:fim id=extratos -->
"#;

const NOTA_SANTOS: &str = r#"---
type: reference
referencia_contrato: 1
citekey: santosRedes2023
zotero_key: EFGH5678
title: Redes neurais modernas
authors:
  - family: Santos
    given: Maria
year: 2023
item_type: journalArticle
container_title: Revista de Computação
volume: "10"
issue: "2"
pages: 15-30
doi: 10.1000/xyz123
---

# Redes neurais modernas
"#;

fn indice() -> ReferenceIndex {
    let silva = parse_reference_note_v1(NOTA_SILVA).expect("nota silva deve parsear");
    let santos = parse_reference_note_v1(NOTA_SANTOS).expect("nota santos deve parsear");
    ReferenceIndex::from_notes(vec![silva, santos])
}

#[test]
fn test_parse_modelo_completo_e_extrato() {
    let nota = parse_reference_note_v1(NOTA_SILVA).expect("parse");
    assert_eq!(nota.citekey, "silvaEducacaoPopular2024");
    assert_eq!(nota.authors.len(), 1);
    assert_eq!(nota.authors[0].family.as_deref(), Some("Silva"));
    assert_eq!(nota.authors[0].given.as_deref(), Some("João Pedro"));
    assert_eq!(nota.place.as_deref(), Some("Florianópolis"));
    assert_eq!(nota.publisher.as_deref(), Some("Editora Exemplo"));
    assert_eq!(nota.extratos.len(), 1);
    let ext = &nota.extratos[0];
    assert_eq!(ext.anchor, "extrato-EFGH5678");
    assert_eq!(ext.page_label.as_deref(), Some("p. 42"));
    assert!(ext.text.contains("O território não é cenário"));
    assert!(!ext.removed);
}

#[test]
fn test_citacao_parentetica_com_pagina_do_extrato() {
    let doc = "A passagem já foi formulada [@silvaEducacaoPopular2024#^extrato-EFGH5678].";
    let res = process_references_v1(doc, &indice(), ReferenceOutputMode::Html);
    assert!(
        res.markdown.contains("(SILVA, 2024, p. 42)"),
        "deve renderizar com a pagina do extrato: {}",
        res.markdown
    );
    assert!(res
        .markdown
        .contains("href=\"#ref-silvaEducacaoPopular2024\""));
    assert!(
        res.diagnostics.is_empty(),
        "sem diagnosticos: {:?}",
        res.diagnostics
    );
    // bibliografia ABNT completa
    assert!(res.markdown.contains("SILVA, João Pedro"));
    assert!(res.markdown.contains("Florianópolis"));
    assert!(res.markdown.contains("Editora Exemplo"));
}

#[test]
fn test_modo_direto_expande_extrato_curto() {
    let doc = "Formulação direta: ![@silvaEducacaoPopular2024#^extrato-EFGH5678]";
    let res = process_references_v1(doc, &indice(), ReferenceOutputMode::Html);
    assert!(
        res.markdown
            .contains("\"O território não é cenário da prática educativa, é parte dela.\""),
        "modo direto deve expandir o texto entre aspas: {}",
        res.markdown
    );
    assert!(res.markdown.contains("(SILVA, 2024, p. 42)"));
    // o comentario da pessoa nao entra na citacao
    assert!(!res.markdown.contains("Ligar com o capítulo 2"));
}

#[test]
fn test_narrativa_multipla_e_supressao() {
    let doc = "Segundo @santosRedes2023, e tambem [@silvaEducacaoPopular2024; @santosRedes2023], vale [-@silvaEducacaoPopular2024].";
    let res = process_references_v1(doc, &indice(), ReferenceOutputMode::Html);
    assert!(
        res.markdown.contains("Santos (2023)"),
        "narrativa: {}",
        res.markdown
    );
    assert!(
        res.markdown.contains("(SILVA, 2024; SANTOS, 2023)"),
        "multipla: {}",
        res.markdown
    );
    assert!(
        res.markdown.contains("(2024)"),
        "supressao de autor: {}",
        res.markdown
    );
}

#[test]
fn test_controle_de_pagina_precedencia() {
    // page=none remove; page=137 substitui; documento ocultando e page=auto reativa
    let doc = "---\nreferencias:\n  pagina: ocultar\n---\nA [@silvaEducacaoPopular2024#^extrato-EFGH5678] B [@silvaEducacaoPopular2024#^extrato-EFGH5678, page=auto] C [@silvaEducacaoPopular2024#^extrato-EFGH5678, page=137] D [@silvaEducacaoPopular2024, page=none]";
    let res = process_references_v1(doc, &indice(), ReferenceOutputMode::Html);
    // No modo HTML cada citação é envolvida em âncora; conferimos os textos.
    for esperado in [
        "(SILVA, 2024)",
        "(SILVA, 2024, p. 42)",
        "(SILVA, 2024, p. 137)",
    ] {
        assert!(
            res.markdown.contains(esperado),
            "precedencia de pagina: falta {esperado} em {}",
            res.markdown
        );
    }
    // A: documento oculta (sem page=) -> sem página; D: page=none -> sem página.
    assert_eq!(
        res.markdown.matches("(SILVA, 2024)").count(),
        2,
        "A e D devem sair sem pagina: {}",
        res.markdown
    );
}

#[test]
fn test_vancouver_de_verdade() {
    let doc = "---\nreferencias:\n  estilo: vancouver\n---\nPrimeiro [@santosRedes2023], depois [@silvaEducacaoPopular2024].";
    let res = process_references_v1(doc, &indice(), ReferenceOutputMode::Html);
    assert!(
        res.markdown.contains("[1]"),
        "vancouver 1: {}",
        res.markdown
    );
    assert!(
        res.markdown.contains("[2]"),
        "vancouver 2: {}",
        res.markdown
    );
    // entrada Vancouver: sobrenome + iniciais, sem formato ABNT
    assert!(
        res.markdown.contains("Santos M."),
        "entrada vancouver de Santos: {}",
        res.markdown
    );
    assert!(
        res.markdown.contains("Rev Computação") || res.markdown.contains("Revista de Computação"),
        "container na entrada vancouver: {}",
        res.markdown
    );
    assert!(
        !res.markdown.contains("SANTOS, Maria."),
        "vancouver nao pode ser numeracao sobre entrada ABNT: {}",
        res.markdown
    );
}

#[test]
fn test_ano_letra_calculado() {
    let a = parse_reference_note_v1(
        "---\ncitekey: silvaAlfa2024\ntitle: Alfa\nauthors:\n  - family: Silva\n    given: João\nyear: 2024\nitem_type: book\n---\n",
    )
    .unwrap();
    let b = parse_reference_note_v1(
        "---\ncitekey: silvaBeta2024\ntitle: Beta\nauthors:\n  - family: Silva\n    given: João\nyear: 2024\nitem_type: book\n---\n",
    )
    .unwrap();
    let idx = ReferenceIndex::from_notes(vec![a, b]);
    let res = process_references_v1(
        "Um [@silvaAlfa2024] e outro [@silvaBeta2024].",
        &idx,
        ReferenceOutputMode::Html,
    );
    assert!(
        res.markdown.contains("(SILVA, 2024a)"),
        "ano-letra a: {}",
        res.markdown
    );
    assert!(
        res.markdown.contains("(SILVA, 2024b)"),
        "ano-letra b: {}",
        res.markdown
    );
}

#[test]
fn test_alias_de_citekey_antiga_com_aviso() {
    let mut nota = parse_reference_note_v1(NOTA_SILVA).unwrap();
    nota.citekeys_anteriores = vec!["silva2024".to_string()];
    let idx = ReferenceIndex::from_notes(vec![nota]);
    let res = process_references_v1(
        "Citacao antiga [@silva2024].",
        &idx,
        ReferenceOutputMode::Html,
    );
    assert!(
        res.markdown.contains("(SILVA, 2024)"),
        "alias resolve: {}",
        res.markdown
    );
    assert!(
        res.diagnostics
            .iter()
            .any(|d| d.kind == ReferenceDiagnosticKind::OutdatedCitekey),
        "deve avisar citekey desatualizada: {:?}",
        res.diagnostics
    );
}

#[test]
fn test_diagnosticos_explicitos() {
    let doc = "Nao resolve [@fantasma2020] nem o extrato [@silvaEducacaoPopular2024#^extrato-INEXISTENTE].";
    let res = process_references_v1(doc, &indice(), ReferenceOutputMode::Html);
    assert!(
        res.markdown.contains("citation-unresolved") || res.markdown.contains("não resolvida"),
        "citacao nao resolvida deve ser marcada: {}",
        res.markdown
    );
    assert!(res
        .diagnostics
        .iter()
        .any(|d| d.kind == ReferenceDiagnosticKind::UnresolvedCitation));
    assert!(res
        .diagnostics
        .iter()
        .any(|d| d.kind == ReferenceDiagnosticKind::MissingExtract));
}

#[test]
fn test_extrato_removido_resolve_com_aviso() {
    let nota_txt = NOTA_SILVA.replace(
        "[!quote]+ Extrato",
        "[!warning]+ Extrato removido no Zotero em 2026-12-13",
    );
    let nota = parse_reference_note_v1(&nota_txt).unwrap();
    assert!(nota.extratos[0].removed);
    let idx = ReferenceIndex::from_notes(vec![nota]);
    let res = process_references_v1(
        "Ainda cita [@silvaEducacaoPopular2024#^extrato-EFGH5678].",
        &idx,
        ReferenceOutputMode::Html,
    );
    assert!(res.markdown.contains("(SILVA, 2024, p. 42)"));
    assert!(res
        .diagnostics
        .iter()
        .any(|d| d.kind == ReferenceDiagnosticKind::RemovedExtract));
}

#[test]
fn test_estilo_invalido_diagnostico() {
    let doc = "---\nreferencias:\n  estilo: inexistente\n---\nTexto [@santosRedes2023].";
    let res = process_references_v1(doc, &indice(), ReferenceOutputMode::Html);
    assert!(res
        .diagnostics
        .iter()
        .any(|d| d.kind == ReferenceDiagnosticKind::InvalidStyle));
    // cai para ABNT
    assert!(res.markdown.contains("(SANTOS, 2023)"));
}

#[test]
fn test_citekey_duplicada_diagnostico() {
    let a = parse_reference_note_v1(NOTA_SANTOS).unwrap();
    let b = parse_reference_note_v1(NOTA_SANTOS).unwrap();
    let idx = ReferenceIndex::from_notes(vec![a, b]);
    assert!(idx
        .load_diagnostics
        .iter()
        .any(|d| d.kind == ReferenceDiagnosticKind::DuplicateCitekey));
}

#[test]
fn test_modo_markdown_sem_html() {
    let doc = "Texto [@silvaEducacaoPopular2024#^extrato-EFGH5678] e direto ![@silvaEducacaoPopular2024#^extrato-EFGH5678]";
    let res = process_references_v1(doc, &indice(), ReferenceOutputMode::Markdown);
    assert!(
        !res.markdown.contains("<a "),
        "pdf nao pode ter ancora html: {}",
        res.markdown
    );
    assert!(
        !res.markdown.contains("<div"),
        "pdf nao pode ter div: {}",
        res.markdown
    );
    assert!(res.markdown.contains("(SILVA, 2024, p. 42)"));
    assert!(res.markdown.contains("## Referências"));
}

#[test]
fn test_pdf_sem_bib_embutido() {
    let fonte = std::fs::read_to_string("src/compiler/mod.rs").expect("mod.rs deve existir");
    assert!(
        !fonte.contains("referencias.bib"),
        "caminho do PDF nao pode usar .bib"
    );
    assert!(
        !fonte.contains("REFERENCIAS_BIB"),
        "caminho do PDF nao pode embutir .bib de exemplo"
    );
    assert!(
        !fonte.contains("TRABALHO_UFSC_CSL"),
        "caminho do PDF nao pode embutir CSL de exemplo"
    );
}

#[test]
fn test_indice_de_disco_recursivo() {
    let dir = std::env::temp_dir().join(format!(
        "joaju_v1_idx_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let sub = dir.join("livros");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("silvaEducacaoPopular2024.md"), NOTA_SILVA).unwrap();
    std::fs::write(dir.join("santosRedes2023.md"), NOTA_SANTOS).unwrap();
    let idx = ReferenceIndex::from_dir(&dir);
    assert!(idx.get("silvaEducacaoPopular2024").is_some());
    assert!(idx.get("santosRedes2023").is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

// Garante que o tipo completo esta acessivel pela API publica da crate.
#[allow(dead_code)]
fn _api_check(n: &ReferenceNoteV1) -> &str {
    &n.citekey
}

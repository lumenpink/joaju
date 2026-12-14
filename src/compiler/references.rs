//! Camada de fontes de referências: monta o [`ReferenceIndex`] do
//! resolvedor v1 (`references_v1`) a partir de disco ou de memória.

pub use joaju_refs::ReferenceNote;

use super::references_v1::{
    process_references_v1, AuthorName, ReferenceIndex, ReferenceNoteV1, ReferenceOutputMode,
    ReferenceResolution,
};
use std::collections::HashMap;
use std::path::Path;

/// Fonte de referências bibliográficas para resolução no documento.
#[derive(Debug, Clone)]
pub enum ReferenceSource<'a> {
    /// Resolução tradicional lendo notas .md em diretório (padrão CLI).
    FileSystem(Option<&'a Path>),
    /// Referências injetadas em memória (ex.: SQLite do Mandu, WASM, testes).
    Memory(&'a HashMap<String, ReferenceNote>),
    /// Prioriza notas em memória; usa disco como fallback para chaves ausentes.
    Hybrid {
        memory: &'a HashMap<String, ReferenceNote>,
        base_dir: Option<&'a Path>,
    },
}

impl<'a> From<&'a HashMap<String, ReferenceNote>> for ReferenceSource<'a> {
    fn from(map: &'a HashMap<String, ReferenceNote>) -> Self {
        ReferenceSource::Memory(map)
    }
}

impl<'a> From<&'a Path> for ReferenceSource<'a> {
    fn from(path: &'a Path) -> Self {
        ReferenceSource::FileSystem(Some(path))
    }
}

/// Converte a nota legada (joaju-refs, autores em string) para o modelo
/// estruturado do contrato v1.
fn convert_legacy(note: &ReferenceNote) -> ReferenceNoteV1 {
    ReferenceNoteV1 {
        citekey: note.citekey.clone(),
        title: note.title.clone(),
        authors: note
            .authors
            .iter()
            .map(|a| AuthorName::from_legacy(a))
            .collect(),
        year: note.year,
        doi: note.doi.clone(),
        publisher: note.publisher.clone(),
        container_title: note.journal.clone(),
        ..Default::default()
    }
}

fn index_from_memory(map: &HashMap<String, ReferenceNote>) -> ReferenceIndex {
    ReferenceIndex::from_notes(map.values().map(convert_legacy).collect())
}

fn index_from_disk(markdown: &str, base_dir: Option<&Path>) -> ReferenceIndex {
    let base = base_dir.unwrap_or_else(|| Path::new("."));
    let mut idx = ReferenceIndex::default();
    for dir_name in super::references_v1::document_refs_dirs(markdown) {
        let dir = base.join(&dir_name);
        if dir.exists() {
            idx.merge(ReferenceIndex::from_dir(&dir));
        }
    }
    idx
}

fn index_for_source(markdown: &str, source: &ReferenceSource) -> ReferenceIndex {
    match source {
        ReferenceSource::Memory(map) => index_from_memory(map),
        ReferenceSource::FileSystem(base_dir) => index_from_disk(markdown, *base_dir),
        ReferenceSource::Hybrid { memory, base_dir } => {
            let mut idx = index_from_memory(memory);
            idx.merge(index_from_disk(markdown, *base_dir));
            idx
        }
    }
}

/// Resolve referências bibliográficas do documento a partir de notas
/// Markdown em disco (diretórios do frontmatter, padrão `refs/`).
pub fn resolve_and_process_references(markdown: &str, base_dir: Option<&Path>) -> String {
    let idx = index_from_disk(markdown, base_dir);
    if idx.is_empty() {
        return markdown.to_string();
    }
    process_references_v1(markdown, &idx, ReferenceOutputMode::Html).markdown
}

/// Resolve referências bibliográficas a partir de uma [`ReferenceSource`].
pub fn resolve_references_with_source(markdown: &str, source: Option<ReferenceSource>) -> String {
    resolve_references_v1_with_mode(markdown, source, ReferenceOutputMode::Html).markdown
}

/// Resolução completa do contrato v1: Markdown renderizado + diagnósticos.
pub fn resolve_references_v1(
    markdown: &str,
    source: Option<ReferenceSource>,
) -> ReferenceResolution {
    resolve_references_v1_with_mode(markdown, source, ReferenceOutputMode::Html)
}

/// Idem, com modo de saída explícito (o PDF usa `Markdown`).
pub fn resolve_references_v1_with_mode(
    markdown: &str,
    source: Option<ReferenceSource>,
    mode: ReferenceOutputMode,
) -> ReferenceResolution {
    let Some(source) = source else {
        return ReferenceResolution {
            markdown: markdown.to_string(),
            diagnostics: Vec::new(),
        };
    };
    let idx = index_for_source(markdown, &source);
    if idx.is_empty() {
        return ReferenceResolution {
            markdown: markdown.to_string(),
            diagnostics: Vec::new(),
        };
    }
    process_references_v1(markdown, &idx, mode)
}

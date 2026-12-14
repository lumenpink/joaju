//! Resolvedor de referências bibliográficas do contrato v1
//! (`docs/contrato-referencias-bibliograficas.md`, repo lumen/mandu).
//!
//! Um único resolvedor alimenta o HTML e o PDF a partir das notas
//! Markdown de referência — sem `.bib`, sem CSL embutido. Ver
//! `docs/specs/101-contrato-referencias-v1.md`.

use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Modelo (seção 4 do contrato)
// ---------------------------------------------------------------------------

/// Autor estruturado: `family` + `given`, ou `literal` para nome que não
/// se decompõe (institucional).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AuthorName {
    pub family: Option<String>,
    pub given: Option<String>,
    pub literal: Option<String>,
}

impl AuthorName {
    /// Converte a forma legada em string ("Família, Nome", "[[Família, Nome]]"
    /// ou "Nome ... Família") para o modelo estruturado.
    pub fn from_legacy(raw: &str) -> Self {
        let clean = raw
            .trim()
            .trim_matches(|c| c == '[' || c == ']')
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .trim()
            .to_string();
        if let Some((family, given)) = clean.split_once(',') {
            AuthorName {
                family: Some(family.trim().to_string()),
                given: Some(given.trim().to_string()),
                literal: None,
            }
        } else {
            let parts: Vec<&str> = clean.split_whitespace().collect();
            if parts.len() <= 1 {
                AuthorName {
                    family: None,
                    given: None,
                    literal: Some(clean),
                }
            } else {
                AuthorName {
                    family: Some(parts[parts.len() - 1].to_string()),
                    given: Some(parts[..parts.len() - 1].join(" ")),
                    literal: None,
                }
            }
        }
    }

    /// Sobrenome (ou nome literal) como escrito na nota.
    pub fn surname(&self) -> String {
        if let Some(lit) = &self.literal {
            return lit.clone();
        }
        self.family.clone().unwrap_or_default()
    }

    /// Forma ABNT: `SOBRENOME, Nome` ou literal em maiúsculas.
    pub fn abnt(&self) -> String {
        if let Some(lit) = &self.literal {
            return lit.to_uppercase();
        }
        let family = self.surname().to_uppercase();
        match &self.given {
            Some(g) if !g.trim().is_empty() => format!("{family}, {g}"),
            _ => family,
        }
    }

    /// Forma Vancouver: `Sobrenome INICIAIS` ou literal.
    pub fn vancouver(&self) -> String {
        if let Some(lit) = &self.literal {
            return lit.clone();
        }
        let family = self.surname();
        match &self.given {
            Some(g) if !g.trim().is_empty() => {
                let initials: String = g
                    .split_whitespace()
                    .filter_map(|w| w.chars().next())
                    .collect::<String>()
                    .to_uppercase();
                format!("{family} {initials}")
            }
            _ => family,
        }
    }
}

/// Extrato ancorado no corpo da nota de referência (seção 5 do contrato).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Extract {
    /// Âncora completa, ex.: `extrato-EFGH5678`.
    pub anchor: String,
    /// Rótulo de página como aparece no documento, ex.: `p. 42`.
    pub page_label: Option<String>,
    /// Cor da anotação no Zotero, quando registrada no cabeçalho.
    pub color: Option<String>,
    /// Texto fiel da seleção (primeiro parágrafo do callout).
    pub text: String,
    /// Comentário da pessoa sobre o extrato, quando houver.
    pub comment: Option<String>,
    /// Marcado como removido na origem (Zotero); continua resolvendo.
    pub removed: bool,
}

/// Nota de referência completa do contrato v1.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReferenceNoteV1 {
    pub citekey: String,
    pub citekeys_anteriores: Vec<String>,
    pub zotero_key: Option<String>,
    pub referencia_contrato: Option<i64>,
    pub title: String,
    pub subtitle: Option<String>,
    pub authors: Vec<AuthorName>,
    pub editors: Vec<AuthorName>,
    pub translators: Vec<AuthorName>,
    pub author_links: Vec<String>,
    pub year: Option<i32>,
    pub item_type: Option<String>,
    pub container_title: Option<String>,
    pub publisher: Option<String>,
    pub place: Option<String>,
    pub edition: Option<String>,
    pub volume: Option<String>,
    pub issue: Option<String>,
    pub pages: Option<String>,
    pub doi: Option<String>,
    pub isbn: Option<String>,
    pub issn: Option<String>,
    pub url: Option<String>,
    pub accessed: Option<String>,
    pub language: Option<String>,
    pub extratos: Vec<Extract>,
}

impl ReferenceNoteV1 {
    pub fn extract(&self, anchor: &str) -> Option<&Extract> {
        self.extratos.iter().find(|e| e.anchor == anchor)
    }

    /// Pessoas responsáveis pela obra: autores, ou editores quando não
    /// há autor (obra organizada).
    pub fn responsible(&self) -> &[AuthorName] {
        if !self.authors.is_empty() {
            &self.authors
        } else {
            &self.editors
        }
    }
}

// ---------------------------------------------------------------------------
// Diagnósticos
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceDiagnosticKind {
    UnresolvedCitation,
    MissingExtract,
    RemovedExtract,
    OutdatedCitekey,
    DuplicateCitekey,
    InvalidStyle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceDiagnostic {
    pub kind: ReferenceDiagnosticKind,
    pub message: String,
}

impl ReferenceDiagnostic {
    fn new(kind: ReferenceDiagnosticKind, message: impl Into<String>) -> Self {
        ReferenceDiagnostic {
            kind,
            message: message.into(),
        }
    }
}

/// Resultado da resolução: Markdown renderizado + diagnósticos explícitos.
#[derive(Debug, Clone, Default)]
pub struct ReferenceResolution {
    pub markdown: String,
    pub diagnostics: Vec<ReferenceDiagnostic>,
}

/// Modo de saída do resolvedor: HTML (âncoras/divs) ou Markdown puro (PDF).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceOutputMode {
    Html,
    Markdown,
}

// ---------------------------------------------------------------------------
// Parsing da nota de referência
// ---------------------------------------------------------------------------

fn split_frontmatter(markdown: &str) -> Option<(String, String)> {
    let trimmed = markdown.trim_start();
    if !trimmed.starts_with("---") {
        return None;
    }
    let after = &trimmed[3..];
    let end = after.find("\n---")?;
    Some((after[..end].to_string(), after[end + 4..].to_string()))
}

fn unquote(s: &str) -> String {
    let t = s.trim();
    if (t.starts_with('"') && t.ends_with('"') && t.len() >= 2)
        || (t.starts_with('\'') && t.ends_with('\'') && t.len() >= 2)
    {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

fn parse_inline_list(s: &str) -> Vec<String> {
    let t = s.trim();
    let inner = t
        .strip_prefix('[')
        .and_then(|x| x.strip_suffix(']'))
        .unwrap_or(t);
    // Divide nas vírgulas fora de aspas: "Smith, Adam" é um item só.
    let mut items = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in inner.chars() {
        match quote {
            Some(q) => {
                cur.push(c);
                if c == q {
                    quote = None;
                }
            }
            None => {
                if c == '"' || c == '\'' {
                    quote = Some(c);
                    cur.push(c);
                } else if c == ',' {
                    items.push(unquote(&cur));
                    cur = String::new();
                } else {
                    cur.push(c);
                }
            }
        }
    }
    if !cur.trim().is_empty() {
        items.push(unquote(&cur));
    }
    items.into_iter().filter(|i| !i.is_empty()).collect()
}

/// Entrada de nível zero do frontmatter: chave + valor na linha +
/// linhas de bloco (indentadas ou itens de lista).
struct FmEntry {
    key: String,
    value: String,
    block: Vec<String>,
}

fn parse_fm_entries(yaml: &str) -> Vec<FmEntry> {
    let mut entries: Vec<FmEntry> = Vec::new();
    for line in yaml.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if indent == 0 && !line.starts_with('-') {
            if let Some((k, v)) = line.split_once(':') {
                entries.push(FmEntry {
                    key: k.trim().to_string(),
                    value: v.trim().to_string(),
                    block: Vec::new(),
                });
                continue;
            }
        }
        if let Some(last) = entries.last_mut() {
            last.block.push(line.to_string());
        }
    }
    entries
}

fn parse_author_block(entry: &FmEntry) -> Vec<AuthorName> {
    let mut authors = Vec::new();
    if !entry.value.is_empty() {
        // Lista inline: authors: ["Silva, João"] ou authors: [Silva]
        for item in parse_inline_list(&entry.value) {
            authors.push(AuthorName::from_legacy(&item));
        }
        return authors;
    }
    let mut current: Option<AuthorName> = None;
    for line in &entry.block {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("- ") {
            if let Some(prev) = current.take() {
                authors.push(prev);
            }
            let rest = rest.trim();
            if rest.is_empty() {
                current = Some(AuthorName::default());
            } else if let Some((k, v)) = rest.split_once(':') {
                let mut a = AuthorName::default();
                set_author_field(&mut a, k.trim(), &unquote(v));
                current = Some(a);
            } else {
                authors.push(AuthorName::from_legacy(&unquote(rest)));
            }
        } else if let Some((k, v)) = t.split_once(':') {
            if let Some(a) = current.as_mut() {
                set_author_field(a, k.trim(), &unquote(v));
            }
        }
    }
    if let Some(prev) = current.take() {
        authors.push(prev);
    }
    authors
}

fn set_author_field(a: &mut AuthorName, key: &str, value: &str) {
    match key {
        "family" => a.family = Some(value.to_string()),
        "given" => a.given = Some(value.to_string()),
        "literal" => a.literal = Some(value.to_string()),
        _ => {}
    }
}

fn parse_string_list(entry: &FmEntry) -> Vec<String> {
    if !entry.value.is_empty() {
        return parse_inline_list(&entry.value);
    }
    entry
        .block
        .iter()
        .filter_map(|l| l.trim().strip_prefix("- ").map(unquote))
        .filter(|s| !s.is_empty())
        .collect()
}

fn parse_extracts(body: &str) -> Vec<Extract> {
    let lines: Vec<&str> = body.lines().collect();
    let mut extracts = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim();
        let Some(anchor) = t.strip_prefix('^') else {
            continue;
        };
        if !anchor.starts_with("extrato-") {
            continue;
        }
        // Callout: linhas consecutivas acima começando com '>'.
        let mut start = i;
        while start > 0 && lines[start - 1].trim_start().starts_with('>') {
            start -= 1;
        }
        if start == i {
            continue;
        }
        let callout: Vec<String> = lines[start..i]
            .iter()
            .map(|l| {
                let s = l.trim_start().strip_prefix('>').unwrap_or(l);
                s.strip_prefix(' ').unwrap_or(s).to_string()
            })
            .collect();
        let header = callout.first().cloned().unwrap_or_default();
        let removed = header.to_lowercase().contains("removido");
        let mut page_label = None;
        let mut color = None;
        for seg in header.split('·') {
            let s = seg.trim();
            if s.starts_with("p.") || s.starts_with("pp.") {
                page_label = Some(s.to_string());
            } else if let Some(c) = s.strip_prefix("cor:") {
                color = Some(c.trim().to_string());
            }
        }
        // Corpo: parágrafos separados por linha de callout vazia.
        // O primeiro parágrafo é o texto; os demais, comentário.
        let mut paragraphs: Vec<String> = Vec::new();
        let mut cur: Vec<String> = Vec::new();
        for l in callout.iter().skip(1) {
            if l.trim().is_empty() {
                if !cur.is_empty() {
                    paragraphs.push(cur.join("\n"));
                    cur = Vec::new();
                }
            } else {
                cur.push(l.clone());
            }
        }
        if !cur.is_empty() {
            paragraphs.push(cur.join("\n"));
        }
        let text = paragraphs.first().cloned().unwrap_or_default();
        let comment = if paragraphs.len() > 1 {
            Some(paragraphs[1..].join("\n\n"))
        } else {
            None
        };
        extracts.push(Extract {
            anchor: anchor.trim().to_string(),
            page_label,
            color,
            text,
            comment,
            removed,
        });
    }
    extracts
}

/// Analisa uma nota Markdown de referência no modelo do contrato v1.
/// Devolve `None` quando a nota não tem `citekey`.
pub fn parse_reference_note_v1(markdown: &str) -> Option<ReferenceNoteV1> {
    let (yaml, body) = split_frontmatter(markdown)?;
    let entries = parse_fm_entries(&yaml);
    let mut note = ReferenceNoteV1::default();
    let mut found = false;
    for e in &entries {
        let scalar = unquote(&e.value);
        match e.key.as_str() {
            "citekey" => {
                note.citekey = scalar.trim_start_matches('@').trim().to_string();
                found = !note.citekey.is_empty();
            }
            "citekeys_anteriores" => note.citekeys_anteriores = parse_string_list(e),
            "zotero_key" => note.zotero_key = Some(scalar),
            "referencia_contrato" => note.referencia_contrato = scalar.parse().ok(),
            "title" | "titulo" => note.title = scalar,
            "subtitle" => note.subtitle = Some(scalar),
            "authors" | "autores" => note.authors = parse_author_block(e),
            "editors" => note.editors = parse_author_block(e),
            "translators" => note.translators = parse_author_block(e),
            "author_links" => note.author_links = parse_string_list(e),
            "year" | "ano" => {
                note.year = scalar
                    .chars()
                    .filter(|c| c.is_ascii_digit())
                    .take(4)
                    .collect::<String>()
                    .parse()
                    .ok()
                    .or_else(|| scalar.parse().ok())
            }
            "item_type" => note.item_type = Some(scalar),
            "container_title" | "journal" | "revista" => note.container_title = Some(scalar),
            "publisher" | "editora" => note.publisher = Some(scalar),
            "place" => note.place = Some(scalar),
            "edition" => note.edition = Some(scalar),
            "volume" => note.volume = Some(scalar),
            "issue" => note.issue = Some(scalar),
            "pages" => note.pages = Some(scalar),
            "doi" => note.doi = Some(scalar),
            "isbn" => note.isbn = Some(scalar),
            "issn" => note.issn = Some(scalar),
            "url" => note.url = Some(scalar),
            "accessed" => note.accessed = Some(scalar),
            "language" => note.language = Some(scalar),
            _ => {}
        }
    }
    if !found {
        return None;
    }
    if note.title.is_empty() {
        note.title = "Sem Título".to_string();
    }
    note.extratos = parse_extracts(&body);
    Some(note)
}

// ---------------------------------------------------------------------------
// Índice de referências
// ---------------------------------------------------------------------------

/// Índice de notas resolvível por citekey e por alias de citekey antiga.
#[derive(Debug, Clone, Default)]
pub struct ReferenceIndex {
    pub notes: HashMap<String, ReferenceNoteV1>,
    pub aliases: HashMap<String, String>,
    pub load_diagnostics: Vec<ReferenceDiagnostic>,
}

impl ReferenceIndex {
    pub fn from_notes(notes: Vec<ReferenceNoteV1>) -> Self {
        let mut idx = ReferenceIndex::default();
        for note in notes {
            idx.insert(note);
        }
        idx
    }

    pub fn insert(&mut self, note: ReferenceNoteV1) {
        if self.notes.contains_key(&note.citekey) {
            self.load_diagnostics.push(ReferenceDiagnostic::new(
                ReferenceDiagnosticKind::DuplicateCitekey,
                format!(
                    "citekey duplicada '{}': a primeira nota vence; a duplicada foi reportada e ignorada",
                    note.citekey
                ),
            ));
            return;
        }
        for alias in &note.citekeys_anteriores {
            self.aliases
                .entry(alias.clone())
                .or_insert_with(|| note.citekey.clone());
        }
        self.notes.insert(note.citekey.clone(), note);
    }

    pub fn merge(&mut self, other: ReferenceIndex) {
        self.load_diagnostics.extend(other.load_diagnostics);
        for (_, note) in other.notes {
            self.insert(note);
        }
    }

    /// Carrega recursivamente todas as notas `.md` de um diretório.
    pub fn from_dir(dir: &Path) -> Self {
        let mut files = Vec::new();
        collect_md(dir, &mut files);
        files.sort();
        let mut idx = ReferenceIndex::default();
        for f in files {
            if let Ok(content) = std::fs::read_to_string(&f) {
                if let Some(note) = parse_reference_note_v1(&content) {
                    idx.insert(note);
                }
            }
        }
        idx
    }

    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
    }

    /// Resolve uma chave; o booleano indica resolução via alias antigo.
    pub fn get(&self, key: &str) -> Option<(&ReferenceNoteV1, bool)> {
        if let Some(n) = self.notes.get(key) {
            return Some((n, false));
        }
        if let Some(canon) = self.aliases.get(key) {
            return self.notes.get(canon).map(|n| (n, true));
        }
        None
    }
}

fn collect_md(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_md(&path, out);
        } else if path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
}

// ---------------------------------------------------------------------------
// Configuração do documento que cita
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    Abnt,
    Vancouver,
}

struct DocConfig {
    style: Style,
    invalid_style: Option<String>,
    hide_pages: bool,
    bib_title: String,
    refs_dirs: Vec<String>,
}

fn parse_doc_config(markdown: &str) -> DocConfig {
    let mut cfg = DocConfig {
        style: Style::Abnt,
        invalid_style: None,
        hide_pages: false,
        bib_title: "Referências".to_string(),
        refs_dirs: vec!["refs".to_string()],
    };
    let Some((yaml, _)) = split_frontmatter(markdown) else {
        return cfg;
    };
    let entries = parse_fm_entries(&yaml);
    let mut style_raw: Option<String> = None;
    for e in &entries {
        match e.key.as_str() {
            "referencias" => {
                for line in &e.block {
                    let t = line.trim();
                    if let Some((k, v)) = t.split_once(':') {
                        let v = unquote(v);
                        match k.trim() {
                            "estilo" => style_raw = Some(v),
                            "pagina" => {
                                if v.eq_ignore_ascii_case("ocultar") {
                                    cfg.hide_pages = true;
                                }
                            }
                            "titulo" => {
                                if !v.is_empty() {
                                    cfg.bib_title = v;
                                }
                            }
                            "dir" => {
                                cfg.refs_dirs = parse_inline_list(&v);
                            }
                            _ => {}
                        }
                    }
                }
            }
            "estilo" | "estilo_referencia" => {
                if style_raw.is_none() {
                    style_raw = Some(unquote(&e.value));
                }
            }
            "refs_dir" => {
                cfg.refs_dirs = vec![unquote(&e.value)];
            }
            _ => {}
        }
    }
    if let Some(raw) = style_raw {
        let low = raw.trim().to_lowercase();
        match low.as_str() {
            "abnt" | "autor-data" | "author-date" => cfg.style = Style::Abnt,
            "vancouver" | "numerico" | "numeric" => cfg.style = Style::Vancouver,
            "" => {}
            _ => cfg.invalid_style = Some(raw),
        }
    }
    cfg
}

/// Diretórios de referências declarados no frontmatter do documento
/// (padrão: `refs`). Usado pela camada de disco de `references.rs`.
pub fn document_refs_dirs(markdown: &str) -> Vec<String> {
    parse_doc_config(markdown).refs_dirs
}

// ---------------------------------------------------------------------------
// Resolução de citações
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum PageAttr {
    Value(String),
    None_,
    Auto,
}

#[derive(Debug, Clone)]
struct Citation {
    key: String,
    suppress_author: bool,
    extract_anchor: Option<String>,
    page_attr: Option<PageAttr>,
    locator: Option<String>,
}

fn parse_citation_tail(cit: &mut Citation, tail: &str) {
    let mut locator_parts: Vec<String> = Vec::new();
    for part in tail.split(',') {
        let p = part.trim();
        if let Some(v) = p.strip_prefix("page=") {
            let v = v.trim();
            cit.page_attr = Some(if v.eq_ignore_ascii_case("none") {
                PageAttr::None_
            } else if v.eq_ignore_ascii_case("auto") {
                PageAttr::Auto
            } else {
                PageAttr::Value(v.to_string())
            });
        } else if !p.is_empty() {
            locator_parts.push(p.to_string());
        }
    }
    if !locator_parts.is_empty() {
        cit.locator = Some(locator_parts.join(", "));
    }
}

fn parse_single_citation(item: &str) -> Option<Citation> {
    let re =
        Regex::new(r"^(-?)@([A-Za-z0-9_:\-\.]+)(?:#\^(extrato-[A-Za-z0-9_\-]+))?(?:\s*,\s*(.+))?$")
            .unwrap();
    let caps = re.captures(item.trim())?;
    let mut cit = Citation {
        key: caps.get(2).unwrap().as_str().to_string(),
        suppress_author: caps.get(1).is_some_and(|m| m.as_str() == "-"),
        extract_anchor: caps.get(3).map(|m| m.as_str().to_string()),
        page_attr: None,
        locator: None,
    };
    if let Some(tail) = caps.get(4) {
        parse_citation_tail(&mut cit, tail.as_str());
    }
    Some(cit)
}

struct Resolver<'a> {
    index: &'a ReferenceIndex,
    cfg: DocConfig,
    mode: ReferenceOutputMode,
    cited_order: Vec<String>,
    vancouver_idx: HashMap<String, usize>,
    year_letters: HashMap<String, String>,
    diagnostics: Vec<ReferenceDiagnostic>,
}

impl<'a> Resolver<'a> {
    fn register_citation(&mut self, canonical: &str) {
        if !self.cited_order.contains(&canonical.to_string()) {
            self.cited_order.push(canonical.to_string());
            let n = self.cited_order.len();
            self.vancouver_idx.insert(canonical.to_string(), n);
        }
    }

    fn year_display(&self, note: &ReferenceNoteV1) -> String {
        let base = note
            .year
            .map(|y| y.to_string())
            .unwrap_or_else(|| "s.d.".to_string());
        if let Some(letter) = self.year_letters.get(&note.citekey) {
            format!("{base}{letter}")
        } else {
            base
        }
    }

    fn effective_page(&self, cit: &Citation, extract: Option<&Extract>) -> Option<String> {
        let from_extract = extract.and_then(|e| e.page_label.clone()).map(|p| {
            if p.starts_with("p.") || p.starts_with("pp.") {
                p
            } else {
                format!("p. {p}")
            }
        });
        match &cit.page_attr {
            Some(PageAttr::None_) => None,
            Some(PageAttr::Value(v)) => {
                if v.starts_with("p.") || v.starts_with("pp.") || v.contains(' ') {
                    Some(v.clone())
                } else {
                    Some(format!("p. {v}"))
                }
            }
            Some(PageAttr::Auto) => from_extract.or_else(|| cit.locator.clone()),
            None => {
                if self.cfg.hide_pages {
                    None
                } else {
                    from_extract.or_else(|| cit.locator.clone())
                }
            }
        }
    }

    fn authors_parenthetical(&self, note: &ReferenceNoteV1) -> String {
        let people = note.responsible();
        match people.len() {
            0 => "ANÔNIMO".to_string(),
            1 => people[0].surname().to_uppercase(),
            2 => format!(
                "{}; {}",
                people[0].surname().to_uppercase(),
                people[1].surname().to_uppercase()
            ),
            _ => format!("{} et al.", people[0].surname().to_uppercase()),
        }
    }

    fn authors_narrative(&self, note: &ReferenceNoteV1) -> String {
        let people = note.responsible();
        match people.len() {
            0 => "Anônimo".to_string(),
            1 => people[0].surname(),
            2 => format!("{} e {}", people[0].surname(), people[1].surname()),
            _ => format!("{} et al.", people[0].surname()),
        }
    }

    fn link(&self, canonical: &str, text: &str) -> String {
        match self.mode {
            ReferenceOutputMode::Html => {
                format!(r##"<a class="citation" href="#ref-{canonical}">{text}</a>"##)
            }
            ReferenceOutputMode::Markdown => text.to_string(),
        }
    }

    fn unresolved_marker(&self, raw: &str, key: &str) -> String {
        match self.mode {
            ReferenceOutputMode::Html => {
                format!(r##"<span class="citation-unresolved" data-citekey="{key}">{raw}</span>"##)
            }
            ReferenceOutputMode::Markdown => {
                format!("**[citação não resolvida: @{key}]**")
            }
        }
    }

    fn diag_once(&mut self, kind: ReferenceDiagnosticKind, message: String) {
        if !self
            .diagnostics
            .iter()
            .any(|d| d.kind == kind && d.message == message)
        {
            self.diagnostics
                .push(ReferenceDiagnostic::new(kind, message));
        }
    }

    /// Resolve uma citação; devolve o texto renderizado (sem link).
    fn render_citation_inner(
        &mut self,
        cit: &Citation,
        narrative: bool,
    ) -> Option<(String, String)> {
        let Some((note, via_alias)) = self.index.get(&cit.key) else {
            self.diag_once(
                ReferenceDiagnosticKind::UnresolvedCitation,
                format!("citação não resolvida: @{}", cit.key),
            );
            return None;
        };
        let canonical = note.citekey.clone();
        if via_alias {
            self.diag_once(
                ReferenceDiagnosticKind::OutdatedCitekey,
                format!(
                    "citação desatualizada: @{} é citekey antiga de @{}",
                    cit.key, canonical
                ),
            );
        }
        self.register_citation(&canonical);

        let mut extract: Option<Extract> = None;
        if let Some(anchor) = &cit.extract_anchor {
            match note.extract(anchor) {
                Some(e) => {
                    if e.removed {
                        self.diag_once(
                            ReferenceDiagnosticKind::RemovedExtract,
                            format!(
                                "extrato {anchor} de @{canonical} foi removido no Zotero; o texto arquivado na nota continua sendo usado"
                            ),
                        );
                    }
                    extract = Some(e.clone());
                }
                None => {
                    self.diag_once(
                        ReferenceDiagnosticKind::MissingExtract,
                        format!("extrato {anchor} não encontrado na nota de @{canonical}"),
                    );
                }
            }
        }

        let page = self.effective_page(cit, extract.as_ref());
        let year = self.year_display(note);
        let text = match self.cfg.style {
            Style::Abnt => {
                if narrative {
                    let authors = self.authors_narrative(note);
                    match &page {
                        Some(p) => format!("{authors} ({year}, {p})"),
                        None => format!("{authors} ({year})"),
                    }
                } else if cit.suppress_author {
                    match &page {
                        Some(p) => format!("({year}, {p})"),
                        None => format!("({year})"),
                    }
                } else {
                    let authors = self.authors_parenthetical(note);
                    match &page {
                        Some(p) => format!("({authors}, {year}, {p})"),
                        None => format!("({authors}, {year})"),
                    }
                }
            }
            Style::Vancouver => {
                let n = self.vancouver_idx[&canonical];
                let num = match &page {
                    Some(p) => format!("[{n}, {p}]"),
                    None => format!("[{n}]"),
                };
                if narrative {
                    format!("{} {num}", self.authors_narrative(note))
                } else {
                    num
                }
            }
        };
        Some((canonical, text))
    }

    fn render_group(&mut self, items: &[Citation], raw: &str) -> String {
        // Grupo com uma única citação usa o caminho simples.
        if items.len() == 1 {
            let cit = items[0].clone();
            return match self.render_citation_inner(&cit, false) {
                Some((canonical, text)) => self.link(&canonical, &text),
                None => self.unresolved_marker(raw, &cit.key),
            };
        }
        // Múltipla: resolve item a item; qualquer item não resolvido marca o grupo.
        let mut rendered: Vec<(String, String)> = Vec::new();
        for cit in items {
            match self.render_citation_inner(cit, false) {
                Some(pair) => rendered.push(pair),
                None => return self.unresolved_marker(raw, &cit.key),
            }
        }
        let first_canonical = rendered[0].0.clone();
        let joined = match self.cfg.style {
            Style::Abnt => {
                let inners: Vec<String> = rendered
                    .iter()
                    .map(|(_, t)| t.trim_matches(|c| c == '(' || c == ')').to_string())
                    .collect();
                format!("({})", inners.join("; "))
            }
            Style::Vancouver => {
                let inners: Vec<String> = rendered
                    .iter()
                    .map(|(_, t)| t.trim_matches(|c| c == '[' || c == ']').to_string())
                    .collect();
                format!("[{}]", inners.join("; "))
            }
        };
        self.link(&first_canonical, &joined)
    }

    fn render_direct(&mut self, cit: &Citation, raw: &str) -> String {
        let Some((note, _)) = self.index.get(&cit.key) else {
            self.diag_once(
                ReferenceDiagnosticKind::UnresolvedCitation,
                format!("citação direta não resolvida: @{}", cit.key),
            );
            return self.unresolved_marker(raw, &cit.key);
        };
        let canonical = note.citekey.clone();
        let Some(anchor) = cit.extract_anchor.clone() else {
            self.diag_once(
                ReferenceDiagnosticKind::MissingExtract,
                format!("citação direta de @{canonical} sem âncora de extrato"),
            );
            return self.unresolved_marker(raw, &cit.key);
        };
        let Some(extract) = note.extract(&anchor).cloned() else {
            self.diag_once(
                ReferenceDiagnosticKind::MissingExtract,
                format!("extrato {anchor} não encontrado na nota de @{canonical}"),
            );
            return self.unresolved_marker(raw, &cit.key);
        };
        if extract.removed {
            self.diag_once(
                ReferenceDiagnosticKind::RemovedExtract,
                format!(
                    "extrato {anchor} de @{canonical} foi removido no Zotero; o texto arquivado na nota continua sendo usado"
                ),
            );
        }
        // Citação parentética companheira, sem o extrato (evita recursão);
        // a página do extrato entra como localizador para a regra de
        // precedência de página valer igual nos dois modos.
        let mut companion = Citation {
            extract_anchor: None,
            ..cit.clone()
        };
        if companion.page_attr.is_none() && companion.locator.is_none() {
            companion.locator = extract.page_label.clone();
        }
        let Some((_, citation_text)) = self.render_citation_inner(&companion, false) else {
            return self.unresolved_marker(raw, &cit.key);
        };
        let linked = self.link(&canonical, &citation_text);
        let text = extract.text.trim();
        let long = text.chars().count() > 240 || text.contains('\n');
        if long {
            let quoted: Vec<String> = text.lines().map(|l| format!("> {l}")).collect();
            format!("{}\n\n{}", quoted.join("\n"), linked)
        } else {
            format!("\"{text}\" {linked}")
        }
    }
}

fn compute_year_letters(index: &ReferenceIndex, cited: &[String]) -> HashMap<String, String> {
    let mut groups: HashMap<(String, i32), Vec<String>> = HashMap::new();
    for key in cited {
        if let Some(note) = index.notes.get(key) {
            if let Some(year) = note.year {
                let surname = note
                    .responsible()
                    .first()
                    .map(|a| a.surname().to_uppercase())
                    .unwrap_or_else(|| "ANÔNIMO".to_string());
                groups.entry((surname, year)).or_default().push(key.clone());
            }
        }
    }
    let mut letters = HashMap::new();
    for (_, mut keys) in groups {
        if keys.len() > 1 {
            keys.sort_by_key(|k| {
                index
                    .notes
                    .get(k)
                    .map(|n| n.title.to_lowercase())
                    .unwrap_or_default()
            });
            for (i, k) in keys.iter().enumerate() {
                let letter = (b'a' + (i as u8).min(25)) as char;
                letters.insert(k.clone(), letter.to_string());
            }
        }
    }
    letters
}

/// Varredura em ordem do documento para saber o que foi citado
/// (ordem de primeira citação e cálculo do ano-letra).
fn scan_cited_keys(markdown: &str, index: &ReferenceIndex) -> Vec<String> {
    let re =
        Regex::new(r"(!?)@([A-Za-z0-9_:\-\.]+)|\[\[([A-Za-z0-9_/\-\.]+)(?:\|[^\]]*)?\]\]").unwrap();
    let mut order: Vec<String> = Vec::new();
    for caps in re.captures_iter(markdown) {
        let raw_key = if let Some(k) = caps.get(2) {
            k.as_str().to_string()
        } else if let Some(t) = caps.get(3) {
            let s = t.as_str();
            let stem = Path::new(s)
                .file_stem()
                .and_then(|x| x.to_str())
                .unwrap_or(s)
                .to_string();
            stem
        } else {
            continue;
        };
        if let Some((note, _)) = index.get(&raw_key) {
            let canon = note.citekey.clone();
            if !order.contains(&canon) {
                order.push(canon);
            }
        }
    }
    order
}

fn format_bibliography_abnt(note: &ReferenceNoteV1, year: &str) -> String {
    let people = note.responsible();
    let authors = if people.is_empty() {
        "ANÔNIMO".to_string()
    } else {
        let joined = people
            .iter()
            .map(|a| a.abnt())
            .collect::<Vec<_>>()
            .join("; ");
        if note.authors.is_empty() && !note.editors.is_empty() {
            format!("{joined} (org.)")
        } else {
            joined
        }
    };
    let mut title = format!("**{}**", note.title);
    if let Some(sub) = &note.subtitle {
        title.push_str(&format!(": {sub}"));
    }
    let mut entry = format!("{authors}. {title}.");
    if let Some(container) = &note.container_title {
        entry.push_str(&format!(" **{container}**"));
        if let Some(place) = &note.place {
            entry.push_str(&format!(", {place}"));
        }
        if let Some(v) = &note.volume {
            entry.push_str(&format!(", v. {v}"));
        }
        if let Some(n) = &note.issue {
            entry.push_str(&format!(", n. {n}"));
        }
        if let Some(p) = &note.pages {
            entry.push_str(&format!(", p. {p}"));
        }
        entry.push_str(&format!(", {year}."));
    } else {
        if let Some(ed) = &note.edition {
            entry.push_str(&format!(" {ed}. ed."));
        }
        match (&note.place, &note.publisher) {
            (Some(place), Some(pub_)) => entry.push_str(&format!(" {place}: {pub_}, {year}.")),
            (None, Some(pub_)) => entry.push_str(&format!(" {pub_}, {year}.")),
            (Some(place), None) => entry.push_str(&format!(" {place}, {year}.")),
            (None, None) => entry.push_str(&format!(" {year}.")),
        }
    }
    if let Some(doi) = &note.doi {
        let clean = doi.trim_start_matches("https://doi.org/").trim();
        entry.push_str(&format!(" DOI: https://doi.org/{clean}."));
    } else if let Some(url) = &note.url {
        entry.push_str(&format!(" Disponível em: {url}."));
        if let Some(acc) = &note.accessed {
            entry.push_str(&format!(" Acesso em: {acc}."));
        }
    }
    entry
}

fn format_bibliography_vancouver(note: &ReferenceNoteV1, year: &str) -> String {
    let people = note.responsible();
    let authors = if people.is_empty() {
        "Anônimo".to_string()
    } else {
        let list: Vec<String> = people.iter().map(|a| a.vancouver()).collect();
        if list.len() > 6 {
            format!("{}, et al.", list[..6].join(", "))
        } else {
            list.join(", ")
        }
    };
    let mut entry = format!("{authors}. {}.", note.title);
    if let Some(container) = &note.container_title {
        entry.push_str(&format!(" {container}."));
    } else if let Some(pub_) = &note.publisher {
        if let Some(place) = &note.place {
            entry.push_str(&format!(" {place}: {pub_};"));
        } else {
            entry.push_str(&format!(" {pub_};"));
        }
    }
    entry.push_str(&format!(" {year}"));
    if let Some(v) = &note.volume {
        entry.push_str(&format!(";{v}"));
        if let Some(n) = &note.issue {
            entry.push_str(&format!("({n})"));
        }
    }
    if let Some(p) = &note.pages {
        entry.push_str(&format!(":{p}"));
    }
    entry.push('.');
    if let Some(doi) = &note.doi {
        let clean = doi.trim_start_matches("https://doi.org/").trim();
        entry.push_str(&format!(" doi:{clean}."));
    }
    entry
}

/// Resolve as citações do documento contra o índice, no modo dado.
/// Nada some em silêncio: tudo que não resolve vira marcador + diagnóstico.
pub fn process_references_v1(
    markdown: &str,
    index: &ReferenceIndex,
    mode: ReferenceOutputMode,
) -> ReferenceResolution {
    let cfg = parse_doc_config(markdown);
    let mut diagnostics: Vec<ReferenceDiagnostic> = index.load_diagnostics.clone();
    if let Some(invalid) = &cfg.invalid_style {
        diagnostics.push(ReferenceDiagnostic::new(
            ReferenceDiagnosticKind::InvalidStyle,
            format!("estilo de referências inválido: '{invalid}'; usando ABNT"),
        ));
    }

    let cited = scan_cited_keys(markdown, index);
    let year_letters = compute_year_letters(index, &cited);

    let mut resolver = Resolver {
        index,
        cfg,
        mode,
        cited_order: Vec::new(),
        vancouver_idx: HashMap::new(),
        year_letters,
        diagnostics: Vec::new(),
    };

    // 1. Modo direto: ![@k#^extrato-…]
    let re_direct = Regex::new(
        r"!\[@([A-Za-z0-9_:\-\.]+)(?:#\^(extrato-[A-Za-z0-9_\-]+))?((?:\s*,\s*[^\]]+)?)\]",
    )
    .unwrap();
    let res1 = re_direct
        .replace_all(markdown, |caps: &regex::Captures| {
            let mut cit = Citation {
                key: caps.get(1).unwrap().as_str().to_string(),
                suppress_author: false,
                extract_anchor: caps.get(2).map(|m| m.as_str().to_string()),
                page_attr: None,
                locator: None,
            };
            if let Some(tail) = caps.get(3) {
                let t = tail.as_str().trim().trim_start_matches(',').trim();
                if !t.is_empty() {
                    parse_citation_tail(&mut cit, t);
                }
            }
            let raw = caps.get(0).unwrap().as_str().to_string();
            resolver.render_direct(&cit, &raw)
        })
        .to_string();

    // 2. Grupos entre colchetes: [@a; @b, page=…]
    let re_group = Regex::new(r"\[([^\[\]\n]*@[^\[\]\n]*)\]").unwrap();
    let res2 = re_group
        .replace_all(&res1, |caps: &regex::Captures| {
            let inner = caps.get(1).unwrap().as_str();
            let raw = caps.get(0).unwrap().as_str().to_string();
            let mut items = Vec::new();
            let mut ok = true;
            for part in inner.split(';') {
                match parse_single_citation(part) {
                    Some(c) => items.push(c),
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok || items.is_empty() {
                return raw;
            }
            resolver.render_group(&items, &raw)
        })
        .to_string();

    // 3. Wikilinks legados: [[k]] ou [[k|p. 42]]
    let re_wiki = Regex::new(r"(^|[^!])\[\[([^\]|\n]+)(?:\|([^\]\n]+))?\]\]").unwrap();
    let res3 = re_wiki
        .replace_all(&res2, |caps: &regex::Captures| {
            let prefix = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let raw_target = caps.get(2).unwrap().as_str().trim();
            let locator = caps.get(3).map(|m| m.as_str().trim().to_string());
            let key = raw_target
                .strip_prefix("refs/")
                .unwrap_or(raw_target)
                .trim_start_matches('@')
                .trim()
                .to_string();
            if resolver.index.get(&key).is_none() {
                return caps.get(0).unwrap().as_str().to_string();
            }
            let cit = Citation {
                key,
                suppress_author: false,
                extract_anchor: None,
                page_attr: None,
                locator,
            };
            match resolver.render_citation_inner(&cit, false) {
                Some((canonical, text)) => {
                    format!("{}{}", prefix, resolver.link(&canonical, &text))
                }
                None => caps.get(0).unwrap().as_str().to_string(),
            }
        })
        .to_string();

    // 4. Narrativa: @k solto (só citekey existente ou com cara de citekey com ano)
    let re_narr = Regex::new(r"(^|[^\w@/\[\.\-])@([A-Za-z][A-Za-z0-9_\-\.]*)").unwrap();
    let res4 = re_narr
        .replace_all(&res3, |caps: &regex::Captures| {
            let prefix = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let raw_key = caps.get(2).unwrap().as_str();
            // O '.' final da frase não faz parte da citekey.
            let key = raw_key.trim_end_matches('.').to_string();
            let suffix = &raw_key[key.len()..];
            let raw = caps.get(0).unwrap().as_str().to_string();
            if resolver.index.get(&key).is_some() {
                let cit = Citation {
                    key: key.clone(),
                    suppress_author: false,
                    extract_anchor: None,
                    page_attr: None,
                    locator: None,
                };
                return match resolver.render_citation_inner(&cit, true) {
                    Some((canonical, text)) => {
                        format!("{}{}{}", prefix, resolver.link(&canonical, &text), suffix)
                    }
                    None => raw,
                };
            }
            // Cara de citekey (contém ano de 4 dígitos) sem resolução: diagnóstico.
            let has_year = Regex::new(r"[0-9]{4}").unwrap().is_match(&key);
            if has_year {
                resolver.diag_once(
                    ReferenceDiagnosticKind::UnresolvedCitation,
                    format!("citação narrativa não resolvida: @{key}"),
                );
                return format!(
                    "{}{}{}",
                    prefix,
                    resolver.unresolved_marker(&format!("@{key}"), &key),
                    suffix
                );
            }
            raw
        })
        .to_string();

    diagnostics.extend(resolver.diagnostics.clone());

    // Bibliografia
    let mut out = res4;
    if !resolver.cited_order.is_empty() {
        let mut entries: Vec<(String, String)> = Vec::new();
        match resolver.cfg.style {
            Style::Abnt => {
                let mut keys = resolver.cited_order.clone();
                keys.sort_by_key(|k| {
                    index
                        .notes
                        .get(k)
                        .map(|n| {
                            let surname = n
                                .responsible()
                                .first()
                                .map(|a| a.surname().to_uppercase())
                                .unwrap_or_else(|| "ZZZ".to_string());
                            (surname, n.year.unwrap_or(0), n.title.to_lowercase())
                        })
                        .unwrap_or_default()
                });
                for k in keys {
                    if let Some(note) = index.notes.get(&k) {
                        let year = resolver.year_display(note);
                        entries.push((k.clone(), format_bibliography_abnt(note, &year)));
                    }
                }
            }
            Style::Vancouver => {
                for (i, k) in resolver.cited_order.iter().enumerate() {
                    if let Some(note) = index.notes.get(k) {
                        let year = resolver.year_display(note);
                        let entry = format_bibliography_vancouver(note, &year);
                        entries.push((k.clone(), format!("{}. {}", i + 1, entry)));
                    }
                }
            }
        }
        match mode {
            ReferenceOutputMode::Html => {
                let divs: Vec<String> = entries
                    .iter()
                    .map(|(k, e)| {
                        format!(r##"<div class="reference-item" id="ref-{k}">{e}</div>"##)
                    })
                    .collect();
                out.push_str(&format!(
                    "\n\n## {}\n\n<div class=\"joaju-references\">\n{}\n</div>\n",
                    resolver.cfg.bib_title,
                    divs.join("\n")
                ));
            }
            ReferenceOutputMode::Markdown => {
                let texts: Vec<String> = entries.into_iter().map(|(_, e)| e).collect();
                out.push_str(&format!(
                    "\n\n## {}\n\n{}\n",
                    resolver.cfg.bib_title,
                    texts.join("\n\n")
                ));
            }
        }
    }

    ReferenceResolution {
        markdown: out,
        diagnostics,
    }
}

use crate::engine;
use regex::Regex;
use serde::Deserialize;

pub mod html;
pub mod references;
pub mod references_v1;
pub use html::{
    compile_markdown_to_html, compile_markdown_to_html_with_base_dir,
    compile_markdown_to_html_with_source, compile_preprocessed_markdown_to_html,
};
pub use references::{
    resolve_and_process_references, resolve_references_v1, resolve_references_v1_with_mode,
    resolve_references_with_source, ReferenceNote, ReferenceSource,
};
pub use references_v1::{
    parse_reference_note_v1, process_references_v1, AuthorName, Extract, ReferenceDiagnostic,
    ReferenceDiagnosticKind, ReferenceIndex, ReferenceNoteV1, ReferenceOutputMode,
    ReferenceResolution,
};

pub use joaju_markdown::{
    convert_markdown_to_typst, normalize_typst_math_expressions, preprocess_gists,
    preprocess_images, preprocess_tables,
};

#[allow(unused_imports)]
use joaju_templates::{TEMPLATE_ABNT, TEMPLATE_UFSC};

#[derive(Debug, Deserialize)]
pub struct CompileRequest {
    pub markdown: Option<String>,
    pub template: Option<String>,
}

pub fn preprocess_code_blocks(md: &str) -> (String, Vec<(String, Vec<u8>)>) {
    let mut assets = Vec::new();
    let mut counter = 0;

    let re_ped = Regex::new(r"(?s)```pedigree\s*\n(.*?)```").unwrap();
    let res1 = re_ped.replace_all(md, |caps: &regex::Captures| {
        let code = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let fmt = Some("pedigree");

        let mut custom_height: Option<String> = None;
        let mut custom_width: Option<String> = None;

        for line in code.lines() {
            let t = line.trim();
            if t.starts_with("%%") {
                let directive_str = t.trim_start_matches('%').trim();
                for token in directive_str.split_whitespace() {
                    if let Some((k, v)) = token.split_once('=') {
                        let k = k.trim().to_lowercase();
                        let v = v.trim().trim_matches('"').trim_matches('\'');
                        if k == "height"
                            || k == "layout.height"
                            || k == "max_height"
                            || k == "layout.max_height"
                        {
                            custom_height = Some(v.to_string());
                        } else if (k == "scale" || k == "width" || k == "layout.width")
                            && !v.is_empty()
                        {
                            custom_width = Some(v.to_string());
                        }
                    }
                }
            }
        }

        match engine::pedigree::render_pedigree(code, fmt) {
            Ok((_, svg)) => {
                let filename = format!("asset_ped_{}.svg", counter);
                counter += 1;
                assets.push((filename.clone(), svg.into_bytes()));

                let width_arg = custom_width.unwrap_or_else(|| "100%".to_string());
                let img_call = match custom_height {
                    Some(h) => format!(
                        "#image(\"{}\", width: {}, height: {}, fit: \"contain\")",
                        filename, width_arg, h
                    ),
                    None => {
                        format!(
                            "#image(\"{}\", width: {}, fit: \"contain\")",
                            filename, width_arg
                        )
                    }
                };

                format!(
                    "\n#block(breakable: false, width: 100%)[#align(center)[{}]]\n",
                    img_call
                )
            }
            Err(_) => caps.get(0).unwrap().as_str().to_string(),
        }
    });

    let re_chem = Regex::new(r"(?s)```chem\s*\n(.*?)```").unwrap();
    let res2 = re_chem.replace_all(&res1, |caps: &regex::Captures| {
        let code = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let fmt = Some("chem");
        match engine::chem::render_chem(code, fmt) {
            Ok((_, svg)) => {
                let filename = format!("asset_chem_{}.svg", counter);
                counter += 1;
                assets.push((filename.clone(), svg.into_bytes()));
                format!("\n#block(breakable: false, width: 100%)[#align(center)[#image(\"{}\", width: 100%, fit: \"contain\")]]\n", filename)
            }
            Err(_) => caps.get(0).unwrap().as_str().to_string(),
        }
    });

    let re_lirica = Regex::new(r"(?s)```lirica\s*\n(.*?)```").unwrap();
    let res3 = re_lirica.replace_all(&res2, |caps: &regex::Captures| {
        let code = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        match engine::lirica::render_lirica(code) {
            Ok(typst) => format!("\n{}\n", typst),
            Err(_) => caps.get(0).unwrap().as_str().to_string(),
        }
    });

    let re_wireframe = Regex::new(r"(?s)```wireframe\s*\n(.*?)```").unwrap();
    let res4 = re_wireframe.replace_all(&res3, |caps: &regex::Captures| {
        let code = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        match engine::wireframe::render_wireframe(code) {
            Ok(typst) => format!("\n{}\n", typst),
            Err(_) => caps.get(0).unwrap().as_str().to_string(),
        }
    });

    let re_sequence = Regex::new(r"(?s)```sequence\s*\n(.*?)```").unwrap();
    let res5 = re_sequence.replace_all(&res4, |caps: &regex::Captures| {
        let code = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        match engine::sequence::render_sequence(code) {
            Ok(typst) => format!("\n{}\n", typst),
            Err(_) => caps.get(0).unwrap().as_str().to_string(),
        }
    });

    let re_graph = Regex::new(r"(?s)```graph\s*\n(.*?)```").unwrap();
    let res6 = re_graph.replace_all(&res5, |caps: &regex::Captures| {
        let code = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        match engine::graph::render_graph(code) {
            Ok(typst) => format!("\n{}\n", typst),
            Err(_) => caps.get(0).unwrap().as_str().to_string(),
        }
    });

    (res6.to_string(), assets)
}

pub fn compile_markdown_to_pdf(markdown: &str) -> Result<Vec<u8>, String> {
    compile_markdown_to_pdf_with_options(markdown, None)
}

pub fn compile_markdown_to_pdf_with_options(
    markdown: &str,
    template_override: Option<&str>,
) -> Result<Vec<u8>, String> {
    let clean_md_owned;
    let clean_md = {
        // Contrato de referências v1 (joaju#101): o PDF usa o mesmo
        // resolvedor do HTML, a partir dos MDs, em modo Markdown.
        // Sem `.bib`/CSL embutido. Base: diretório de trabalho.
        let resolved = references::resolve_references_v1_with_mode(
            markdown,
            Some(references::ReferenceSource::FileSystem(None)),
            references_v1::ReferenceOutputMode::Markdown,
        );
        clean_md_owned = resolved.markdown;
        clean_md_owned.trim()
    };
    if clean_md.is_empty() {
        return Err("Conteúdo Markdown vazio".to_string());
    }

    let mut title = "Documento Acadêmico".to_string();
    let mut subtitle: Option<String> = None;
    let mut author = "".to_string();
    let mut institution = "".to_string();
    let mut city = "".to_string();
    let mut year = "".to_string();
    let mut template_name = template_override.map(|s| s.to_string());

    let mut body_md = clean_md;
    if let Some(stripped) = clean_md.strip_prefix("---") {
        if let Some(end_idx) = stripped.find("---") {
            let frontmatter = &stripped[..end_idx];
            body_md = stripped[end_idx + 3..].trim();
            let mut lines = frontmatter.lines().peekable();
            while let Some(line) = lines.next() {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_lowercase();
                    let v_trimmed = v.trim();
                    let val = if v_trimmed == "|-"
                        || v_trimmed == "|"
                        || v_trimmed == ">"
                        || v_trimmed == ">-"
                        || v_trimmed.is_empty()
                    {
                        let mut block_lines = Vec::new();
                        while let Some(next_line) = lines.peek() {
                            if next_line.starts_with("  ") || next_line.starts_with('\t') {
                                block_lines.push(next_line.trim());
                                lines.next();
                            } else if next_line.trim().is_empty() {
                                lines.next();
                            } else {
                                break;
                            }
                        }
                        if !block_lines.is_empty() {
                            block_lines.join("\n")
                        } else {
                            v_trimmed.trim_matches('"').trim_matches('\'').to_string()
                        }
                    } else {
                        v_trimmed.trim_matches('"').trim_matches('\'').to_string()
                    };

                    if key == "titulo" || key == "title" {
                        title = val;
                    } else if key == "subtitulo" || key == "subtitle" {
                        subtitle = Some(val);
                    } else if key == "autor" || key == "author" {
                        author = val;
                    } else if key == "instituicao" || key == "institution" {
                        institution = val;
                    } else if key == "local" || key == "city" {
                        city = val;
                    } else if key == "ano" || key == "year" {
                        year = val;
                    } else if (key == "template" || key == "modelo" || key == "perfil")
                        && template_name.is_none()
                    {
                        template_name = Some(val);
                    }
                }
            }
        }
    }

    let (code_blocks_processed, assets) = preprocess_code_blocks(body_md);
    let mut processed = preprocess_tables(&code_blocks_processed);
    processed = preprocess_images(&processed);
    processed = preprocess_gists(&processed);
    processed = normalize_typst_math_expressions(&processed);
    processed = convert_markdown_to_typst(&processed);

    let mut typst_code = String::new();

    match template_name.as_deref() {
        Some("trabalho-ufsc") | Some("ufsc") => {
            typst_code.push_str("#import \"trabalho-ufsc.typ\": trabalho_ufsc\n\n");
            typst_code.push_str("#show: doc => trabalho_ufsc(\n  doc,\n");
            if !institution.is_empty() {
                typst_code.push_str(&format!(
                    "  instituicao: \"{}\",\n",
                    institution.replace('\n', "\\n").replace('"', "\\\"")
                ));
            }
            if !author.is_empty() {
                typst_code.push_str(&format!("  autor: \"{}\",\n", author.replace('"', "\\\"")));
            }
            typst_code.push_str(&format!("  titulo: \"{}\",\n", title.replace('"', "\\\"")));
            if let Some(ref sub) = subtitle {
                typst_code.push_str(&format!("  subtitulo: \"{}\",\n", sub.replace('"', "\\\"")));
            }
            if !city.is_empty() {
                typst_code.push_str(&format!("  local: \"{}\",\n", city.replace('"', "\\\"")));
            }
            if !year.is_empty() {
                typst_code.push_str(&format!("  ano: \"{}\",\n", year.replace('"', "\\\"")));
            }
            typst_code.push_str(")\n\n");
            let clean_body = processed.replace("= REFERÊNCIAS BIBLIOGRÁFICAS", "");
            typst_code.push_str(&clean_body);
        }
        Some("abnt") | Some("artigo") => {
            typst_code.push_str("#import \"template.typ\": abnt\n\n");
            typst_code.push_str("#show: doc => abnt(doc)\n\n");
            typst_code.push_str(&format!("= {}\n\n", title));
            if !author.is_empty() {
                typst_code.push_str(&format!("*{}*\n\n", author));
            }
            typst_code.push_str("#v(0.5cm)\n\n");
            typst_code.push_str(&processed);
        }
        _ => {
            typst_code.push_str(
                "#set page(paper: \"a4\", margin: (top: 2.5cm, bottom: 2.5cm, left: 3cm, right: 2cm))\n",
            );
            typst_code.push_str("#set text(size: 11pt, lang: \"pt\")\n");
            typst_code.push_str("#set par(justify: true, leading: 0.75em)\n\n");

            typst_code.push_str(&format!("= {}\n\n", title));
            if !author.is_empty() {
                typst_code.push_str(&format!("*{}*\n\n", author));
            }
            typst_code.push_str("#v(0.5cm)\n\n");
            typst_code.push_str(&processed);
        }
    }

    let file_resolver_assets: Vec<(&str, &[u8])> = assets
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    compile_typst_to_pdf_with_assets(&typst_code, file_resolver_assets)
}

#[cfg(all(feature = "pdf", not(target_os = "android")))]
#[repr(C)]
struct JoajuPdfAsset {
    name: *const std::os::raw::c_char,
    data: *const u8,
    len: usize,
}

#[cfg(all(feature = "pdf", not(target_os = "android")))]
extern "C" {
    fn joaju_pdf_compile_with_assets(
        typst_code: *const std::os::raw::c_char,
        assets_ptr: *const JoajuPdfAsset,
        assets_len: usize,
        out_pdf_data: *mut *mut u8,
        out_pdf_len: *mut usize,
        out_error: *mut *mut std::os::raw::c_char,
    ) -> i32;
    fn joaju_pdf_free_bytes(ptr: *mut u8, len: usize);
    fn joaju_pdf_free_string(ptr: *mut std::os::raw::c_char);
}

pub fn compile_typst_to_pdf(typst_code: &str) -> Result<Vec<u8>, String> {
    compile_typst_to_pdf_with_assets(typst_code, vec![])
}

#[cfg(all(feature = "pdf", not(target_os = "android")))]
pub fn compile_typst_to_pdf_with_assets(
    typst_code: &str,
    mut assets: Vec<(&str, &[u8])>,
) -> Result<Vec<u8>, String> {
    use std::ffi::{CStr, CString};
    use std::ptr;

    assets.push(("trabalho-ufsc.typ", TEMPLATE_UFSC.as_bytes()));
    assets.push(("template.typ", TEMPLATE_ABNT.as_bytes()));

    let c_code = CString::new(typst_code).map_err(|e| e.to_string())?;

    let c_names: Vec<CString> = assets
        .iter()
        .map(|(name, _)| CString::new(*name).unwrap_or_default())
        .collect();

    let raw_assets: Vec<JoajuPdfAsset> = assets
        .iter()
        .zip(c_names.iter())
        .map(|((_, bytes), c_name)| JoajuPdfAsset {
            name: c_name.as_ptr(),
            data: bytes.as_ptr(),
            len: bytes.len(),
        })
        .collect();

    let mut out_data: *mut u8 = ptr::null_mut();
    let mut out_len: usize = 0;
    let mut out_err: *mut std::os::raw::c_char = ptr::null_mut();

    let rc = unsafe {
        joaju_pdf_compile_with_assets(
            c_code.as_ptr(),
            raw_assets.as_ptr(),
            raw_assets.len(),
            &mut out_data,
            &mut out_len,
            &mut out_err,
        )
    };

    if rc == 0 && !out_data.is_null() {
        let slice = unsafe { std::slice::from_raw_parts(out_data, out_len) };
        let vec = slice.to_vec();
        unsafe { joaju_pdf_free_bytes(out_data, out_len) };
        Ok(vec)
    } else {
        let err_msg = if !out_err.is_null() {
            let msg = unsafe { CStr::from_ptr(out_err).to_string_lossy().into_owned() };
            unsafe { joaju_pdf_free_string(out_err) };
            msg
        } else {
            "Erro desconhecido ao compilar PDF".to_string()
        };
        Err(err_msg)
    }
}

#[cfg(all(feature = "pdf", target_os = "android"))]
pub fn compile_typst_to_pdf_with_assets(
    _typst_code: &str,
    _assets: Vec<(&str, &[u8])>,
) -> Result<Vec<u8>, String> {
    Err("PDF compilation via Typst is not supported on Android".to_string())
}

#[cfg(not(feature = "pdf"))]
pub fn compile_typst_to_pdf_with_assets(
    _typst_code: &str,
    _assets: Vec<(&str, &[u8])>,
) -> Result<Vec<u8>, String> {
    Err("PDF compilation is disabled. Compile joaju with the 'pdf' feature enabled.".to_string())
}

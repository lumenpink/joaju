use std::env;
use std::path::PathBuf;
use std::process::Command;

const JOAJU_PDF_REQUIRED_VERSION: &str = "0.1.0-dev.47";

/// Baixa a staticlib do joaju-pdf. O artefato e publico: o header de
/// autorizacao so e enviado quando `token` esta presente.
fn download_staticlib(url: &str, dest: &PathBuf, token: Option<&str>) -> bool {
    let mut cmd = Command::new("curl");
    cmd.arg("-s").arg("-f");
    if let Some(t) = token {
        cmd.arg("-H").arg(format!("Authorization: token {t}"));
    }
    cmd.arg("-o").arg(dest).arg(url);
    match cmd.status() {
        Ok(status) => status.success() && dest.exists(),
        Err(_) => false,
    }
}

fn main() {
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let target = env::var("TARGET").unwrap_or_else(|_| "x86_64-unknown-linux-musl".to_string());

    let full_version = env::var("JOAJU_FULL_VERSION")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| {
            std::fs::read_to_string("VERSION")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|v| !v.is_empty())
        })
        .unwrap_or_else(|| env::var("CARGO_PKG_VERSION").unwrap());

    println!("cargo:rustc-env=JOAJU_FULL_VERSION={full_version}");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=VERSION");
    println!("cargo:rerun-if-env-changed=JOAJU_FULL_VERSION");

    // PDF feature flag check: if 'pdf' feature is not enabled, do not link or download joaju-pdf
    if env::var("CARGO_FEATURE_PDF").is_err() {
        return;
    }

    // Android targets do not link joaju-pdf staticlib
    if target.contains("android") {
        return;
    }

    // 1. Verificar se existe biblioteca estática local construída no repositório joaju-pdf
    let local_paths = [
        PathBuf::from("/home/lumen/src/joaju-pdf/target/x86_64-unknown-linux-musl/release"),
        PathBuf::from(format!("/home/lumen/src/joaju-pdf/target/{target}/release")),
        PathBuf::from("/home/lumen/src/joaju-pdf/target/release"),
        PathBuf::from(format!("/home/lumen/src/joaju-pdf/target/{target}/debug")),
        PathBuf::from("/home/lumen/src/joaju-pdf/target/debug"),
    ];

    let mut found_dir = None;
    for p in &local_paths {
        if p.join("libjoaju_pdf.a").exists() || p.join("joaju_pdf.lib").exists() {
            found_dir = Some(p.clone());
            break;
        }
    }

    let link_dir = if let Some(dir) = found_dir {
        dir
    } else {
        // 2. Se não existir localmente, baixar o artefato da Forgejo Generic Packages
        let target_artifact = if target.contains("windows") {
            "libjoaju_pdf-x86_64-windows.a"
        } else if target.contains("aarch64") {
            "libjoaju_pdf-aarch64-linux.a"
        } else {
            "libjoaju_pdf-x86_64-linux.a"
        };

        let dest_lib = out_dir.join("libjoaju_pdf.a");
        if !dest_lib.exists() {
            let version = env::var("JOAJU_PDF_STATIC_VERSION")
                .unwrap_or_else(|_| JOAJU_PDF_REQUIRED_VERSION.to_string());
            let url = format!(
                "https://gambi.2lp.in/api/packages/lumen/generic/joaju-pdf-static/{version}/{target_artifact}"
            );

            // Artefato publico: baixa sem token por padrao. Se uma variavel
            // de token estiver definida, envia o header por compatibilidade;
            // a ausencia de token nao e erro (joaju#102).
            let token: Option<String> = env::var("GAMBI_2LP_IN_TOKEN")
                .or_else(|_| env::var("GIT_2LP_TOKEN"))
                .or_else(|_| env::var("REGISTRY_TOKEN"))
                .or_else(|_| env::var("FORGEJO_TOKEN"))
                .ok()
                .filter(|t| !t.trim().is_empty());

            let downloaded = download_staticlib(&url, &dest_lib, token.as_deref());

            if !downloaded {
                let fallbacks = ["latest-dev", "0.1.0-dev", "0.1.0"];
                for fb in fallbacks {
                    let fallback_url = format!(
                        "https://gambi.2lp.in/api/packages/lumen/generic/joaju-pdf-static/{fb}/{target_artifact}"
                    );
                    if download_staticlib(&fallback_url, &dest_lib, token.as_deref()) {
                        break;
                    }
                }
            }
        }
        out_dir
    };

    println!("cargo:rustc-link-search=native={}", link_dir.display());
    println!("cargo:rustc-link-lib=static=joaju_pdf");
    println!("cargo:rustc-link-arg=-Wl,--allow-multiple-definition");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=VERSION");
    println!("cargo:rerun-if-env-changed=JOAJU_FULL_VERSION");

    let full_version = env::var("JOAJU_FULL_VERSION")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| {
            std::fs::read_to_string("VERSION")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|v| !v.is_empty())
        })
        .unwrap_or_else(|| env::var("CARGO_PKG_VERSION").unwrap());

    println!("cargo:rustc-env=JOAJU_FULL_VERSION={full_version}");
}

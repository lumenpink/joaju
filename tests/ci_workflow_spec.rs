use std::fs;

#[test]
fn test_ci_workflow_has_kombinat_notification_and_no_latest() {
    let ci_path = ".forgejo/workflows/ci.yml";
    let content = fs::read_to_string(ci_path).expect("ci.yml must exist");

    assert!(
        !content.contains("127.0.0.1:4040"),
        "ci.yml must not notify legacy Kombinat daemon on 4040"
    );

    assert!(
        content.contains("cargo publish --registry gambi"),
        "ci.yml must publish to Gambi registry"
    );

    assert!(
        !content.contains("joaju-static/latest/"),
        "ci.yml must not publish static packages to mutable 'latest' alias"
    );
}

#[test]
fn test_ci_workflow_stages_catalog_json_to_banca() {
    let ci_path = ".forgejo/workflows/ci.yml";
    let content = fs::read_to_string(ci_path).expect("ci.yml must exist");

    assert!(
        content.contains("site/downloads/catalog.json"),
        "ci.yml must stage site/downloads/catalog.json when committing to Banca"
    );
}

#[test]
fn test_ci_workflow_injects_full_version_in_build() {
    let ci_path = ".forgejo/workflows/ci.yml";
    let content = fs::read_to_string(ci_path).expect("ci.yml must exist");

    assert!(
        content.contains("JOAJU_FULL_VERSION"),
        "ci.yml must provide JOAJU_FULL_VERSION to compiler"
    );
}

#[test]
fn test_ci_workflow_sem_token_nos_jobs_de_download() {
    let ci_path = ".forgejo/workflows/ci.yml";
    let content = fs::read_to_string(ci_path).expect("ci.yml must exist");

    // O job de teste (download/build/teste) nao pode materializar token.
    let test_job = content
        .split("  deploy-banca:")
        .next()
        .expect("ci.yml deve ter job test antes de deploy-banca");
    assert!(
        !test_job.contains("credentials.toml"),
        "job test nao pode escrever credentials.toml"
    );

    // credentials.toml so pode aparecer no passo de publish do crate.
    assert_eq!(
        content.matches("credentials.toml").count(),
        1,
        "credentials.toml deve aparecer uma unica vez (passo de publish)"
    );
    let publish_idx = content
        .find("Publish Crate to Canonical Gambi Registry")
        .expect("ci.yml deve ter passo de publish do crate");
    let cred_idx = content
        .find("credentials.toml")
        .expect("credentials.toml deve existir no publish");
    assert!(
        cred_idx > publish_idx,
        "credentials.toml deve ser escrito dentro do passo de publish"
    );

    // A configuracao do registro (URL) continua presente para download.
    assert!(
        content.contains("sparse+https://gambi.2lp.in/api/packages/lumen/cargo/"),
        "ci.yml deve manter a URL do registro gambi para download sem token"
    );
}

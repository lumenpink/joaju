use std::fs;

#[test]
fn test_compose_joaju_usa_imagem_precompilada() {
    let content = fs::read_to_string("compose.yaml").expect("compose.yaml deve existir");
    assert!(
        content.contains("image: gambi.2lp.in/lumen/joaju:latest"),
        "servico joaju deve referenciar a imagem pre-compilada publicada na Gambi"
    );
    // build local continua possivel com a mesma tag
    assert!(
        content.contains("build: ."),
        "compose deve manter build local do servico joaju"
    );
}

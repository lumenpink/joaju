# Spec 102 — Remover token hardcoded do build.rs

Ticket: lumen/joaju#102 (segurança, auditoria de tokens 2026-12-13).

## Problema
`build.rs` embutia, como fallback, um token da Gambi usado para baixar a
staticlib do joaju-pdf do registro de pacotes genéricos. O artefato é
público: o download sem autenticação retorna HTTP 200. Token só é
necessário para publicar pacote e para push, nunca para baixar.

## Desenho
- Remover o fallback hardcoded: nenhum literal de token no código.
- Download passa a ser feito **sem** header de autorização por padrão.
- Compatibilidade: se uma das variáveis de ambiente de token estiver
  definida e não vazia (`GAMBI_2LP_IN_TOKEN`, `GIT_2LP_TOKEN`,
  `REGISTRY_TOKEN`, `FORGEJO_TOKEN`), o header é enviado; a ausência de
  token **não** é erro.
- A lógica de download é extraída para uma função auxiliar que recebe
  `Option<&str>` e só monta o header quando há token.

## Aceite
- Nenhum literal de token no `build.rs` (teste de varredura em
  `tests/build_rs_token_spec.rs`).
- Build limpo, sem nenhuma variável de token no ambiente, baixa a
  staticlib (feature `pdf`) e compila.
- Suíte de testes verde; fmt/clippy limpos.

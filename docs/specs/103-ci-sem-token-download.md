# Spec 103 — CI sem token nos jobs que só baixam crates

Ticket: lumen/joaju#103 (auditoria de tokens 2026-12-13).

## Problema
`.forgejo/workflows/ci.yml` escrevia o token da Gambi no
`credentials.toml` do cargo já no passo de configuração dos jobs `test`
e `deploy-banca`, embora o registro declare `auth-required: false` e
responda sem autenticação para download. Só publicar pacote e push
precisam de credencial.

## Desenho
- Job `test`: o passo "Configure Canonical Gambi Cargo Registry" passa a
  escrever só o `config.toml` (URL do registro), sem env de token e sem
  `credentials.toml`.
- Job `deploy-banca`: idem no passo de configuração. O token para o
  `cargo publish` é materializado **dentro** do passo
  "Publish Crate to Canonical Gambi Registry", imediatamente antes da
  publicação, que é o único momento do workflow que precisa dele no
  cargo. Os passos que publicam staticlib via curl e o push para a Banca
  já recebiam o token por env própria e não mudam.

## Aceite
- Nenhum passo de download/build/teste escreve `credentials.toml`.
- `credentials.toml` aparece uma única vez no workflow, no passo de
  publish do crate.
- Suíte local verde (inclui `tests/ci_workflow_spec.rs`); CI da forja
  pode ficar em fila — vale a suíte local declarada.

# Spec 101 — Contrato de referências v1 no Joaju

Ticket: lumen/joaju#101. Fonte: `docs/contrato-referencias-bibliograficas.md`
no repo lumen/mandu (contrato v1, aprovado pela Lumen em 2026-12-13,
PR mandu#82). Sem compatibilidade reversa com o formato atual onde o
contrato quebra o formato (seção 10 do contrato).

## Desenho

Novo módulo `src/compiler/references_v1.rs`, resolvedor único usado pelo
HTML (`prepare_markdown`/`compile_markdown_to_html*`) e pelo PDF
(`compile_markdown_to_pdf_with_options`, modo de saída Markdown):

- **Modelo completo (seção 4 do contrato):** `ReferenceNoteV1` com
  autores/editores/tradutores estruturados (`family`/`given`/`literal`),
  `subtitle`, `container_title`, `place`, `edition`, `volume`, `issue`,
  `pages`, `doi`, `isbn`, `issn`, `url`, `accessed`, `language`,
  `item_type`, `zotero_key`, `citekeys_anteriores`, extratos da seção 5.
  Parser de frontmatter próprio (subconjunto YAML das notas), sem nova
  dependência. Strings legadas de autor ("Família, Nome", wikilink) são
  toleradas na leitura e convertidas ao modelo estruturado.
- **Extratos (seção 5):** callout com âncora `^extrato-…`; página é o
  rótulo do cabeçalho; primeiro parágrafo do callout é o texto, os
  seguintes são comentário; extrato marcado como removido na origem
  continua resolvendo, com diagnóstico.
- **Sintaxe (seção 6):** `[@k]`, `@k` narrativa (`Silva (2024)`),
  `[@a; @b]` múltipla, `[-@k]` supressão de autor, localizador livre,
  extrato modo referência `[@k#^extrato-…]` e modo direto
  `![@k#^extrato-…]` (curta entre aspas até 240 caracteres; longa em
  bloco). Wikilink `[[k]]`/`[[k|p. …]]` segue aceito como forma legada
  parentética.
- **Página (seção 6.3):** `page=N|none|auto` por citação vence
  `referencias.pagina: ocultar` do documento, que vence o padrão
  (página do extrato ou localizador).
- **Estilos:** `referencias.estilo: abnt|vancouver` (legado:
  `estilo: numerico` = Vancouver). ABNT e Vancouver de verdade, na
  citação e na lista; ano-letra (`2024a`) calculado na renderização.
  Estilo inválido gera diagnóstico e cai para ABNT.
- **Diagnósticos explícitos:** citação não resolvida (marcada no texto
  renderizado), extrato ausente, extrato removido na origem, citekey
  antiga via alias (aviso), citekey duplicada na indexação e estilo
  inválido. API: `resolve_references_v1` devolve
  `ReferenceResolution { markdown, diagnostics }`.
- **PDF sem `.bib`:** removidos o `#bibliography("referencias.bib")` do
  template UFSC e os assets embutidos `REFERENCIAS_BIB`/`TRABALHO_UFSC_CSL`;
  o PDF resolve as citações dos MDs pelo mesmo resolvedor (modo
  Markdown) quando há índice em disco. Limitação nomeada: o caminho do
  PDF usa o diretório de trabalho como base das refs (a assinatura
  atual não recebe `base_dir`).

## Quebra nomeada de testes legados
A forma narrativa muda de `(SILVA, 2024)` para `Silva (2024)` (contrato
§6.1); as asserções de `tests/references_spec.rs` e
`tests/prepare_markdown_spec.rs` que codificavam a forma antiga foram
atualizadas para a forma do contrato.

## Aceite
- Testes novos em `tests/references_v1_spec.rs` cobrindo os itens acima.
- Suíte completa verde; fmt/clippy limpos; nenhum `.bib`/CSL embutido
  restante no caminho de renderização.

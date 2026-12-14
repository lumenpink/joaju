# Spec 52 — Imagem pré-compilada no compose

Ticket: lumen/joaju#52.

## Pedido original
Adicionar `image: git.2lp.in/lumen/joaju:latest` no serviço `joaju` do
`compose.yaml` para pull pré-compilado.

## Avaliação (2026-12-13)
- A imagem **existe**: o registro de pacotes da Gambi lista o pacote
  container `lumen/joaju` com a versão `latest` (API de pacotes).
- O host canônico do registro hoje é `gambi.2lp.in`: é o host de todos
  os artefatos do ecossistema (cargo, generic, containers da CI) e o
  padrão dos compose vizinhos (ex.: lacraia usa
  `gambi.2lp.in/lumen/lacraia:latest`). `git.2lp.in` não responde nos
  endpoints da forja/registro (`/api/v1/version` e `/v2/`), então o nome
  do ticket (out/2026) é o nome antigo do host.
- Decisão: usar `gambi.2lp.in/lumen/joaju:latest`, mantendo `build: .`
  — com os dois campos, o compose faz pull da imagem publicada quando
  disponível e o build local continua possível com a mesma tag.

## Aceite
- `compose.yaml` válido (YAML) com `image:` no serviço `joaju`.
- Teste de varredura em `tests/compose_image_spec.rs`.

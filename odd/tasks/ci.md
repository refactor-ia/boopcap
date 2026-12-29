# ci — CI confiable en Mac y Windows

Issue: refactor-ia/boopcap#1.

## Specs

- C1 — El CI de Mac no depende de las máquinas Apple Silicon de GitHub. Los tests corren en una Mac Intel, y la app se compila para Apple Silicon.
- C2 — Un commit nuevo en un PR cancela la corrida anterior de ese PR. En `main` no se cancela ninguna.
- C3 — Solo `main` guarda la caché de Rust; los PR la leen.
- C4 — Las versiones de Rust y de las acciones son fijas o de una versión mayor vigente, y ningún trabajo pasa de 30 minutos de ejecución.
- C5 — Cargo reintenta hasta 10 veces una descarga que falla por la red.

## Tasks

- [x] T1 — C1 a C4: `.github/workflows/ci.yml` — PR #8, commit ab799fb
- [ ] T2 — C5: reintentos de red — rama `ci/1-reintentos-red`

## Log

- L1 — Juan (2026-12-29): "CI tiene que andar fino, muy fino".
- L2 — De los 14 intentos de Mac con `macos-latest` que terminaron sin que los canceláramos, 9 se cancelaron sin máquina ni pasos, casi todos a los 15 minutos. GitHub reconoce falta de capacidad en Apple Silicon: actions/runner-images#15291.
- L3 — Prueba con cuatro etiquetas a la vez (corrida 52596829851): `macos-26-intel` y `macos-15-intel` arrancaron en 4 y 6 segundos; `macos-26` y `macos-15` seguían en cola a los 95.
- L4 — Los tests dejan de correr en Apple Silicon dentro del CI. Se corren ahí en la Mac de desarrollo antes de cada PR. Cuando GitHub retire Intel o recupere capacidad, volver a Apple Silicon.
- L5 — La caché ocupaba 9,3 GB de los 10 GB del repositorio porque cada PR guardaba la suya.
- L6 — Primera corrida en Intel (52597368248, `b382e6b`), sin caché: clippy tardó 334 s, los tests 216 s y la compilación se cortó a los 569 s por el límite de 20 minutos. Tests y compilación pasan a trabajos paralelos, con límite de 30.
- L7 — T1 (2026-12-29): los cuatro trabajos pasaron en `6c627e3` (corrida 52601157050), en 13 minutos y sin caché de Rust.
- L8 — La primera corrida de `main` (52604103451, `ab799fb`) falló al compilar en Mac: la máquina perdió la red y Cargo agotó sus reintentos al bajar una dependencia. En la misma máquina también falló la descarga de la caché. No fue el código.

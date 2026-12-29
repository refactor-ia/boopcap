# captura-pantalla — Captura de pantalla completa, ventana y zona

Issue: refactor-ia/boopcap#1. Roadmap: #2.

## Specs

- S1 — App base con Rust y Tauri, que compile en Mac y Windows desde GitHub Actions.
- S2 — Captura de pantalla completa y de ventana, guardada como PNG y copiada al portapapeles.
- S3 — Captura de una zona elegida con el mouse.
- S4 — Atajo global e ícono en la barra del sistema.
- S5 — Aviso claro si falta el permiso de grabación de pantalla en Mac; no guarda una imagen vacía.
- S6 — Las tres capturas funcionan en Mac y Windows, con dos monitores y escalas distintas.

## Tasks

- [x] T1 — S1: app base y CI — PR #3, commit 71645bb
- [x] T2 — S2: pantalla completa y ventana — rama `feat/1-captura-pantalla-ventana`
- [ ] T3 — S3: zona
- [ ] T4 — S4: atajo global e ícono
- [ ] T5 — S5: permiso en Mac — aviso incluido en T2; falta probar el caso sin permiso
- [ ] T6 — S6: prueba manual en Mac y Windows

## Log

- L1 — Juan (2026-12-29): Mac y Windows desde el día uno; "rust y tauri. Pero en orden".
- L2 — Juan aprobó los seis milestones y esta tarea.
- L3 — Juan no tiene Windows; consigue uno o armamos una VM. Bloquea solo T6.
- L4 — Interfaz en Svelte, elegida por el agente. Los íconos son los de la plantilla de Tauri; hay que reemplazarlos antes de publicar.
- L5 — Juan probó T2 en su Mac (2026-12-29): "la captura anduvo ok, portapapeles también, los png también". Windows sigue pendiente en T6.
- L6 — En Mac, `xcap` 0.11 usa `CGWindowListCreateImage`, obsoleta. Si deja de andar, pasar a ScreenCaptureKit.

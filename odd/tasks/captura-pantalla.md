# captura-pantalla — Captura de pantalla completa, ventana y zona

Issue: refactor-ia/boopcap#1. Roadmap: #2.

## Specs

- S1 — App base con Rust y Tauri, que compile en Mac y Windows desde GitHub Actions.
- S2 — Captura de pantalla completa y de ventana, guardada como PNG y copiada al portapapeles.
- S3 — Captura de una zona elegida con el mouse.
- S4 — Atajo global e ícono en la barra del sistema.
- S5 — Aviso claro si falta el permiso de grabación de pantalla en Mac; no guarda una imagen vacía.
- S6 — Las tres capturas funcionan en Mac, con dos monitores y escalas distintas. En Windows, el código compila y pasa los tests en CI; la prueba en una PC real queda afuera (L14).
- S7 — Si falla la escritura del PNG, no queda un archivo incompleto y la imagen se copia igual al portapapeles. Si la captura se guardó pero falló el portapapeles o la vuelta de la ventana, la persona se entera de que está guardada y de qué falló, aunque Boopcap estuviera oculto.
- S8 — Cancelar con Escape a mitad del arrastre no guarda nada al soltar el mouse. Un clic con un temblor de menos de 4 unidades en ambos sentidos no guarda una imagen: la selección sigue abierta.

## Tasks

- [x] T1 — S1: app base y CI — PR #3, commit 71645bb
- [x] T2 — S2: pantalla completa y ventana — PR #4, commit beecc3e
- [x] T3 — S3: zona — PR #5, commit 041cbbe
- [x] T4 — S4: atajo global e ícono, y zona sobre apps en pantalla completa en Mac — PR #6, commit 7c1c6ea
- [x] T5 — S5: permiso en Mac — incluido en T2, comprobado en L13
- [x] T6 — S6: revisión con Cortex y evidencia de los PR #4 a #7 (L14)
- [x] T9 — S6: comprobar las capturas con pantallas de escalas distintas (L16) — comprobado en L22
- [x] T7 — S7: corregir los hallazgos de la revisión con Cortex (L15) — PR #7, commit 97d80b3, comprobado en L19
- [x] T8 — S8: corregir los dos hallazgos de la segunda revisión con Cortex (L18) — PR #7, commit 97d80b3, comprobado en L20

## Log

- L1 — Juan (2026-12-29): Mac y Windows desde el día uno; "rust y tauri. Pero en orden".
- L2 — Juan aprobó los seis milestones y esta tarea.
- L3 — Juan no tiene Windows; consigue uno o armamos una VM. Bloquea solo T6.
- L4 — Interfaz en Svelte, elegida por el agente. Los íconos son los de la plantilla de Tauri; hay que reemplazarlos antes de publicar.
- L5 — Juan probó T2 en su Mac (2026-12-29): "la captura anduvo ok, portapapeles también, los png también". Windows sigue pendiente en T6.
- L6 — En Mac, `xcap` 0.11 usa `CGWindowListCreateImage`, obsoleta. Si deja de andar, pasar a ScreenCaptureKit.
- L7 — Juan probó T3 en su Mac con dos pantallas (2026-12-29): "anduvo todo". Windows sigue pendiente en T6.
- L8 — En Mac, la selección de zona no cubre una app en pantalla completa. Se resuelve en T4, porque ahí el atajo permite empezar sin salir de esa app.
- L9 — Las compilaciones locales en Mac se firman con `APPLE_SIGNING_IDENTITY`: sin firma fija, macOS invalida el permiso de captura en cada compilación.
- L10 — Atajo elegido por el agente: Cmd+Shift+2 en Mac y Ctrl+Shift+2 en Windows. Cerrar la ventana deja la app en la barra.
- L11 — En Mac, la app sale del Dock mientras dura la selección de zona: macOS no deja poner ventanas comunes sobre una app en pantalla completa.
- L12 — Juan probó T4 en su Mac (2026-12-29): el permiso se conservó al recompilar con firma; atajo, captura sobre pantalla completa, cierre e ícono, bien. Al cancelar con Escape quedó en su gestor de ventanas; lo atribuye al gestor y lo da por bueno. Sin investigar.
- L13 — T5 (2026-12-29): con el permiso rechazado por macOS (14:51:33 a 14:51:54), Juan vio el aviso y no se guardó ninguna imagen en `Imágenes/Boopcap`.
- L14 — Juan (2026-12-29): "suma al workflow tirarle cortex con las skills que hagan falta como un plus de seguridad. Sin eso no considero mergeable un pr. Además evidencia, necesito evidencia tangible de que esta ok lo que estamos mandando ... esto esta en la skill de maintainer delivery. Sin eso no esta listo. 1. si pasa lo que te pido arriba mergeas. 2. windows afuera mejor. Dependemos de las pruebas y no tengo una acá para hacerlo."
- L15 — Revisión con Cortex de los PR #4 (`f43da1c`), #5 (`6c13f59`) y #6 (`b46b037`): sin defectos de código que bloqueen. Se corrigen en T7: PNG incompleto con el disco lleno, falla silenciosa del portapapeles con la ventana oculta y captura guardada que parece fallida. Quedan anotados: dos copias abiertas en Windows, permiso quitado con la app abierta y pantalla desconectada durante la selección (los dos últimos, sin comprobar).
- L16 — Las cuatro pantallas de Juan informan escala 2 (`NSScreen.backingScaleFactor`, 2026-12-29). La parte de S6 sobre escalas distintas sigue sin comprobar en un equipo real.
- L17 — T7 implementada: con el código anterior fallaron 4 tests por lo esperado; con la corrección pasan los 19 en Mac. Falta comprobar en la app abierta que la ventana vuelva con el aviso.
- L18 — Segunda revisión con Cortex, con modelos distintos del que escribió el código: `nan/glm5.4` en los PR #4 a #7 y `nan/deepseek-v4-flash` como prueba adversarial. Ningún hallazgo bloquea. Se corrigen en T8 dos sospechas: un arrastre sin soltar que se envía después de Escape, y el clic con temblor que guarda una imagen diminuta. La primera ronda (L15) corrió con el mismo modelo que escribió el código y no cuenta como independiente.
- L19 — S7 en la app abierta (Mac, `9ae3ba6`), con la carpeta sin permiso de escritura: el aviso dice que no se guardó y que la imagen sí se copió, y no queda ningún archivo nuevo. Con la ventana cerrada a mitad de una captura (proceso ralentizado a propósito), se ocultó a las 16:13:40.264 y volvió sola a las 16:13:40.645 con el aviso. Sin comprobar: disco lleno y portapapeles bloqueado reales, y la vuelta desde una zona elegida con la ventana oculta.
- L20 — S8 en la página de selección, en Chrome y con el backend simulado: arrastrar, Escape y soltar enviaba `cancelled` y `selected` en `3fc9c8d`; en `9ae3ba6`, solo `cancelled`. El clic con temblor está cubierto por un test.
- L21 — Tercera revisión, de `9ae3ba6`, con `nan/glm5.4`: ningún hallazgo bloquea. Quedan anotados: si además de la escritura falla el borrado, el archivo incompleto queda sin aviso; y si la ventana no puede volver después de una selección fallida, ese segundo error no se informa.
- L22 — T9 (2026-12-29), en Mac, sobre `153a1ad` con código de prueba que no se subió: dos pantallas virtuales, de escala 1 y 2, a la vez. Pantalla completa, ventana y zona dieron el tamaño y la posición exactos de un rectángulo conocido (zona: 301 × 200 y 602 × 400 píxeles, sin ningún píxel ajeno), y la selección cubrió las cuatro esquinas de cada pantalla. El arrastre se simuló dentro de la página. Sin comprobar: un monitor físico de escala 1 y escalas distintas en Windows.

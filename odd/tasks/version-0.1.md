# version-0.1 — Primera versión pública

Issue: refactor-ia/boopcap#52. Roadmap: #2.

## Specs

- S1 — "te parece si sacamos nuestra primer release?": v0.1.0, marcada como preliminar, solo para Mac con macOS 14 o posterior. Windows se anuncia como en camino, sin descarga.
- S2 — Se instala sin advertencias: firmada con Developer ID a nombre del dueño, aprobada por Apple y en un `.dmg`. Anda en Apple Silicon y en Intel.
- S3 — Cerrar el editor de capturas con marcas sin guardar no las pierde en silencio.
- S4 — El README dice qué hace, cómo se instala, qué permisos pide y para qué, y todos los atajos. En español.
- S5 — Las notas de la versión dicen qué trae y qué falta.
- S6 — Lo publicado es la misma app que probó el dueño, con su huella para comprobarlo.

## Tasks

- [ ] T1 — S3: avisar antes de cerrar el editor
- [ ] T2 — S4: README
- [ ] T3 — S1, S2, S5, S6: compilar, firmar, aprobar, probar y publicar
- [x] T4 — S2: ventana del instalador, diseño `design/instalador/05-barba.html`

## Log

- L1 — Pedido: "te parece si sacamos nuestra primer release?". Decidido por Juan: "Solo Mac", "Sí, con mi nombre" y "Solo español". El editor de video no la frena: va en la próxima.
- L2 — T1. Al cerrar un editor con marcas sin guardar se pregunta: guardar y cerrar, cerrar sin guardar o seguir editando. Si guardar falla, no se cierra. Salir de la app, también con Cmd+Q, muestra primero esa captura. El fondo solo no cuenta como cambio, porque se recuerda para la próxima.
- L3 — T2. README nuevo, con los atajos sacados de `shortcuts.rs` y del editor. Las dos imágenes son de la simulación, con datos de ejemplo. Dice que en Intel y en Windows no se probó.
- L4 — Revisión de T1 y T2 con `nan/glm5.4`. Encontró un BLOCKING: salir desde el Dock no pasa por el menú, y se perdía lo pendiente. Ahora se responde a la pregunta que hace macOS antes de cerrar una app, que cubre Cmd+Q, el Dock y apagar la Mac; el mecanismo se probó en un programa aparte. Después de guardar o descartar todo, la app termina de salir sola. Límite: si se sale mientras se graba la pantalla y hay algo pendiente, el editor pasa al frente y queda en el video.
- L5 — Segunda revisión con `nan/glm5.4`: dio por resuelto lo del Dock y marcó otro BLOCKING, que la app podía quedar imposible de cerrar. Era falso: `can_quit` deja salir si no hay ninguna ventana pendiente. Lo confirmó una pasada adversaria con `nan/deepseek-v4-flash`, que además encontró dos fallas ciertas, corregidas: después de responder la app no terminaba de salir, y lo que estaba a medio dibujar o escribir no contaba como pendiente.
- L6 — Revisión nativa de T1 y T2, aprobada. Corregido: «Guardar y cerrar» espera a un guardado que ya estaba en curso.
- L7 — Se publica en GitHub. Sin tiendas: "creo que no lo voy a publicar en tiendas". Se usa el perfil de Apple que Juan ya tenía en su llavero.
- L8 — Pedido: "tenemos forma de embellecer esto?", por la ventana del instalador. Ahora tiene fondo, íconos grandes en su lugar y la indicación de arrastrar. La app es la misma.
- L9 — Pedidos: "tiene que ser algo puaaaaaaa novedoso" y "con el theme de refactoria? algo de branding no viene mal?". Dirección armada: la carpeta Aplicaciones es la nariz de una cara hecha con la barba de puntos de RefactorIA y, de ojos, el símbolo de Boopcap. "Hacele boop."
- L10 — Diseño elegido por Juan: `design/instalador/05-barba.html`, "La barba de RefactorIA". Los otros cinco de `design/instalador/` quedan como alternativas. "boop" y "IA" usan el violeta de la marca. Única excepción a los colores del sistema: `#8650ff` detrás de los nombres de los íconos, porque macOS los escribe en blanco o en negro según el modo, y ahí los dos se leen igual (4,6:1).
- L11 — Juan, con el instalador abierto y la ventana estirada: "eso blanco me quema los ojos". macOS pinta de blanco lo que el fondo no cubre. El fondo pasa de 720 × 460 a 3840 × 2560, con la barba entera, y las pastillas se corren 4 puntos y se ensanchan para "Boopcap.app".
- L12 — Juan, con el instalador de fondo grande: "ahora si".
- L13 — Revisión nativa en `3b2089b`, aprobada. Corregido: con una app ya compilada, el script comprueba su versión y que sea universal, y dice que se compiló aparte. Revisión con `nan/glm5.4` en `24808f8`: nada que bloquee; corregido que el README no decía que Windows está en camino. Quedan para después: tests del aviso al cerrar; que pedir guardar dos veces durante un guardado y después «Guardar y cerrar» deja la ventana abierta, sin perder nada; contar en el README cómo se arma el instalador.
- L14 — La app publicada se compiló en `cc91fe0`. Desde ahí solo cambiaron el README, este documento y `scripts/`.

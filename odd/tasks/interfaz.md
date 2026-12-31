# interfaz — Rediseño de la interfaz de captura y grabación

Issue: refactor-ia/boopcap#22. Roadmap: #2. Diseño elegido: `design/interfaz-boopcap/02-miniaturas.html`; mientras graba, la barra de `03-barra.html`. Reglas visuales: sistema de diseño de RefactorIA, tema oscuro.

## Specs

- S1 — La ventana principal sigue `02-miniaturas.html`: a la izquierda, Capturar o Grabar, los interruptores de Micrófono, Audio del sistema y Cámara (solo al grabar) y un único botón principal que nombra lo elegido; a la derecha, tarjetas de pantallas, "Elegir zona" y ventanas. Se elige una tarjeta y se confirma con el botón.
- S2 — Cada pantalla y cada ventana muestra una miniatura real. Nunca se guarda en el disco. Si una falla o tarda, la tarjeta se puede elegir igual. Se renuevan al abrir, al volver a la ventana y con Actualizar.
- S3 — No se pierde nada de lo que ya hay: avisos de error y de resultado con su texto, atajo no disponible, aviso de cámara al grabar una ventana, ayuda de la burbuja, lista vacía de ventanas, pausa, "Guardando…", y captura desde el atajo o el ícono.
- S4 — Al empezar a grabar, la ventana principal se oculta y aparece una barra chica, siempre encima y arrastrable, con el estado, el tiempo, Pausar o Reanudar y Detener. Al terminar, la barra se va y vuelve la ventana con el resultado. Si la barra no se puede abrir, la ventana queda visible y se controla desde ahí.
- S5 — La barra no sale en el video. En Mac ya se excluyen las ventanas de Boopcap; en Windows se marca la ventana como protegida.
- S6 — El ícono de la app, la burbuja de la cámara y la elección de zona usan el mismo sistema visual.
- S7 — Se usa entera con el teclado, con foco visible, contraste AA y `prefers-reduced-motion`. La ventana se puede achicar sin cortar controles. Las fuentes van dentro de la app: nada se baja de internet.
- S8 — En Windows compila y pasa los tests en CI. La prueba en una PC real queda afuera.

## Tasks

- [x] T1 — S1, S2, S3, S7: ventana principal con miniaturas (PR 23)
- [x] T2 — S4, S5, S7: barra mientras se graba (PR 24)
- [x] T3 — S6: ícono, cámara y elección de zona (PR 25)

Un PR por tarea.

## Log

- L1 — Pedido: "yo creo que antes que esto tenemos que meterle cariño a la interfaz ... la UI esta (no quiero ser grosero) horrible. Es espantosa realmente. Tenemos gentle-design usa todo lo que tenemos en el design system para lograr esto".
- L2 — Elegido entre tres propuestas: "voy con lo tuyo si, la 2 con la barrita de la 3". Las otras quedan como alternativas en `design/interfaz-boopcap/`. La versión clara queda para después.
- L3 — El sistema de diseño vive en un repo privado de RefactorIA: su documentación no se publica acá, solo los valores que usa la app. Se suman sus tres colores de video: `--video-accent` #a77dff (selección), `--video-signal-problem` #ff4d6d (grabando y errores) y `--video-signal-ok` #3cdc96 (guardado).
- L4 — T1. Las miniaturas van en PNG, el único formato que `xcap` ya trae en los dos sistemas, y se piden de a una con 3 s de espera: una ventana colgada no frena a las demás. Si la lista falló, solo Actualizar reintenta, para no repetir el pedido de permiso. Mientras se graba se puede seguir capturando, como antes. T1 supera las 400 líneas porque la página se reescribe entera: partirla dejaría una interfaz a medias.
- L5 — El 2026-12-30 se cayó WindowServer durante la prueba de T1 y macOS cerró la sesión de Juan. Los errores del sistema empezaron al crear las pantallas virtuales, antes de abrir la app: son la causa más probable, sin confirmar. No se usan más en esa Mac.
- L6 — Loop pedido por Juan: "podes encargarte en serio y meterte en un loop como el que hicimos ayer?". Las tres tareas se preparan enteras, con CI y revisión, sin abrir la app ni mergear. La prueba en la app real y el merge esperan su OK.
- L7 — Revisión de T1. Una tanda de miniaturas cortada se retoma, el fallo al renovar la lista va en un aviso aparte y al abrir no se enfoca el botón principal, para que Enter no se ponga a grabar. Límite aceptado: volver a la ventana antes de 2 s no renueva la lista.
- L8 — T2. `bar::sync` lee el estado de la grabación y ajusta las ventanas de a una llamada por vez: si una grabación termina mientras la barra se abre, la última llamada la cierra. Al salir de la app no se tocan ventanas. Cerrar la barra con el teclado muestra la ventana principal. Si la grabación termina durante una elección de zona, la ventana con el resultado aparece cuando la elección termina. Si quien empezó tenía el foco en la ventana, pasa a la barra. En Windows, si se abre la ventana principal mientras se graba, sale en el video: límite ya aceptado en Grabación.
- L9 — T3. El ícono une las esquinas de una captura con el punto de grabar; se genera con `pnpm tauri icon src-tauri/icons/icon.svg`. Los colores y las fuentes pasan a `src/tokens.css`, sin fondo, porque la barra, la cámara y la zona son transparentes. Se suma una ayuda a la elección de zona, "Arrastrá para elegir la zona. Con Esc cancelás.": antes la pantalla se oscurecía sin explicar qué hacer.
- L10 — Juan probó la app firmada de `9642a36`, con las tres partes, después de pedirle que grabara la pantalla donde está la barra y mirara que no saliera en el video: "quedó impecable". Hay dos videos de esa sesión, de 14,6 y 11,8 s. macOS siguió sin caídas. Sin comprobar: lo que lista cada PR.
- L11 — Pedido: "agregaría un glow personalizado a la barrita para que se vea facilmente si es posible. Yo uso entorno oscuro y con 4 pantallas ... casi ni la veo." La barra tiene brillo: rojo y latiendo al grabar, ámbar en pausa, violeta al guardar. Elegir el color queda para las preferencias.

# atajos — Manejar todo con el teclado

Issue: refactor-ia/boopcap#39. Roadmap: #2.

## Specs

- S1 — "tenemos que ser capaces de manejar todo el sistema vía commbinaciones de teclas (shortcuts)".
- S2 — Desde cualquier app, para "poder usarlo desde una streamdeck": capturar, grabar, cámara, sonido y abrir ventanas. Se eligen, desactivan y restablecen en Preferencias. Si una combinación no está disponible, se avisa.
- S3 — En el editor: herramientas, color, grosor, pasar de una marca a otra, moverla y cambiarle el tamaño.
- S4 — En la galería y la ventana principal se elige y se confirma sin el mouse.
- S5 — Los tres atajos que ya existían siguen iguales. En Windows compila y pasa los tests en CI; la prueba en una PC real queda afuera.

## Tasks

- [ ] T1 — S1, S2, S5: atajos globales
- [ ] T2 — S3, S4: editor, galería y ventana principal

## Log

- L1 — Pedido: "tenemos que pensar en que esto se pueda manejar con shortcuts para poder usarlo desde una streamdeck por ejemplo" y "tenemos que ser capaces de manejar todo el sistema vía commbinaciones de teclas (shortcuts) los usuarios de macos sobretodo son avanzadicimos con tema de lanzar cosas desde el teclado". La lista de acciones y teclas: "me parece perfecto. Perfecto."
- L2 — Pedido para tener en cuenta: "esta app va a ser configurada, por mis usuarios, vía mcp para hacer sus propios flujos" y "La doc tiene que tener 2 patitas: 1. user focused, 2. agent focused". Por eso cada acción tiene un nombre fijo en una sola lista, `ACTIONS`: el MCP podrá usar la misma. El MCP es su propio milestone.
- L3 — Sin enlaces `boopcap://`: cualquier página web podría empezar una grabación. Las teclas F1 a F24 sirven sin modificador, porque un Stream Deck las puede mandar sin chocar con nada. La cámara, el sonido y los filtros los sigue manejando la página principal, aunque esté oculta: es la que recuerda lo elegido.
- L4 — En una de siete simulaciones, el atajo del audio del sistema no llegó a la grabación siguiente. Causa probable, encontrada en la revisión: la página ignoraba ese atajo si todavía creía estar grabando, por ejemplo mientras se guardaba el video. Ahora vale siempre.
- L5 — Revisión de T1. Detener y pausar siguen andando mientras se elige una combinación, dos pulsaciones seguidas no dan error y una grabación que empieza mientras se guarda la anterior se muestra bien. Límite: el micrófono y el audio del sistema cambian sin ningún aviso si la ventana está oculta.
- L6 — Segunda revisión de T1 y revisión nativa, sin BLOCKING. Corregido: un error viejo traía la ventana al frente con cualquier atajo, y uno recién cambiado podía seguir como no disponible. Descartado: que registrar atajos congele la app; la única llamada ya corre en el hilo principal. Límites: detener y pausar recién muestran si están ocupados al grabar, y si el sistema no permite ningún atajo la app no arranca. Juan los probó en la app de `c95577f`: "atajos ok."

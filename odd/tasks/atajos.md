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
- L6 — Juan probó los atajos globales en la app de `c95577f`: "atajos ok." No detalló cada uno. Segunda revisión de T1 y revisión nativa, sin BLOCKING. Corregido: un error viejo traía la ventana al frente con cualquier atajo, y uno recién cambiado podía seguir como no disponible. Descartado: que registrar atajos congele la app; la única llamada ya corre en el hilo principal. Límites: detener y pausar recién muestran si están ocupados al grabar, y si el sistema no permite ningún atajo la app no arranca.
- L7 — T2. Editor: V, F, L, R, E, B, H, D, T y X eligen herramienta; 1 a 5, grosor o nivel; C, color; Tab recorre las marcas y después sigue de largo; Opción+flechas cambia el tamaño. Galería: flechas, Enter y Espacio. Ventana principal: Cmd+1, Cmd+2, Cmd+coma, flechas y Enter; con Ctrl en Windows.
- L8 — Privacidad para el MCP, acordado: siempre un aviso mientras se graba y pedido de permiso. Documentación en dos partes, acordada: usuarios y agentes.
- L9 — Pedido: "vayas configurando la streamdeck que tengo conectada. Asegurate de usar el design system también para la creación de los botones. Yo crearía un perfil para boopcap específico".
- L10 — Perfil "Boopcap" creado en el Stream Deck + de Juan con el MCP oficial de Elgato, sin tocar los otros cinco. Dos páginas (Grabar y Capturar) de ocho teclas, con los íconos y colores de la app, y cuatro perillas: cámara, filtro, micrófono y audio del sistema. Teclas e imágenes leídas de vuelta; falta apretarlas en el equipo.
- L11 — Revisión de T2 con `nan/glm5.4`, sin BLOCKING. Corregido: Enter en un interruptor empezaba a grabar; Tab ya no obliga a recorrer las marcas antes de los controles; mover y cambiar el tamaño se deshacen por separado; achicar no hace desaparecer una marca; flechas de la galería. Límite: en teclados no latinos no andan las letras de herramienta.
- L12 — Avisos de la revisión nativa del PR 33, corregidos acá: la punta de una flecha larga queda dentro del recuadro y se puede elegir con un clic, y el relleno no queda pegado en la vista previa.
- L13 — Segunda revisión de T2 (`286b212`): recomienda aceptarlo. El tamaño mínimo ahora acompaña al de la captura. Queda pendiente mostrar los atajos del editor en la interfaz: hoy están solo en el globo de cada botón, y los de grosor, color y tamaño no figuran. Va con la documentación para usuarios.
- L14 — Juan eligió entrar al perfil del Stream Deck reemplazando el botón RAW de Inicio, que abría `/Volumes/Grabaciones/raw`.
- L15 — Revisión nativa de T2, aprobada. Corregido: a mitad de un arrastre, las teclas de color y grosor cambiaban la herramienta y el cambio se perdía en la marca. Límites: con el teclado se puede llevar la punta de una línea o flecha encima de su cola, y achicar algo ya mínimo suma un paso de deshacer vacío.
- L16 — Juan probó en la app de `b0ef72f` el teclado en las ventanas y el Stream Deck, y marcó que anduvieron bien. Pedido: "sobre las letras creo qe tendría que ser en base al idioma?". Acordado: la letra de cada herramienta sale de su nombre en el idioma de la app, y cada traducción trae las suyas. Hoy solo hay español.

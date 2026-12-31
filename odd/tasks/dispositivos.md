# dispositivos — Elegir micrófono y cámara

Issue: refactor-ia/boopcap#49. Roadmap: #2. Mac y Windows.

## Specs

- S1 — "tenemos que tener la posibilidad de elegir que mic usar, lo mismo la cámara por si tenemo smuchas".
- S2 — Se elige en la ventana principal, debajo de cada interruptor, y se recuerda. La primera opción es "El del sistema", que sigue al predeterminado, como hasta ahora.
- S3 — Si lo elegido no está conectado, se ve en la lista y, al grabar, se avisa y no se graba. Nunca se usa otro sin decirlo.
- S4 — Vale también para las grabaciones que empiezan con un atajo, aunque la ventana esté oculta.
- S5 — Si se conecta o desconecta un dispositivo con la ventana abierta, la lista se actualiza.
- S6 — Ver la lista no pide permisos ni enciende nada.
- S7 — Se usa con teclado, con foco visible. En Windows compila y pasa los tests; la prueba en una PC real queda afuera.

## Tasks

- [ ] T1 — S1 a S7: micrófono
- [ ] T2 — S1 a S7: cámara

## Log

- L1 — Pedido: "tenemos que tener la posibilidad de elegir que mic usar, lo mismo la cámara por si tenemo smuchas."
- L2 — Se guarda el identificador del sistema junto con el nombre, para poder decir cuál falta. En la página, como el resto de lo elegido para grabar. La cámara va aparte: la abre la página, y puede que no dé los nombres sin encenderla; eso se comprueba antes de escribirla.

- T1, micrófono: la página guarda `{ id, name }` y lo manda en `Audio.device`. Va también el nombre, y no solo el identificador, porque el sistema no sabe nombrar un micrófono desconectado y el aviso tiene que decir cuál es.
- T1: `Audio::chosen` decide qué micrófono usar. Se llama antes de pedir permisos y de crear el archivo, y otra vez al abrirlo, por si se desconectó en el medio.
- T1, falta que lo pruebe una persona en Mac: que la lista no pida permisos, que muestre los micrófonos externos, grabar con uno elegido y desconectarlo con la ventana abierta. En Windows solo se comprobó que compila.
- Juan probó en la app de `a779875` la lista, grabar con uno elegido, desconectarlo y volver a conectarlo, y que ver la lista no pida permisos: "anduvo ok todo". No detalló cada paso.
- Revisión nativa de T1, aprobada. Corregido: si el micrófono se desconectaba con el menú abierto y se lo elegía igual, quedaba el del sistema sin aviso. Límite: en Windows, si uno se desconecta justo mientras se arma la lista, esa vez no se actualiza; a los dos segundos se pide de nuevo.
- El micrófono entró a `main` con el PR 50.
- T2, cámara. Si para abrir la elegida el sistema obliga a encender antes la predeterminada, Juan lo aceptó: "si el sistema pide eso habrá que hacerlo de esa manera si es un momentito." Solo si no hay forma de evitarlo, sin mostrarla ni grabarla, y se avisa en pantalla.
- T2: la página y el sistema identifican las cámaras de otra forma, así que se comparan los nombres (`web_id` en `camera.rs`). Con dos del mismo nombre no se elige ninguna y se avisa. La predeterminada se enciende solo si la página todavía no da los nombres, y nunca se muestra.
- T2: tampoco se graba mientras la cámara elegida se está abriendo: podría fallar con la grabación empezada. Si se desconecta en plena grabación, se avisa en la burbuja y en la ventana principal, y la grabación sigue, como hasta ahora.
- T2: la lista de cámaras se pide solo con el interruptor prendido. En Windows no figuran las cámaras virtuales que solo existen en DirectShow, porque Media Foundation no las lista.
- T2, falta que lo pruebe una persona en Mac: que ver la lista no pida permisos, cuánto queda encendida la predeterminada, abrir una externa y un iPhone, y desconectar la elegida. En Windows solo se comprobó que compila.
- Revisión de T2 con `nan/glm5.4`. Encontró un BLOCKING: no se avisaba en pantalla que se enciende la del sistema. Corregido, y si esa no se puede encender, el aviso ya no culpa a la elegida. Descartado: que falte el iPhone, porque macOS lo informa como cámara incorporada. Límite: en Windows, si la elegida se desconecta mientras se graba, el aviso depende de que el sistema lo informe a la página.

# camara — Estilos de cámara

Issue: refactor-ia/boopcap#26. Roadmap: #2. Diseño: el de `odd/tasks/interfaz.md`.

## Specs

- S1 — Forma de la cámara: círculo (la de siempre), cuadrado redondeado, "rectangular 16:9 y vertical 9:16".
- S2 — Tamaño: chica, mediana (la de siempre) y grande.
- S3 — "agregar un halo a la camara": sin halo (como siempre), borde o brillo, en cuatro colores.
- S4 — Se elige en la ventana principal, debajo del interruptor de Cámara, y se ve al instante, también mientras se graba. Lo que se ve es lo que sale en el video.
- S5 — Boopcap recuerda lo elegido al volver a abrirlo.
- S7 — "posibilidad de aplicar LUT's a la camara": filtros incluidos y uno propio desde un archivo `.cube`. Se ve al instante, sale en el video y Boopcap lo recuerda.
- S6 — Al cambiar de forma o tamaño, la cámara no se sale de la pantalla. Sigue valiendo que, al empezar a grabar, entra entera en lo que se graba.

## Tasks

- [x] T1 — S1 a S6 (PR 27)
- [ ] T2 — S7: filtros de color

## Log

- L1 — Pedido: "me gusta la estética. Falta algún tipo de powerup que le pueda agregar cada usuario por ejemplo agregar un halo a la camara, hacerla rectangular 16:9 y vertical 9:16 o cosas así." y "Ver cosas por el estilo como tiene shottr o cap de auto zoom también al hacer click?".
- L2 — Se empieza por la cámara, que es lo primero que pidió. El auto zoom y los fondos para capturas esperan que Juan decida el orden: el zoom necesita guardar pantalla, cámara y clics por separado.
- L3 — Lo elegido se guarda en la página principal (`localStorage`), que es la única que lo cambia; Rust solo recibe el estilo y ajusta la ventana. La ventana de la cámara crece 24 puntos por lado cuando hay brillo, para que no se corte.
- L4 — Revisión. Los cambios de estilo van de a uno y gana el último. Mientras se graba, si la cámara estaba adentro de la pantalla o la zona, al agrandarla sigue adentro. La cámara no se dibuja hasta conocer su estilo.
- L5 — Pedido: "posibilidad de aplicar LUT's a la camara? no se que tan complejo es eso?". S7 y T2. Seis filtros incluidos, calculados por la app, y uno propio desde un archivo `.cube` 3D de hasta 64. El color se aplica con WebGL en la ventana de la cámara; sin filtro no se dibuja nada extra. Afuera: LUT 1D, rangos de color distintos de 0 a 1 y control de intensidad.
- L6 — Revisión de los filtros. Descartado: que un LUT recordado no se aplique al reabrir; se manda antes de mostrar la cámara y se probó. Límites aceptados: sin WebGL 2, la cámara sale sin filtro y sin aviso; solo se probó en Chrome, falta WebKit.
- L7 — Juan probó los filtros en la app: "funcionan todos menos 'mi lut'", "lo selecciono y no hace nada", y del filtro en el video, "queda espectacular". Causa probable, sin reproducirla en la app: WebKit no abre el selector de archivos desde un menú. Ahora hay un botón, "Cargar LUT". Sus nueve archivos `.cube` se leen bien.
- L8 — Juan cargó su LUT en la app: "quedo impecable. Solo faltaría mostrar el LUT que cargue cual es". Se muestra el nombre del archivo. Uno cargado antes de este cambio no lo tiene hasta cargarlo de nuevo.

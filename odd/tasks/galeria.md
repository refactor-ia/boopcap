# galeria — Galería de grabaciones y capturas

Issue: refactor-ia/boopcap#36. Roadmap: #2. Diseño: el de `odd/tasks/interfaz.md`.

## Specs

- S1 — "una galería dentro de la app para ver las grabaciones y tenerlas a mano ahi así el usuario no tiene que irse a recorrer todo para visualizarlos".
- S2 — Se abre con un botón junto a Preferencias, o con "Ver" en el aviso de una grabación guardada. Muestra las carpetas elegidas en Preferencias, de lo más nuevo a lo más viejo.
- S3 — Una grabación se reproduce ahí mismo. Una captura se abre en el editor. Las dos se pueden mostrar en su carpeta.
- S4 — La página solo puede leer los videos y capturas de esas carpetas.
- S5 — Se usa con teclado. En Windows compila y pasa los tests en CI; la prueba en una PC real queda afuera.

## Tasks

- [ ] T1 — S1 a S5

## Log

- L1 — Pedido: "podemos agregar una galería dentro de la app para ver las grabaciones y tenerlas a mano ahi así el usuario no tiene que irse a recorrer todo para visualizarlos?".
- L2 — Va en su propia ventana, para dejarla abierta y ver los videos grandes. Se suman las capturas, porque ya se pueden editar. Muestra todos los MP4 y PNG de la carpeta, no solo los de Boopcap. Afuera: borrar, renombrar, buscar y subcarpetas. Los videos se leen con el protocolo de archivos de Tauri, con permiso archivo por archivo.
- L3 — Revisión con `nan/glm5.4` y `nan/deepseek-v4-flash`. Se descartan los enlaces simbólicos y el error de un video se ve en el reproductor. Límites aceptados: el permiso de los videos ya listados dura hasta cerrar la app, un archivo con enlace duro cuenta como de la carpeta, y con cientos de videos a la vista la memoria crece.
- L4 — Juan probó la galería y la app se cerró. Causa: `wry` 0.58.2 aborta la app si WebKit cancela un pedido de archivo. Reproducido fuera de la app y corregido con 0.58.3, en su propio PR.
- L5 — Juan probó la galería con el arreglo, en la app de `dc5ea79`: "galería ok anduvo perfecta."
- L6 — Segunda pasada adversaria: un enlace puesto de antemano ya no deja leer afuera. Queda el caso de un archivo cambiado por un enlace en el instante de abrirlo. Juan eligió "Aceptar y dejarlo escrito".
- L7 — Avisos de la revisión nativa del PR 37, corregidos aparte: la grabación en curso no aparece en la lista, un error con un video abierto se ve sobre el video, y al cerrarlo la lista se actualiza.
- L8 — Revisión de esos avisos con `nan/glm5.4`, sin BLOCKING. Límite aceptado: al empezar o al detener, durante un instante la grabación puede verse en la lista sin estar terminada. Evitarlo como se propuso frenaría la app mientras se cierra el video.

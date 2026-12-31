# editor — Editor de capturas

Issue: refactor-ia/boopcap#29. Roadmap: #2. Diseño: el de `odd/tasks/interfaz.md`.

## Specs

- S1 — Una captura se puede abrir en un editor: con un botón "Editar" en el aviso, o siempre, con un interruptor en Capturar que Boopcap recuerda. Vale también para las capturas del atajo y del ícono. Capturar sigue copiando y guardando la original como hasta ahora.
- S2 — Fondos: sin fondo, degradados y colores lisos; margen, esquinas redondeadas, sombra y proporción (la de la captura, 16:9, 1:1 y 9:16). Boopcap recuerda lo último usado.
- S3 — "Copiar y guardar" copia el resultado y lo guarda como un archivo nuevo. La original no se toca.
- S4 — "hacerle notas, agregar formas, flechas, highlight como con un marcador fluo, escrituras": flecha, línea, rectángulo, elipse, resaltador, texto y dibujo a mano, con color y grosor. Se pueden mover, borrar, deshacer y rehacer.
- S5 — Guardado: "definir donde se guarda" y "una serie de parametors que el usuario pueda personalizar ... ejemplo nombreapp, dia, hora, etc etc".
- S7 — "fondos de pantalla predefinidos, no solo colores. En distintos tonos oscuros".
- S8 — Resaltar un bloque: "que yo seleccione un bloque y quede marcado con fluo", "donde yo solamente elija el color". El resaltador a mano se mantiene.
- S9 — "una tool para difuminar con varios niveles para anonimizar info que no quiero compartir". Lo difuminado no se puede recuperar del archivo guardado.
- S10 — "dar fondo a las formas con control de opacidad".
- S11 — Más grosores finos: "el mínimo queda muy grueso para mi".
- S12 — Trazo con presión en formas y flechas: "arranca con un grosor y termina con otro", "cuando arranca finito y termina mas grueso da una sensasión como de presión al dibujar".
- S6 — Se usa con teclado, con foco visible y contraste AA. En Windows compila y pasa los tests en CI; la prueba en una PC real queda afuera.

## Tasks

- [ ] T1 — S1, S2, S3, S6: abrir la captura, fondos y guardar
- [ ] T2 — S4, S6: anotaciones
- [ ] T3 — S5, S6: preferencias de guardado
- [ ] T4 — S7 a S12: fondos con dibujo, bloque fluo, difuminado, relleno y trazo con presión

## Log

- L1 — Pedido: "Yo seguiría con los fondos y te sumo algo mas. posibilidad de aplicar LUT's a la camara? no se que tan complejo es eso? Después a la captura de imagenes automáticamente la copia al portapapeles eso esta bueno y la guarda pero .... no tengo un config para definir donde se guarda ni como. Para esto capaz esta bueno tener una serie de parametors que el usuario pueda personalizar ... ejemplo nombreapp, dia, hora, etc etc. Además me gustaría, si es posible, la posibilidad de abrir la imagen en un editor para hacerle notas, agregar formas, flechas, highlight como con un marcador fluo, escrituras, etc. Uso mucho los recortes que hago conk shottr hasta pague la licencia y me resulta muy útil esto. Yo arrancaría cokn lo de los fondos".
- L2 — Fondos y anotaciones van en el mismo editor. Cada captura abre su propia ventana: abrir otra no pierde lo que se estaba editando. Orden: fondos, anotaciones, guardado. Los LUT de la cámara y el auto zoom van después, en su propio trabajo.
- L3 — La imagen se compone en un `canvas` de la página, a tamaño real. Rust recibe el PNG terminado y usa el mismo camino que una captura para copiar y guardar.
- L4 — Revisión de T1. Guardar una edición no cambia qué captura abre "Editar": sigue siendo la original. Descartado: que el atajo no abra el editor con la ventana principal cerrada, porque cerrarla solo la oculta.
- L5 — T2. Las marcas son objetos en una capa aparte del fondo: se mueven, cambian y borran, y dibujar sobre una captura de 6K sigue fluido. El resaltador es translúcido y no multiplica, para que también se vea sobre fondos oscuros. Límites: cerrar la ventana descarta las marcas sin avisar, y dibujar necesita el mouse. Atajos: Cmd+Z, Cmd+Shift+Z, Cmd+S o Cmd+C para copiar y guardar, Suprimir y Escape; en Windows, con Ctrl.
- L6 — Revisión de T2. Descartado: que editar un texto ensucie el historial; se probó y deshacer recupera el original, también si se lo vacía. El color y el grosor se aplican al texto que se está escribiendo. Las marcas pueden salir de la captura y quedar sobre el fondo, a propósito.
- L7 — T3. Preferencias en un archivo propio de la app, `preferencias.json`. El nombre se arma con `{app}`, `{título}`, `{fecha}`, `{hora}`, `{año}`, `{mes}` y `{día}`; en una pantalla o una zona, `{app}` es "Pantalla" o "Zona" y no hay título. Una edición se llama como la original más "editada". Si la carpeta elegida no está, por ejemplo un disco desconectado, se avisa y no se guarda en otro lado; la captura igual queda en el portapapeles. Se suma el color de la barra, que era el "glow personalizado". Dependencia nueva: `tauri-plugin-dialog`, el selector de carpetas del sistema.
- L8 — Revisión de T3. Un nombre reservado de Windows, como "con", lleva un guion bajo adelante. Límite aceptado: si alguien edita a mano `preferencias.json` y lo deja inválido, se usan las de siempre y el próximo cambio lo pisa. Descartado: que la barra no tome el color nuevo, porque se crea en cada grabación.
- L9 — Juan probó en su Mac la app firmada de `bf49f1d`, con la barra, los fondos, las anotaciones y las preferencias: "esta todo ok genial me encanta." No detalló cada paso.
- L10 — Pedido nuevo, textual: "agregaría fondos de pantalla predefinidos, no solo colores. En distintos tonos oscuros y cosas así. [...] preciso un control mas, yo uso mucho el resaltado con fluo pero no manual así porque con el mouse se me va la linea y queda feo, ese mantenelo pero preciso una forma adicional de que yo seleccione un bloque y quede marcado con fluo. En shottr eso no lo tenía y me re jodía ... terminaba con un invento haciendo un rectangilo cambiandole el borde y agregandole un fondo con poca opacidad para que se vea lo que estoy remarcando. Me gustaría una tool especial para eso donde yo solamente elija el color [...] falta una tool para difuminar con varios niveles para anonimizar info que no quiero compartir. falta poder dar fondo a las formas con control de opacidad también. agregaría algún nivel mas de grosor de linea para flechas y formas el mínimo queda muy grueso para mi [...] algo que me gusta mucho mucho mucho de shottr es que las formas, flechas, etc no son lineales [...] arranca con un grosor y termina con otro [...] Lo mismo las flechas ... cuando arranca finito y termina mas grueso da una sensasión como de presión al dibujar que es genial".
- L11 — T4. Diez fondos con dibujo, pintados por la app: no hay imágenes que descargar ni licenciar. Cinco grosores en vez de tres. Flechas, líneas, formas y dibujo a mano empiezan finos y terminan gruesos. El relleno usa el color de la forma. El difuminado promedia la zona en bloques: lo original no queda en el archivo guardado, pero sí en la captura original, que no se toca. En una prueba con texto ficticio, "Suave" dejaba adivinar números y desde "Fuerte" no se leía; por eso los dos primeros niveles avisan y se empieza en "Fuerte". Las marcas de versiones anteriores no existen: no se guardan.
- L12 — Revisión adversaria del difuminado. Se corrigieron dos escapes: donde la captura tiene transparencias se traslucía el original, y un nivel suave encima de uno fuerte lo debilitaba. Además, un difuminado tapa las anotaciones que ya estaban debajo, "Tapar" usa un color fijo y no se puede guardar a mitad de un arrastre. Límite: con letras muy grandes, "Fuerte" y "Muy fuerte" pueden dejar reconocer formas; para datos críticos, "Tapar".
- L13 — Juan probó la app conjunta de `f54b7c8` o `af7855e`, con las herramientas nuevas y los filtros: bloque fluo, grosores, relleno, fondos con dibujo y difuminado, "impecable". Del trazo: "me gusta vamos bien encaminados pero hay un defecto [...] ves como termina el trazo en las figuras estas? queda raro. Capaz podemos inventar algo para que no sea lineal? y termine con el ancho que tiene el primer punto?". En rectángulos y elipses el trazo engrosa hacia la mitad y vuelve a afinar.

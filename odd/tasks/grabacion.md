# grabacion — Grabación de pantalla con audio y cámara

Issue: refactor-ia/boopcap#12. Roadmap: #2.

## Specs

- S1 — Grabar una pantalla completa a MP4 en la carpeta de videos. Mientras graba hay un aviso visible. Se detiene desde la app, el ícono de la barra o un atajo.
- S2 — Grabar una ventana o una zona elegida con el mouse.
- S3 — Grabar el micrófono y el audio del sistema, cada uno opcional y sincronizado con el video.
- S4 — Mostrar la cámara en una burbuja que sale en la grabación.
- S5 — Pausar y reanudar sin que la pausa quede en el video. Si la app se cierra de golpe, queda un archivo que se puede abrir.
- S6 — Sin un permiso necesario, la app lo avisa y no graba algo distinto de lo pedido.
- S7 — En Windows el código compila y pasa los tests en CI. La prueba en una PC real queda afuera.
- S8 — Al empezar a grabar una pantalla o una zona, si la burbuja está afuera, se mueve sola a la esquina de abajo a la izquierda de lo que se graba. Si ya está adentro, no se toca. Al grabar una ventana, donde la cámara no sale, se avisa.
- S9 — El micrófono se graba con el volumen que entrega el sistema, sin procesarlo. El nivel lo configura cada usuario.

## Tasks

- [x] T1 — S1, S6, S7: pantalla completa a MP4
- [x] T2 — S2: ventana y zona
- [x] T3 — S3, S6: micrófono y audio del sistema
- [x] T4 — S4, S6: cámara en una burbuja
- [x] T5 — S5: pausa y recuperación
- [x] T6 — S8: la burbuja va a lo que se graba
- [x] T7 — S9: nivelar la voz. Hecha y retirada (L51)

## Loop

Cinco vueltas, una por tarea. Cada vuelta: implementar, probar con señales conocidas, revisar con Cortex y con la revisión nativa, corregir, pasar el CI y mergear. Lo que no se logra en su vuelta se anota con el motivo y no frena a la siguiente, salvo que dependa de eso.

Antes de abrir una pregunta o una investigación se busca en "Temas cerrados". Si está, no se repite. Solo se reabre con evidencia nueva, y se anota cuál.

## Temas cerrados

- C1 — Rust, Tauri 2 y Svelte (`captura-pantalla.md`, L1 y L4).
- C2 — Windows sin prueba en una PC real; el CI es obligatorio.
- C3 — CI en Mac Intel, sin LTO, con caché solo de `main` (`ci.md`).
- C4 — La zona se elige con la selección que ya existe (`src-tauri/src/zone.rs`).
- C5 — Los avisos y permisos de Mac los acepta solo Juan. Lo que dependa de uno nuevo se anota como no comprobado.
- C6 — Las pruebas usan pantallas virtuales y señales generadas: no se graba la voz, la cámara ni la pantalla de Juan.

## Log

- L1 — Juan (2026-12-29) aprobó el alcance y pidió avanzar solo, en un loop de cinco vueltas, sin repetir temas cerrados, con Cortex y RDD completos.
- L2 — Se confirma la opción nativa, sin los módulos de Cap. En Mac, ScreenCaptureKit y AVAssetWriter graban 1600×1000 y 2800×1800 en H.264: 8,00 s y 7,98 s para 8 s pedidos, también con la pantalla quieta, y una señal que cambia cada segundo cae cada segundo en el video.
- L3 — En Windows se captura con `windows-capture`, pero se codifica directo con Media Foundation: el codificador de esa librería usa HEVC, encola cuadros sin límite e ignora los tiempos del audio.
- L4 — La app pide macOS 14 o más nuevo: es lo que necesita ScreenCaptureKit para saber el tamaño real de lo que graba.
- L5 — El atajo para detener es Cmd+Shift+1 en Mac y Ctrl+Shift+1 en Windows, y solo se ocupa mientras se graba. Más de 4K se achica. Boopcap no sale en sus videos en Mac; en Windows sí.
- L6 — Probado con la app firmada en Mac: detener desde la app, salir a mitad de una grabación y desconectar la pantalla dejan un MP4 que se abre. Sin comprobar: el atajo y el ícono con un clic real, y el consumo con mucho movimiento.
- L7 — Con toda la pantalla de 2800×1800 cambiando sin parar, en Mac: 527 cuadros en 20,01 s (26 por segundo), 42 MB de memoria y 0,32 s de CPU del proceso, sin contar el codificador del sistema.
- L8 — Corregido: detener y salir enseguida podía trabar la app, porque el hilo que detenía esperaba al principal y el principal esperaba a ese hilo. La revisión nativa respondió que este cambio no la requiere (riesgo medio).
- L9 — Cortex con NAN (`glm5.4` y `deepseek-v4-flash`), sin BLOCKING. Corregido: detener antes del primer cuadro dejaba un archivo vacío; en Mac el disco lleno no se avisaba hasta detener, y agregar un cuadro con el codificador ocupado podía cerrar la app. Descartado con el código de `windows-capture`: si el codificador de Windows no arranca, el error sí llega.
- L10 — Probado en Mac con un disco de 5 MB: el corte se detecta al llenarse, pero el MP4 no se abre. Queda para T5. Sin comprobar: cambio de resolución y permiso quitado a mitad de una grabación.
- L11 — T1 mergeada en el PR 13 (`172034d`): CI en Mac y Windows, tres revisiones de Cortex sin BLOCKING y auditoría APTO. El codificador de Windows pasó su test en el CI. Probado después de L8: detener y salir casi a la vez cierra la app en menos de medio segundo y deja un video que se abre.
- L12 — La ventana se graba aunque cambie de tamaño: entra completa, sin deformarse, y lo que sobra queda negro. El video conserva el tamaño del principio.
- L13 — Medido en Mac con el grabador: zona de escala 1 y 2 con hasta 1 píxel de diferencia; ventana entera en las dos escalas. Al destruirse la ventana, macOS corta y Boopcap avisa. Si la app solo la esconde, el video sigue con la última imagen y sin aviso.
- L14 — Cortex con NAN en T2: `deepseek-v4-flash` marcó como BLOCKING que `buffer_crop` recibe ancho y alto, y `glm5.4` sospechó que exige medidas pares. Descartado con el código de `windows-capture` 2.0.1: recibe coordenadas finales y no exige pares. Corregido en Windows: no empieza si la ventana está minimizada sin tamaño o si la zona ya no entra en la pantalla. Sin comprobar: qué queda en el video si se minimiza la ventana mientras graba.
- L15 — "Grabar zona" probado completo en Mac con la app firmada, en las pantallas virtuales de escala 1 y 2: 4,01 s cada video y la zona correcta. El arrastre se simuló dentro de la página.
- L16 — Una ventana grabada en el instante en que aparece queda unos píxeles más chica (1236×996 en vez de 1240×1000), por la animación de apertura de macOS. Un segundo después mide exacto. No se corrige.
- L17 — T3: Boopcap suma el micrófono y el sistema en una sola pista AAC, porque muchos reproductores solo hacen sonar la primera. Mezclador propio (`record/mixer.rs`), con medio segundo de margen para que lleguen los dos. Lo que suena antes del primer cuadro no entra.
- L18 — T3 en Windows usa `wasapi` 0.29.0 (MIT). Con la pantalla quieta se repite el último cuadro para que el video vaya delante del sonido, porque Media Foundation puede frenar una pista si la otra no avanza.
- L19 — Micrófono activado y audio del sistema desactivado al abrir la app. Si el micrófono falta, se desconecta o no tiene permiso, no se graba en silencio: se avisa. Si se cambia de dispositivo en el sistema a mitad de una grabación, Boopcap sigue con el que tenía al empezar.
- L20 — Medido en Mac con el grabador y una ventana que cambia de color y suena a la vez, 440 Hz a la izquierda y 880 Hz a la derecha: en 20 s los pitidos caen cada 1,000 s, sin corrimiento, a menos de 0,11 s de la imagen y cada canal en su lado. En la primera toma, una imagen salió 0,6 s tarde; no se repitió en las dos siguientes y no se conoce la causa.
- L21 — En la app firmada de `bd75371`, grabando solo esa ventana con el audio del sistema: 14 pitidos en 14,12 s, uno por segundo exacto, a menos de 0,03 s de la imagen.
- L22 — Correcciones de la revisión de Cortex (`nan/glm5.4` y `nan/deepseek-v4-flash`): un sonido adelantado más de 10 s a lo ya entregado se descarta, así un tiempo equivocado o un codificador frenado no llenan la memoria; el permiso del micrófono se pide sin retener el turno, para que se pueda salir; en Mac, si el final del sonido no entra en 10 s, se avisa; en Windows, si el audio no arranca, se espera a su hilo antes de borrar el archivo.
- L23 — Descartado leyendo `wasapi` 0.29.0 (`api.rs`, `initialize_client`): abrir la salida con `Direction::Capture` sí activa el loopback. Tema cerrado.
- L25 — La imagen tardía de L20 volvió a salir: 0,6 s en una toma de 20 s y 0,3 s en una de 60 s, una vez en cada una. Con un registro temporal se vio que Boopcap no descartó ni demoró ningún cuadro: macOS mandó uno a tiempo con la imagen anterior y otro después con la nueva. No se sabe si demora la ventana de prueba o la captura del sistema. No se corrige en T3.
- L24 — Corte: T3 supera las 400 líneas por commit sumado, pero se entrega en un solo PR con commits separados para Mac, Windows, interfaz y correcciones, porque la interfaz no sirve sin los dos sistemas.
- L26 — T4: la cámara es una ventana redonda de la app, siempre encima. Sale en el video porque está en la pantalla; en Mac se la exceptúa del filtro que deja afuera a Boopcap. No sale al grabar una ventana.
- L27 — Probado en Mac con una app firmada que cambia la cámara por una señal generada, en una pantalla virtual de 1600×1000: en pantalla completa y en una zona de 500×400 la burbuja sale redonda, espejada, en su lugar y en movimiento, sin el resto de Boopcap. Sigue visible mientras se elige la zona. El arrastre de la zona fue simulado.
- L28 — Falla encontrada y corregida: al mostrar la cámara con la grabación en marcha se la veía en pantalla, pero no salía en el video. En Mac el filtro solo conoce las ventanas que había al empezar; ahora se actualiza (`camera_update`). Probado mostrándola, sacándola y volviéndola a mostrar en una misma grabación.
- L29 — Con OmniWM abierto la burbuja se corrió de lugar apenas se abrió. También acomodó la ventana de prueba, así que se lo toma como causa, sin confirmarlo con OmniWM cerrado. Se puede arrastrar a otro lugar.
- L30 — Sin comprobar en T4: cámara real, su permiso y su desconexión; arrastrar la burbuja con el mouse; Windows en una PC real.
- L31 — Cortex sobre T4 (`nan/glm5.4` y `nan/deepseek-v4-flash`), sin BLOCKING. Corregido: la espera a que macOS liste la ventana de la cámara (hasta 2 s) se hace sin retener el turno, para no demorar la salida, y también si todavía no se graba, porque la grabación podía empezar justo en ese momento sin conocerla. Se encontró leyendo el código; no se reprodujo.
- L32 — T5, pausa: el tiempo del video se calcula aparte del reloj (`record/timeline.rs`) y no avanza durante la pausa. La captura sigue abierta: así se reanuda al instante y se conoce la última imagen. Se pausa y reanuda desde la app, el ícono y Cmd+Shift+9 (Ctrl+Shift+9 en Windows).
- L33 — Falla encontrada y corregida en T5: en Mac, con el archivo por fragmentos, AVAssetWriter cortaba la grabación a los pocos segundos (-11800, de fondo -16341) si los cuadros llegaban a ritmo irregular, que es lo normal con una pantalla quieta. Descartado con mediciones: el sonido, la duración declarada, la unidad de tiempo, los cuadros reordenados y los cuadros clave. Con 30 cuadros por segundo parejos, repitiendo la última imagen, no volvió a pasar.
- L34 — Medido en Mac con el grabador: 11 tomas cortadas con `kill -9`, con pantalla quieta, casi quieta y en movimiento, con y sin sonido; en las de 12 s se salvaron 10 o 12 s y en la de 60 s, 60. Una pausa de 3 s en 18 s dio 15,09 s de video, con el sonido a tiempo. Grabar 20 s usa 0,5 s de CPU y 46 MB, sin contar el codificador del sistema.
- L35 — Cierra L10: con un disco de 5 MB la grabación se corta, avisa y ahora el video se abre.
- L36 — Windows: se escribe en MP4 por fragmentos de Media Foundation. Lo comprueba un test del CI que copia el archivo antes de cerrarlo y abre la copia. No se cerró la app de golpe en una PC real.
- L37 — El test de Windows de L36 pasó en el CI. En Mac, la app firmada de `50ea61e`: pausar y reanudar con los botones dio 8,48 s, igual que el contador; cerrada con `kill -9` a los 28 s dejó 26 s legibles.
- L38 — Cortex sobre T5 (`nan/glm5.4` y `nan/deepseek-v4-flash`), sin BLOCKING, y revisión nativa aprobada. Corregido: al detener en Mac con el codificador atrasado se perdían los últimos cuadros; ahora se espera hasta 10 s, alternando imagen y sonido, y si no alcanza se avisa. Con el cierre del archivo, detener puede tardar hasta 20 s en el peor caso. Probado frenando el codificador con un parche temporal: si se recupera, el video queda completo; si no, avisa y lo escrito se abre.
- L39 — Límites aceptados en T5: con el codificador atrasado, los cuadros que faltaban se completan con una imagen más nueva; dos clics muy rápidos en Pausar pausan y reanudan. El tamaño no cambió de forma apreciable: 17 y 24 MB contra 19 y 25 MB en `main`, en 20 s con toda la pantalla en movimiento.
- L40 — Corte: T5 supera las 400 líneas, pero va en un solo PR, porque la pausa y el ritmo parejo de los cuadros comparten el mismo escritor.
- L41 — T5 mergeada en el PR 17 (`33d93ca`). El CI verde en Mac y Windows es el del último commit del PR, `3f5cf5f`. La primera auditoría dio NO APTO por afirmaciones sin respaldo en el texto del PR; corregidas, la segunda dio APTO. Salir de la app en pausa deja un video que se abre.
- L42 — Límite conocido: en un video cortado con `kill -9`, dos cuadros cerca del segundo 2 pueden compartir tiempo con el anterior. Se vio en Mac con la pantalla en movimiento y sonido. El video se lee entero.
- L43 — Sin comprobar al terminar las cinco tareas, según los PR 13 a 17:
  - Micrófono y cámara reales: permisos, voz, imagen, mezcla, desconexión y avisos de falla. S6 queda sin confirmar para los dos, así que el issue #12 sigue abierto.
  - Windows en una PC real, incluidos la burbuja y un cierre de golpe (fuera de alcance, C2).
  - Con una pulsación, un clic o un arrastre reales: los atajos, el ícono, elegir la zona y mover la burbuja.
  - En Mac, que no entre el sonido de otra app al grabar una ventana. Que la burbuja no salga en ese caso y el clic en el Dock solo se leyeron en el código.
  - Mientras graba: minimizar la ventana, cambiar la resolución, quitar el permiso de pantalla y suspender la Mac.
  - Un codificador atrasado de verdad (solo se lo simuló) y salir en el instante en que se prende la cámara.
- L44 — La pausa tiene pruebas automáticas de la cuenta de tiempos y, en Windows, del video. Faltan del botón de pausa, del contador y del final del sonido en Mac.
- L45 — Juan probó la app con micrófono y cámara reales: "grabo bien, la camara la levantó bien pero no aparece en la grabación. Te pregunto proque capaz es el funcionamiento esperado ... tengo que mover el marco de la camara dentro de la pantalla que estoy grabando?". Por las medidas, grabó la pantalla integrada; la burbuja estaba en otra. Propuesta aceptada ("hace ese cambio si"): S8 y T6.
- L46 — T6 probada en Mac con la app firmada, una señal en lugar de la cámara y dos pantallas virtuales: la burbuja pasó de otra pantalla a la que se grababa, en escala 1 y 2, y sale desde el primer cuadro. También fue a una zona elegida con un arrastre simulado, y no se movió al grabar después la pantalla que ya la contenía. Al grabar una ventana no sale y aparece el aviso. Si no se la puede mover, no se empieza a grabar y se muestra el error. En Windows solo compila.
- L47 — Revisión de T6. Descartado: que en Mac la burbuja quede mal al cambiar de escala; se midió de 2 a 1 y de 1 a 2 y quedó donde se pidió, porque la posición va en puntos. Límite aceptado: si la zona es más chica que la burbuja (220 puntos), la burbuja la tapa casi toda o entera, sin aviso; se la puede apagar.
- L48 — Juan confirmó S3, S4, S6 y S8 con micrófono y cámara reales: la burbuja fue sola a la pantalla grabada, se lo ve y se lo entiende, y la voz va a la par de la boca. El video dura 28,6 s y se lee entero.
- L49 — La voz de esa toma quedó en -31 LUFS. Propuesta aceptada ("si hacelo"): S9 y T7. Se nivela mientras se graba, solo el micrófono y sin opción para apagarlo. El ruido de fondo se estima con lo más bajo de los últimos 15 s, y solo se sube lo que lo supera por 9 dB; por eso un sonido sin pausas no se nivela.
- L50 — Revisión de T7, sin BLOCKING. El limitador quedó medido con la voz real: baja más de 3 dB el 0,21 % del tiempo y 6,4 dB como máximo. Con tipeo simulado, la voz que sigue no queda más baja, pero las teclas suben unos 15 dB, como la voz; sin nadie hablando, hasta 20 dB. Límite aceptado: distinguir teclas de voz pide otro tipo de detección. También quedan: las pausas y los huecos no pasan por el nivelador, que al reanudar sigue hasta 0,4 s con el volumen anterior, y reserva memoria en cada tramo de audio.
- L51 — Juan comparó una toma suya con y sin nivelar (-29,3 y -15,7 LUFS) y descartó la nivelación: "quedo enlatado. yo no haría nada de toqueteo del audio. Que el usuario configure su mic y listo". Se retira el código de T7 y cambia S9. De la toma sin nivelar había dicho "para mi se escucha muy bien". Tema cerrado: no procesar la voz.

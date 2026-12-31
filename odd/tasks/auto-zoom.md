# auto-zoom — Acercarse a donde se hace clic

Issue: refactor-ia/boopcap#46. Roadmap: #2. Es un prototipo, solo para Mac: sirve para ver si gusta antes de invertir más.

## Specs

- S1 — "Ver cosas por el estilo como tiene shottr o cap de auto zoom también al hacer click": al terminar una grabación se arma otro video que se acerca a cada clic y después se aleja.
- S2 — Se prende con un interruptor "Acercar al hacer clic" en Grabar. Arranca apagado y se recuerda. Los atajos para grabar también lo respetan. Al grabar una ventana no actúa y se avisa, igual que la cámara. En Windows no aparece.
- S3 — La grabación original no se toca nunca. El video nuevo se llama como el original más " zoom" y queda en la misma carpeta. Si no hubo clics no se arma nada.
- S4 — Un clic en pausa, o fuera de lo que se graba, no cuenta. Los clics seguidos no hacen entrar y salir a cada rato: se queda acercado y se corre. Nunca se ve más allá del borde de la imagen. El acercamiento es suave, no lineal.
- S5 — El video nuevo conserva el sonido, el tamaño y la duración del original.
- S6 — Si no se puede armar, se avisa y la grabación original queda bien.
- S7 — Las posiciones de los clics no se guardan en disco ni salen de la app. Sin permisos nuevos de macOS.

## Tasks

- [ ] T1 — S1 a S7: prototipo

## Log

- L1 — Pedido: "Ver cosas por el estilo como tiene shottr o cap de auto zoom también al hacer click?". Decidido antes con Juan: conservar siempre el original y empezar por un prototipo mínimo.
- L2 — Cómo: mientras se graba, un hilo mira cada pocos milisegundos si el botón está apretado, sin permisos nuevos. Al terminar, el sistema arma el segundo video con acercamientos por tramos. Límites del prototipo: la burbuja de la cámara es parte de la imagen, así que también se agranda o queda afuera; las ventanas quedan afuera porque se pueden mover mientras se graba.
- L3 — T1 hecho, sin commit. Los clics sobre las ventanas de Boopcap que no salen en el video, como la barra, no cuentan (S3 y S4): sin eso, detener desde la barra contaría siempre como un clic y siempre se armaría el segundo video. La cámara sí cuenta, porque sale.
- L4 — Probado con videos sintéticos, uno de ellos escrito con AVAssetWriter como los de Boopcap: mismo tamaño, 240 cuadros, 8,000 s y sonido; se acerca a cada clic en su momento y el original no cambia. Falta probar en una pantalla real que los clics se detecten y se ubiquen bien, y que macOS no pida permisos.
- L5 — Límite: si se cierra la app mientras se arma el segundo video, queda un archivo `.zoom` a medio hacer al lado del original. La galería no lo muestra.
- L6 — Revisión con `nan/glm5.4`, sin BLOCKING. Corregido: si no se detectan clics, se avisa; los videos se arman de a uno; y un resto de un armado cortado no impide el siguiente. El resto ahora termina en `.zoom-parcial`. No se borran restos al arrancar, para no eliminar archivos de esa carpeta sin que nadie lo pida. Límites: un clic justo antes del final deja el video acercado, y armar uno mientras se graba otra vez compite por el procesador; falta medirlo.

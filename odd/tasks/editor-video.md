# editor-video — Editor de video

Issue: refactor-ia/boopcap#48. Roadmap: #2, revisión v2. Mac y Windows.

## Specs

- S1 — "el editor tiene que ser sencillo pero útil parecido a lo que ya tenemos con las imagenes".
- S2 — "separaría por canales video arriba y zooms abajo".
- S3 — "posibilidad de agregar objetos como textos, thirds, efectos, fades, etc".
- S4 — "que el usuario elija un template donde ubicar la camara y vos la fijas en el canvas ahí donde cada uno decida". Un zoom agranda la pantalla, no la cámara.
- S5 — Los zooms son menos y más largos que en el prototipo: "se van muy rápido entonces tenemos zoom's in y zoom's out muy seguidos ... marea un poco".
- S6 — Lo que se ve en el editor es lo que se exporta, en Mac y en Windows.
- S7 — Dos modos de grabar: Rápida, como hoy, y Para editar.
- S8 — Lo grabado no se modifica nunca.

## Tasks

- [ ] T1 — S6: prueba técnica del motor. Código para tirar, en `spike/`
- [ ] T2 — S7, S8: grabar para editar
- [ ] T3 — S1, S2, S5, S6, S8: editor con dos canales
- [ ] T4 — S4: plantillas de cámara
- [ ] T5 — S3: textos, lower thirds y fades

## T1: cuándo se aprueba el motor dentro de la página

| Criterio | Pasa si |
|---|---|
| Vista previa contra cuadro exportado, 30 instantes (SSIM) | media de 0,98 o más y mínimo de 0,96 o más |
| Parches de color | diferencia de 3/255 o menos por canal |
| Ir a un cuadro y cortar | 100 de 100 cuadros correctos |
| Exportar 4K en la Mac del dueño | 60 s o menos por minuto de video |
| Exportar 1080p en la misma Mac | 30 s o menos por minuto |
| Desfase entre imagen y sonido a los 30 min | 33 ms o menos |
| Estabilidad | 3 exportaciones seguidas, sin que la memoria crezca con la duración |

Se descarta si la imagen o el cuadro exacto fallan sin arreglo, si el codificador se cuelga, o si 4K pasa de 120 s por minuto. Entre 60 y 120 se mide dónde se va el tiempo antes de decidir.

## Log

- L1 — Pedido tras probar el prototipo de auto zoom: "lo del segundo video es raro ... no es mejor montar un editor de video con los zooms ahí? Así es como lo hacen todos aparte." y los puntos citados en S1 a S5. Roadmap y dos modos aprobados el 31/12.
- L2 — Dos motores posibles. Dentro de la página: menos esfuerzo y reusa filtros y LUT, con riesgo en 4K. En Rust con wgpu: más esfuerzo, y el mejor encaminado si algún día se compone en vivo. "estamos a nada de tener una suite completa y sustituir meld u obs": transmitir no es un objetivo, pero cuenta como desempate. T1 prueba primero el de la página.
- L3 — T1 medido en WKWebView (M4 Max, macOS 27.2.1, con la Mac en uso normal, carga de 5 a 10). El motor de la página sirve en esta Mac: 4K en 16,6 s por minuto (mediana de 3) y 1080p en 5,2; SSIM en 4K de 0,997 de media y 0,991 de mínimo; 100 de 100 cuadros; desfase de 0,04 ms a los 30 min. Dos reservas: en 1080p a 24 Mbps un parche de la cámara dio 3,57/255 contra el color original en una de tres corridas, y el pico de memoria pasó de 633 MB con 1 min de 4K a 1.091 MB con 5 min, aunque se estabilizó cerca de 840. Falta WebView2 en una PC con Windows. Código en `spike/`.
- L4 — Lo que T3 tiene que saber: WebKit marca el video exportado como rango completo y lo codifica en rango limitado (blanco 235 al decodificar con ffmpeg), así que hay que corregir la marca al armar el MP4; en 1080p, 12 Mbps no alcanza para los colores; `latencyMode` "quality" no se colgó y es más rápido que "realtime" (16,6 contra 38,0 s por minuto).

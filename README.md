<p align="center"><img src="src-tauri/icons/128x128@2x.png" width="112" alt=""></p>

# Boopcap

Capturá, grabá y anotá tu pantalla. Open source, gratis y sin cuenta: todo queda en tu computadora.

**[Descargar para Mac](https://github.com/refactor-ia/boopcap/releases)** · macOS 14 o posterior, Apple Silicon e Intel

> **Versión preliminar.** Es la primera que se publica, y se probó en una Mac con Apple Silicon. En una Mac con Intel todavía nadie la probó. En Windows compila y pasa los tests, pero tampoco se probó en una PC real: esa versión está en camino.

![La ventana de Boopcap, con las pantallas y ventanas para elegir](docs/ventana.png)

*Las imágenes usan datos de ejemplo.*

## Qué hace

- **Captura** una pantalla, una ventana o una zona. Queda copiada y guardada.
- **Graba** con micrófono, audio del sistema y cámara, y te deja un MP4. Se puede pausar.
- **Edita las capturas:** flechas que se curvan, formas, resaltador, texto, difuminado y fondos.
- **Tu cámara a tu gusto:** forma, tamaño, halo, filtros y tus propios LUT en formato `.cube`.
- **Galería** para ver tus videos y seguir editando tus capturas.
- **Se maneja con el teclado,** y también desde un Stream Deck.

![El editor de capturas, con una flecha curva](docs/editor.png)

## Instalar

1. Descargá el `.dmg` de la [última versión](https://github.com/refactor-ia/boopcap/releases) y abrilo.
2. Arrastrá Boopcap a Aplicaciones.
3. Abrila. La primera vez que captures, macOS te va a pedir permisos.

### Qué permisos pide

| Permiso | Para qué | Cuándo |
|---|---|---|
| Grabación de pantalla | Capturar y grabar | Siempre |
| Micrófono | Grabar tu voz | Solo si lo prendés |
| Cámara | Mostrarte en el video | Solo si la prendés |

Si cambiás un permiso en Configuración del Sistema, cerrá Boopcap y volvé a abrirla.

### Dónde queda todo

Las capturas van a `Imágenes/Boopcap` y las grabaciones a `Películas/Boopcap`. En **Preferencias** podés cambiar las carpetas, el nombre de los archivos y los atajos. Boopcap no manda nada a internet.

## Atajos

Andan desde cualquier app. Se cambian o se apagan en Preferencias.

| Atajo | Qué hace |
|---|---|
| ⌘⇧2 | Capturar una zona |
| ⌃⌥⌘P | Capturar la pantalla donde está el mouse |
| ⌃⌥⌘V | Capturar la ventana del frente |
| ⌃⌥⌘Z | Repetir la última zona |
| ⌃⌥⌘E | Editar la última captura |
| ⌃⌥⌘R | Grabar la pantalla donde está el mouse, o detener |
| ⌃⌥⌘A | Grabar una zona |
| ⌃⌥⌘W | Grabar la ventana del frente |
| ⌘⇧1 | Detener la grabación |
| ⌘⇧9 | Pausar o reanudar |
| ⌃⌥⌘C | Prender o apagar la cámara |
| ⌃⌥⌘F · S · T | Cambiar el filtro, la forma o el tamaño de la cámara |
| ⌃⌥⌘M · U | Micrófono o audio del sistema, para la próxima grabación |
| ⌃⌥⌘B · G | Abrir Boopcap o la galería |

<details>
<summary><strong>En el editor de capturas</strong></summary>

| Tecla | Qué hace |
|---|---|
| V | Elegir, mover y ajustar |
| F · L · R · E | Flecha, línea, rectángulo, elipse |
| B · H · D | Resaltar un bloque, resaltador a mano, dibujo a mano |
| T · X | Texto, difuminar |
| 1 a 5 | Grosor, o nivel del difuminado |
| C | Color siguiente |
| Tab | Pasar a la marca siguiente |
| Flechas | Mover lo elegido; con ⇧, de a 10 |
| ⌥ y flechas | Cambiarle el tamaño |
| ⌫ | Borrar lo elegido |
| ⌘Z · ⌘⇧Z | Deshacer, rehacer |
| ⌘S | Copiar y guardar |

Para curvar una flecha, tirá del punto violeta que tiene en el medio.

</details>

<details>
<summary><strong>En la ventana principal y la galería</strong></summary>

| Tecla | Qué hace |
|---|---|
| ⌘1 · ⌘2 | Capturar o grabar |
| ⌘, | Preferencias |
| Flechas y ↩ | Elegir y empezar; en la galería, recorrer y abrir |
| Esc | Cerrar el video |

</details>

## Antes de compartir una captura

- Para tapar un dato, usá el nivel **Tapar** del difuminado. Los más suaves pueden llegar a leerse.
- La captura original, sin tapar, sigue en tu carpeta. Compartí la que dice "editada".

## Lo que viene

1. Un editor de video, con escenas y acercamientos.
2. Tu propio alojamiento, con links y control de acceso.
3. Transcripción, y guías y manuales a partir de una grabación.
4. Un MCP para configurar Boopcap y para que un agente responda con tus tutoriales.

El detalle está en el [roadmap](https://github.com/refactor-ia/boopcap/issues/2). Si algo falla o se te ocurre una idea, abrí un [issue](https://github.com/refactor-ia/boopcap/issues).

## Compilarla

Hacen falta [Rust](https://rustup.rs), Node 22 y pnpm.

```bash
pnpm install
pnpm tauri build
```

## Licencia

[AGPL-3.0](LICENSE)

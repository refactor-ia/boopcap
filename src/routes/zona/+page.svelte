<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import "../../tokens.css";

  type Point = { x: number; y: number };

  let canvas: HTMLCanvasElement;
  let drag = $state<{ start: Point; end: Point }>();

  const send = (event: { type: string; [field: string]: unknown }) =>
    invoke("zone_event", { event });

  const point = (e: PointerEvent): Point => ({ x: e.clientX, y: e.clientY });

  function start(e: PointerEvent) {
    if (e.button !== 0) return;
    // El arrastre sigue siendo de esta pantalla aunque el mouse salga de ella.
    document.documentElement.setPointerCapture(e.pointerId);
    drag = { start: point(e), end: point(e) };
  }

  function move(e: PointerEvent) {
    if (drag) drag.end = point(e);
  }

  function finish(e: PointerEvent) {
    if (!drag || e.button !== 0) return;
    const { start } = drag;
    const end = point(e);
    drag = undefined;
    send({
      type: "selected",
      selection: {
        startX: start.x,
        startY: start.y,
        endX: end.x,
        endY: end.y,
        viewWidth: window.innerWidth,
        viewHeight: window.innerHeight,
      },
    });
  }

  function cancel(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    // Si el botón sigue apretado, soltarlo ya no elige nada.
    drag = undefined;
    send({ type: "cancelled" });
  }

  onMount(async () => {
    try {
      const width = Number(new URLSearchParams(location.search).get("width"));
      const pixels = new Uint8ClampedArray(await invoke<ArrayBuffer>("zone_image"));
      const image = new ImageData(pixels, width);
      canvas.width = image.width;
      canvas.height = image.height;
      canvas.getContext("2d")!.putImageData(image, 0, 0);
      await send({ type: "ready" });
    } catch (e) {
      await send({ type: "failed", message: String(e) });
    }
  });
</script>

<svelte:window
  onpointerdown={start}
  onpointermove={move}
  onpointerup={finish}
  onpointercancel={() => (drag = undefined)}
  onkeydown={cancel}
  oncontextmenu={(e) => e.preventDefault()}
/>

<div class="screen">
  <canvas bind:this={canvas}></canvas>
  {#if drag}
    <div
      class="selection"
      style:left="{Math.min(drag.start.x, drag.end.x)}px"
      style:top="{Math.min(drag.start.y, drag.end.y)}px"
      style:width="{Math.abs(drag.end.x - drag.start.x)}px"
      style:height="{Math.abs(drag.end.y - drag.start.y)}px"
    ></div>
  {:else}
    <div class="dim"></div>
    <p>Arrastrá para elegir la zona. Con Esc cancelás.</p>
  {/if}
</div>

<style>
  .screen {
    position: fixed;
    inset: 0;
    overflow: hidden;
    cursor: crosshair;
    user-select: none;
    -webkit-user-select: none;
    touch-action: none;
  }

  canvas {
    display: block;
    width: 100%;
    height: 100%;
  }

  .dim {
    position: absolute;
    inset: 0;
    background: rgb(0 0 0 / 50%);
  }

  /* La línea oscura separa el borde de un fondo claro; la otra sombra oscurece lo que queda afuera. */
  .selection {
    position: absolute;
    outline: 2px solid var(--video-accent);
    box-shadow:
      0 0 0 4px var(--background),
      0 0 0 200vmax rgb(0 0 0 / 50%);
  }

  /* No está en la captura: la imagen se tomó antes de mostrar esta capa. */
  p {
    position: absolute;
    top: 50%;
    left: 50%;
    margin: 0;
    padding: 12px 16px;
    transform: translate(-50%, -50%);
    border: 1px solid var(--border);
    border-radius: var(--radius-main);
    background: var(--background);
    color: var(--text);
    font: 500 16px/1.4 var(--font-primary);
    text-align: center;
  }
</style>

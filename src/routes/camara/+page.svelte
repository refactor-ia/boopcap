<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { onMount } from "svelte";
  import "../../tokens.css";
  import { colors, type Look } from "$lib/look";
  import { createFilter, presetLut, unpackLut, type Lut } from "$lib/lut";

  let video: HTMLVideoElement;
  let error = $state("");
  let look = $state<Look>();
  let canvas: HTMLCanvasElement;
  let filter: ReturnType<typeof createFilter> | undefined;
  let filtered = $state(false);

  /** Con un filtro, el video queda abajo y se ve el lienzo. Sin filtro, no se dibuja nada. */
  async function applyFilter(name: Look["filter"]) {
    let lut: Lut | undefined;
    if (name === "custom") {
      const packed = new Uint8Array(await invoke<ArrayBuffer>("camera_lut"));
      if (packed.length) lut = unpackLut(packed);
    } else lut = presetLut(name);
    // Mientras se pedía pudo cambiar de nuevo.
    if (look?.filter !== name) return;
    try {
      if (lut) (filter ??= createFilter(canvas)).use(lut);
      filtered = !!lut;
    } catch (e) {
      // Sin placa de video compatible, se ve la cámara sin filtro.
      console.error(e);
      filtered = false;
    }
  }

  /** El sistema puede reiniciar la placa de video: hasta que vuelva, se ve la cámara sin filtro. */
  function loseFilter(e: Event) {
    // Sin esto, el navegador no avisa cuando vuelve.
    e.preventDefault();
    filter = undefined;
    filtered = false;
  }

  $effect(() => {
    if (look) applyFilter(look.filter);
  });

  $effect(() => {
    if (!filtered) return;
    let frame = 0;
    // Una vez por cuadro de la cámara, no por cada refresco de la pantalla.
    (function draw() {
      filter?.draw(video);
      frame = video.requestVideoFrameCallback(draw);
    })();
    return () => video.cancelVideoFrameCallback(frame);
  });

  const reasons: Record<string, string> = {
    NotFoundError: "No se encontró ninguna cámara.",
    NotAllowedError: "Falta el permiso para usar la cámara. Activalo en la configuración del sistema.",
    NotReadableError: "No se pudo usar la cámara. Puede que otra app la esté usando.",
  };

  onMount(() => {
    let stream: MediaStream | undefined;
    let closed = false;
    const stop = () => stream?.getTracks().forEach((track) => track.stop());

    async function start() {
      try {
        stream = await navigator.mediaDevices.getUserMedia({
          video: { width: { ideal: 1280 }, height: { ideal: 720 } },
        });
        if (closed) return stop();
        for (const track of stream.getTracks()) {
          track.onended = () => (error = "Se desconectó la cámara.");
        }
        video.srcObject = stream;
        await video.play();
      } catch (e) {
        const { name, message } = e as Error;
        error = reasons[name] ?? `No se pudo usar la cámara: ${message}`;
      }
    }

    // Primero escucha: así no se pierde un cambio hecho mientras se abre.
    const listening = getCurrentWebviewWindow().listen<Look>("camera-look", ({ payload }) => {
      look = payload;
    });
    listening.then(async () => (look ??= (await invoke<Look | null>("camera_look")) ?? undefined));

    canvas.addEventListener("webglcontextlost", loseFilter);
    canvas.addEventListener("webglcontextrestored", () => look && applyFilter(look.filter));

    start();
    return () => {
      listening.then((unlisten) => unlisten());
      closed = true;
      stop();
    };
  });
</script>

<main
  data-tauri-drag-region="deep"
  class={[look?.shape, look?.halo]}
  hidden={!look}
  style:--halo={look && colors[look.color]}
>
  <div class="picture">
    <!-- svelte-ignore a11y_media_has_caption: es la cámara en vivo, sin sonido -->
    <video bind:this={video} muted playsinline hidden={!!error}></video>
    <canvas bind:this={canvas} hidden={!filtered || !!error}></canvas>
    {#if error}<p role="alert">{error}</p>{/if}
  </div>
</main>

<style>
  :global(html, body) {
    margin: 0;
    height: 100%;
    overflow: hidden;
    background: transparent;
  }

  main {
    height: 100vh;
    cursor: grab;
    user-select: none;
  }

  /* El margen es el lugar que `camera.rs` suma alrededor para el brillo. */
  .glow {
    padding: 24px;
    box-sizing: border-box;
  }

  .picture {
    position: relative;
    display: grid;
    place-items: center;
    height: 100%;
    overflow: hidden;
    border-radius: 50%;
    background: var(--background-2);
    color: var(--text);
    font: 13px/1.4 var(--font-primary);
    text-align: center;
  }

  .square .picture,
  .wide .picture,
  .tall .picture {
    border-radius: 24px;
  }

  .glow .picture {
    box-shadow:
      0 0 0 3px var(--halo),
      0 0 18px 3px var(--halo);
  }

  /* Por dentro y encima del video, así no agranda la ventana. */
  .border .picture::after {
    content: "";
    position: absolute;
    inset: 0;
    border: 5px solid var(--halo);
    border-radius: inherit;
  }

  canvas {
    position: absolute;
    inset: 0;
  }

  video,
  canvas {
    width: 100%;
    height: 100%;
    object-fit: cover;
    /* Como un espejo: es lo que se espera al verse. */
    transform: scaleX(-1);
  }

  p {
    padding: 1rem;
  }
</style>

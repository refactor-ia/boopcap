<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { onMount } from "svelte";
  import "../../tokens.css";
  import { colors, type Look } from "$lib/look";
  import { createFilter, presetLut, unpackLut, type Lut } from "$lib/lut";

  type Device = { id: string; name: string };

  let video: HTMLVideoElement;
  let error = $state("");
  // Se está abriendo la cámara elegida.
  let searching = $state(false);
  // Para encontrarla hubo que encender un instante la del sistema.
  let borrowing = $state(false);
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
    // Cada cambio de cámara es otro intento: lo que llega de uno anterior se descarta.
    let attempt = 0;
    const stop = (opened = stream) => opened?.getTracks().forEach((track) => track.stop());

    /** Sin `deviceId`, abre la del sistema. */
    const open = (deviceId?: string) =>
      navigator.mediaDevices.getUserMedia({
        video: {
          width: { ideal: 1280 },
          height: { ideal: 720 },
          ...(deviceId && { deviceId: { exact: deviceId } }),
        },
      });

    async function match(device: Device) {
      const all = await navigator.mediaDevices.enumerateDevices();
      const cameras = all
        .filter(({ kind }) => kind === "videoinput")
        .map(({ deviceId, label }) => ({ deviceId, label }));
      return invoke<string | null>("match_camera", { device, cameras });
    }

    async function find(device: Device, late: () => boolean) {
      const known = await match(device);
      if (known || late()) return known;
      // El sistema puede no dar los nombres hasta que haya una cámara encendida. Se enciende la
      // predeterminada solo para pedirlos, sin mostrarla.
      borrowing = true;
      const usual = await open().catch((e: Error) => {
        const reason = reasons[e.name] ?? e.message;
        throw `Para encontrar la cámara «${device.name}» hay que encender un instante la del sistema, y no se pudo: ${reason}`;
      });
      try {
        return late() ? null : await match(device);
      } finally {
        stop(usual);
      }
    }

    async function start() {
      const current = ++attempt;
      const late = () => current !== attempt;
      let device: Device | null = null;
      const fail = (reason: string) => {
        error = reason;
        if (device) invoke("camera_opened", { id: device.id, problem: reason });
      };
      try {
        device = await invoke<Device | null>("camera_device");
        if (late()) return;
        error = "";
        searching = !!device;
        borrowing = false;
        let id: string | null = null;
        if (device) {
          // La anterior sigue encendida mientras tanto: así el sistema ya da los nombres.
          id = await find(device, late);
          if (late()) return;
          if (!id) throw `El sistema no dejó encontrar la cámara «${device.name}». Elegí otra.`;
        }
        stop();
        const opened = await open(id ?? undefined);
        if (late()) return stop(opened);
        stream = opened;
        for (const track of stream.getTracks()) {
          track.onended = () => {
            if (late()) return;
            fail(
              device
                ? `Se desconectó la cámara «${device.name}». Elegí otra, o conectala y volvé a encenderla.`
                : "Se desconectó la cámara.",
            );
          };
        }
        video.srcObject = stream;
        searching = false;
        await video.play();
        // Pudo desconectarse justo antes: no hay que tapar ese aviso.
        if (device && !late() && !error) invoke("camera_opened", { id: device.id, problem: null });
      } catch (e) {
        if (late()) return;
        stop();
        searching = false;
        if (typeof e === "string") return fail(e);
        const { name, message } = e as Error;
        const reason = reasons[name] ?? `No se pudo usar la cámara: ${message}`;
        fail(device ? `Al abrir la cámara «${device.name}»: ${reason}` : reason);
      }
    }

    // Primero escucha: así no se pierde un cambio hecho mientras se abre.
    const listening = getCurrentWebviewWindow().listen<Look>("camera-look", ({ payload }) => {
      look = payload;
    });
    listening.then(async () => (look ??= (await invoke<Look | null>("camera_look")) ?? undefined));

    canvas.addEventListener("webglcontextlost", loseFilter);
    canvas.addEventListener("webglcontextrestored", () => look && applyFilter(look.filter));

    const switching = getCurrentWebviewWindow().listen("camera-device", () => start());
    switching.then(() => start());
    return () => {
      listening.then((unlisten) => unlisten());
      switching.then((unlisten) => unlisten());
      attempt++;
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
    <video bind:this={video} muted playsinline hidden={!!error || searching}></video>
    <canvas bind:this={canvas} hidden={!filtered || !!error || searching}></canvas>
    {#if error}
      <p role="alert">{error}</p>
    {:else if searching}
      <p role="status">
        {borrowing
          ? "Se enciende un instante la cámara del sistema para buscar la elegida. No se muestra ni se graba."
          : "Buscando la cámara elegida…"}
      </p>
    {/if}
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

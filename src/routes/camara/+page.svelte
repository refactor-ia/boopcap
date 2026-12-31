<script lang="ts">
  import { onMount } from "svelte";
  import "../../tokens.css";

  let video: HTMLVideoElement;
  let error = $state("");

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
          video: { width: { ideal: 640 }, height: { ideal: 480 } },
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

    start();
    return () => {
      closed = true;
      stop();
    };
  });
</script>

<main data-tauri-drag-region="deep">
  <!-- svelte-ignore a11y_media_has_caption: es la cámara en vivo, sin sonido -->
  <video bind:this={video} muted playsinline hidden={!!error}></video>
  {#if error}<p role="alert">{error}</p>{/if}
</main>

<style>
  :global(html, body) {
    margin: 0;
    height: 100%;
    overflow: hidden;
    background: transparent;
  }

  main {
    display: grid;
    place-items: center;
    height: 100vh;
    overflow: hidden;
    border-radius: 50%;
    background: var(--background-2);
    color: var(--text);
    font: 13px/1.4 var(--font-primary);
    text-align: center;
    cursor: grab;
    user-select: none;
  }

  video {
    width: 100%;
    height: 100%;
    object-fit: cover;
    /* Como un espejo: es lo que se espera al verse. */
    transform: scaleX(-1);
  }

  p {
    padding: 1.5rem;
  }
</style>

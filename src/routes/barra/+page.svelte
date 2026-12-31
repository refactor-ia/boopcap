<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import "../../app.css";
  import Icon from "$lib/Icon.svelte";
  import { colors, type Look } from "$lib/look";

  type Progress = { status: "idle" | "recording" | "paused"; elapsed: number };

  let progress = $state<Progress>();
  let stopping = $state(false);
  // Sin un color elegido, cambia según el estado.
  let glow = $state<string>();

  const paused = $derived(progress?.status === "paused");
  // Al detener desde el atajo o el ícono, el estado pasa a `idle` mientras se cierra el video.
  const saving = $derived(stopping || progress?.status === "idle");
  const label = $derived(saving ? "Guardando…" : paused ? "En pausa" : "Grabando");

  const clock = $derived.by(() => {
    const seconds = Math.floor((progress?.elapsed ?? 0) / 1000);
    const two = (n: number) => String(n).padStart(2, "0");
    const hours = Math.floor(seconds / 3600);
    const minutes = Math.floor(seconds / 60) % 60;
    return `${hours ? `${hours}:${two(minutes)}` : minutes}:${two(seconds % 60)}`;
  });

  async function update() {
    const next = await invoke<Progress>("recording_progress");
    // Mientras se guarda queda a la vista cuánto duró.
    progress = next.status === "idle" ? { ...next, elapsed: progress?.elapsed ?? 0 } : next;
  }

  async function togglePause() {
    await invoke("toggle_pause");
    await update();
  }

  function stop() {
    stopping = true;
    invoke("stop_recording");
  }

  onMount(() => {
    update();
    invoke<{ barColor: string }>("settings").then(({ barColor }) => {
      glow = colors[barColor as Look["color"]];
    });
    // También toma los cambios que llegan del atajo y del ícono.
    const timer = setInterval(update, 250);
    return () => clearInterval(timer);
  });
</script>

<main
  class={{ paused, saving }}
  style:--glow={glow}
  data-tauri-drag-region="deep"
  aria-label="Controles de la grabación"
>
  <p role="status"><span class={["dot", { paused, saving }]}></span>{label}</p>
  <span class="clock">{clock}</span>
  <div class="actions">
    <button disabled={saving} onclick={togglePause} tabindex="0">
      <Icon name={paused ? "resume" : "pause"} />{paused ? "Reanudar" : "Pausar"}
    </button>
    <button class="primary" disabled={saving} onclick={stop} tabindex="0">
      <Icon name="stop" />Detener
    </button>
  </div>
</main>

<style>
  :global(html, body) {
    height: 100%;
    overflow: hidden;
    background: transparent;
  }

  main {
    /* El lugar que deja `GLOW` en `bar.rs`: tienen que coincidir. */
    --space: 28px;
    --glow: var(--video-signal-problem);
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    height: calc(100vh - 2 * var(--space));
    margin: var(--space);
    padding: 0 12px 0 16px;
    border-radius: var(--radius-main);
    background: var(--background);
    white-space: nowrap;
    cursor: grab;
    user-select: none;
  }

  main.paused {
    --glow: var(--accent-spark);
  }

  main.saving {
    --glow: var(--video-accent);
  }

  /* Tiene que encontrarse de un vistazo sobre un fondo oscuro y con varias pantallas. */
  main::before {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow:
      0 0 0 2px var(--glow),
      0 0 24px 4px var(--glow);
    pointer-events: none;
    animation: breathe 2.4s ease-in-out infinite;
  }

  main.paused::before,
  main.saving::before {
    animation: none;
  }

  @keyframes breathe {
    50% {
      opacity: 0.55;
    }
  }

  .dot {
    display: inline-block;
    width: 12px;
    height: 12px;
    margin-right: 8px;
    border-radius: var(--radius-round);
    background: var(--video-signal-problem);
    vertical-align: -1px;
  }

  .dot.paused {
    border-radius: 2px;
    background: var(--accent-spark);
  }

  .dot.saving {
    background: var(--glow);
  }

  .clock {
    font: 24px/1 var(--font-mono);
    font-variant-numeric: tabular-nums;
  }

  .actions {
    display: flex;
    gap: 8px;
    margin-left: auto;
  }

  button {
    padding: 8px 12px;
  }
</style>

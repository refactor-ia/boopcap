<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import "../../app.css";
  import Icon from "$lib/Icon.svelte";

  type Progress = { status: "idle" | "recording" | "paused"; elapsed: number };

  let progress = $state<Progress>();
  let stopping = $state(false);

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
    // También toma los cambios que llegan del atajo y del ícono.
    const timer = setInterval(update, 250);
    return () => clearInterval(timer);
  });
</script>

<main data-tauri-drag-region="deep" aria-label="Controles de la grabación">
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
    display: flex;
    align-items: center;
    gap: 12px;
    height: 100vh;
    padding: 0 12px 0 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius-main);
    background: var(--background);
    white-space: nowrap;
    cursor: grab;
    user-select: none;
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
    background: var(--text-2);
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

  /* No hay lugar para que se levanten: la ventana termina en el borde. */
  button:enabled:hover {
    transform: none;
  }
</style>

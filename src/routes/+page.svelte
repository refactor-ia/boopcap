<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";

  type Source = { id: number; name: string };
  type Sources = { monitors: Source[]; windows: Source[] };
  type Capture = { path: string; copied: boolean };

  let sources = $state<Sources>({ monitors: [], windows: [] });
  let message = $state("");
  let error = $state("");
  let busy = $state(false);

  async function run(action: () => Promise<void>) {
    busy = true;
    error = "";
    message = "";
    try {
      await action();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  const refresh = () =>
    run(async () => {
      sources = await invoke<Sources>("list_sources");
    });

  const capture = (command: "capture_monitor" | "capture_window" | "capture_zone", id?: number) =>
    run(async () => {
      const result = await invoke<Capture | null>(command, { id });
      // Se canceló la selección de zona.
      if (!result) return;
      const { path, copied } = result;
      message = copied
        ? `Copiada al portapapeles y guardada en ${path}`
        : `Guardada en ${path}, pero no se pudo copiar al portapapeles.`;
    });

  onMount(refresh);
</script>

<main>
  <header>
    <h1>Boopcap</h1>
    <button onclick={refresh} disabled={busy}>Actualizar</button>
  </header>

  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}

  <button disabled={busy} onclick={() => capture("capture_zone")}>Capturar zona</button>

  <h2>Pantallas</h2>
  <ul>
    {#each sources.monitors as monitor (monitor.id)}
      <li>
        <button disabled={busy} onclick={() => capture("capture_monitor", monitor.id)}>
          {monitor.name}
        </button>
      </li>
    {/each}
  </ul>

  <h2>Ventanas</h2>
  <ul>
    {#each sources.windows as window (window.id)}
      <li>
        <button disabled={busy} onclick={() => capture("capture_window", window.id)}>
          {window.name}
        </button>
      </li>
    {:else}
      <li>No hay ventanas para capturar.</li>
    {/each}
  </ul>
</main>

<style>
  :global(:root) {
    font-family: system-ui, sans-serif;
    color-scheme: light dark;
  }

  main {
    max-width: 40rem;
    margin: 0 auto;
    padding: 1rem;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  h2 {
    font-size: 1rem;
  }

  ul {
    display: grid;
    gap: 0.5rem;
    padding: 0;
    list-style: none;
  }

  li button {
    width: 100%;
    padding: 0.6rem;
    text-align: left;
  }

  p {
    overflow-wrap: anywhere;
  }

  .error {
    color: light-dark(#b00020, #ff8a9a);
  }
</style>

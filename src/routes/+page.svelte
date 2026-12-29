<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";

  type Source = { id: number; name: string };
  type Sources = { monitors: Source[]; windows: Source[] };
  type Capture = { path: string; copied: boolean };

  let sources = $state<Sources>({ monitors: [], windows: [] });
  let message = $state("");
  let error = $state("");
  let busy = $state(false);
  let shortcut = $state<{ keys: string; available: boolean }>();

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

  function report(result: Capture | null) {
    // Se canceló la selección de zona.
    if (!result) return;
    const { path, copied } = result;
    message = copied
      ? `Copiada al portapapeles y guardada en ${path}`
      : `Guardada en ${path}, pero no se pudo copiar al portapapeles.`;
  }

  const capture = (command: "capture_monitor" | "capture_window" | "capture_zone", id?: number) =>
    run(async () => report(await invoke<Capture | null>(command, { id })));

  onMount(() => {
    refresh();
    invoke<typeof shortcut>("shortcut_status").then((status) => (shortcut = status));
    // Capturas que empezaron desde el atajo o el ícono de la barra.
    const unlisten = listen<{ Ok: Capture | null } | { Err: string }>("zone-result", ({ payload }) =>
      run(async () => {
        if ("Err" in payload) throw payload.Err;
        report(payload.Ok);
      }),
    );
    return () => unlisten.then((stop) => stop());
  });
</script>

<main>
  <header>
    <h1>Boopcap</h1>
    <button onclick={refresh} disabled={busy}>Actualizar</button>
  </header>

  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}

  <button disabled={busy} onclick={() => capture("capture_zone")}>Capturar zona</button>
  {#if shortcut?.available}
    <kbd>{shortcut.keys}</kbd>
  {:else if shortcut}
    <p class="error">
      El atajo {shortcut.keys} no está disponible: puede que lo esté usando otra aplicación. Podés
      capturar con este botón o desde el ícono de Boopcap en la barra.
    </p>
  {/if}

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

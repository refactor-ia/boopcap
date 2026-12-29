<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";

  type Source = { id: number; name: string };
  type Sources = { monitors: Source[]; windows: Source[] };

  let sources = $state<Sources>({ monitors: [], windows: [] });
  let message = $state("");
  let error = $state("");
  let busy = $state(false);
  // Segundos grabados, o `undefined` si no se está grabando.
  let recorded = $state<number>();
  let stopping = $state(false);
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

  // Sin aviso, se canceló la selección de zona.
  const capture = (command: "capture_monitor" | "capture_window" | "capture_zone", id?: number) =>
    run(async () => {
      message = (await invoke<string | null>(command, { id })) ?? "";
    });

  const record = (monitor: number) => run(() => invoke("start_recording", { monitor }));

  // El resultado llega con el evento `recording-finished`.
  function stopRecording() {
    stopping = true;
    invoke("stop_recording");
  }

  async function updateRecorded() {
    const elapsed = await invoke<number | null>("recording_elapsed");
    recorded = elapsed === null ? undefined : Math.floor(elapsed / 1000);
  }

  const clock = (seconds: number) =>
    `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;

  onMount(() => {
    refresh();
    updateRecorded();
    const timer = setInterval(() => {
      if (recorded !== undefined) updateRecorded();
    }, 1000);
    invoke<typeof shortcut>("shortcut_status").then((status) => (shortcut = status));
    // Capturas que empezaron desde el atajo o el ícono de la barra.
    const unlisten = listen<{ Ok: string | null } | { Err: string }>("zone-result", ({ payload }) =>
      run(async () => {
        if ("Err" in payload) throw payload.Err;
        message = payload.Ok ?? "";
      }),
    );
    const unlistenStarted = listen("recording-started", updateRecorded);
    const unlistenFinished = listen<{ Ok: string } | { Err: string }>(
      "recording-finished",
      ({ payload }) => {
        recorded = undefined;
        stopping = false;
        message = "Ok" in payload ? payload.Ok : "";
        error = "Err" in payload ? payload.Err : "";
      },
    );
    return () => {
      clearInterval(timer);
      for (const pending of [unlisten, unlistenStarted, unlistenFinished]) {
        pending.then((stop) => stop());
      }
    };
  });
</script>

<main>
  <header>
    <h1>Boopcap</h1>
    <button onclick={refresh} disabled={busy}>Actualizar</button>
  </header>

  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}

  {#if recorded !== undefined}
    <p class="recording">
      <span>● Grabando {clock(recorded)}</span>
      <button disabled={stopping} onclick={stopRecording}>
        {stopping ? "Guardando…" : "Detener grabación"}
      </button>
    </p>
  {/if}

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
      <li class="monitor">
        <button disabled={busy} onclick={() => capture("capture_monitor", monitor.id)}>
          {monitor.name}
        </button>
        <button
          disabled={busy || recorded !== undefined}
          aria-label="Grabar {monitor.name}"
          onclick={() => record(monitor.id)}
        >
          Grabar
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

  .monitor {
    display: flex;
    gap: 0.5rem;
  }

  .monitor button:last-child {
    width: auto;
  }

  .recording {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-variant-numeric: tabular-nums;
  }

  p {
    overflow-wrap: anywhere;
  }

  .error {
    color: light-dark(#b00020, #ff8a9a);
  }
</style>

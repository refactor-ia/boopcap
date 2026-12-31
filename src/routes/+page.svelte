<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount, tick } from "svelte";
  import "../app.css";
  import CameraLook from "$lib/CameraLook.svelte";
  import Icon, { type IconName } from "$lib/Icon.svelte";
  import { loadLook, options, saveLook, type Look } from "$lib/look";
  import Settings from "$lib/Settings.svelte";
  import { loadLut, packLut } from "$lib/lut";

  type Listed = { id: number; title: string; detail: string };
  type Source = Listed & { type: "monitor" | "window"; key: string };

  type Device = { id: string; name: string };

  /** Una ventana colgada puede no responder: se sigue con las demás. */
  const THUMBNAIL_TIMEOUT = 3000;
  const ZONE = "zone";
  const names = { monitor: "pantalla", window: "ventana" };

  let monitors = $state<Source[]>([]);
  let windows = $state<Source[]>([]);
  let listed = $state(false);
  let thumbnails = $state<Record<string, string>>({});
  let mode = $state<"capture" | "record">("record");
  let picked = $state<string>();
  let message = $state("");
  // El aviso es de una captura, que se puede abrir en el editor.
  let captured = $state(false);
  // El aviso es de una grabación guardada, que se puede ver en la galería.
  let saved = $state(false);
  let openEditor = $state(localStorage.getItem("open-editor") === "true");
  let error = $state("");
  // Aparte, para que un fallo al renovar la lista no tape el resultado de una grabación.
  let listError = $state("");
  let busy = $state(false);
  // Segundos grabados, o `undefined` si no se está grabando.
  let recorded = $state<number>();
  let paused = $state(false);
  let stopping = $state(false);
  let audio = $state({
    microphone: true,
    system: false,
    // El micrófono elegido, o `null` para usar el del sistema.
    device: JSON.parse(localStorage.getItem("microphone") ?? "null") as Device | null,
  });
  // Los conectados. Vacío hasta que se sepa cuáles son.
  let connected = $state<{ microphones?: Device[]; cameras?: Device[] }>({});
  let camera = $state(false);
  // La cámara elegida, o `null` para usar la del sistema.
  let cameraDevice = $state(JSON.parse(localStorage.getItem("camera") ?? "null") as Device | null);
  let look = $state(loadLook());
  let settings: Settings;
  let shortcut = $state<{ keys: string; available: boolean }>();
  let pauseButton = $state<HTMLButtonElement>();
  let confirmButton = $state<HTMLButtonElement>();

  const recording = $derived(recorded !== undefined);
  // Si lo elegido ya no está, no se elige otra cosa por la persona.
  const source = $derived([...monitors, ...windows].find(({ key }) => key === picked));
  const target = $derived(picked === ZONE ? "zona" : source && names[source.type]);

  // Lo elegido figura siempre: si no está conectado, no se elige otro por la persona. El aviso va
  // adelante porque un nombre largo se corta.
  function choices(devices: Device[] | undefined, chosen: Device | null) {
    if (!chosen || devices?.some(({ id }) => id === chosen.id)) return devices ?? [];
    const name = devices ? `No conectado: ${chosen.name}` : chosen.name;
    return [...(devices ?? []), { id: chosen.id, name }];
  }
  const microphoneChoices = $derived(choices(connected.microphones, audio.device));
  const cameraChoices = $derived(choices(connected.cameras, cameraDevice));

  /** Solo recupera el foco cuando el elemento que lo tenía se deshabilitó o desapareció. */
  async function keepFocus(target: () => HTMLElement | null | undefined) {
    await tick();
    const active = document.activeElement;
    if (active && active !== document.body && !active.matches(":disabled")) return;
    if (!document.hasFocus()) return;
    target()?.focus();
  }

  // Solo al empezar o terminar: al abrir, Enter no tiene que ponerse a grabar.
  let wasRecording = false;
  $effect(() => {
    if (recording === wasRecording) return;
    wasRecording = recording;
    keepFocus(() => (recording ? pauseButton : confirmButton));
  });

  async function run(action: () => Promise<void>) {
    const focused = document.activeElement as HTMLElement | null;
    busy = true;
    error = "";
    message = "";
    captured = saved = false;
    try {
      await action();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
      keepFocus(() => focused);
    }
  }

  let refreshing = false;
  let refreshAgain = false;
  // Cuándo terminó la última tanda completa. Una cortada no cuenta: hay que retomarla.
  let refreshedAt = 0;
  // Pedidos sin respuesta: no se repiten, para no acumularlos sobre una ventana colgada.
  const waiting = new Set<string>();

  /** Una tanda por vez: si se pide otra, la actual se corta y se empieza de nuevo. */
  async function refresh() {
    refreshAgain = true;
    if (refreshing) return;
    refreshing = true;
    try {
      while (refreshAgain) {
        refreshAgain = false;
        const sources = await invoke<{ monitors: Listed[]; windows: Listed[] }>("list_sources");
        const typed = (type: Source["type"]) => (source: Listed) => ({
          ...source,
          type,
          key: `${type}-${source.id}`,
        });
        monitors = sources.monitors.map(typed("monitor"));
        windows = sources.windows.map(typed("window"));
        picked ??= monitors[0]?.key;
        listed = true;
        listError = "";
        if (await refreshThumbnails([...monitors, ...windows])) refreshedAt = Date.now();
      }
    } catch (e) {
      listed = false;
      listError = String(e);
    } finally {
      refreshing = false;
    }
  }

  /** Devuelve si llegó hasta el final. */
  async function refreshThumbnails(sources: Source[]) {
    for (const key of Object.keys(thumbnails)) {
      if (!sources.some((source) => source.key === key)) setThumbnail(key);
    }
    for (const { type, id, key } of sources) {
      if (refreshAgain || busy || recording) return false;
      if (waiting.has(key)) continue;
      waiting.add(key);
      const image = invoke<ArrayBuffer>("thumbnail", { source: { type, id } }).finally(() =>
        waiting.delete(key),
      );
      const timeout = new Promise<never>((_, reject) => setTimeout(reject, THUMBNAIL_TIMEOUT));
      try {
        const png = await Promise.race([image, timeout]);
        setThumbnail(key, URL.createObjectURL(new Blob([png], { type: "image/png" })));
      } catch {
        // La tarjeta queda con su ícono y se puede elegir igual.
        setThumbnail(key);
      }
    }
    return true;
  }

  function setThumbnail(key: string, url?: string) {
    if (thumbnails[key]) URL.revokeObjectURL(thumbnails[key]);
    if (url) thumbnails[key] = url;
    else delete thumbnails[key];
  }

  /**
   * Renovación sin que nadie la pida. Si la última lista falló no insiste: sin permiso, el pedido
   * del sistema le saca el foco a la ventana y volvería a aparecer cada vez que lo recupera.
   */
  function autoRefresh() {
    if (!listed || busy || recording || Date.now() - refreshedAt < 2000) return;
    refresh();
  }

  const listing = new Set<keyof typeof connected>();

  /** De a un pedido por vez de cada lista, para no acumularlos si el sistema no contesta. */
  async function refreshDevices(kind: keyof typeof connected) {
    if (listing.has(kind)) return;
    listing.add(kind);
    try {
      const devices = await invoke<Device[]>(`list_${kind}`);
      // Sin cambios no se toca nada: el menú puede estar abierto.
      if (JSON.stringify(devices) !== JSON.stringify(connected[kind])) connected[kind] = devices;
    } catch {
      // Queda la última lista. Al usar el elegido se comprueba igual que esté conectado.
    } finally {
      listing.delete(kind);
    }
  }

  function refreshVisibleDevices() {
    refreshDevices("microphones");
    if (camera) refreshDevices("cameras");
  }

  /** Con el menú abierto, el elegido pudo desconectarse: se recuerda igual, y la lista lo dice. */
  function pickMicrophone(device: Device | null) {
    audio.device = device;
    localStorage.setItem("microphone", JSON.stringify(device));
  }

  /** Si no se puede abrir, lo avisa la cámara con `camera-problem`. */
  async function pickCamera(device: Device | null) {
    cameraDevice = device;
    localStorage.setItem("camera", JSON.stringify(device));
    error = "";
    try {
      await invoke("set_camera_device", { device });
    } catch (e) {
      error = String(e);
    }
  }

  function refreshByHand() {
    error = "";
    message = "";
    captured = saved = false;
    refresh();
  }

  /** Sin aviso, se canceló la selección de zona. */
  async function showCapture(notice: string | null) {
    message = notice ?? "";
    captured = !!notice;
    if (captured && openEditor) await invoke("edit_last_capture");
  }

  async function openGallery() {
    try {
      await invoke("open_gallery");
    } catch (e) {
      error = String(e);
    }
  }

  async function editCapture() {
    try {
      await invoke("edit_last_capture");
    } catch (e) {
      error = String(e);
    }
  }

  async function confirm() {
    if (mode === "capture") {
      await run(async () => {
        const saved = source
          ? await invoke<string>(`capture_${source.type}`, { id: source.id })
          : await invoke<string | null>("capture_zone");
        await showCapture(saved);
      });
    } else {
      await run(async () => {
        if (!source) return invoke("record_zone", { audio });
        const { type, id } = source;
        await invoke("start_recording", { source: { type, id }, audio });
        if (type === "window" && camera) message = "La cámara no sale al grabar una ventana.";
      });
      await updateRecorded();
    }
    autoRefresh();
  }

  async function toggleCamera() {
    await run(async () => {
      try {
        if (camera) await sendLut();
        await invoke("show_camera", { visible: camera, look, device: cameraDevice });
      } finally {
        camera = await invoke<boolean>("camera_visible");
      }
    });
    refreshVisibleDevices();
    autoRefresh();
  }

  /** Va antes que el estilo: la cámara lo pide cuando se entera del cambio. */
  async function sendLut() {
    const lut = look.filter === "custom" && loadLut();
    if (lut) await invoke("set_camera_lut", packLut(lut));
  }

  let changingLook = false;
  let changeLookAgain = false;

  /** De a un cambio por vez, y el último gana: dos juntos podrían aplicarse en otro orden. */
  async function changeLook() {
    saveLook(look);
    changeLookAgain = true;
    if (changingLook) return;
    changingLook = true;
    try {
      while (changeLookAgain) {
        changeLookAgain = false;
        await sendLut();
        await invoke("set_camera_look", { look });
      }
    } catch (e) {
      error = String(e);
    } finally {
      changingLook = false;
    }
  }

  async function loadShortcut() {
    const all = await invoke<{ id: string; keys: string; available: boolean }[]>("shortcuts");
    shortcut = all.find(({ id }) => id === "capture_zone");
  }

  /** Lo que se pidió con un atajo global. La ventana puede estar oculta. */
  async function runShortcut(action: string, source: ["monitor" | "window", number] | null) {
    // Uno viejo no tiene que traer la ventana al frente.
    error = "";
    if (action === "camera") {
      camera = !camera;
      await toggleCamera();
    } else if (action === "filter" || action === "shape" || action === "size") {
      // Un LUT propio entra en la rueda solo si hay uno cargado.
      const values = Object.keys(options[action]).filter((v) => v !== "custom" || loadLut());
      const next = values[(values.indexOf(look[action]) + 1) % values.length];
      look = { ...look, [action]: next } as Look;
      await changeLook();
    } else if (action === "microphone" || action === "system") {
      // Vale también mientras se graba o se guarda: es para la próxima.
      audio[action] = !audio[action];
    } else if (busy) {
      // Dos pulsaciones seguidas no son dos grabaciones.
      return;
    } else if (action === "record_zone") {
      await run(() => invoke("record_zone", { audio }));
      await updateRecorded();
    } else if (action === "record" && source) {
      const [type, id] = source;
      await run(async () => {
        await invoke("start_recording", { source: { type, id }, audio });
      });
      await updateRecorded();
    }
    // Con la ventana oculta, un error no lo vería nadie.
    if (error) await invoke("open_main");
  }

  // El resultado llega con el evento `recording-finished`.
  function stopRecording() {
    stopping = true;
    invoke("stop_recording");
  }

  async function updateRecorded() {
    const { status, elapsed } = await invoke<{
      status: "idle" | "recording" | "paused";
      elapsed: number;
    }>("recording_progress");
    recorded = status === "idle" ? undefined : Math.floor(elapsed / 1000);
    paused = status === "paused";
  }

  const clock = (seconds: number) =>
    `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;

  onMount(() => {
    // Primero se sabe si se está grabando: en ese caso no se piden miniaturas.
    updateRecorded().finally(refresh);
    invoke<boolean>("camera_visible").then((visible) => (camera = visible));
    const timer = setInterval(() => {
      if (recording) updateRecorded();
    }, 1000);
    refreshVisibleDevices();
    const devicesTimer = setInterval(() => {
      if (!document.hidden) refreshVisibleDevices();
    }, 2000);
    loadShortcut();
    const listeners = [
      getCurrentWindow().onFocusChanged(({ payload: focused }) => {
        if (!focused) return;
        autoRefresh();
        refreshVisibleDevices();
      }),
      // Capturas que empezaron desde el atajo o el ícono de la barra.
      listen<{ Ok: string | null } | { Err: string }>("zone-result", async ({ payload }) => {
        await run(async () => {
          if ("Err" in payload) throw payload.Err;
          await showCapture(payload.Ok);
        });
        if (!document.hidden) autoRefresh();
      }),
      listen("camera-closed", () => (camera = false)),
      listen<string>("camera-problem", ({ payload }) => (error = payload)),
      listen("recording-changed", updateRecorded),
      listen("shortcuts-changed", loadShortcut),
      listen<{ action: string; source: ["monitor" | "window", number] | null }>(
        "shortcut",
        ({ payload }) => runShortcut(payload.action, payload.source),
      ),
      listen<{ Ok: string } | { Err: string }>("recording-finished", ({ payload }) => {
        // Con un atajo pudo empezar otra mientras esta se guardaba.
        updateRecorded();
        stopping = false;
        message = "Ok" in payload ? payload.Ok : "";
        captured = false;
        saved = "Ok" in payload;
        error = "Err" in payload ? payload.Err : "";
        if (!document.hidden) autoRefresh();
      }),
    ];
    return () => {
      clearInterval(timer);
      clearInterval(devicesTimer);
      for (const pending of listeners) pending.then((stop) => stop());
      for (const key of Object.keys(thumbnails)) setThumbnail(key);
    };
  });

  function shortcutHere(e: KeyboardEvent) {
    // En Preferencias, las teclas son de Preferencias.
    if (document.querySelector("dialog[open]")) return;
    const command = e.metaKey || e.ctrlKey;
    const target = e.target as HTMLElement;
    if (command && e.code === "Digit1") mode = "capture";
    else if (command && e.code === "Digit2") mode = "record";
    else if (command && e.key === ",") settings.open();
    else if (command || e.altKey || e.shiftKey) return;
    else if (e.key.startsWith("Arrow") && target === document.body) {
      // Desde ahí, las flechas ya recorren las tarjetas.
      document.querySelector<HTMLElement>('input[name="source"]:checked')?.focus();
    } else if (e.key === "Enter" && !target.matches("button, select, [role=switch]")) {
      confirmButton?.click();
    } else return;
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={shortcutHere} />

<!-- Con `tabindex`, Tab llega a los controles aunque en macOS esté apagada la navegación con teclado. -->

{#snippet modeOption(value: typeof mode, label: string)}
  <label>
    <input type="radio" name="mode" {value} bind:group={mode} tabindex="0" />
    <Icon name={value} />{label}
  </label>
{/snippet}

{#snippet switchFace(icon: IconName, label: string)}
  <Icon name={icon} /><span>{label}</span><span class="track"></span>
{/snippet}

{#snippet deviceSelect(
  label: string,
  usual: string,
  devices: Device[],
  chosen: Device | null,
  pick: (device: Device | null) => void,
)}
  <select
    aria-label={label}
    title={devices.find(({ id }) => id === chosen?.id)?.name}
    value={chosen?.id ?? ""}
    onchange={(e) => {
      const { value: id, text: name } = e.currentTarget.selectedOptions[0];
      pick(id ? { id, name } : null);
    }}
    disabled={busy || recording}
    tabindex="0"
  >
    <option value="">{usual}</option>
    {#each devices as { id, name } (id)}
      <option value={id}>{name}</option>
    {/each}
  </select>
{/snippet}

{#snippet card(key: string, icon: IconName, title: string, detail: string)}
  <label class="card" title="{title} — {detail}">
    <input type="radio" name="source" value={key} bind:group={picked} tabindex="0" />
    <span class="picture">
      {#if thumbnails[key]}
        <img src={thumbnails[key]} alt="" />
      {:else}
        <Icon name={icon} size={36} />
      {/if}
    </span>
    <span class="name">{title}</span>
    <span class="name muted">{detail}</span>
  </label>
{/snippet}

<main>
  <div class="top">
    {#if recorded !== undefined}
      <section class="recording" aria-label="Grabación en curso">
        <p role="status"><span class={["dot", { paused }]}></span>{paused ? "En pausa" : "Grabando"}</p>
        <span class="clock">{clock(recorded)}</span>
        <div class="actions">
          <button
            bind:this={pauseButton}
            disabled={stopping}
            onclick={() => invoke("toggle_pause")}
            tabindex="0"
          >
            <Icon name={paused ? "resume" : "pause"} />{paused ? "Reanudar" : "Pausar"}
          </button>
          <button class="primary" disabled={stopping} onclick={stopRecording} tabindex="0">
            <Icon name="stop" />{stopping ? "Guardando…" : "Detener grabación"}
          </button>
        </div>
      </section>
    {/if}
    <div role="alert">
      {#if error}<p class="notice error">{error}</p>{/if}
      {#if listError}<p class="notice error">{listError}</p>{/if}
    </div>
    <div role="status">
      {#if message}
        <div class="notice">
          <p>{message}</p>
          {#if captured}<button onclick={editCapture} tabindex="0">Editar</button>{/if}
          {#if saved}<button onclick={openGallery} tabindex="0">Ver</button>{/if}
        </div>
      {/if}
    </div>
  </div>

  <div class="middle">
    <div class="controls">
      <div class="title">
        <h1>Boopcap<span class="cursor" aria-hidden="true">_</span></h1>
        <div>
          <button title="Galería" aria-label="Galería" onclick={openGallery} tabindex="0">
            <Icon name="gallery" />
          </button>
          <button
            title="Preferencias"
            aria-label="Preferencias"
            onclick={() => settings.open()}
            tabindex="0"
          >
            <Icon name="settings" />
          </button>
        </div>
      </div>
      <div class="modes" role="radiogroup" aria-label="Qué hacer">
        {@render modeOption("capture", "Capturar")}
        {@render modeOption("record", "Grabar")}
      </div>
      {#if mode === "record"}
        <div>
          <fieldset disabled={busy || recording} aria-label="Sonido de las grabaciones">
            <label class="switch">
              <input type="checkbox" role="switch" bind:checked={audio.microphone} tabindex="0" />
              {@render switchFace("microphone", "Micrófono")}
            </label>
            {#if audio.microphone}
              {@render deviceSelect(
                "Qué micrófono usar",
                "El del sistema",
                microphoneChoices,
                audio.device,
                pickMicrophone,
              )}
            {/if}
            <label class="switch">
              <input type="checkbox" role="switch" bind:checked={audio.system} tabindex="0" />
              {@render switchFace("system", "Audio del sistema")}
            </label>
          </fieldset>
          <label class="switch">
            <input
              type="checkbox"
              role="switch"
              bind:checked={camera}
              disabled={busy}
              onchange={toggleCamera}
              tabindex="0"
            />
            {@render switchFace("camera", "Cámara")}
          </label>
          {#if camera}
            {@render deviceSelect(
              "Qué cámara usar",
              "La del sistema",
              cameraChoices,
              cameraDevice,
              pickCamera,
            )}
            <CameraLook bind:look onchange={changeLook} />
            <p class="muted help">
              {#if source?.type === "window"}
                La cámara no sale al grabar una ventana.
              {:else}
                Arrastrala a donde quieras. Si queda afuera de lo que grabás, entra sola al empezar.
                No sale al grabar una ventana.
              {/if}
            </p>
          {/if}
        </div>
      {:else}
        <div>
          <label class="switch">
            <input
              type="checkbox"
              role="switch"
              bind:checked={openEditor}
              onchange={() => localStorage.setItem("open-editor", String(openEditor))}
              tabindex="0"
            />
            {@render switchFace("edit", "Abrir en el editor")}
          </label>
          <p class="muted help">La captura se copia al portapapeles y se guarda en tu carpeta.</p>
        </div>
      {/if}
    </div>

    <div class="sources">
      <header>
        <h2 id="screens">Pantallas y zona.</h2>
        <button disabled={busy} onclick={refreshByHand} tabindex="0">Actualizar</button>
      </header>
      <div class="group" role="radiogroup" aria-label="Pantalla, zona o ventana">
        <div class="cards" role="group" aria-labelledby="screens">
          {#each monitors as { key, title, detail } (key)}
            {@render card(key, "monitor", title, detail)}
          {/each}
          {@render card(
            ZONE,
            "zone",
            "Elegir zona",
            mode === "capture" && shortcut?.available && shortcut.keys ? shortcut.keys : "La marcás al empezar",
          )}
        </div>
        {#if shortcut && !shortcut.available}
          <p class="error">
            El atajo {shortcut.keys} no está disponible: puede que lo esté usando otra aplicación.
            Podés capturar desde esta ventana o desde el ícono de Boopcap en la barra.
          </p>
        {/if}
        <h2 id="windows">Ventanas.</h2>
        <div class="cards" role="group" aria-labelledby="windows">
          {#each windows as { key, title, detail } (key)}
            {@render card(key, "window", title, detail)}
          {:else}
            {#if listed}<p class="muted">No hay ventanas para capturar.</p>{/if}
          {/each}
        </div>
      </div>
    </div>
  </div>

  <div class="confirm">
    <p class="muted picked" title={source && `${source.title} — ${source.detail}`}>
      {#if source}
        {source.title} — {source.detail}
      {:else if target}
        Marcás el área en la pantalla al empezar.
      {:else}
        Elegí una pantalla, una zona o una ventana.
      {/if}
    </p>
    <button
      class="primary"
      bind:this={confirmButton}
      disabled={busy || !target || (mode === "record" && recording)}
      onclick={confirm}
      tabindex="0"
    >
      <Icon name={mode} />{mode === "record" ? "Grabar" : "Capturar"}
      {target}
    </button>
  </div>
</main>

<Settings bind:this={settings} />

<style>
  main {
    display: grid;
    grid-template:
      "controls top" auto
      "controls sources" minmax(0, 1fr)
      "confirm sources" auto / 264px minmax(0, 1fr);
    height: 100vh;
  }

  .top {
    grid-area: top;
    max-height: 45vh;
    overflow-y: auto;
  }

  .middle {
    display: contents;
  }

  .controls {
    display: flex;
    flex-direction: column;
    grid-area: controls;
    gap: 24px;
    padding: 24px;
    overflow-y: auto;
    background: var(--background-2);
  }

  .sources {
    grid-area: sources;
    padding: 24px;
    overflow-y: auto;
  }

  .confirm {
    display: grid;
    grid-area: confirm;
    gap: 12px;
    padding: 16px 24px 24px;
    background: var(--background-2);
  }

  .muted {
    color: var(--text-2);
  }

  .error {
    color: var(--video-signal-problem);
  }

  .cursor {
    color: var(--accent-spark);
    font-family: var(--font-mono);
    font-weight: 400;
    animation: blink 1s steps(1) infinite;
  }

  .title {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .title button {
    min-height: 32px;
    padding: 5px;
    border-color: transparent;
    color: var(--text-2);
  }

  @keyframes blink {
    50% {
      opacity: 0;
    }
  }

  .notice {
    margin: 16px 24px 0;
    padding: 12px 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius-small);
    background: var(--background-2);
  }

  div.notice {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }

  .notice.error {
    border-color: var(--video-signal-problem);
  }

  .recording {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px 16px;
    margin: 16px 24px 0;
    padding: 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius-main);
    background: var(--background-2);
  }

  .dot {
    display: inline-block;
    width: 12px;
    height: 12px;
    margin-right: 8px;
    border-radius: var(--radius-round);
    background: var(--video-signal-problem);
    animation: blink 1s steps(1) infinite;
  }

  .dot.paused {
    border-radius: 2px;
    background: var(--accent-spark);
    animation: none;
  }

  .clock {
    font: 32px/1 var(--font-mono);
    font-variant-numeric: tabular-nums;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    margin-left: auto;
  }

  label {
    position: relative;
    cursor: pointer;
    transition: var(--hover);
  }

  label:has(:disabled) {
    opacity: 0.5;
    cursor: default;
  }

  /* Cubre toda la etiqueta y no se ve: el estado lo muestra lo que tiene al lado. */
  input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    cursor: inherit;
  }

  .modes {
    display: flex;
    padding: 4px;
    border-radius: var(--radius-small);
    background: var(--background);
  }

  .modes label {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: 40px;
    border-radius: var(--radius-small);
    color: var(--text-2);
    font-weight: 500;
  }

  .modes label:has(:checked) {
    background: var(--background-3);
    box-shadow: inset 0 0 0 1px var(--video-accent);
    color: var(--text);
  }

  .switch {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 44px;
    padding: 0 8px;
    border-radius: var(--radius-small);
  }

  .track {
    position: relative;
    width: 36px;
    height: 20px;
    margin-left: auto;
    border: 1px solid var(--text-2);
    border-radius: var(--radius-round);
    transition: var(--hover);
  }

  .track::after {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 12px;
    height: 12px;
    border-radius: var(--radius-round);
    background: var(--text-2);
    content: "";
    transition: var(--hover);
  }

  .switch :checked ~ .track {
    border-color: var(--video-accent);
    background: var(--brand-500);
  }

  .switch :checked ~ .track::after {
    left: 19px;
    background: var(--text);
  }

  select {
    width: calc(100% - 16px);
    min-height: 40px;
    margin: 0 8px 8px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-small);
    background: var(--background);
    color: var(--text);
    font: 400 13px var(--font-primary);
    text-overflow: ellipsis;
  }

  select:focus-visible {
    outline: 2px solid var(--text);
    outline-offset: 2px;
  }

  select:disabled {
    opacity: 0.5;
  }

  .help {
    padding: 8px 8px 0;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 16px;
  }

  .group {
    display: grid;
    gap: 16px;
  }

  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
    gap: 16px;
  }

  .card {
    display: grid;
    min-width: 0;
    padding: 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius-main);
  }

  .card:has(:checked) {
    border-color: var(--video-accent);
    background: var(--background-3);
    box-shadow: var(--glow-md);
  }

  .picture {
    display: grid;
    height: 112px;
    margin-bottom: 8px;
    overflow: hidden;
    place-items: center;
    border: 1px solid var(--border);
    border-radius: var(--radius-small);
    background: var(--background-2);
  }

  img {
    width: 100%;
    height: 110px;
    object-fit: contain;
  }

  .name {
    padding: 0 4px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .picked {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }

  @media (hover: hover) {
    label:not(:has(:disabled)):hover {
      background: var(--background-3);
      color: var(--text);
    }
  }

  @media (max-width: 760px) {
    main {
      grid-template: "top" auto "middle" minmax(0, 1fr) "confirm" auto / minmax(0, 1fr);
    }

    .middle {
      display: block;
      grid-area: middle;
      overflow-y: auto;
    }

    .controls,
    .sources {
      overflow: visible;
    }

    .top:has(section, p) {
      padding-bottom: 16px;
    }
  }
</style>

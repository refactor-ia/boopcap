<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { colors, options } from "./look";
  import ShortcutList from "./ShortcutList.svelte";

  type Kind = "image" | "video";

  let dialog: HTMLDialogElement;
  let folders = $state<Record<Kind, string>>({ image: "", video: "" });
  let custom = $state<Record<Kind, boolean>>({ image: false, video: false });
  let name = $state("");
  let preview = $state("");
  let barColor = $state("");
  let error = $state("");
  let shown = $state(false);

  const kinds: [Kind, string][] = [
    ["image", "Capturas"],
    ["video", "Grabaciones"],
  ];
  const parts = ["{app}", "{título}", "{fecha}", "{hora}", "{año}", "{mes}", "{día}"];
  const barColors: [string, string][] = [
    ["", "Según el estado"],
    ...Object.entries(options.color),
  ];

  async function attempt(action: () => Promise<unknown>) {
    try {
      await action();
    } catch (e) {
      const message = String(e);
      error = message.charAt(0).toUpperCase() + message.slice(1);
    }
  }

  async function load() {
    const settings = await invoke<{
      imageDir: string | null;
      videoDir: string | null;
      name: string;
      barColor: string;
    }>("settings");
    name = settings.name;
    barColor = settings.barColor;
    custom = { image: !!settings.imageDir, video: !!settings.videoDir };
    // Lo elegido se muestra aunque ya no exista: si no, no se sabría qué cambiar.
    folders = { image: settings.imageDir ?? "", video: settings.videoDir ?? "" };
    await showPreview();
    for (const [kind] of kinds) {
      await attempt(async () => (folders[kind] = await invoke<string>("current_folder", { kind })));
    }
  }

  export function open() {
    error = "";
    dialog.showModal();
    shown = true;
    attempt(load);
  }

  async function showPreview() {
    preview = await invoke<string>("preview_file_name", { name });
  }

  const changeFolder = (command: string, kind: Kind) =>
    attempt(async () => {
      error = "";
      await invoke(command, { kind });
      await load();
    });

  const saveName = () => attempt(() => invoke("set_file_name", { name }));

  function addPart(part: string) {
    name = `${name.trimEnd()} ${part}`.trimStart();
    showPreview();
    saveName();
  }
</script>

<dialog bind:this={dialog} aria-labelledby="settings-title" onclose={() => (shown = false)}>
  <div>
    <header>
      <h2 id="settings-title">Preferencias.</h2>
      <button onclick={() => dialog.close()} tabindex="0">Listo</button>
    </header>
    <div role="alert">{#if error}<p class="error">{error}</p>{/if}</div>
  </div>

  <section aria-labelledby="settings-folders">
    <h3 id="settings-folders">Dónde se guarda</h3>
    {#each kinds as [kind, label] (kind)}
      <div class="folder">
        <p>{label}<span class="muted" title={folders[kind]}>{folders[kind]}</span></p>
        {#if custom[kind]}
          <button onclick={() => changeFolder("reset_folder", kind)} tabindex="0">
            La de siempre
          </button>
        {/if}
        <button
          aria-label="Elegir la carpeta de {label.toLowerCase()}"
          onclick={() => changeFolder("choose_folder", kind)}
          tabindex="0">Elegir</button
        >
      </div>
    {/each}
  </section>

  <section>
    <h3><label for="settings-name">Nombre de los archivos</label></h3>
    <input
      id="settings-name"
      type="text"
      spellcheck="false"
      bind:value={name}
      oninput={showPreview}
      onchange={saveName}
      aria-describedby="settings-preview"
      tabindex="0"
    />
    <div class="parts" role="group" aria-label="Agregar al nombre">
      {#each parts as part (part)}
        <button onclick={() => addPart(part)} tabindex="0">{part}</button>
      {/each}
    </div>
    <p id="settings-preview" class="muted">Queda así: {preview}</p>
  </section>

  <fieldset>
    <legend>Brillo de la barra al grabar</legend>
    <div class="colors">
      {#each barColors as [value, label] (value)}
        <label title={label}>
          <input
            type="radio"
            name="bar-color"
            {value}
            aria-label={label}
            bind:group={barColor}
            onchange={() => attempt(() => invoke("set_bar_color", { color: barColor }))}
            tabindex="0"
          />
          <span style:background={colors[value as keyof typeof colors]} class={{ state: !value }}
          ></span>
        </label>
      {/each}
    </div>
  </fieldset>

  <section aria-labelledby="settings-shortcuts">
    <h3 id="settings-shortcuts">Atajos, desde cualquier app</h3>
    <p class="muted">
      Hacé clic en uno y apretá la combinación nueva. También sirven para un Stream Deck.
    </p>
    {#if shown}<ShortcutList />{/if}
  </section>
</dialog>

<style>
  dialog {
    width: min(560px, calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    padding: 24px;
    border: 1px solid var(--border);
    border-radius: var(--radius-main);
    background: var(--background-2);
    color: var(--text);
    overflow-y: auto;
  }

  dialog[open] {
    display: grid;
    gap: 24px;
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 60%);
  }

  header,
  .folder {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  header {
    justify-content: space-between;
  }

  section {
    display: grid;
    gap: 12px;
  }

  h3,
  legend {
    margin: 0;
    padding: 0;
    font-size: 14px;
    font-weight: 500;
  }

  .folder p {
    display: grid;
    flex: 1;
    min-width: 0;
  }

  .folder span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  button {
    min-height: 36px;
    padding: 4px 12px;
    font-size: 14px;
    white-space: nowrap;
  }

  input[type="text"] {
    min-height: 44px;
    padding: 8px 12px;
    border: 1px solid var(--text-2);
    border-radius: var(--radius-small);
    background: var(--background);
    color: var(--text);
    font: 400 16px var(--font-primary);
  }

  input[type="text"]:focus-visible {
    outline: 2px solid var(--text);
    outline-offset: 2px;
  }

  .parts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .colors {
    display: flex;
    gap: 12px;
    margin-top: 12px;
  }

  .colors label {
    position: relative;
    width: 32px;
    height: 32px;
    border-radius: 50%;
  }

  .colors input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }

  .colors span {
    display: block;
    height: 100%;
    border-radius: 50%;
  }

  .colors .state {
    background: conic-gradient(
      var(--video-signal-problem) 0 33%,
      var(--accent-spark) 33% 66%,
      var(--video-accent) 66%
    );
  }

  .colors label:has(:checked) {
    box-shadow:
      0 0 0 2px var(--background-2),
      0 0 0 4px var(--text);
  }

  .muted {
    color: var(--text-2);
  }

  .error {
    margin-top: 12px;
    color: var(--video-signal-problem);
  }
</style>

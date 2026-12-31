<script lang="ts">
  import { convertFileSrc, invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import "../../app.css";
  import Icon from "$lib/Icon.svelte";

  type Kind = "video" | "image";
  type Item = { kind: Kind; name: string; modified: number; size: number; path: string | null };

  const kinds: [Kind, string][] = [
    ["video", "Grabaciones"],
    ["image", "Capturas"],
  ];
  const empty = {
    video: "Todavía no hay grabaciones. Cuando grabes, van a aparecer acá.",
    image: "Todavía no hay capturas. Cuando captures, van a aparecer acá.",
  };
  /** Se muestran de a tandas: abrir cientos de videos juntos trabaría la ventana. */
  const PAGE = 24;

  let kind = $state<Kind>("video");
  let items = $state.raw<Item[]>([]);
  let limit = $state(PAGE);
  let loaded = $state(false);
  let error = $state("");
  let playing = $state.raw<Item>();
  // Aparte: el aviso de la página queda detrás del video.
  let unplayable = $state(false);
  let player: HTMLDialogElement;
  // Por nombre y fecha: si un archivo cambia, su miniatura también.
  let thumbnails = $state<Record<string, string>>({});

  const keyOf = ({ name, modified }: Item) => `${modified} ${name}`;
  const shown = $derived(items.slice(0, limit));

  async function attempt(action: () => Promise<unknown>) {
    error = "";
    try {
      await action();
    } catch (e) {
      const message = String(e);
      error = message.charAt(0).toUpperCase() + message.slice(1);
    }
  }

  const load = () =>
    attempt(async () => {
      const wanted = kind;
      const found = await invoke<Item[]>("gallery_items", { kind: wanted });
      // Mientras se leía la carpeta pudo cambiar de pestaña.
      if (kind !== wanted) return;
      items = found;
      loaded = true;
      loadThumbnails();
    });

  let loading = false;

  /** De a una, y siempre la primera que falta de las que se ven. */
  async function loadThumbnails() {
    if (loading) return;
    loading = true;
    const failed = new Set<string>();
    const next = () =>
      shown.find((i) => i.kind === "image" && !thumbnails[keyOf(i)] && !failed.has(keyOf(i)));
    for (let item = next(); item; item = next()) {
      try {
        const png = await invoke<ArrayBuffer>("gallery_thumbnail", { name: item.name });
        thumbnails[keyOf(item)] = URL.createObjectURL(new Blob([png], { type: "image/png" }));
      } catch {
        // Queda el ícono.
        failed.add(keyOf(item));
      }
    }
    loading = false;
  }

  function choose(next: Kind) {
    kind = next;
    items = [];
    loaded = false;
    limit = PAGE;
    load();
  }

  function open(item: Item) {
    if (item.kind === "image") {
      attempt(() => invoke("edit_from_gallery", { name: item.name }));
      return;
    }
    playing = item;
    unplayable = false;
    error = "";
    player.showModal();
  }

  function closed() {
    playing = undefined;
    // Con un video abierto no se recarga: mientras tanto pudo haber otra grabación.
    load();
  }

  /** Las flechas recorren la grilla; Enter y Espacio abren, como en cualquier botón. */
  function browse(e: KeyboardEvent) {
    const steps: Record<string, [number, number]> = {
      ArrowLeft: [-1, 0],
      ArrowRight: [1, 0],
      ArrowUp: [0, -1],
      ArrowDown: [0, 1],
    };
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (playing || !Object.hasOwn(steps, e.code) || e.target instanceof HTMLInputElement) return;
    const cards = [...document.querySelectorAll<HTMLElement>("button.open")];
    if (cards.length === 0) return;
    const at = cards.indexOf(document.activeElement as HTMLElement);
    const top = cards[0].getBoundingClientRect().top;
    const columns = cards.filter((card) => card.getBoundingClientRect().top === top).length;
    const [x, y] = steps[e.code];
    let next = at < 0 ? 0 : at + x + y * columns;
    // La última fila puede estar incompleta.
    const rowOf = (index: number) => Math.floor(index / columns);
    if (y > 0 && next >= cards.length && rowOf(at) < rowOf(cards.length - 1)) next = cards.length - 1;
    cards[next]?.focus();
    e.preventDefault();
  }

  const reveal = ({ kind, name }: Item) =>
    attempt(() => invoke("reveal_from_gallery", { kind, name }));

  const date = new Intl.DateTimeFormat("es", { dateStyle: "medium", timeStyle: "short" });
  const megabytes = (size: number) =>
    `${(size / 1e6).toLocaleString("es", { maximumFractionDigits: 1 })} MB`;

  onMount(() => {
    load();
    return () => Object.values(thumbnails).forEach((url) => URL.revokeObjectURL(url));
  });
</script>

<!-- Al volver a la ventana puede haber algo nuevo. -->
<svelte:window onfocus={() => !playing && load()} onkeydown={browse} />

<main>
  <header>
    <h1>Galería.</h1>
    <div class="kinds" role="radiogroup" aria-label="Qué ver">
      {#each kinds as [value, label] (value)}
        <label>
          <input
            type="radio"
            name="kind"
            {value}
            checked={kind === value}
            onchange={() => choose(value)}
            tabindex="0"
          />{label}
        </label>
      {/each}
    </div>
  </header>
  <div role="alert">{#if error}<p class="error">{error}</p>{/if}</div>

  <ul>
    {#each shown as item (keyOf(item))}
      <li>
        <button
          class="open"
          aria-label="{item.kind === 'video' ? 'Reproducir' : 'Editar'} {item.name}"
          title={item.name}
          onclick={() => open(item)}
          tabindex="0"
        >
          {#if item.path}
            <!-- `#t` muestra un cuadro del comienzo en vez de una pantalla negra. -->
            <video
              src="{convertFileSrc(item.path)}#t=0.5"
              preload="metadata"
              muted
              playsinline
              tabindex="-1"
            ></video>
            <span class="play"><Icon name="resume" size={24} /></span>
          {:else if thumbnails[keyOf(item)]}
            <img src={thumbnails[keyOf(item)]} alt="" />
          {:else}
            <Icon name="capture" size={36} />
          {/if}
        </button>
        <div class="about">
          <p title={item.name}>{item.name.replace(/\.[^.]+$/, "")}</p>
          <p class="muted">{date.format(item.modified)} · {megabytes(item.size)}</p>
          <button onclick={() => reveal(item)} aria-label="Ver {item.name} en su carpeta" tabindex="0">
            Ver en la carpeta
          </button>
        </div>
      </li>
    {/each}
  </ul>
  {#if loaded && items.length === 0}<p class="muted">{empty[kind]}</p>{/if}
  {#if items.length > limit}
    <button
      class="more"
      onclick={() => {
        limit += PAGE;
        loadThumbnails();
      }}
      tabindex="0">Mostrar más</button
    >
  {/if}
</main>

<!-- Al cerrar se quita el video, así deja de sonar y suelta el archivo. -->
<dialog bind:this={player} aria-label={playing?.name} onclose={closed}>
  {#if playing?.path}
    <header>
      <h2>{playing.name}</h2>
      <button onclick={() => playing && reveal(playing)} tabindex="0">Ver en la carpeta</button>
      <button onclick={() => player.close()} tabindex="0">Cerrar</button>
    </header>
    <div role="alert">
      {#if error}<p class="error">{error}</p>{/if}
      {#if unplayable}<p class="error">No se pudo reproducir este video. Probá abrirlo desde su carpeta.</p>{/if}
    </div>
    <!-- svelte-ignore a11y_media_has_caption, a11y_autoplay, a11y_autofocus: todavía no se transcribe, y la persona acaba de pedir verlo -->
    <video
      src={convertFileSrc(playing.path)}
      controls
      autofocus
      autoplay
      onerror={() => (unplayable = true)}
    ></video>
  {/if}
</dialog>

<style>
  main {
    display: grid;
    gap: 24px;
    align-content: start;
    height: 100vh;
    padding: 24px;
    overflow-y: auto;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .kinds {
    display: flex;
    padding: 4px;
    border-radius: var(--radius-small);
    background: var(--background-2);
  }

  .kinds label {
    position: relative;
    display: grid;
    place-items: center;
    min-height: 40px;
    padding: 0 16px;
    border-radius: var(--radius-small);
    color: var(--text-2);
    font-weight: 500;
  }

  .kinds label:has(:checked) {
    background: var(--background-3);
    box-shadow: inset 0 0 0 1px var(--video-accent);
    color: var(--text);
  }

  .kinds input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 260px), 1fr));
    gap: 16px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    min-width: 0;
    padding: 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius-main);
    background: var(--background);
  }

  .open {
    position: relative;
    display: grid;
    place-items: center;
    width: 100%;
    aspect-ratio: 16 / 10;
    padding: 0;
    border-color: var(--border);
    background: var(--background-2);
    overflow: hidden;
  }

  .open:enabled:hover {
    background: var(--background-2);
    color: var(--text);
  }

  .open video,
  .open img {
    width: 100%;
    height: 100%;
    min-height: 0;
    object-fit: contain;
    pointer-events: none;
  }

  .play {
    position: absolute;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: 50%;
    background: rgb(11 7 20 / 75%);
  }

  .about {
    display: grid;
    gap: 4px;
    padding: 8px 4px 0;
  }

  .about p,
  h2 {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .about button,
  dialog button {
    min-height: 32px;
    margin-top: 4px;
    padding: 4px 12px;
    font-size: 13px;
  }

  .more {
    justify-self: center;
  }

  dialog {
    width: min(1200px, calc(100vw - 32px));
    max-width: none;
    max-height: calc(100vh - 32px);
    padding: 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius-main);
    background: var(--background-2);
    color: var(--text);
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 70%);
  }

  dialog header {
    flex-wrap: nowrap;
    margin-bottom: 12px;
  }

  dialog h2 {
    flex: 1;
    min-width: 0;
    line-height: 1.4;
  }

  dialog button {
    margin: 0;
    white-space: nowrap;
  }

  dialog video {
    display: block;
    width: 100%;
    max-height: calc(100vh - 130px);
    border-radius: var(--radius-small);
    background: #000;
  }

  .muted {
    color: var(--text-2);
  }

  .error {
    color: var(--video-signal-problem);
  }
</style>

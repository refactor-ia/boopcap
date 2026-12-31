<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import "../../app.css";
  import { draw, fills, loadBackdrop, ratios, saveBackdrop } from "$lib/backdrop";

  let canvas = $state<HTMLCanvasElement>();
  let image = $state.raw<ImageBitmap>();
  let backdrop = $state(loadBackdrop());
  let message = $state("");
  let error = $state("");
  let saving = $state(false);

  const sliders = [
    ["padding", "Margen"],
    ["radius", "Esquinas"],
    ["shadow", "Sombra"],
  ] as const;

  const swatch = (stops: string[]) =>
    `linear-gradient(135deg, ${stops[0]}, ${stops[stops.length - 1]})`;

  $effect(() => {
    if (!canvas || !image) return;
    draw(canvas, image, backdrop);
    saveBackdrop(backdrop);
    // El aviso era de otra versión de la imagen.
    message = "";
  });

  async function save() {
    if (!canvas) return;
    saving = true;
    error = "";
    try {
      const png = await new Promise<Blob | null>((done) => canvas!.toBlob(done, "image/png"));
      if (!png) throw "La imagen es demasiado grande para guardarla.";
      message = await invoke<string>("save_edited", await png.arrayBuffer());
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }

  onMount(async () => {
    try {
      const png = await invoke<ArrayBuffer>("editor_image");
      image = await createImageBitmap(new Blob([png], { type: "image/png" }));
    } catch (e) {
      error = String(e);
    }
  });
</script>

<!-- `tabindex`: para que Tab llegue también en macOS, igual que en la ventana principal. -->
<main>
  <div class="stage">
    <canvas bind:this={canvas} hidden={!image} aria-label="Vista del resultado"></canvas>
  </div>

  <div class="panel">
    <h1>Fondo.</h1>
    <fieldset class="fills" disabled={saving} aria-label="Fondo">
      {#each Object.entries(fills) as [value, { label, stops }] (value)}
        <label title={label}>
          <input
            type="radio"
            name="fill"
            {value}
            aria-label={label}
            bind:group={backdrop.fill}
            tabindex="0"
          />
          <span
            class={{ none: stops.length === 0 }}
            style:background={stops.length ? swatch(stops) : null}
          ></span>
        </label>
      {/each}
    </fieldset>
    <fieldset class="details" disabled={saving || backdrop.fill === "none"}>
      {#each sliders as [name, label] (name)}
        <label class="slider">
          {label}
          <input type="range" min="0" max="100" bind:value={backdrop[name]} tabindex="0" />
        </label>
      {/each}
      <div class="ratios" role="radiogroup" aria-label="Proporción">
        {#each Object.entries(ratios) as [value, { label }] (value)}
          <label>
            <input
              type="radio"
              name="ratio"
              {value}
              bind:group={backdrop.ratio}
              tabindex="0"
            />{label}
          </label>
        {/each}
      </div>
    </fieldset>

    <div class="save">
      <div role="alert">{#if error}<p class="error">{error}</p>{/if}</div>
      <div role="status">{#if message}<p class="muted">{message}</p>{/if}</div>
      <button class="primary" disabled={!image || saving} onclick={save} tabindex="0">
        {saving ? "Guardando…" : "Copiar y guardar"}
      </button>
    </div>
  </div>
</main>

<style>
  main {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 264px;
    height: 100vh;
  }

  .stage {
    display: grid;
    place-items: center;
    min-height: 0;
    padding: 24px;
    overflow: hidden;
  }

  canvas {
    max-width: 100%;
    max-height: calc(100vh - 48px);
    outline: 1px solid var(--border);
  }

  .panel {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 24px;
    overflow-y: auto;
    background: var(--background-2);
  }

  .fills {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 10px;
  }

  .fills label {
    position: relative;
    aspect-ratio: 1;
    border-radius: var(--radius-small);
  }

  .fills span {
    display: block;
    height: 100%;
    border: 1px solid var(--border);
    border-radius: inherit;
  }

  .fills .none {
    background: linear-gradient(
      to top right,
      transparent 47%,
      var(--video-signal-problem) 47% 53%,
      transparent 53%
    );
  }

  .fills label:has(:checked) {
    box-shadow:
      0 0 0 2px var(--background-2),
      0 0 0 4px var(--video-accent);
  }

  input[type="radio"] {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }

  .details {
    display: grid;
    gap: 16px;
  }

  .details:disabled {
    opacity: 0.5;
  }

  .slider {
    display: grid;
    gap: 4px;
    border-radius: var(--radius-small);
  }

  .slider input {
    width: 100%;
    margin: 0;
    accent-color: var(--brand-500);
  }

  .ratios {
    display: flex;
    padding: 4px;
    border-radius: var(--radius-small);
    background: var(--background);
  }

  .ratios label {
    position: relative;
    display: grid;
    flex: 1 auto;
    place-items: center;
    min-height: 32px;
    border-radius: var(--radius-small);
    color: var(--text-2);
    font-size: 13px;
  }

  .ratios label:has(:checked) {
    background: var(--background-3);
    box-shadow: inset 0 0 0 1px var(--video-accent);
    color: var(--text);
  }

  .save {
    display: grid;
    gap: 12px;
    margin-top: auto;
  }

  .muted {
    color: var(--text-2);
  }

  .error {
    color: var(--video-signal-problem);
  }
</style>

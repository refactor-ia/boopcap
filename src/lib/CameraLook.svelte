<script lang="ts">
  import { colors, options, type Look } from "./look";
  import { loadLut, lutName, MAX_FILE_SIZE, parseCube, saveLut } from "./lut";

  let { look = $bindable(), onchange }: { look: Look; onchange: () => void } = $props();

  let hasLut = $state(!!loadLut());
  let name = $state(lutName());
  let error = $state("");
  let file: HTMLInputElement;

  function pickFilter(filter: string) {
    error = "";
    // En Mac un menú no puede abrir el selector de archivos: hace falta un clic en un botón.
    if (filter === "custom" && !hasLut) error = "Primero cargá un archivo .cube con el botón.";
    else pick("filter", filter);
  }

  async function readLut() {
    const chosen = file.files?.[0];
    file.value = "";
    if (!chosen) return;
    error = "";
    try {
      if (chosen.size > MAX_FILE_SIZE) throw "Ese archivo es demasiado grande para ser un LUT.";
      const chosenName = chosen.name.replace(/\.cube$/i, "");
      saveLut(parseCube(await chosen.text()), chosenName);
      name = chosenName;
      hasLut = true;
      pick("filter", "custom");
    } catch (e) {
      error = typeof e === "string" ? e : "No se pudo guardar ese filtro.";
    }
  }

  function pick(key: keyof Look, value: string) {
    look = { ...look, [key]: value };
    onchange();
  }
</script>

<!-- `tabindex`: igual que en la ventana principal, para que Tab llegue también en macOS. -->
{#snippet group(key: "size" | "halo", legend: string)}
  <div class="group" role="radiogroup" aria-label={legend}>
    {#each Object.entries(options[key]) as [value, label] (value)}
      <label>
        <input
          type="radio"
          name={key}
          {value}
          checked={look[key] === value}
          onchange={() => pick(key, value)}
          tabindex="0"
        />
        {label}
      </label>
    {/each}
  </div>
{/snippet}

<div class="look">
  <div class="group" role="radiogroup" aria-label="Forma de la cámara">
    {#each Object.entries(options.shape) as [value, label] (value)}
      <label title={label}>
        <input
          type="radio"
          name="shape"
          {value}
          aria-label={label}
          checked={look.shape === value}
          onchange={() => pick("shape", value)}
          tabindex="0"
        />
        <span class={["shape", value]}></span>
      </label>
    {/each}
  </div>
  {@render group("size", "Tamaño de la cámara")}
  {@render group("halo", "Halo de la cámara")}
  {#if look.halo !== "none"}
    <div class="group" role="radiogroup" aria-label="Color del halo">
      {#each Object.entries(options.color) as [value, label] (value)}
        <label title={label}>
          <input
            type="radio"
            name="color"
            {value}
            aria-label={label}
            checked={look.color === value}
            onchange={() => pick("color", value)}
            tabindex="0"
          />
          <span class="color" style:background={colors[value as Look["color"]]}></span>
        </label>
      {/each}
    </div>
  {/if}
  <div class="filter">
    <select
      aria-label="Filtro de color de la cámara"
      value={look.filter}
      onchange={(e) => {
        pickFilter(e.currentTarget.value);
        // Si se cancela la elección del archivo, sigue el que estaba.
        e.currentTarget.value = look.filter;
      }}
      tabindex="0"
    >
      {#each Object.entries(options.filter) as [value, label] (value)}
        <option {value}>{label}</option>
      {/each}
    </select>
    <button onclick={() => file.click()} tabindex="0" title="Elegir un archivo .cube">
      {hasLut ? "Cambiar LUT" : "Cargar LUT"}
    </button>
    <input bind:this={file} type="file" accept=".cube" hidden onchange={readLut} />
  </div>
  {#if look.filter === "custom" && name}
    <p class="name" title={name}>LUT: {name}</p>
  {/if}
  <div role="alert">{#if error}<p class="error">{error}</p>{/if}</div>
</div>

<style>
  .look {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    padding: 8px 8px 0;
  }

  .group {
    display: flex;
    padding: 4px;
    border-radius: var(--radius-small);
    background: var(--background);
  }

  label {
    position: relative;
    display: grid;
    flex: 1;
    place-items: center;
    min-height: 32px;
    border-radius: var(--radius-small);
    color: var(--text-2);
    font-size: 13px;
    cursor: pointer;
  }

  label:has(:checked) {
    background: var(--background-3);
    box-shadow: inset 0 0 0 1px var(--video-accent);
    color: var(--text);
  }

  label input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }

  .filter {
    display: grid;
    gap: 8px;
  }

  select {
    flex: 1;
    min-width: 0;
    min-height: 40px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-small);
    background: var(--background);
    color: var(--text);
    font: 400 13px var(--font-primary);
  }

  select:focus-visible {
    outline: 2px solid var(--text);
    outline-offset: 2px;
  }

  .filter button {
    min-height: 40px;
    padding: 4px 10px;
    font-size: 13px;
  }

  .name {
    color: var(--text-2);
    font-size: 13px;
  }

  .error {
    color: var(--video-signal-problem);
  }

  .shape {
    width: 16px;
    height: 16px;
    border: 1.5px solid currentColor;
    border-radius: 4px;
  }

  .circle {
    border-radius: 50%;
  }

  .wide {
    width: 22px;
    height: 13px;
  }

  .tall {
    width: 13px;
    height: 22px;
  }

  .color {
    width: 16px;
    height: 16px;
    border-radius: 50%;
  }
</style>

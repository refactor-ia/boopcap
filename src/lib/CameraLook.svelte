<script lang="ts">
  import { colors, options, type Look } from "./look";

  let { look = $bindable(), onchange }: { look: Look; onchange: () => void } = $props();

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
</div>

<style>
  .look {
    display: grid;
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

  input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    cursor: pointer;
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

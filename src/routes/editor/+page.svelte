<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import "../../app.css";
  import { draw, fills, layout, loadBackdrop, ratios, saveBackdrop } from "$lib/backdrop";
  import Icon, { type IconName } from "$lib/Icon.svelte";
  import {
    bounds,
    colors,
    drawMark,
    extend,
    fontSize,
    LINE_HEIGHT,
    move,
    shapes,
    touches,
    unitOf,
    weights,
    type Mark,
    type Point,
    type Shape,
  } from "$lib/marks";

  let canvas = $state<HTMLCanvasElement>();
  // Capa aparte: dibujar no tiene que rehacer el fondo en cada movimiento.
  let layer = $state<HTMLCanvasElement>();
  let shownWidth = $state(0);
  let image = $state.raw<ImageBitmap>();
  let backdrop = $state(loadBackdrop());
  let message = $state("");
  let error = $state("");
  let saving = $state(false);

  let tool = $state<"select" | Shape>("arrow");
  let ink = $state("#ff4d6d");
  let marker = $state("#ffe14d");
  let weight = $state(1);

  let marks = $state.raw<Mark[]>([]);
  // Lo que se está dibujando o moviendo: entra en `marks` al soltar.
  let draft = $state.raw<Mark>();
  let selected = $state<number>();
  let grabbed: Point | undefined;
  // El dedo o el mouse que empezó: los demás no mueven ni terminan el trazo.
  let pointer: number | undefined;
  let past = $state.raw<Mark[][]>([]);
  let future = $state.raw<Mark[][]>([]);
  // Texto que se está escribiendo. `index` es la marca que reemplaza, si ya existía.
  let writing = $state<{ mark: Mark; index?: number }>();

  const writingLines = $derived((writing?.mark.text ?? "").split("\n"));
  const place = $derived(image && layout(image.width, image.height, backdrop));
  const unit = $derived(image ? unitOf(image.width, image.height) : 1);
  const scale = $derived(place ? shownWidth / place.width : 1);
  const current = $derived(
    writing ? writing.mark : selected === undefined ? undefined : marks[selected],
  );
  const usesMarker = $derived((current?.shape ?? tool) === "highlight");
  const color = $derived(current?.color ?? (usesMarker ? marker : ink));
  const shownWeight = $derived(current?.weight ?? weight);
  const outline = $derived.by(() => {
    const mark = grabbed ? (draft ?? current) : current;
    return mark && layer && bounds(layer.getContext("2d")!, mark, unit);
  });

  function change(next: Mark[]) {
    past = [...past, marks];
    future = [];
    marks = next;
    message = "";
  }

  function undo() {
    if (past.length === 0) return;
    future = [marks, ...future];
    marks = past[past.length - 1];
    past = past.slice(0, -1);
    selected = undefined;
    message = "";
  }

  function redo() {
    if (future.length === 0) return;
    past = [...past, marks];
    [marks, ...future] = future;
    selected = undefined;
    message = "";
  }

  const replace = (index: number, mark: Mark) => marks.map((m, i) => (i === index ? mark : m));

  const matches = (mark: Mark, style: Partial<Mark>) =>
    mark.color === (style.color ?? mark.color) && mark.weight === (style.weight ?? mark.weight);

  /** Cambia la marca elegida o el texto que se escribe, y lo que se usa para las próximas. */
  function restyle(style: Partial<Pick<Mark, "color" | "weight">>) {
    if (writing) Object.assign(writing.mark, style);
    else if (selected !== undefined && !matches(marks[selected], style)) {
      change(replace(selected, { ...marks[selected], ...style }));
    }
    if (style.weight !== undefined) weight = style.weight;
    if (style.color && usesMarker) marker = style.color;
    else if (style.color) ink = style.color;
  }

  function remove() {
    if (selected === undefined) return;
    change(marks.filter((_, i) => i !== selected));
    selected = undefined;
  }

  function pointOf(e: PointerEvent): Point {
    const box = layer!.getBoundingClientRect();
    return {
      x: (e.clientX - box.left) / scale - place!.x,
      y: (e.clientY - box.top) / scale - place!.y,
    };
  }

  /** La marca de más arriba en ese punto. */
  function markAt(point: Point, only?: Shape) {
    const context = layer!.getContext("2d")!;
    const index = marks.findLastIndex(
      (mark) => (!only || mark.shape === only) && touches(context, mark, point, unit),
    );
    return index < 0 ? undefined : index;
  }

  function press(e: PointerEvent) {
    if (e.button !== 0 || saving || draft) return;
    // El clic no tiene que sacarle el foco al texto antes de guardarlo.
    e.preventDefault();
    // Sin esto, Cmd+C copiaría un aviso seleccionado antes en vez de la imagen.
    getSelection()?.removeAllRanges();
    if (writing) return finishText();
    const point = pointOf(e);
    if (tool === "text") {
      const index = markAt(point, "text");
      const mark = index === undefined ? undefined : marks[index];
      selected = undefined;
      writing = {
        index,
        // Una copia: lo ya escrito sigue en el historial tal como estaba.
        mark: mark ? { ...mark } : { shape: "text", color: ink, weight, points: [point], text: "" },
      };
      return;
    }
    layer!.setPointerCapture(e.pointerId);
    pointer = e.pointerId;
    if (tool === "select") {
      selected = markAt(point);
      if (selected !== undefined) {
        grabbed = point;
        draft = marks[selected];
      }
      return;
    }
    selected = undefined;
    draft = { shape: tool, color: tool === "highlight" ? marker : ink, weight, points: [point] };
  }

  function drag(e: PointerEvent) {
    if (!draft || e.pointerId !== pointer) return;
    const point = pointOf(e);
    draft =
      grabbed && selected !== undefined
        ? move(marks[selected], point.x - grabbed.x, point.y - grabbed.y)
        : extend(draft, point);
  }

  function release(e: PointerEvent) {
    if (!draft || e.pointerId !== pointer) return;
    if (grabbed && selected !== undefined) {
      const [from, to] = [marks[selected].points[0], draft.points[0]];
      if (from.x !== to.x || from.y !== to.y) change(replace(selected, draft));
    } else if (draft.points.length > 1) {
      change([...marks, draft]);
    }
    cancelDrag();
  }

  function cancelDrag() {
    draft = undefined;
    grabbed = undefined;
  }

  function finishText() {
    if (!writing) return;
    const { mark, index } = writing;
    writing = undefined;
    const text = mark.text?.trimEnd() ?? "";
    if (index === undefined) {
      if (text) change([...marks, { ...mark, text }]);
    } else if (!text) {
      change(marks.filter((_, i) => i !== index));
    } else if (text !== marks[index].text || !matches(marks[index], mark)) {
      change(replace(index, { ...mark, text }));
    }
  }

  /** Elegir color o grosor no cierra el texto que se está escribiendo. */
  function keepWriting(e: MouseEvent) {
    if (writing) e.preventDefault();
  }

  const focus = (element: HTMLElement) => element.focus();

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

  $effect(() => {
    if (!layer || !place) return;
    // Cambiar las medidas, aunque sean las mismas, reserva toda la memoria de nuevo.
    if (layer.width !== place.width) layer.width = place.width;
    if (layer.height !== place.height) layer.height = place.height;
    const context = layer.getContext("2d")!;
    context.setTransform(1, 0, 0, 1, 0, 0);
    context.clearRect(0, 0, place.width, place.height);
    context.translate(place.x, place.y);
    marks.forEach((mark, i) => {
      if (writing?.index === i) return;
      drawMark(context, draft && grabbed && selected === i ? draft : mark, unit);
    });
    if (draft && !grabbed) drawMark(context, draft, unit);
  });

  /** Lo que se guarda: el fondo con las marcas encima. */
  function result() {
    if (marks.length === 0) return canvas!;
    const merged = document.createElement("canvas");
    merged.width = canvas!.width;
    merged.height = canvas!.height;
    const context = merged.getContext("2d")!;
    context.drawImage(canvas!, 0, 0);
    context.translate(place!.x, place!.y);
    for (const mark of marks) drawMark(context, mark, unit);
    return merged;
  }

  async function save() {
    if (!image || saving) return;
    finishText();
    selected = undefined;
    saving = true;
    error = "";
    try {
      const png = await new Promise<Blob | null>((done) => result().toBlob(done, "image/png"));
      if (!png) throw "La imagen es demasiado grande para guardarla.";
      message = await invoke<string>("save_edited", await png.arrayBuffer());
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }

  function shortcut(e: KeyboardEvent) {
    const letter = e.key.toLowerCase();
    const command = e.metaKey || e.ctrlKey;
    // Mientras se escribe, deshacer, copiar y borrar son los del texto.
    if (writing) {
      if (letter === "escape") finishText();
      else if (command && letter === "s") save();
      else return;
    } else if (command && letter === "z") {
      if (e.shiftKey) redo();
      else undo();
    } else if (command && (letter === "s" || letter === "c")) {
      // Un aviso seleccionado se copia como cualquier texto.
      if (letter === "c" && getSelection()?.toString()) return;
      save();
    } else if (letter === "delete" || letter === "backspace") {
      remove();
    } else if (letter === "escape") {
      cancelDrag();
      selected = undefined;
    } else {
      return;
    }
    e.preventDefault();
  }

  onMount(async () => {
    try {
      const png = await invoke<ArrayBuffer>("editor_image");
      // Un `canvas` no espera a la fuente: sin esto, el primer texto saldría con otra.
      await document.fonts.load("500 16px Inter");
      image = await createImageBitmap(new Blob([png], { type: "image/png" }));
    } catch (e) {
      error = String(e);
    }
  });
</script>

<svelte:window onkeydown={shortcut} />

{#snippet toolOption(value: typeof tool, label: string)}
  <label title={label}>
    <input
      type="radio"
      name="tool"
      {value}
      aria-label={label}
      bind:group={tool}
      onchange={() => (selected = undefined)}
      tabindex="0"
    />
    <Icon name={value} />
  </label>
{/snippet}

{#snippet action(icon: IconName, label: string, run: () => void, disabled: boolean)}
  <button title={label} aria-label={label} {disabled} onclick={run} tabindex="0">
    <Icon name={icon} />
  </button>
{/snippet}

<!-- `tabindex`: para que Tab llegue también en macOS, igual que en la ventana principal. -->
<main>
  <div class="work">
    <div class="tools">
      <div class="set" role="radiogroup" aria-label="Herramienta">
        {@render toolOption("select", "Elegir y mover")}
        {#each Object.entries(shapes) as [value, label] (value)}
          {@render toolOption(value as Shape, label)}
        {/each}
      </div>
      <div class="set" role="group" aria-label="Color">
        {#each Object.entries(colors) as [value, label] (value)}
          <button
            class="color"
            title={label}
            aria-label={label}
            aria-pressed={color === value}
            onclick={() => restyle({ color: value })}
            onmousedown={keepWriting}
            tabindex="0"
          >
            <span style:background={value}></span>
          </button>
        {/each}
      </div>
      <div class="set" role="group" aria-label="Grosor">
        {#each weights as label, value (label)}
          <button
            title={label}
            aria-label={label}
            aria-pressed={shownWeight === value}
            onclick={() => restyle({ weight: value })}
            onmousedown={keepWriting}
            tabindex="0"
          >
            <span class="weight" style:height="{[2, 4, 7][value]}px"></span>
          </button>
        {/each}
      </div>
      <div class="set">
        {@render action("undo", "Deshacer", undo, past.length === 0)}
        {@render action("redo", "Rehacer", redo, future.length === 0)}
        {@render action("remove", "Borrar lo elegido", remove, selected === undefined)}
      </div>
    </div>
    <div class="stage">
      <div class="sheet" hidden={!image} bind:clientWidth={shownWidth}>
        <canvas bind:this={canvas} aria-label="Vista del resultado"></canvas>
        <canvas
          class={["layer", tool]}
          bind:this={layer}
          aria-label="Anotaciones"
          onpointerdown={press}
          onpointermove={drag}
          onpointerup={release}
          onpointercancel={(e) => e.pointerId === pointer && cancelDrag()}
        ></canvas>
        {#if outline && place}
          <div
            class="outline"
            style:left="{(outline.x + place.x) * scale}px"
            style:top="{(outline.y + place.y) * scale}px"
            style:width="{outline.width * scale}px"
            style:height="{outline.height * scale}px"
          ></div>
        {/if}
        {#if writing && place}
          <textarea
            aria-label="Texto de la anotación"
            rows={writingLines.length}
            cols={writingLines.reduce((n, line) => Math.max(n, line.length + 2), 4)}
            bind:value={writing.mark.text}
            onblur={finishText}
            {@attach focus}
            style:left="{(writing.mark.points[0].x + place.x) * scale}px"
            style:top="{(writing.mark.points[0].y + place.y) * scale}px"
            style:color={writing.mark.color}
            style:font-size="{fontSize(writing.mark.weight, unit) * scale}px"
            style:line-height={LINE_HEIGHT}
          ></textarea>
        {/if}
      </div>
    </div>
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

  .work {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    min-width: 0;
  }

  .tools {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
    padding: 12px 12px 0;
  }

  .set {
    display: flex;
    padding: 4px;
    border-radius: var(--radius-small);
    background: var(--background-2);
  }

  .set label,
  .set button {
    position: relative;
    display: grid;
    place-items: center;
    width: 32px;
    min-height: 32px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-small);
    color: var(--text-2);
  }

  .set .color {
    width: 26px;
  }

  .set label:has(:checked),
  .set [aria-pressed="true"] {
    background: var(--background-3);
    box-shadow: inset 0 0 0 1px var(--video-accent);
    color: var(--text);
  }

  .color span {
    width: 14px;
    height: 14px;
    border: 1px solid var(--border);
    border-radius: 50%;
  }

  .weight {
    width: 16px;
    border-radius: 4px;
    background: currentColor;
  }

  .stage {
    display: grid;
    place-items: center;
    min-height: 0;
    padding: 24px;
    overflow: hidden;
  }

  .sheet {
    position: relative;
    max-width: 100%;
  }

  canvas {
    display: block;
    max-width: 100%;
    max-height: calc(100vh - 160px);
    outline: 1px solid var(--border);
  }

  .layer {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    cursor: crosshair;
    touch-action: none;
  }

  .layer.select {
    cursor: default;
  }

  .layer.text {
    cursor: text;
  }

  .outline {
    position: absolute;
    border: 1px dashed var(--text);
    outline: 1px dashed var(--background);
    pointer-events: none;
  }

  textarea {
    position: absolute;
    padding: 0;
    border: 0;
    outline: 1px dashed var(--video-accent);
    outline-offset: 4px;
    background: none;
    font-family: var(--font-primary);
    font-weight: 500;
    white-space: pre;
    overflow: hidden;
    resize: none;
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

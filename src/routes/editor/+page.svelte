<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { onMount } from "svelte";
  import "../../app.css";
  import {
    draw,
    fills,
    frameOf,
    layout,
    loadBackdrop,
    paint,
    ratios,
    saveBackdrop,
  } from "$lib/backdrop";
  import Icon, { type IconName } from "$lib/Icon.svelte";
  import {
    bounds,
    colors,
    drawMarks,
    extend,
    fontSize,
    handlesOf,
    isFillable,
    isMarker,
    isPath,
    levels,
    LINE_HEIGHT,
    move,
    shapes,
    stretch,
    touches,
    unitOf,
    weights,
    type Handle,
    type Mark,
    type Point,
    type Shape,
  } from "$lib/marks";
  import { wallpapers } from "$lib/wallpapers";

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
  const toolKeys: Record<string, typeof tool> = {
    v: "select",
    f: "arrow",
    l: "line",
    r: "rect",
    e: "ellipse",
    b: "block",
    h: "highlight",
    d: "pen",
    t: "text",
    x: "blur",
  };
  const keyOf = (value: typeof tool) =>
    Object.keys(toolKeys).find((key) => toolKeys[key] === value)!.toUpperCase();

  let ink = $state("#ff4d6d");
  let marker = $state("#ffe14d");
  let weight = $state(2);
  // Aparte: el nivel de difuminado no es un grosor. Empieza en uno que no se lee.
  let level = $state(2);
  let fill = $state(0);
  // El relleno mientras se arrastra el control: recién al soltar es un paso para deshacer.
  let filling = $state<number>();

  const none: Mark[] = [];
  let marks = $state.raw(none);
  // Las que ya están en un archivo.
  let savedMarks = $state.raw(none);
  // Lo que se está dibujando o moviendo: entra en `marks` al soltar.
  let draft = $state.raw<Mark>();
  let selected = $state<number>();
  let grabbed: Point | undefined;
  // El tirador que se arrastra, si se está cambiando el tamaño en vez de moviendo.
  let handle: Handle | undefined;
  let cursor = $state<string>();
  // Lo que dejó la última flecha del teclado: varias seguidas son un solo paso para deshacer.
  let nudged: Mark | undefined;
  let nudgedBy: typeof nudge | undefined;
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
  const active = $derived(
    writing ? writing.mark : selected === undefined ? undefined : marks[selected],
  );
  // Al dibujar, lo último queda a mano para ajustarlo, pero el color y el grosor son de lo próximo.
  const current = $derived(writing || tool === "select" ? active : undefined);
  const shape = $derived(current?.shape ?? tool);
  const usesMarker = $derived(isMarker(shape));
  const color = $derived(current?.color ?? (usesMarker ? marker : ink));
  const shownWeight = $derived(current?.weight ?? (shape === "blur" ? level : weight));
  const shownFill = $derived(current?.fill ?? (current ? 0 : fill));
  const outline = $derived.by(() => {
    const mark = grabbed ? (draft ?? active) : active;
    return mark && layer && bounds(layer.getContext("2d")!, mark, unit);
  });
  const handles = $derived.by(() => {
    if (writing || !active) return [];
    return handlesOf(grabbed && draft ? draft : active, 44 / scale);
  });

  function change(next: Mark[]) {
    past = [...past, marks];
    future = [];
    marks = next;
    nudged = undefined;
    message = "";
  }

  function undo() {
    filling = undefined;
    if (past.length === 0) return;
    future = [marks, ...future];
    marks = past[past.length - 1];
    past = past.slice(0, -1);
    nudged = undefined;
    selected = undefined;
    message = "";
  }

  function redo() {
    filling = undefined;
    if (future.length === 0) return;
    past = [...past, marks];
    [marks, ...future] = future;
    nudged = undefined;
    selected = undefined;
    message = "";
  }

  const replace = (index: number, mark: Mark) => marks.map((m, i) => (i === index ? mark : m));

  const matches = (mark: Mark, style: Partial<Mark>) =>
    mark.color === (style.color ?? mark.color) &&
    mark.weight === (style.weight ?? mark.weight) &&
    (mark.fill ?? 0) === (style.fill ?? mark.fill ?? 0);

  /** Cambia la marca elegida o el texto que se escribe, y lo que se usa para las próximas. */
  function restyle(style: Partial<Pick<Mark, "color" | "weight" | "fill">>) {
    if (writing) Object.assign(writing.mark, style);
    else if (current && selected !== undefined && !matches(current, style)) {
      change(replace(selected, { ...current, ...style }));
    }
    if (style.fill !== undefined) fill = style.fill;
    if (style.weight !== undefined && shape === "blur") level = style.weight;
    else if (style.weight !== undefined) weight = style.weight;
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

  function handleAt(point: Point) {
    // Al dibujar hay que apuntarle justo: lo próximo suele empezar pegado a lo anterior.
    const reach = (tool === "select" ? 8 : 4.5) / scale;
    return handles.find(({ x, y }) => Math.hypot(point.x - x, point.y - y) <= reach);
  }

  /** Muestra para dónde se puede tirar de cada punto. */
  function hover(point: Point) {
    const found = handleAt(point);
    if (!found) cursor = undefined;
    else if (found.end !== undefined) cursor = "grab";
    else if (!found.side.x) cursor = "ns-resize";
    else if (!found.side.y) cursor = "ew-resize";
    else cursor = found.side.x === found.side.y ? "nwse-resize" : "nesw-resize";
  }

  /** Ajuste fino, en píxeles de la captura. */
  function nudge(dx: number, dy: number) {
    if (selected === undefined || draft) return;
    settle(move(marks[selected], dx, dy), nudge);
  }

  /** Varias teclas seguidas del mismo ajuste, sobre la misma marca, se deshacen juntas. */
  function settle(mark: Mark, by: typeof nudge) {
    if (selected === undefined) return;
    if (marks[selected] === nudged && nudgedBy === by) {
      marks = replace(selected, mark);
      future = [];
      message = "";
    } else change(replace(selected, mark));
    nudged = mark;
    nudgedBy = by;
  }

  /** Como tirar de la esquina de abajo a la derecha, o de la punta en una línea. */
  function grow(dx: number, dy: number) {
    if (selected === undefined || draft) return;
    const all = handlesOf(marks[selected], 0);
    const tip = marks[selected].points.length - 1;
    const corner = all.find(
      ({ side, end, bend }) => (end === tip && !bend) || (side.x === 1 && side.y === 1),
    );
    if (!corner) return;
    const to = { x: corner.x + dx, y: corner.y + dy };
    if (corner.end === undefined) {
      // Que achicar no la haga desaparecer ni la dé vuelta.
      const start = all.find(({ side }) => side.x === -1 && side.y === -1)!;
      if (dx < 0) to.x = Math.max(to.x, Math.min(corner.x, start.x + 8 * unit));
      if (dy < 0) to.y = Math.max(to.y, Math.min(corner.y, start.y + 8 * unit));
    }
    settle(stretch(marks[selected], corner, to), grow);
  }

  /** Pasa a la marca siguiente o anterior. Devuelve si había otra. */
  function step(by: number) {
    const next = (selected ?? (by > 0 ? -1 : marks.length)) + by;
    if (next < 0 || next >= marks.length) return false;
    selected = next;
    return true;
  }

  function useTool(next: typeof tool) {
    tool = next;
    if (next !== "select") selected = undefined;
  }

  function press(e: PointerEvent) {
    if (e.button !== 0 || saving || draft) return;
    // El clic no tiene que sacarle el foco al texto antes de guardarlo.
    e.preventDefault();
    // Sin esto, Cmd+C copiaría un aviso seleccionado antes en vez de la imagen.
    getSelection()?.removeAllRanges();
    if (writing) return finishText();
    // Las flechas del teclado pasan a mover la marca, no la herramienta que tenía el foco.
    (document.activeElement as HTMLElement | null)?.blur();
    const point = pointOf(e);
    handle = handleAt(point);
    if (handle && selected !== undefined) {
      layer!.setPointerCapture(e.pointerId);
      pointer = e.pointerId;
      grabbed = point;
      draft = marks[selected];
      return;
    }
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
    draft = {
      shape: tool,
      color: isMarker(tool) ? marker : ink,
      weight: tool === "blur" ? level : weight,
      points: [point],
      fill: isFillable(tool) ? fill : undefined,
    };
  }

  function drag(e: PointerEvent) {
    const point = pointOf(e);
    if (!draft) return hover(point);
    if (e.pointerId !== pointer) return;
    if (!grabbed || selected === undefined) draft = extend(draft, point);
    else {
      const [dx, dy] = [point.x - grabbed.x, point.y - grabbed.y];
      draft = handle
        ? stretch(marks[selected], handle, { x: handle.x + dx, y: handle.y + dy }, 6 / scale)
        : move(marks[selected], dx, dy);
    }
  }

  function release(e: PointerEvent) {
    if (!draft || e.pointerId !== pointer) return;
    if (grabbed && selected !== undefined) {
      const { points } = draft;
      const same = marks[selected].points.every(
        ({ x, y }, i) => x === points[i]?.x && y === points[i].y,
      );
      if (!same) change(replace(selected, draft));
    } else if (draft.points.length > 1) {
      change([...marks, draft]);
      // Queda con sus tiradores. Un trazo a mano no: molestarían para seguir escribiendo. Un
      // difuminado tampoco: moverlo sin querer destaparía lo que cubre.
      if (!isPath(draft.shape) && draft.shape !== "blur") selected = marks.length - 1;
    }
    cancelDrag();
  }

  function cancelDrag() {
    filling = undefined;
    draft = undefined;
    grabbed = undefined;
    handle = undefined;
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

  const previews = Object.fromEntries(
    Object.keys(wallpapers).map((name) => [name, paint(name, 120, 120).toDataURL()]),
  );

  $effect(() => {
    if (!canvas || !image) return;
    draw(canvas, image, backdrop);
    saveBackdrop(backdrop);
    // El aviso era de otra versión de la imagen.
    message = "";
  });

  $effect(() => {
    if (!layer || !place || !image) return;
    // Cambiar las medidas, aunque sean las mismas, reserva toda la memoria de nuevo.
    if (layer.width !== place.width) layer.width = place.width;
    if (layer.height !== place.height) layer.height = place.height;
    const context = layer.getContext("2d")!;
    context.setTransform(1, 0, 0, 1, 0, 0);
    context.clearRect(0, 0, place.width, place.height);
    context.translate(place.x, place.y);
    const shown = marks
      .map((mark, i) => {
        if (selected !== i) return mark;
        if (draft && grabbed) return draft;
        return filling === undefined || !current ? mark : { ...mark, fill: filling };
      })
      .filter((_, i) => writing?.index !== i);
    if (draft && !grabbed) shown.push(draft);
    const frame = frameOf(image.width, image.height, backdrop);
    drawMarks(context, shown, unit, image, frame);
  });

  /** Lo que se guarda: el fondo con las marcas encima. */
  function result(image: ImageBitmap) {
    const merged = document.createElement("canvas");
    draw(merged, image, backdrop, true);
    const context = merged.getContext("2d")!;
    context.resetTransform();
    context.translate(place!.x, place!.y);
    drawMarks(context, marks, unit, image, frameOf(image.width, image.height, backdrop));
    return merged;
  }

  let running: Promise<void> | undefined;
  const save = () => (running = write());

  async function write() {
    // A mitad de un arrastre faltaría esa marca: podría ser la que tapa un dato.
    if (!image || saving || draft) return;
    finishText();
    selected = undefined;
    const written = marks;
    saving = true;
    error = "";
    try {
      const png = await new Promise<Blob | null>((done) => result(image!).toBlob(done, "image/png"));
      if (!png) throw "La imagen es demasiado grande para guardarla.";
      message = await invoke<string>("save_edited", await png.arrayBuffer());
      savedMarks = written;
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
    } else if (letter.startsWith("arrow") && selected !== undefined) {
      // En un control, las flechas son del control.
      if (e.target instanceof HTMLInputElement) return;
      const change = e.altKey ? grow : nudge;
      const by = e.shiftKey ? 10 : 1;
      if (letter === "arrowleft") change(-by, 0);
      else if (letter === "arrowright") change(by, 0);
      else if (letter === "arrowup") change(0, -by);
      else change(0, by);
    } else if (letter === "escape") {
      cancelDrag();
      selected = undefined;
    } else if (command || e.altKey || draft) {
      // A mitad de un arrastre, el cambio se perdería al soltar.
      return;
    } else if (letter === "tab") {
      // Recorre las marcas con el foco en ellas o después de elegir una con el mouse. Tras la
      // última, sigue de largo como siempre.
      const focused = document.activeElement;
      const here = focused === layer || (focused === document.body && selected !== undefined);
      if (tool !== "select" || !here || !step(e.shiftKey ? -1 : 1)) return;
    } else if (Object.hasOwn(toolKeys, letter)) {
      useTool(toolKeys[letter]);
    } else if (letter >= "1" && letter <= "5" && shape !== "block") {
      restyle({ weight: Number(letter) - 1 });
    } else if (letter === "c" && shape !== "blur") {
      const all = Object.keys(colors);
      restyle({ color: all[(all.indexOf(color) + 1) % all.length] });
    } else {
      return;
    }
    e.preventDefault();
  }

  // Cuenta también lo que está a medias. Vaciar un texto que ya existía lo borra.
  const unsaved = $derived(
    marks !== savedMarks ||
      !!draft ||
      (!!writing && (writing.index !== undefined || !!writing.mark.text?.trim())),
  );

  // Al cerrar la ventana o la app, Rust pregunta si hay algo pendiente.
  $effect(() => {
    invoke("editor_unsaved", { unsaved });
  });

  onMount(() => {
    const listening = getCurrentWebviewWindow().listen("editor-save", async () => {
      // Puede haber un guardado en curso: hay que esperarlo.
      await running;
      if (unsaved) await save();
      // Si falló, queda abierta con el error a la vista.
      await invoke("close_editor", { saved: !unsaved });
    });
    return () => listening.then((stop) => stop());
  });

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
  <label title="{label} ({keyOf(value)})">
    <input
      type="radio"
      name="tool"
      {value}
      aria-label={label}
      bind:group={tool}
      onchange={() => value !== "select" && (selected = undefined)}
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

{#snippet fillOption(value: string, label: string, background?: string)}
  <label title={label}>
    <input
      type="radio"
      name="fill"
      {value}
      aria-label={label}
      bind:group={backdrop.fill}
      tabindex="0"
    />
    <span class={{ none: value === "none" }} style:background></span>
  </label>
{/snippet}

<!-- `tabindex`: para que Tab llegue también en macOS, igual que en la ventana principal. -->
<main>
  <div class="work">
    <div class="tools">
      <div class="set" role="radiogroup" aria-label="Herramienta">
        {@render toolOption("select", "Elegir, mover y ajustar")}
        {#each Object.entries(shapes) as [value, label] (value)}
          {@render toolOption(value as Shape, label)}
        {/each}
      </div>
      {#if shape !== "blur"}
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
      {/if}
      {#if shape !== "block"}
        <div class="set" role="group" aria-label={shape === "blur" ? "Nivel de difuminado" : "Grosor"}>
          {#each shape === "blur" ? levels : weights as label, value (value)}
            <button
              title={label}
              aria-label={label}
              aria-pressed={shownWeight === value}
              onclick={() => restyle({ weight: value })}
              onmousedown={keepWriting}
              tabindex="0"
            >
              {#if shape === "blur"}
                {value + 1}
              {:else}
                <span class="weight" style:height="{[1, 2, 4, 6, 9][value]}px"></span>
              {/if}
            </button>
          {/each}
        </div>
      {/if}
      {#if shape === "blur"}
        <p class="set level" role="status">
          {levels[shownWeight]}{shownWeight < 2 ? ": puede llegar a leerse" : ""}
        </p>
      {/if}
      {#if isFillable(shape)}
        <label class="set fill">
          Relleno
          <input
            type="range"
            min="0"
            max="100"
            step="5"
            value={shownFill}
            oninput={(e) => (filling = Number(e.currentTarget.value))}
            onblur={() => (filling = undefined)}
            onchange={(e) => {
              filling = undefined;
              restyle({ fill: Number(e.currentTarget.value) });
            }}
            tabindex="0"
          />
          <span>{filling ?? shownFill}%</span>
        </label>
      {/if}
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
          style:cursor
          bind:this={layer}
          tabindex="0"
          aria-label={selected === undefined
            ? `Anotaciones: ${marks.length}`
            : `Anotación ${selected + 1} de ${marks.length}`}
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
        {#if place}
          {#each handles as { x, y, side, end, bend } (`${side.x} ${side.y} ${end} ${bend}`)}
            <div
              class={["handle", { bend }]}
              style:left="{(x + place.x) * scale}px"
              style:top="{(y + place.y) * scale}px"
            ></div>
          {/each}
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
        {@render fillOption(value, label, stops.length ? swatch(stops) : undefined)}
      {/each}
      {#each Object.entries(wallpapers) as [value, { label }] (value)}
        {@render fillOption(value, label, `url(${previews[value]}) center / cover`)}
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

  .set > label,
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

  .set > label:has(:checked),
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

  .fill,
  .level {
    align-items: center;
    gap: 8px;
    padding: 4px 12px;
    color: var(--text-2);
    font-size: 13px;
  }

  .fill input {
    width: 90px;
    margin: 0;
    accent-color: var(--brand-500);
  }

  .fill span {
    min-width: 4ch;
    font-variant-numeric: tabular-nums;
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

  .handle {
    position: absolute;
    width: 9px;
    height: 9px;
    margin: -4.5px;
    border: 1.5px solid var(--brand-500);
    border-radius: 50%;
    background: var(--text);
    pointer-events: none;
  }

  /* Todavía no es un desvío: se nota menos. */
  .handle.bend {
    width: 7px;
    height: 7px;
    margin: -3.5px;
    background: var(--brand-500);
    border-color: var(--text);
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

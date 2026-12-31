<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";

  type Item = { id: string; label: string; keys: string; available: boolean };

  let items = $state.raw<Item[]>([]);
  // La acción que está esperando una combinación.
  let choosing = $state<string>();
  let failed = $state<{ id: string; message: string }>();

  const mac = navigator.userAgent.includes("Mac");
  const symbols: Record<string, string> = { Ctrl: "⌃", Alt: "⌥", Shift: "⇧", Cmd: "⌘" };
  const show = (keys: string) =>
    mac ? keys.split("+").map((key) => symbols[key] ?? key).join("") : keys;

  const load = async () => (items = await invoke<Item[]>("shortcuts"));

  async function save(id: string, keys: string | null) {
    failed = undefined;
    try {
      await invoke("set_shortcut", { id, keys });
    } catch (e) {
      failed = { id, message: String(e) };
    }
    await load();
  }

  function choose(id: string, button: HTMLButtonElement) {
    choosing = id;
    // En Mac, un clic no le da el foco a un botón, y sin foco no llegan las teclas.
    button.focus();
    failed = undefined;
    // Si no, apretar una combinación ya usada la dispararía.
    invoke("listen_shortcuts", { active: false });
  }

  async function finish() {
    if (!choosing) return;
    choosing = undefined;
    await invoke("listen_shortcuts", { active: true });
  }

  /** La tecla física: con Opción, la letra que escribe es otra. */
  function nameOf(code: string) {
    const [, short] = /^(?:Key|Digit|Arrow)(.+)$/.exec(code) ?? [];
    return short ?? code;
  }

  async function press(e: KeyboardEvent) {
    if (!choosing) return;
    // Tab sale del campo como siempre.
    if (e.code === "Tab") return;
    e.preventDefault();
    e.stopPropagation();
    if (/^(Shift|Control|Alt|Meta)/.test(e.code)) return;
    const id = choosing;
    const keys = [
      e.ctrlKey && "Ctrl",
      e.altKey && "Alt",
      e.shiftKey && "Shift",
      e.metaKey && (mac ? "Cmd" : "Super"),
      nameOf(e.code),
    ];
    await finish();
    if (e.code !== "Escape") await save(id, keys.filter(Boolean).join("+"));
  }

  onMount(() => {
    load();
    // Cerrar Preferencias a mitad de una elección no puede dejar a Boopcap sin atajos.
    return finish;
  });
</script>

<ul>
  {#each items as { id, label, keys, available } (id)}
    <li>
      <span id="shortcut-{id}">{label}</span>
      <button
        class={["keys", { choosing: choosing === id }]}
        aria-describedby="shortcut-{id}"
        onclick={(e) => choose(id, e.currentTarget)}
        onkeydown={press}
        onblur={finish}
        tabindex="0"
      >
        <span aria-live="polite">{choosing === id ? "Apretá las teclas…" : keys ? show(keys) : "Sin atajo"}</span>
      </button>
      <button
        class="small"
        aria-label="Quitar el atajo de {label}"
        title="Quitar"
        disabled={!keys}
        onclick={() => save(id, "")}
        tabindex="0">✕</button
      >
      <button
        class="small"
        aria-label="Volver al atajo de siempre de {label}"
        title="El de siempre"
        onclick={() => save(id, null)}
        tabindex="0">↺</button
      >
      <div class="problem" role="alert">
        {#if failed?.id === id}
          {failed.message}
        {:else if !available}
          No está disponible: puede que lo use otra app.
        {/if}
      </div>
    </li>
  {/each}
</ul>

<style>
  ul {
    display: grid;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto auto;
    align-items: center;
    gap: 6px;
  }

  button {
    min-height: 32px;
    padding: 4px 10px;
    font-size: 13px;
  }

  .keys {
    min-width: 128px;
    border-color: var(--border);
    background: var(--background);
  }

  .choosing {
    border-color: var(--video-accent);
  }

  .small {
    border-color: transparent;
    color: var(--text-2);
  }

  .problem {
    grid-column: 1 / -1;
    color: var(--video-signal-problem);
    font-size: 13px;
  }

  .problem:empty {
    display: none;
  }
</style>

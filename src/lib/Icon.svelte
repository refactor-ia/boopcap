<script module lang="ts">
  const paths = {
    capture: "M4 8h4l2-3h4l2 3h4v11H4zM9 13a3 3 0 1 0 6 0 3 3 0 1 0-6 0",
    record: "M4 12a8 8 0 1 0 16 0 8 8 0 1 0-16 0M9 12a3 3 0 1 0 6 0 3 3 0 1 0-6 0",
    microphone: "M9 6a3 3 0 0 1 6 0v5a3 3 0 0 1-6 0zM5 11a7 7 0 0 0 14 0M12 18v3",
    system: "M4 9v6h4l5 4V5L8 9zM17 9a4 4 0 0 1 0 6",
    camera: "M5 6h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2zM15 11l6-3v8l-6-3",
    monitor: "M5 4h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM8 20h8M12 16v4",
    window: "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM3 9h18M6 6.5h.01",
    zone: "M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M9 12h6M12 9v6",
    zoom: "M4 10a6 6 0 1 0 12 0 6 6 0 1 0-12 0M14.5 14.5 20 20M10 7.5v5M7.5 10h5",
    edit: "M4 20h4L19 9l-4-4L4 16zM13 7l4 4",
    select: "m5 4 6 16 2.5-6.5L20 11z",
    arrow: "M5 19 19 5M10 5h9v9",
    line: "M5 19 19 5",
    rect: "M6 6h12a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1z",
    ellipse: "M4 12a8 6 0 1 0 16 0 8 6 0 1 0-16 0",
    highlight: "m9 15-3 5h6l1-2M9 15l7-11 4 3-7 11z",
    block: "M4 8h16v8H4zM4 11h16M4 14h16",
    blur: "M5 5h4v4H5zM15 5h4v4h-4zM10 10h4v4h-4zM5 15h4v4H5zM15 15h4v4h-4z",
    pen: "M4 17c3-9 6-11 8-9s-4 8-1 9 4-5 9-6",
    text: "M5 7V5h14v2M12 5v14M9 19h6",
    undo: "M9 7 4 12l5 5M4 12h10a6 6 0 0 1 6 6",
    redo: "m15 7 5 5-5 5M20 12H10a6 6 0 0 0-6 6",
    remove: "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13",
    gallery: "M5 4h14a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zM4 16l5-5 4 4 2-2 5 5M14 8.5h.01",
    settings: "M4 7h9M17 7h3M4 17h3M11 17h9M13 7a2 2 0 1 0 4 0 2 2 0 1 0-4 0M7 17a2 2 0 1 0 4 0 2 2 0 1 0-4 0",
    pause: "M9 6v12M15 6v12",
    resume: "m8 5 11 7-11 7z",
    stop: "M8 6h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z",
  };

  export type IconName = keyof typeof paths;
</script>

<script lang="ts">
  let { name, size = 20 }: { name: IconName; size?: number } = $props();
</script>

<svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true"><path d={paths[name]} /></svg>

<style>
  svg {
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>

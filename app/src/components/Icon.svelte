<script lang="ts">
  // Small inline icon set (1.5px strokes, 16px grid). No icon font to load.
  let { name, size = 16 }: { name: string; size?: number } = $props();

  const paths: Record<string, string> = {
    play: "M5 3.5v9l7.5-4.5z",
    stop: "M4.5 4.5h7v7h-7z",
    hammer: "M9.5 2.5l4 4-1.5 1.5-1-1-5.5 5.5a1.4 1.4 0 0 1-2-2L9 5l-1-1z",
    chevron: "M4 6l4 4 4-4",
    up: "M4 10l4-4 4 4",
    // Cog: 8 teeth (outer radius 6.5, root radius 5) around a 2px-radius hub.
    gear: "M12.83 6.71L14.52 6.97L14.52 9.03L12.83 9.29A5 5 0 0 1 12.33 10.5L13.34 11.88L11.88 13.34L10.5 12.33A5 5 0 0 1 9.29 12.83L9.03 14.52L6.97 14.52L6.71 12.83A5 5 0 0 1 5.5 12.33L4.12 13.34L2.66 11.88L3.67 10.5A5 5 0 0 1 3.17 9.29L1.48 9.03L1.48 6.97L3.17 6.71A5 5 0 0 1 3.67 5.5L2.66 4.12L4.12 2.66L5.5 3.67A5 5 0 0 1 6.71 3.17L6.97 1.48L9.03 1.48L9.29 3.17A5 5 0 0 1 10.5 3.67L11.88 2.66L13.34 4.12L12.33 5.5A5 5 0 0 1 12.83 6.71ZM8 6a2 2 0 1 0 0 4 2 2 0 0 0 0-4z",
    folder: "M2 4.5a1 1 0 0 1 1-1h3l1.5 1.5H13a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z",
    // A folder with an arrow leaving it: "Close project" (not ✕, the window's own).
    "folder-close": "M2 4.5a1 1 0 0 1 1-1h3l1.5 1.5H13a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1zM10.5 9H5.5M7.5 7L5.5 9l2 2",
    file: "M4 1.5h5l3 3v10H4zM9 1.5v3h3",
    x: "M4 4l8 8M12 4l-8 8",
    error: "M8 1.8a6.2 6.2 0 1 0 0 12.4A6.2 6.2 0 0 0 8 1.8zM8 4.8v3.8M8 10.8v.4",
    warning: "M8 2l6.5 11.5h-13zM8 6.2v3.4M8 11.4v.4",
    info: "M8 1.8a6.2 6.2 0 1 0 0 12.4A6.2 6.2 0 0 0 8 1.8zM8 7.2v4M8 4.8v.4",
    crash: "M9 1.5L3.5 9H8l-1 5.5L12.5 7H8z",
    refresh: "M13 3v3.5H9.5M3 13V9.5h3.5M12.3 6.5A5 5 0 0 0 3.6 5M3.7 9.5a5 5 0 0 0 8.7 1.5",
    broom: "M10.5 1.5L7 6M4 7.5l5 3-1.5 4h-6l1-4zM5.8 9.6L4.5 14.5",
    external: "M9 2.5h4.5V7M13.5 2.5L7 9M11.5 9.5v4h-9v-9h4",
    copy: "M5.5 5.5h8v8h-8zM2.5 10.5v-8h8",
    search: "M7 2.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9zM10.3 10.3l3.7 3.7",
    plug: "M5.5 1.5v3M10.5 1.5v3M3.5 4.5h9v3a4.5 4.5 0 0 1-9 0zM8 12v2.5",
    dots: "M3.5 8h.01M8 8h.01M12.5 8h.01",
    bolt: "M9 1.5L3.5 9H8l-1 5.5L12.5 7H8z",
    eye: "M1.5 8s2.5-4.5 6.5-4.5S14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8zM8 6.2a1.8 1.8 0 1 0 0 3.6 1.8 1.8 0 0 0 0-3.6z",
    target: "M8 1.8a6.2 6.2 0 1 0 0 12.4A6.2 6.2 0 0 0 8 1.8zM8 5a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
    down: "M8 3v10M4 9l4 4 4-4",
    bell: "M4 11.5V7a4 4 0 0 1 8 0v4.5l1 1H3zM6.5 14h3",
    cloud: "M4.5 12.5a3 3 0 0 1-.4-6 4 4 0 0 1 7.7-.8 3.4 3.4 0 0 1 .2 6.8z",
    // Panel with a left column: the sidebar.
    sidebar: "M2 3h12v10H2zM6 3v10",
    files: "M5.5 1.5h4.5l2.5 2.5v8.5h-7zM10 1.5V4h2.5M3.5 4.5v10h6",
    // Two sparks: the AI panel and "explain".
    sparkles: "M6.5 2l1.1 3.4L11 6.5 7.6 7.6 6.5 11 5.4 7.6 2 6.5l3.4-1.1zM12 9l.6 1.7 1.7.6-1.7.6L12 13.6l-.6-1.7-1.7-.6 1.7-.6z",
    // A terminal window with a prompt: "Ask the external agent".
    terminal: "M2 3h12v10H2zM4.5 6.5L6.5 8l-2 1.5M8 10h3",
    // A bug: body, legs, antennae (Debug).
    bug: "M5.5 7a2.5 2.5 0 0 1 5 0v3.5a2.5 2.5 0 0 1-5 0zM8 7v6M2.5 9h3M10.5 9h3M3 12.5l2.6-1M13 12.5l-2.6-1M3 5.5l2.6 1.2M13 5.5l-2.6 1.2M6.5 3l.8 1.6M9.5 3l-.8 1.6",
    // Debug session: Continue (a bar then play), Pause, Step over (an arc
    // over a dot), Step into (an arrow down to a dot), Step out (up from it).
    continue: "M3 3.5v9M6 3.5v9l7-4.5z",
    pause: "M5 3.5v9M11 3.5v9",
    "step-over": "M2.5 9a5.5 5.5 0 0 1 10.6-2M13.5 3.5v3.5H10",
    "step-into": "M8 1.5v8M5 6.5L8 9.5l3-3",
    "step-out": "M8 10.5V2.5M5 5.5L8 2.5l3 3",
    // Push pin, head up-right, needle down-left.
    pin: "M9.5 1.5l5 5-1.5.5-3 3 .5 3-1 1-7-7 1-1 3 .5 3-3zM5 11l-3.5 3.5",
  };
</script>

<svg width={size} height={size} viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5"
  stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  {#if name === "play" || name === "stop"}
    <path d={paths[name]} fill="currentColor" stroke="none" />
  {:else if name === "continue"}
    <path d="M3 3.5v9" />
    <path d="M6 3.5v9l7-4.5z" fill="currentColor" stroke="none" />
  {:else if name === "step-over" || name === "step-into" || name === "step-out"}
    <path d={paths[name]} />
    <circle cx="8" cy={name === "step-over" ? 12.5 : 13.5} r="1.4" fill="currentColor" stroke="none" />
  {:else if name === "dots"}
    <path d={paths[name]} stroke-width="2.4" />
  {:else}
    <path d={paths[name] ?? ""} />
  {/if}
</svg>

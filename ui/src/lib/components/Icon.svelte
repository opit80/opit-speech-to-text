<script lang="ts">
  interface Props {
    name: "mic" | "stop" | "x" | "retry" | "copy" | "trash" | "play" | "pause" | "search" | "home" | "history" | "files" | "rules" | "profiles" | "settings" | "usage" | "check" | "warning" | "plus" | "key" | "wand" | "pencil" | "info" | "up" | "down" | "left" | "right" | "keyboard" | "insert" | "shield";
    size?: number;
  }
  let { name, size = 16 }: Props = $props();
  const paths: Record<Props["name"], string> = {
    files: "M5 3h9l5 5v13H5ZM14 3v6h5M8 13h8M8 17h8",
    usage: "M4 3v17h17M8 16v-5M13 16V6M18 16V9",
    mic: "M9 5a3 3 0 0 1 6 0v7a3 3 0 0 1-6 0ZM5 10v2a7 7 0 0 0 14 0v-2M12 19v3M8 22h8",
    stop: "M5 5h14v14H5Z",
    x: "m6 6 12 12M6 18 18 6",
    retry: "M3 10a9 9 0 1 1 1 7M3 4v6h6",
    copy: "M9 9h12v12H9ZM5 15H3V3h12v2",
    trash: "M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7M14 10v7",
    play: "m7 4 14 8-14 8Z",
    pause: "M6 4h4v16H6ZM14 4h4v16h-4Z",
    search: "M19 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0Zm-2 7 5 5",
    home: "m3 10 9-7 9 7M5 9v12h14V9M9 21v-7h6v7",
    history: "M3 10a9 9 0 1 1 1 7M3 4v6h6M12 7v5l3 2",
    rules: "M8 6h13M8 12h13M8 18h13M3 6h1M3 12h1M3 18h1",
    profiles: "M15 7a3 3 0 1 1-6 0 3 3 0 0 1 6 0ZM5 21v-3a7 7 0 0 1 14 0v3M19 4a3 3 0 0 1 0 6M21 14a5 5 0 0 1 2 4v3",
    settings: "M4 6h16M4 12h16M4 18h16M8 3v6M16 9v6M10 15v6",
    check: "m4 12 5 5L20 6",
    warning: "m12 3 10 18H2ZM12 9v5M12 17v1",
    plus: "M12 4v16M4 12h16",
    key: "M11 8a4 4 0 1 1-8 0 4 4 0 0 1 8 0Zm-1 3 10 10M16 17l3-3M19 20l3-3",
    wand: "m4 20 13-13 3 3L7 23ZM14 10l3 3M5 3v6M2 6h6M19 1v4M17 3h4",
    pencil: "M4 20h4L19 9l-4-4L4 16ZM13 7l4 4",
    info: "M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0ZM12 11v6M12 7.5v.01",
    up: "m6 15 6-6 6 6",
    down: "m6 9 6 6 6-6",
    left: "m15 6-6 6 6 6",
    right: "m9 6 6 6-6 6",
    keyboard: "M2 6h20v12H2ZM6 10h.01M10 10h.01M14 10h.01M18 10h.01M7 14h10",
    insert: "M9 4h2l1 1 1-1h2M9 20h2l1-1 1 1h2M12 5v14M8 8H3v8h5M16 8h5v8h-5",
    shield: "M12 3 4 6v6c0 5 4 8 8 9 4-1 8-4 8-9V6ZM9 12l2 2 4-4",
  };
</script>

<svg width={size} height={size} viewBox="0 0 24 24" stroke="currentColor" fill="none" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d={paths[name]} />
</svg>

<style>
  svg { display: inline-block; flex-shrink: 0; vertical-align: middle; }
</style>

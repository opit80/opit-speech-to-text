<script lang="ts">
  import { onRecordingProgress } from "../../lib/bridge/events";
  import { formatClock } from "../../lib/utils/format";
  import { pushLevel, WAVE_BARS } from "./recording-meter";

  let { paused }: { paused: boolean } = $props();
  let bars = $state<number[]>(Array(WAVE_BARS).fill(0));
  let elapsed = $state<number | null>(null);
  let max = $state(0);
  let skip = false;

  $effect(() => {
    let disposed = false;
    let stop: (() => void) | undefined;
    onRecordingProgress((progress) => {
      if (disposed) return;
      elapsed = progress.elapsed_ms;
      max = progress.max_ms;
      // Every other report moves the wave: ten bars a second are easier to read than twenty.
      skip = !skip;
      if (!skip && !paused) bars = pushLevel(bars, progress.level);
    }).then((unlisten) => { if (disposed) unlisten(); else stop = unlisten; }).catch(() => {});
    return () => { disposed = true; stop?.(); };
  });
</script>

<div class="meter" class:paused>
  <div class="wave" aria-hidden="true">{#each bars as level, i (i)}<span style:transform={`scaleY(${Math.max(0.12, level)})`}></span>{/each}</div>
  {#if elapsed !== null}<span class="time">{formatClock(Math.floor(elapsed / 1000) * 1000)} / {formatClock(max)}</span>{/if}
</div>

<style>
  .meter { display: flex; align-items: center; gap: var(--space-3); height: 24px; }
  .wave { display: flex; align-items: center; gap: 3px; height: 100%; }
  .wave span { width: 3px; height: 100%; border-radius: var(--radius-sm); background: var(--danger); transition: transform 90ms linear; }
  .paused .wave { opacity: 0.5; }
  .time { color: var(--text-muted); font-size: var(--text-sm); font-variant-numeric: tabular-nums; }
</style>

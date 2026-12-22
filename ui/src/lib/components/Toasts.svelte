<script lang="ts">
  import { leave, rise, shift } from "../utils/motion";
  import { toasts } from "../state/toast.svelte";
</script>

<div class="toasts" aria-live="polite" aria-atomic="false">
  {#each toasts as item (item.id)}
    <div class="toast" class:error={item.tone === "error"} in:rise out:leave animate:shift>
      <span>{item.text}</span>
      {#if item.action}<button type="button" onclick={item.action.run}>{item.action.label}</button>{/if}
    </div>
  {/each}
</div>

<style>
  .toasts { position: fixed; right: var(--space-5); bottom: var(--space-5); display: flex; flex-direction: column; gap: var(--space-2); max-width: min(400px, calc(100vw - var(--space-6))); pointer-events: none; z-index: 10; }
  .toast { display: flex; align-items: center; gap: var(--space-4); background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); box-shadow: var(--shadow); padding: var(--space-3) var(--space-4); overflow-wrap: anywhere; }
  .toast button { min-height: 24px; padding: 0 var(--space-1); border: 0; border-radius: var(--radius-sm); background: transparent; color: var(--accent); font-weight: 600; cursor: pointer; pointer-events: auto; }
  .toast button:hover { color: var(--accent-hover); }
  .error { background: var(--danger-bg); }
</style>

<script lang="ts">
  import type { Snippet } from "svelte";
  interface Props {
    open: boolean;
    title: string;
    children: Snippet;
    actions?: Snippet;
    onclose?: () => void;
  }
  let { open = $bindable(), title, children, actions, onclose }: Props = $props();
  let dialog = $state<HTMLDialogElement>();
  const id = $props.id();
  // Callers often derive the title from state they reset on close; the closing dialog keeps the last one.
  let lastTitle = "";
  const heading = $derived.by(() => (open ? (lastTitle = title) : lastTitle || title));

  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) dialog.showModal();
    else if (!open && dialog.open) dialog.close();
  });

  function closed() {
    open = false;
    onclose?.();
  }
</script>

<dialog bind:this={dialog} aria-labelledby={id} onclose={closed}>
  <h2 {id}>{heading}</h2>
  <div class="body">{@render children()}</div>
  {#if actions}<div class="actions">{@render actions()}</div>{/if}
</dialog>

<style>
  dialog { width: min(520px, calc(100% - var(--space-6))); max-height: calc(100% - var(--space-6)); padding: var(--space-5); background: var(--surface); color: var(--text); border: 1px solid var(--border); border-radius: var(--radius); box-shadow: var(--shadow); }
  dialog::backdrop { background: var(--text); opacity: 0.35; }
  dialog[open] { animation: dialog-in var(--motion) var(--ease-out); }
  dialog[open]::backdrop { animation: fade-in var(--motion) var(--ease-out); }
  /* The exit is purely visual: close() has already returned focus and released the page. Engines
     without discrete transitions hide the dialog at once. */
  @supports (transition-behavior: allow-discrete) and (overlay: auto) {
    dialog:not([open]) { opacity: 0; transform: scale(0.98); pointer-events: none; transition: opacity var(--motion-fast) var(--ease-in-out), transform var(--motion-fast) var(--ease-in-out), display var(--motion-fast) allow-discrete, overlay var(--motion-fast) allow-discrete; }
    dialog:not([open])::backdrop { opacity: 0; transition: opacity var(--motion-fast) var(--ease-in-out), display var(--motion-fast) allow-discrete, overlay var(--motion-fast) allow-discrete; }
  }
  @keyframes dialog-in { from { opacity: 0; transform: translateY(12px) scale(0.97); } }
  .body { margin-top: var(--space-4); }
  .actions { display: flex; justify-content: flex-end; gap: var(--space-2); margin-top: var(--space-5); }
</style>

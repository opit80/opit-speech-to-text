<script module lang="ts">
  const ACTION = "\u0000action";
  const LIST_KEYS = ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End", "PageUp", "PageDown"];
</script>

<script lang="ts">
  import Field from "./Field.svelte";
  interface Props {
    value: string;
    options: { value: string; label: string; disabled?: boolean }[];
    label: string;
    /** Extra information, shown in a tooltip on the label. */
    info?: string | null;
    disabled?: boolean;
    onchange?: (value: string) => void;
    /** First entry of the list that does something instead of choosing a value. */
    action?: { label: string; run: () => void };
  }
  let { value = $bindable(), options, label, info, disabled = false, onchange, action }: Props = $props();

  function changed(event: Event & { currentTarget: HTMLSelectElement }) {
    const select = event.currentTarget;
    if (select.value !== ACTION) { onchange?.(select.value); return; }
    select.value = value;
    action?.run();
  }

  /** On Windows, arrows and letters change a closed list at once, which could run the action by accident. */
  function openFirst(event: KeyboardEvent & { currentTarget: HTMLSelectElement }) {
    if (!action || event.ctrlKey || event.altKey || event.metaKey) return;
    if (!LIST_KEYS.includes(event.key) && (event.key.length !== 1 || event.key === " ")) return;
    try {
      if (event.currentTarget.matches(":open")) return;
      event.currentTarget.showPicker();
      event.preventDefault();
    } catch { /* an engine without these opens the list by itself */ }
  }
</script>

<Field {label} {info}>
  {#snippet children(id, describedBy)}
    <select {id} bind:value={() => value, (next) => { if (next !== ACTION) value = next; }} {disabled} aria-describedby={describedBy}
      onkeydown={openFirst} onchange={changed}>
      {#if action}<option value={ACTION}>{action.label}</option><hr />{/if}
      {#each options as option (option.value)}<option value={option.value} disabled={option.disabled}>{option.label}</option>{/each}
    </select>
  {/snippet}
</Field>

<style>
  select { width: 100%; }
  select:disabled { opacity: 0.6; }
</style>

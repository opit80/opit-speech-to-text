<script lang="ts">
  import Icon from "./Icon.svelte";
  export interface ChoiceTile {
    value: string;
    label: string;
    /** A short state below the label. */
    note?: string;
    tone?: "success" | "warning";
  }
  interface Props {
    /** Accessible name of the group; not shown. */
    legend: string;
    options: ChoiceTile[];
    value: string;
    /** One-line tiles without notes, as wide as their text. */
    compact?: boolean;
    /** Narrower tiles, for long lists of short names. */
    dense?: boolean;
    disabled?: boolean;
    onchange: (value: string) => void;
  }
  let { legend, options, value, compact = false, dense = false, disabled = false, onchange }: Props = $props();
  const group = $props.id();
</script>

<fieldset class:compact class:dense {disabled}>
  <legend class="visually-hidden">{legend}</legend>
  {#each options as option (option.value)}
    <label class="tile">
      <input type="radio" name={group} value={option.value} checked={option.value === value} onchange={() => onchange(option.value)} />
      <span class="text">
        <span class="label">{option.label}</span>
        {#if option.note}<span class="note {option.tone ?? ''}">{option.note}</span>{/if}
      </span>
      {#if !compact}<span class="mark"><Icon name="check" size={14} /></span>{/if}
    </label>
  {/each}
</fieldset>

<style>
  fieldset { display: grid; grid-template-columns: repeat(auto-fill, minmax(168px, 1fr)); gap: var(--space-2); min-width: 0; margin: 0; padding: 0; border: 0; }
  .dense { grid-template-columns: repeat(auto-fill, minmax(146px, 1fr)); }
  .tile { position: relative; display: flex; align-items: center; gap: var(--space-2); min-height: 56px; padding: var(--space-2) var(--space-3); border: 1px solid var(--border); border-radius: var(--radius); background: var(--surface); cursor: pointer; transition: background-color var(--motion) var(--ease-out), border-color var(--motion) var(--ease-out), box-shadow var(--motion) var(--ease-out); }
  .tile:hover { border-color: var(--control-border); }
  .tile:has(:checked) { border-color: var(--accent); background: var(--info-bg); box-shadow: inset 0 0 0 1px var(--accent); }
  .tile:has(:focus-visible) { outline: 2px solid var(--focus); outline-offset: 2px; }
  input { position: absolute; inset: 0; width: 100%; height: 100%; min-height: 0; margin: 0; opacity: 0; cursor: pointer; }
  .text { display: flex; flex-direction: column; flex: 1; min-width: 0; }
  .label { font-weight: 600; overflow-wrap: anywhere; }
  .note { color: var(--text-muted); font-size: var(--text-sm); }
  .note.success { color: var(--success); }
  .note.warning { color: var(--warning); }
  .mark { display: inline-flex; color: var(--accent); opacity: 0; transform: scale(0.6); transition: opacity var(--motion-fast) var(--ease-out), transform var(--motion) var(--ease-spring); }
  .tile:has(:checked) .mark { opacity: 1; transform: none; }
  .dense .mark { position: absolute; top: var(--space-2); right: var(--space-2); }
  .compact { display: flex; flex-wrap: wrap; }
  .compact .tile { min-height: 32px; padding: var(--space-1) var(--space-3); }
  .compact .label { font-weight: 400; }
  fieldset:disabled .tile { opacity: 0.6; cursor: default; }
</style>

<script lang="ts">
  import { tick } from "svelte";
  import { t } from "../state/app.svelte";
  import { searchItems, type SearchItem } from "../utils/search";
  import { hold } from "../utils/motion";
  import Button from "./Button.svelte";
  import Dialog from "./Dialog.svelte";
  import Icon from "./Icon.svelte";

  export interface PickerItem extends SearchItem {
    value: string;
    /** Why the item cannot be chosen; it stays visible. */
    unavailable?: string;
  }
  interface Props {
    open: boolean;
    title: string;
    searchLabel: string;
    items: PickerItem[];
    value: string;
    onpick: (value: string) => void;
  }
  let { open = $bindable(), title, searchLabel, items, value, onpick }: Props = $props();
  let query = $state("");
  let list = $state<HTMLElement>();
  const found = $derived(searchItems(items, query));

  // Each opening starts with the whole list, at the current choice.
  $effect(() => {
    if (!open) return;
    query = "";
    void tick().then(() => list?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: "center" }));
  });

  function pick(item: PickerItem) {
    if (item.unavailable) return;
    open = false;
    onpick(item.value);
  }

  function searchKey(event: KeyboardEvent) {
    if (event.key !== "Enter") return;
    event.preventDefault();
    const first = found.find((item) => !item.unavailable);
    if (query.trim() && first) pick(first);
  }
</script>

<Dialog bind:open {title}>
  <!-- svelte-ignore a11y_autofocus -->
  <input type="search" autofocus bind:value={query} placeholder={searchLabel} aria-label={searchLabel}
    autocomplete="off" spellcheck="false" onkeydown={searchKey} />
  <p class="visually-hidden" role="status">{t("picker.count", { count: found.length })}</p>
  {#if open}
    <ul bind:this={list} out:hold>
      {#each found as item (item.value)}
        <li>
          <button type="button" aria-current={item.value === value} aria-disabled={!!item.unavailable} onclick={() => pick(item)}>
            <span class="text">
              <span class="label">{item.label}</span>
              {#if item.unavailable ?? item.note}<span class="note">{item.unavailable ?? item.note}</span>{/if}
            </span>
            {#if item.value === value}<Icon name="check" size={14} />{/if}
          </button>
        </li>
      {:else}
        <li class="none">{t("picker.none")}</li>
      {/each}
    </ul>
  {/if}
  {#snippet actions()}<Button onclick={() => open = false}>{t("common.cancel")}</Button>{/snippet}
</Dialog>

<style>
  input { width: 100%; }
  ul { height: min(420px, 50vh); margin: var(--space-3) 0 0; padding: 0; overflow-y: auto; list-style: none; border: 1px solid var(--border); border-radius: var(--radius-sm); }
  li + li { border-top: 1px solid var(--border); }
  button { display: flex; align-items: center; gap: var(--space-3); width: 100%; min-height: 40px; padding: var(--space-2) var(--space-3); border: 0; background: transparent; color: inherit; font: inherit; text-align: left; cursor: pointer; transition: background-color var(--motion-fast) var(--ease-out); }
  button:hover { background: var(--surface-2); }
  button:focus-visible { outline: 2px solid var(--focus); outline-offset: -2px; }
  button[aria-current="true"] { background: var(--info-bg); }
  button[aria-current="true"] :global(svg) { color: var(--accent); }
  button[aria-disabled="true"] { cursor: default; background: transparent; }
  button[aria-disabled="true"] .label { color: var(--text-muted); font-weight: 400; }
  .text { display: flex; flex-direction: column; flex: 1; min-width: 0; }
  .label { font-weight: 600; overflow-wrap: anywhere; }
  .note { color: var(--text-muted); font-size: var(--text-sm); overflow-wrap: anywhere; }
  .none { padding: var(--space-4); color: var(--text-muted); text-align: center; }
</style>

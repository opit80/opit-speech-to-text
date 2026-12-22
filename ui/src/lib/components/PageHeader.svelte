<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";
  import InfoTip from "./InfoTip.svelte";
  interface Props {
    title: string;
    info?: string;
    /** Link to the page this one belongs to. */
    back?: { href: string; label: string };
    actions?: Snippet;
  }
  let { title, info, back, actions }: Props = $props();
</script>

<header>
  <div class="heading">
    {#if back}<a class="back" href={back.href} aria-label={back.label} title={back.label}><Icon name="left" size={20} /></a>{/if}
    <h1 tabindex="-1"><InfoTip text={info}>{title}</InfoTip></h1>
  </div>
  {#if actions}<div class="actions">{@render actions()}</div>{/if}
</header>

<style>
  header { display: flex; align-items: flex-start; justify-content: space-between; gap: var(--space-4); margin-bottom: var(--space-5); }
  .heading { display: flex; align-items: center; gap: var(--space-2); min-width: 0; }
  .back { display: inline-flex; align-items: center; justify-content: center; flex-shrink: 0; width: 32px; height: 32px; margin-left: calc(-1 * var(--space-2)); border-radius: var(--radius-sm); color: var(--text); transition: background-color var(--motion-fast) var(--ease-out); }
  .back:hover { background: var(--surface-2); }
  h1:focus { outline: none; }
  .actions { display: flex; align-items: center; gap: var(--space-2); flex-shrink: 0; }
</style>

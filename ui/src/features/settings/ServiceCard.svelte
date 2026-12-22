<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon, { type IconName } from "../../lib/components/Icon.svelte";
  interface Props {
    icon: IconName;
    title: string;
    /** Right side of the header, e.g. an on/off switch. */
    aside?: Snippet;
    children: Snippet;
  }
  let { icon, title, aside, children }: Props = $props();
  const id = $props.id();
</script>

<section class="card" aria-labelledby={id}>
  <header>
    <span class="icon"><Icon name={icon} size={20} /></span>
    <h2 {id}>{title}</h2>
    {@render aside?.()}
  </header>
  {@render children()}
</section>

<style>
  section { display: flex; flex-direction: column; gap: var(--space-4); padding: var(--space-5); }
  header { display: flex; align-items: center; gap: var(--space-3); }
  .icon { display: inline-flex; align-items: center; justify-content: center; flex-shrink: 0; width: 36px; height: 36px; border-radius: var(--radius); background: var(--info-bg); color: var(--accent); }
  h2 { flex: 1; min-width: 0; }
</style>

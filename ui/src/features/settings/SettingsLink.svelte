<script lang="ts">
  import type { ComponentProps } from "svelte";
  import { routeHash, type SettingsSection } from "../../lib/navigation/route";
  import Icon from "../../lib/components/Icon.svelte";
  interface Props {
    section: SettingsSection;
    title: string;
    /** The current value, so most visits need no click. */
    summary?: string;
    icon?: ComponentProps<typeof Icon>["name"];
    warning?: boolean;
  }
  let { section, title, summary, icon, warning = false }: Props = $props();
</script>

<a href={routeHash("settings", section)} data-section={section}>
  {#if icon}<Icon name={icon} size={20} />{/if}
  <span class="text">
    <span>{title}</span>
    {#if summary}<span class="summary" class:warning>{summary}</span>{/if}
  </span>
  <Icon name="right" />
</a>

<style>
  a { display: flex; align-items: center; gap: var(--space-4); min-height: 56px; padding: var(--space-2) var(--space-4); color: var(--text); text-decoration: none; transition: background-color var(--motion-fast) var(--ease-out); }
  a:hover { background: var(--surface-2); }
  a:focus-visible { outline-offset: -2px; border-radius: var(--radius); }
  a :global(svg) { color: var(--text-muted); }
  .text { display: flex; flex-direction: column; flex: 1; min-width: 0; }
  .summary { color: var(--text-muted); font-size: var(--text-sm); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .summary.warning { color: var(--danger); }
</style>

<script lang="ts">
  import { routeHash, type SettingsSection } from "../../lib/navigation/route";
  import Icon, { type IconName } from "../../lib/components/Icon.svelte";
  interface Props {
    section: SettingsSection;
    title: string;
    icon: IconName;
  }
  let { section, title, icon }: Props = $props();
</script>

<a href={routeHash("settings", section)} data-section={section}>
  <Icon name={icon} size={20} />
  <span class="text">{title}</span>
  <Icon name="right" />
</a>

<style>
  a { display: flex; align-items: center; gap: var(--space-4); min-height: 52px; padding: var(--space-2) var(--space-4); color: var(--text); text-decoration: none; transition: background-color var(--motion-fast) var(--ease-out); }
  a:hover { background: var(--control); }
  a:focus-visible { outline-offset: -2px; border-radius: var(--radius); }
  a :global(svg) { color: var(--text-muted); }
  .text { flex: 1; min-width: 0; }
</style>

<script lang="ts">
  import { app, t } from "../../lib/state/app.svelte";
  import type { HotkeyTarget } from "../../lib/bridge/types";
  import { reveal, rise } from "../../lib/utils/motion";
  import Button from "../../lib/components/Button.svelte";
  import InfoTip from "../../lib/components/InfoTip.svelte";
  import { formatCombo } from "../dictation/hotkey";
  import HotkeyInput from "../dictation/HotkeyInput.svelte";

  interface Props {
    label: string;
    info?: string;
    keys: string[];
    target: HotkeyTarget;
    optional?: boolean;
    /** The error of the last save, if it failed. */
    error?: string | null;
    /** Resolves to whether the keys were saved. */
    onchange: (keys: string[]) => Promise<boolean>;
  }
  let { label, info, keys, target, optional = false, error, onchange }: Props = $props();
  let open = $state(false);
  let toggle = $state<HTMLElement>();
  const id = $props.id();

  async function change(next: string[]) {
    const saved = await onchange(next);
    // On Linux the editor stays: it still has to install the desktop shortcut and show its status.
    if (!saved || app.capabilities?.platform === "linux") return;
    open = false;
    toggle?.querySelector("button")?.focus();
  }
</script>

<li>
  <div class="line">
    <span class="name"><InfoTip text={info}><span id={`${id}-name`}>{label}</span></InfoTip></span>
    {#if keys.length}<kbd>{formatCombo(keys, app.lang, app.capabilities?.platform)}</kbd>
    {:else}<span class="muted">{t("settings.shortcut_unset")}</span>{/if}
    <span bind:this={toggle}>
      <Button aria-expanded={open} aria-describedby={`${id}-name`} onclick={() => { open = !open; }}>
        {t(open ? "common.close" : keys.length ? "settings.change" : "settings.shortcut_assign")}
      </Button>
    </span>
  </div>
  {#if open}
    <div class="editor stack" in:rise role="group" aria-labelledby={`${id}-name`}>
      <HotkeyInput {keys} {target} {optional} autoCapture clearLabel={t("settings.shortcut_off")} onchange={change} />
    </div>
  {/if}
  {#if error}<p class="error" role="alert" transition:reveal>{error}</p>{/if}
</li>

<style>
  li { padding: var(--space-3) 0; }
  li + :global(li) { border-top: 1px solid var(--border); }
  .line { display: flex; align-items: center; gap: var(--space-3); flex-wrap: wrap; }
  .name { flex: 1 1 180px; min-width: 0; }
  kbd { font: 600 var(--text-sm) var(--font-mono); padding: var(--space-1) var(--space-2); border: 1px solid var(--border); border-radius: var(--radius-sm); background: var(--surface-2); }
  .editor { margin-top: var(--space-3); padding: var(--space-3); border-radius: var(--radius-sm); background: var(--surface-2); }
  .error { margin-top: var(--space-2); color: var(--danger); font-size: var(--text-sm); }
</style>

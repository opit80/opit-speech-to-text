<script lang="ts">
  import { tick } from "svelte";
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

  const linux = $derived(app.capabilities?.platform === "linux");

  async function close() {
    open = false;
    await tick();
    toggle?.querySelector("button")?.focus();
  }

  async function change(next: string[]) {
    const saved = await onchange(next);
    // On Linux the editor stays: it still has to install the desktop shortcut and show its status.
    if (!saved || linux) return;
    await close();
  }
</script>

<li>
  <div class="line">
    <span class="name"><InfoTip text={info}><span id={`${id}-name`}>{label}</span></InfoTip></span>
    {#if keys.length}<kbd>{formatCombo(keys, app.lang, app.capabilities?.platform)}</kbd>{/if}
    {#if !open || linux}
      <span bind:this={toggle}>
        <Button aria-expanded={open} aria-describedby={`${id}-name`} onclick={() => { open = !open; }}>
          {t(open ? "common.close" : keys.length ? "settings.change" : "settings.shortcut_assign")}
        </Button>
      </span>
    {/if}
  </div>
  {#if open}
    <div class="editor stack" in:rise role="group" aria-labelledby={`${id}-name`}>
      <HotkeyInput {keys} {target} {optional} autoCapture clearLabel={t("settings.shortcut_off")} onchange={change} oncancel={linux ? undefined : () => void close()} />
    </div>
  {/if}
  {#if error}<p class="error" role="alert" transition:reveal>{error}</p>{/if}
</li>

<style>
  li { padding: var(--space-3) 0; }
  li + :global(li) { border-top: 1px solid var(--border); }
  .line { display: flex; align-items: center; gap: var(--space-3); flex-wrap: wrap; }
  .name { flex: 1 1 180px; min-width: 0; }
  .editor { margin-top: var(--space-3); padding: var(--space-3); border-radius: var(--radius-sm); background: var(--surface-2); }
  .error { margin-top: var(--space-2); color: var(--danger); font-size: var(--text-sm); }
</style>

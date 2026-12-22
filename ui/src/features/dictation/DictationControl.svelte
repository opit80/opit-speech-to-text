<script lang="ts">
  import type { Snippet } from "svelte";
  import { t } from "../../lib/state/app.svelte";
  import type { MessageKey } from "../../lib/i18n";
  import { reveal, rise } from "../../lib/utils/motion";
  import type { CancelAction, DictationState, DictationStatus } from "../../lib/bridge/types";
  import Button from "../../lib/components/Button.svelte";
  import Icon from "../../lib/components/Icon.svelte";
  import RecordingMeter from "./RecordingMeter.svelte";

  interface Props {
    status: DictationStatus;
    busy: boolean;
    disabled: boolean;
    shortcut: string;
    shortcutEnabled: boolean;
    /** The active service has no API key, so a dictation could not be transcribed. */
    needsKey?: boolean;
    onaddkey: () => void;
    /** Pickers below the bar. */
    options?: Snippet;
    optionsVisible?: boolean;
    ontoggle: () => void;
    oncancel: (action: CancelAction) => void;
    feedback?: Snippet;
    feedbackVisible?: boolean;
  }
  let { status, busy, disabled, shortcut, shortcutEnabled, needsKey = false, onaddkey, options, optionsVisible = false, ontoggle, oncancel, feedback, feedbackVisible = false }: Props = $props();
  const recording = $derived(status.state === "recording");
  const working = $derived(status.state === "transcribing" || status.state === "cleaning" || status.state === "asking" || status.state === "pasting");
  const titles: Record<DictationState, MessageKey> = {
    idle: "home.control.ready_title", recording: "home.control.recording_title", transcribing: "home.control.processing_title",
    asking: "status.asking", cleaning: "status.cleaning", pasting: "status.pasting", cancelled: "status.cancelled", error: "status.error",
  };
  const actionKey = $derived(busy ? "home.working" : recording ? "home.stop" : "home.start");
  const icon = $derived(recording ? "stop" : working ? "wand" : "mic");
  const blocked = $derived(needsKey && status.state === "idle");
  const title = $derived(t(blocked ? "home.key_needed" : status.paused ? "status.paused" : titles[status.state]));
</script>

<section class="recorder" class:recording class:working class:paused={status.paused} aria-labelledby="record-title">
  <div class="bar">
    <button type="button" class="mic" disabled={busy || disabled || blocked || (!recording && status.waiting >= 3)} aria-busy={busy}
      aria-label={t(actionKey)} title={t(actionKey)} onclick={ontoggle}>
      {#key icon}<span class="glyph"><Icon name={icon} size={24} /></span>{/key}
    </button>
    <div class="copy">
      <h2 id="record-title" role="status">{#key title}<span class="title" in:rise>{title}</span>{/key}</h2>
      {#if status.retry_wait}
        <p role="status" in:rise>{t(`error.kind.${status.retry_wait.kind}`)} — {t("dictation.retry_wait", status.retry_wait)}</p>
      {:else if recording}
        <div in:rise><RecordingMeter paused={status.paused} /></div>
      {/if}
      {#if status.waiting > 0}<p role="status">{t("home.waiting", { count: status.waiting })}</p>{/if}
    </div>
    {#if status.cancel_action}
      <div in:rise>
        <Button disabled={busy || disabled} onclick={() => { if (status.cancel_action) oncancel(status.cancel_action); }}>
          {#if status.cancel_action === "cancel"}<Icon name="x" />{/if}{t(status.cancel_action === "skip_cleanup" ? "home.skip_cleanup" : "home.cancel")}
        </Button>
      </div>
    {:else if blocked}
      <div in:rise><Button variant="primary" onclick={onaddkey}>{t("home.add_key")}</Button></div>
    {:else}
      <a class="shortcut" in:rise href="#/settings/shortcuts" title={t("home.control.change_shortcut")}>
        {#if shortcutEnabled}<kbd>{shortcut}</kbd>{:else}{t("home.shortcut_off")}{/if}
      </a>
    {/if}
  </div>
  {#if options && optionsVisible}<div class="options">{@render options()}</div>{/if}
  {#if feedback && feedbackVisible}<div class="feedback" transition:reveal>{@render feedback()}</div>{/if}
</section>

<style>
  .recorder { border: 1px solid var(--border); border-radius: var(--radius); background: var(--surface); }
  .bar { display: flex; align-items: center; gap: var(--space-4); padding: var(--space-4); min-height: 88px; }
  .mic { position: relative; display: inline-flex; align-items: center; justify-content: center; flex-shrink: 0; width: 56px; height: 56px; padding: 0; border: 0; border-radius: 50%; background: var(--accent); color: var(--accent-text); cursor: pointer; transition: background-color var(--motion-slow) var(--ease-out), transform var(--motion) var(--ease-spring), opacity var(--motion-fast) var(--ease-out); }
  .mic:hover { background: var(--accent-hover); }
  .mic:hover:enabled { transform: scale(1.04); }
  .mic:active:enabled { transform: scale(0.96); }
  .recording .mic { background: var(--danger); }
  .recording .mic:hover { background: var(--danger-hover); }
  .mic:disabled { opacity: 0.6; cursor: default; }
  .glyph { display: inline-flex; animation: pop-in var(--motion-slow) var(--ease-spring); }
  .title { display: inline-block; }
  /* The ring moves only while something is happening: a pulse for recording, an arc for processing. */
  .mic::after { content: ""; position: absolute; inset: 0; border-radius: 50%; opacity: 0; pointer-events: none; }
  .recording:not(.paused) .mic::after { border: 2px solid var(--danger); animation: ring var(--motion-pulse) var(--ease-out) infinite; }
  .working .mic::after { inset: -6px; border: 2px solid var(--accent); border-right-color: transparent; border-bottom-color: transparent; opacity: 1; animation: spin var(--motion-spin) linear infinite; }
  .copy { flex: 1; min-width: 0; }
  .copy p { color: var(--text-muted); font-size: var(--text-sm); overflow-wrap: anywhere; }
  .options, .feedback { padding: 0 var(--space-4) var(--space-4); }
  .shortcut { color: var(--text-muted); text-decoration: none; font-size: var(--text-sm); }
  .shortcut kbd { display: block; transition: background-color var(--motion-fast) var(--ease-out); }
  .shortcut:hover { color: var(--text); }
  .shortcut:hover kbd { background: var(--control-hover); }
  @keyframes ring { from { opacity: 0.6; transform: scale(1); } to { opacity: 0; transform: scale(1.35); } }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>

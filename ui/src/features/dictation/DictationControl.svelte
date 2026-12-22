<script lang="ts">
  import type { Snippet } from "svelte";
  import { t } from "../../lib/state/app.svelte";
  import type { MessageKey } from "../../lib/i18n";
  import { leave, reveal, rise } from "../../lib/utils/motion";
  import type { DictationState, DictationStatus, HotkeyMode } from "../../lib/bridge/types";
  import Button from "../../lib/components/Button.svelte";
  import Icon from "../../lib/components/Icon.svelte";
  import InfoTip from "../../lib/components/InfoTip.svelte";
  import StatusBadge from "./StatusBadge.svelte";

  interface Props {
    status: DictationStatus;
    busy: boolean;
    disabled: boolean;
    shortcut: string;
    shortcutEnabled: boolean;
    mode: HotkeyMode;
    ontoggle: () => void;
    oncancel: () => void;
    feedback?: Snippet;
    feedbackVisible?: boolean;
  }
  let { status, busy, disabled, shortcut, shortcutEnabled, mode, ontoggle, oncancel, feedback, feedbackVisible = false }: Props = $props();
  const recording = $derived(status.state === "recording");
  const working = $derived(status.state === "transcribing" || status.state === "cleaning" || status.state === "asking" || status.state === "pasting");
  const titles: Record<DictationState, MessageKey> = {
    idle: "home.control.ready_title", recording: "home.control.recording_title", transcribing: "home.control.processing_title",
    asking: "status.asking", cleaning: "status.cleaning", pasting: "status.pasting", cancelled: "status.cancelled", error: "status.error",
  };
  const actionKey = $derived(busy ? "home.working" : recording ? "home.stop" : "home.start");
  const icon = $derived(recording ? "stop" : working ? "wand" : "mic");
  const title = $derived(t(status.paused ? "status.paused" : titles[status.state]));
  const wave = [10, 16, 24, 12, 30, 20, 34, 18, 26, 14, 22, 10];
</script>

<section class="recorder" class:recording class:working class:paused={status.paused} aria-labelledby="record-title">
  <div class="recorder-top">
    <span class="section-label"><Icon name="mic" size={14} />{t("home.control.section")}</span>
    <div class="state" role="status"><StatusBadge {status} />{#if status.waiting > 0}<span>{t("home.waiting", { count: status.waiting })}</span>{/if}</div>
  </div>
  <div class="controls">
    <div class="mic-control">
      <Button variant="ghost" disabled={busy || disabled || (!recording && status.waiting >= 3)} aria-busy={busy} aria-label={t(actionKey)} onclick={ontoggle}>
        <span class="mic-orb">{#key icon}<span class="glyph"><Icon name={icon} size={30} /></span>{/key}</span>
        <span class="control-label">{t(actionKey)}</span>
      </Button>
    </div>
    <div class="copy">
      <h2><InfoTip text={status.state === "idle" && !status.paused ? t("home.control.ready_body") : undefined}><span id="record-title">{#key title}<span class="title">{title}</span>{/key}</span></InfoTip></h2>
      {#if status.retry_wait}
        <p role="status">{t(`error.kind.${status.retry_wait.kind}`)} — {t("dictation.retry_wait", status.retry_wait)}</p>
      {/if}
      {#if recording}
        <div class="wave" class:paused={status.paused} aria-hidden="true" transition:reveal>{#each wave as height, i}<span style:height={`${height}px`} style:animation-delay={`${i * -0.11}s`}></span>{/each}</div>
      {/if}
    </div>
    {#if recording || working}<div class="cancel" in:rise out:leave><Button variant="ghost" disabled={busy || disabled} aria-label={t("home.cancel")} onclick={oncancel}><Icon name="x" /></Button></div>{/if}
  </div>
  {#if feedback && feedbackVisible}<div class="feedback">{@render feedback()}</div>{/if}
  <div class="recorder-bottom">
    <a class="shortcut" href="#/settings" aria-label={t("home.control.change_shortcut")}><Icon name="key" size={14} /><span>{t("home.control.shortcut")}</span>{#if shortcutEnabled}<kbd>{shortcut}</kbd>{:else}<span>{t("home.shortcut_off")}</span>{/if}</a>
    <span class="mode">{t(mode === "push_to_talk" ? "home.control.mode_ptt" : "home.control.mode_toggle")}</span>
  </div>
</section>

<style>
  .recorder { border: 1px solid var(--border); border-radius: var(--radius); background: var(--surface); overflow: hidden; }
  .recorder-top { display: flex; align-items: center; justify-content: space-between; gap: var(--space-3); padding: var(--space-4) var(--space-5) 0; }
  .section-label { display: inline-flex; align-items: center; gap: var(--space-2); color: var(--text-muted); font-size: var(--text-sm); font-weight: 600; }
  .state { display: inline-flex; align-items: center; gap: var(--space-2); color: var(--text-muted); font-size: var(--text-sm); }
  .feedback { padding: 0 var(--space-5) var(--space-4); }
  .controls { display: grid; grid-template-columns: 104px minmax(0, 1fr) auto; align-items: center; gap: var(--space-5); padding: var(--space-5); min-height: 148px; }
  .mic-control { display: flex; flex-direction: column; align-items: center; gap: var(--space-2); }
  .mic-control :global(button) { width: 104px; min-height: 104px; padding: 0; background: transparent; transition: transform var(--motion) var(--ease-spring), opacity var(--motion-fast) var(--ease-out); }
  .mic-control :global(.label) { flex-direction: column; }
  .mic-orb { position: relative; width: 76px; height: 76px; display: flex; align-items: center; justify-content: center; border-radius: 50%; background: var(--accent); color: var(--accent-text); transition: background-color var(--motion-slow) var(--ease-out); }
  .recording .mic-orb { background: var(--danger); }
  .glyph { display: inline-flex; animation: pop-in var(--motion-slow) var(--ease-spring); }
  .title { display: inline-block; animation: rise-in var(--motion) var(--ease-out); }
  /* The ring moves only while something is happening: a pulse for recording, an arc for processing. */
  .mic-orb::after { content: ""; position: absolute; inset: 0; border-radius: 50%; opacity: 0; pointer-events: none; }
  .recording:not(.paused) .mic-orb::after { border: 2px solid var(--danger); animation: ring var(--motion-pulse) var(--ease-out) infinite; }
  .working .mic-orb::after { inset: -6px; border: 2px solid var(--accent); border-right-color: transparent; border-bottom-color: transparent; opacity: 1; animation: spin var(--motion-spin) linear infinite; }
  .mic-control :global(button:hover) { background: transparent; transform: scale(1.04); }
  .mic-control :global(button:active) { transform: scale(0.96); }
  .mic-control :global(button:disabled) { transform: none; }
  .control-label { color: var(--text-muted); font-size: var(--text-sm); text-align: center; }
  h2 { font-size: var(--text-2xl); font-weight: 600; letter-spacing: -0.5px; margin-bottom: var(--space-2); }
  .copy p { max-width: 46ch; color: var(--text-muted); }
  .wave { display: flex; align-items: center; gap: var(--space-1); height: 34px; margin-top: var(--space-2); }
  .wave span { width: 3px; background: var(--danger); border-radius: var(--radius-sm); animation: level calc(var(--motion-pulse) / 2) ease-in-out infinite alternate; }
  .wave.paused span { animation-play-state: paused; }
  .recorder-bottom { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: var(--space-2); padding: var(--space-3) var(--space-5); background: var(--surface-2); border-top: 1px solid var(--border); }
  .shortcut { display: inline-flex; align-items: center; flex-wrap: wrap; gap: var(--space-2); color: var(--text-muted); text-decoration: none; font-size: var(--text-sm); }
  .shortcut:hover { color: var(--accent); }
  kbd { color: var(--text); font: 600 var(--text-sm) var(--font-mono); padding: var(--space-1) var(--space-2); border: 1px solid var(--border); border-radius: var(--radius-sm); background: var(--surface); }
  .mode { color: var(--text-muted); font-size: var(--text-sm); }
  @keyframes ring { from { opacity: 0.6; transform: scale(1); } to { opacity: 0; transform: scale(1.35); } }
  @keyframes spin { to { transform: rotate(360deg); } }
  @keyframes level { from { transform: scaleY(0.45); } to { transform: scaleY(1); } }
  @media (max-width: 680px) { .controls { grid-template-columns: 80px minmax(0, 1fr); gap: var(--space-3); padding: var(--space-4); } .cancel { grid-column: 2; } h2 { font-size: var(--text-xl); } .mic-control :global(button) { width: 80px; min-height: 96px; } .mic-orb { width: 64px; height: 64px; } .recorder-top, .recorder-bottom { padding-left: var(--space-4); padding-right: var(--space-4); } }
</style>

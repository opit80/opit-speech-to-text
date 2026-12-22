<script lang="ts">
  import type { Snippet } from "svelte";
  import { t } from "../../lib/state/app.svelte";
  import type { MessageKey } from "../../lib/i18n";
  import type { CancelAction, DictationState, DictationStatus, HotkeyMode } from "../../lib/bridge/types";
  import Button from "../../lib/components/Button.svelte";
  import Icon from "../../lib/components/Icon.svelte";
  import InfoTip from "../../lib/components/InfoTip.svelte";

  interface Props {
    status: DictationStatus;
    busy: boolean;
    disabled: boolean;
    shortcut: string;
    shortcutEnabled: boolean;
    mode: HotkeyMode;
    /** What is used for the next dictation, shown while idle. */
    details?: string;
    /** Pickers below the bar. */
    options?: Snippet;
    optionsVisible?: boolean;
    ontoggle: () => void;
    oncancel: (action: CancelAction) => void;
    feedback?: Snippet;
    feedbackVisible?: boolean;
  }
  let { status, busy, disabled, shortcut, shortcutEnabled, mode, details, options, optionsVisible = false, ontoggle, oncancel, feedback, feedbackVisible = false }: Props = $props();
  const recording = $derived(status.state === "recording");
  const working = $derived(status.state === "transcribing" || status.state === "cleaning" || status.state === "asking" || status.state === "pasting");
  const titles: Record<DictationState, MessageKey> = {
    idle: "home.control.ready_title", recording: "home.control.recording_title", transcribing: "home.control.processing_title",
    asking: "status.asking", cleaning: "status.cleaning", pasting: "status.pasting", cancelled: "status.cancelled", error: "status.error",
  };
  const actionKey = $derived(busy ? "home.working" : recording ? "home.stop" : "home.start");
  const wave = [8, 12, 18, 10, 22, 14, 24, 12, 18, 10, 14, 8];
</script>

<section class="recorder" class:recording aria-labelledby="record-title">
  <div class="bar">
    <button type="button" class="mic" disabled={busy || disabled || (!recording && status.waiting >= 3)} aria-busy={busy}
      aria-label={t(actionKey)} title={t(actionKey)} onclick={ontoggle}>
      <Icon name={recording ? "stop" : working ? "wand" : "mic"} size={24} />
    </button>
    <div class="copy">
      <h2><InfoTip text={status.state === "idle" && !status.paused ? t("home.control.ready_body") : undefined}><span id="record-title" role="status">{t(status.paused ? "status.paused" : titles[status.state])}</span></InfoTip></h2>
      {#if status.retry_wait}
        <p role="status">{t(`error.kind.${status.retry_wait.kind}`)} — {t("dictation.retry_wait", status.retry_wait)}</p>
      {:else if recording}
        <div class="wave" class:paused={status.paused} aria-hidden="true">{#each wave as height, i}<span style:height={`${height}px`} style:animation-delay={`${i * -0.11}s`}></span>{/each}</div>
      {:else if details && status.state === "idle"}
        <p>{details}</p>
      {/if}
      {#if status.waiting > 0}<p role="status">{t("home.waiting", { count: status.waiting })}</p>{/if}
    </div>
    {#if status.cancel_action}
      <Button disabled={busy || disabled} onclick={() => { if (status.cancel_action) oncancel(status.cancel_action); }}>
        {#if status.cancel_action === "cancel"}<Icon name="x" />{/if}{t(status.cancel_action === "skip_cleanup" ? "home.skip_cleanup" : "home.cancel")}
      </Button>
    {:else}
      <a class="shortcut" href="#/settings/shortcuts" title={t("home.control.change_shortcut")}>
        {#if shortcutEnabled}<kbd>{shortcut}</kbd><span>{t(mode === "push_to_talk" ? "home.control.mode_ptt" : "home.control.mode_toggle")}</span>
        {:else}<span>{t("home.shortcut_off")}</span>{/if}
      </a>
    {/if}
  </div>
  {#if options && optionsVisible}<div class="options">{@render options()}</div>{/if}
  {#if feedback && feedbackVisible}<div class="feedback">{@render feedback()}</div>{/if}
</section>

<style>
  .recorder { border: 1px solid var(--border); border-radius: var(--radius); background: var(--surface); }
  .bar { display: flex; align-items: center; gap: var(--space-4); padding: var(--space-4); min-height: 88px; }
  .mic { display: inline-flex; align-items: center; justify-content: center; flex-shrink: 0; width: 56px; height: 56px; padding: 0; border: 0; border-radius: 50%; background: var(--accent); color: var(--accent-text); cursor: pointer; }
  .mic:hover { background: var(--accent-hover); }
  .recording .mic { background: var(--danger); }
  .recording .mic:hover { background: var(--danger-hover); }
  .mic:disabled { opacity: 0.6; cursor: default; }
  .copy { flex: 1; min-width: 0; }
  .copy p { color: var(--text-muted); font-size: var(--text-sm); overflow-wrap: anywhere; }
  .options, .feedback { padding: 0 var(--space-4) var(--space-4); }
  .wave { display: flex; align-items: center; gap: var(--space-1); height: 24px; }
  .wave span { width: 3px; background: var(--danger); border-radius: var(--radius-sm); animation: level 700ms ease-in-out infinite alternate; }
  .wave.paused span { animation-play-state: paused; }
  .shortcut { display: flex; flex-direction: column; align-items: flex-end; gap: var(--space-1); color: var(--text-muted); text-decoration: none; font-size: var(--text-sm); }
  .shortcut:hover { color: var(--accent); }
  kbd { color: var(--text); font: 600 var(--text-sm) var(--font-mono); padding: var(--space-1) var(--space-2); border: 1px solid var(--border); border-radius: var(--radius-sm); background: var(--surface-2); }
  @keyframes level { from { transform: scaleY(0.45); } to { transform: scaleY(1); } }
</style>

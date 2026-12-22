<script lang="ts">
  import { t } from "../../lib/state/app.svelte";
  import type { MessageKey } from "../../lib/i18n";
  import type { DictationState, DictationStatus } from "../../lib/bridge/types";
  let { status }: { status: DictationStatus } = $props();
  const keys: Record<DictationState, MessageKey> = {
    idle: "status.idle", recording: "status.recording", transcribing: "status.transcribing",
    asking: "status.asking", cleaning: "status.cleaning", pasting: "status.pasting", cancelled: "status.cancelled", error: "status.error",
  };
</script>

<span class="badge {status.state}" class:paused={status.paused} title={status.state === "error" ? status.message : undefined}>
  <span class="dot" aria-hidden="true"></span>{t(status.paused ? "status.paused" : keys[status.state])}
</span>

<style>
  .badge { display: inline-flex; align-items: center; gap: var(--space-2); }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--text-muted); transition: background-color var(--motion) var(--ease-out); }
  .idle .dot { background: var(--success); }
  .recording .dot { background: var(--danger); animation: pulse var(--motion-pulse) ease-in-out infinite; }
  .paused .dot { animation: none; }
  .asking .dot, .cleaning .dot, .transcribing .dot, .pasting .dot { background: var(--accent); }
  .error .dot { background: var(--danger); }
  @keyframes pulse { 50% { opacity: 0.4; } }
</style>

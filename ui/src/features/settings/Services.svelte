<script lang="ts">
  import { t } from "../../lib/state/app.svelte";
  import Profiles from "../profiles/Profiles.svelte";
  import CleanupSettings from "./CleanupSettings.svelte";
  import ServiceCard from "./ServiceCard.svelte";

  let { onkeysaved }: { onkeysaved?: () => void } = $props();
</script>

<!-- In the order a dictation passes through them. -->
<div class="flow">
  <ServiceCard icon="mic" title={t("services.speech_title")}><Profiles /></ServiceCard>
  <CleanupSettings {onkeysaved} />
</div>

<style>
  .flow { display: flex; flex-direction: column; gap: var(--space-4); }
</style>

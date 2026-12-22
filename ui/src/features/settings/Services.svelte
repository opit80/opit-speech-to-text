<script lang="ts">
  import { t } from "../../lib/state/app.svelte";
  import Icon from "../../lib/components/Icon.svelte";
  import Profiles from "../profiles/Profiles.svelte";
  import CleanupSettings from "./CleanupSettings.svelte";
  import ServiceCard from "./ServiceCard.svelte";
  import SettingsLink from "./SettingsLink.svelte";

  let { onkeysaved }: { onkeysaved?: () => void } = $props();
</script>

<!-- In the order a dictation passes through them. -->
<div class="flow">
  <ServiceCard icon="mic" title={t("services.speech_title")} description={t("services.speech_body")}><Profiles /></ServiceCard>
  <span class="arrow"><Icon name="down" size={20} /></span>
  <CleanupSettings {onkeysaved} />
</div>
<div class="card links">
  <SettingsLink section="styles" icon="pencil" title={t("services.styles_page")} summary={t("services.styles_hint")} />
  <SettingsLink section="ask" icon="wand" title={t("ask.title")} summary={t("ask.description")} />
</div>

<style>
  .flow { display: flex; flex-direction: column; }
  .arrow { display: flex; justify-content: center; padding: var(--space-1) 0; color: var(--text-muted); }
  .links { margin-top: var(--space-4); padding: 0; overflow: hidden; }
  .links > :global(a + a) { border-top: 1px solid var(--border); }
</style>

import { t } from "../../lib/state/app.svelte";
import type { CleanupService } from "./cleanup";

/** The name of an AI cleanup service in the UI language. */
export const serviceName = (service: CleanupService) =>
  service.id === "local" ? t("services.local_server") : service.id === "custom" ? t("services.custom") : service.name;

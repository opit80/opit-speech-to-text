import { isCommandError } from "../bridge/errors";
import type { AppConfig } from "../bridge/types";

export function isNewerConfig(current: AppConfig | null, next: AppConfig): boolean {
  return current === null || next.revision > current.revision;
}

/** Replay the edit when another config writer commits before our save. */
export async function saveConfigWithRetry(
  snapshot: () => AppConfig,
  read: () => Promise<AppConfig>,
  save: (draft: AppConfig) => Promise<AppConfig>,
  accept: (config: AppConfig) => void,
  mutate: (draft: AppConfig) => void,
): Promise<AppConfig> {
  const maxAttempts = 3;
  for (let attempt = 1; ; attempt++) {
    const draft = snapshot();
    mutate(draft);
    try {
      const saved = await save(draft);
      accept(saved);
      return saved;
    } catch (error) {
      if (!isCommandError(error) || error.code !== "conflict") throw error;
      accept(await read());
      if (attempt === maxAttempts) throw error;
    }
  }
}

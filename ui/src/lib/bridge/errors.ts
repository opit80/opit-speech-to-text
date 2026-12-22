import { hasKey, translate } from "../i18n";
import { COMMAND_ERROR_CODES, ERROR_KINDS, type CommandError, type Lang } from "./types";

const commandCodes = new Set<unknown>(COMMAND_ERROR_CODES);
const errorKinds = new Set<unknown>(ERROR_KINDS);

export function isCommandError(value: unknown): value is CommandError {
  if (typeof value !== "object" || value === null) return false;
  const v = value as Record<string, unknown>;
  return commandCodes.has(v.code) && typeof v.message === "string" && (v.kind === null || errorKinds.has(v.kind));
}

/** One line of localized text for anything a command can reject with. */
export function describeError(error: unknown, lang: Lang): string {
  if (isCommandError(error)) {
    const kindKey = `error.kind.${error.kind}`;
    if (error.kind && hasKey(kindKey)) return translate(lang, kindKey);
    const codeKey = `error.code.${error.code}`;
    if (hasKey(codeKey)) return translate(lang, codeKey, { message: error.message });
    return translate(lang, "error.unexpected", { message: error.message });
  }
  const message = typeof error === "object" && error !== null && "message" in error && typeof error.message === "string"
    ? error.message : String(error);
  return translate(lang, "error.unexpected", { message });
}

import type { Lang } from "../bridge/types";
import { translate } from "../i18n";

const LOCALES: Record<Lang, string> = { en: "en-US", tr: "tr-TR" };

function sameDay(a: Date, b: Date): boolean {
  return a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
}

/** "14:05". */
export function formatTime(ms: number, lang: Lang): string {
  return new Intl.DateTimeFormat(LOCALES[lang], { hour: "2-digit", minute: "2-digit", hour12: false }).format(ms);
}

/** Local calendar day, e.g. "2026-10-01"; equal for two times on the same day. */
export function dayKey(ms: number): string {
  const date = new Date(ms);
  return [date.getFullYear(), date.getMonth() + 1, date.getDate()].map((n) => String(n).padStart(2, "0")).join("-");
}

/** Heading of a day: "Today", "Yesterday", "12 Eylül Cumartesi"; other years include the year. */
export function formatDay(ms: number, lang: Lang, now: number = Date.now()): string {
  const date = new Date(ms);
  const today = new Date(now);
  if (sameDay(date, today)) return translate(lang, "common.today");
  // The calendar day before, not 24 hours ago: days can be 23 or 25 hours long.
  if (sameDay(date, new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1))) return translate(lang, "common.yesterday");
  const options: Intl.DateTimeFormatOptions = { day: "numeric", month: "long", weekday: "long" };
  if (date.getFullYear() !== today.getFullYear()) options.year = "numeric";
  return new Intl.DateTimeFormat(LOCALES[lang], options).format(date);
}

/** Today → "14:05"; this year → "12 Eyl 14:05"; older → with the year. */
export function formatDateTime(ms: number, lang: Lang, now: number = Date.now()): string {
  const date = new Date(ms);
  const today = new Date(now);
  const time: Intl.DateTimeFormatOptions = { hour: "2-digit", minute: "2-digit", hour12: false };
  if (sameDay(date, today)) return new Intl.DateTimeFormat(LOCALES[lang], time).format(date);
  const options: Intl.DateTimeFormatOptions = { ...time, day: "numeric", month: "short" };
  if (date.getFullYear() !== today.getFullYear()) options.year = "numeric";
  return new Intl.DateTimeFormat(LOCALES[lang], options).format(date);
}

/** 900 → "0,9 sn" (tr) / "0.9 s" (en). */
export function formatSeconds(ms: number, lang: Lang): string {
  const n = new Intl.NumberFormat(LOCALES[lang], { maximumFractionDigits: 1 }).format(ms / 1000);
  return `${n} ${translate(lang, "common.seconds")}`;
}

/** Keep processing latency in milliseconds, with locale-aware grouping. */
export function formatMilliseconds(ms: number, lang: Lang): string {
  const n = new Intl.NumberFormat(LOCALES[lang], { maximumFractionDigits: 0 }).format(ms);
  return `${n} ${translate(lang, "common.milliseconds")}`;
}

/** 125400 → "2:05". */
export function formatClock(ms: number): string {
  const total = Math.round(ms / 1000);
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}

export function formatNumber(n: number, lang: Lang): string {
  return new Intl.NumberFormat(LOCALES[lang]).format(n);
}

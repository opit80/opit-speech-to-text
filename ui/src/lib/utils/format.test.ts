import { describe, expect, it } from "vitest";
import { dayKey, formatClock, formatDateTime, formatDay, formatMilliseconds, formatSeconds, formatTime } from "./format";

describe("format", () => {
  const now = new Date(2026, 9, 1, 18, 0).getTime();
  it("shows only the time for today", () => {
    expect(formatDateTime(new Date(2026, 9, 1, 9, 5).getTime(), "tr", now)).toBe("09:05");
  });
  it("adds the date for other days and the year for other years", () => {
    expect(formatDateTime(new Date(2026, 8, 12, 14, 5).getTime(), "tr", now)).toMatch(/12 Eyl.*14:05/);
    expect(formatDateTime(new Date(2025, 8, 12, 14, 5).getTime(), "en", now)).toMatch(/2025/);
  });
  it("names today and yesterday, then dates", () => {
    expect(formatDay(new Date(2026, 9, 1, 0, 0).getTime(), "tr", now)).toBe("Bugün");
    expect(formatDay(new Date(2026, 8, 30, 23, 59).getTime(), "tr", now)).toBe("Dün");
    expect(formatDay(new Date(2026, 8, 30, 0, 0).getTime(), "en", now)).toBe("Yesterday");
    expect(formatDay(new Date(2026, 8, 12, 14, 5).getTime(), "tr", now)).toMatch(/12 Eylül.*Cumartesi/);
    expect(formatDay(new Date(2026, 8, 12, 14, 5).getTime(), "tr", now)).not.toMatch(/2026/);
    expect(formatDay(new Date(2025, 8, 12, 14, 5).getTime(), "en", now)).toMatch(/2025/);
  });
  it("treats January 1 as the day after December 31", () => {
    expect(formatDay(new Date(2025, 11, 31, 22, 0).getTime(), "en", new Date(2026, 0, 1, 1, 0).getTime())).toBe("Yesterday");
  });
  it("formats the time and the local day key", () => {
    expect(formatTime(new Date(2026, 9, 1, 9, 5).getTime(), "tr")).toBe("09:05");
    expect(dayKey(new Date(2026, 9, 1, 0, 0).getTime())).toBe("2026-10-01");
    expect(dayKey(new Date(2026, 9, 1, 23, 59).getTime())).toBe("2026-10-01");
  });
  it("formats seconds with the right decimal mark and unit", () => {
    expect(formatSeconds(900, "tr")).toBe("0,9 sn");
    expect(formatSeconds(900, "en")).toBe("0.9 s");
    expect(formatSeconds(12000, "en")).toBe("12 s");
  });
  it("formats a clock", () => {
    expect(formatClock(5000)).toBe("0:05");
    expect(formatClock(125400)).toBe("2:05");
  });
  it("keeps latency in milliseconds, rounding averages and grouping by locale", () => {
    expect(formatMilliseconds(900, "tr")).toBe("900 ms");
    expect(formatMilliseconds(1200.4, "tr")).toBe("1.200 ms");
    expect(formatMilliseconds(1200.6, "en")).toBe("1,201 ms");
    expect(formatMilliseconds(0, "en")).toBe("0 ms");
  });
});

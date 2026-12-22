export interface SearchItem {
  label: string;
  /** Second line; searched too. */
  note?: string;
}

/** Lower case without accents, so "Istanbul", "İstanbul" and "ıstanbul" are the same word. */
export function searchable(value: string): string {
  return value.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replace(/ı/g, "i");
}

/** Items that contain every word of the query; labels that start with it come first. */
export function searchItems<T extends SearchItem>(items: T[], query: string): T[] {
  const whole = searchable(query.trim());
  if (!whole) return items;
  const words = whole.split(/\s+/);
  const ranked = items.flatMap((item) => {
    const label = searchable(item.label);
    const all = `${label} ${searchable(item.note ?? "")}`;
    if (!words.every((word) => all.includes(word))) return [];
    return [{ item, rank: label.startsWith(whole) ? 0 : words.every((word) => label.includes(word)) ? 1 : 2 }];
  });
  return ranked.sort((a, b) => a.rank - b.rank).map(({ item }) => item);
}

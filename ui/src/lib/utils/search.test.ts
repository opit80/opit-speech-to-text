import { describe, expect, it } from "vitest";
import { searchItems, searchable } from "./search";

const items = [
  { label: "Cloudflare Workers AI", note: "api.cloudflare.com" },
  { label: "AI21 Labs", note: "api.ai21.com" },
  { label: "Mistral", note: "api.mistral.ai" },
  { label: "SiliconFlow (China)", note: "api.siliconflow.cn" },
];
const labels = (query: string) => searchItems(items, query).map((item) => item.label);

describe("searchItems", () => {
  it("keeps the whole list and its order without a query", () => {
    expect(searchItems(items, "  ")).toBe(items);
  });
  it("puts labels that start with the query first, then other labels, then notes", () => {
    expect(labels("ai")).toEqual(["AI21 Labs", "Cloudflare Workers AI", "Mistral"]);
  });
  it("needs every word, in any order", () => {
    expect(labels("china silicon")).toEqual(["SiliconFlow (China)"]);
    expect(labels("mistral china")).toEqual([]);
  });
  it("ignores case, accents and the Turkish dotted and dotless i", () => {
    expect(new Set(["MISTRAL", "MİSTRAL", "mıstral", "mistrál"].map(searchable))).toEqual(new Set(["mistral"]));
  });
});

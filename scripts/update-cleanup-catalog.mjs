// Rebuilds crates/core/src/cleanup/catalog.json, the list of services offered for AI cleanup.
//
//   node scripts/update-cleanup-catalog.mjs [models.json | URL]
//
// The source is the public models.dev catalogue, the one OpenCode uses. Without an argument it is
// downloaded; OpenCode's own copy is ~/.cache/opencode/models.json.
import { readFile, writeFile } from "node:fs/promises";

const source = process.argv[2] ?? "https://models.dev/api.json";
const target = new URL("../crates/core/src/cleanup/catalog.json", import.meta.url);

// Services whose own SDK hides the address of their OpenAI-compatible chat API. The first six are
// also presets and must keep the address used in cleanup/config.rs.
const ADDRESSES = {
  baseten: "https://inference.baseten.co/v1",
  openrouter: "https://openrouter.ai/api/v1",
  google: "https://generativelanguage.googleapis.com/v1beta/openai",
  deepseek: "https://api.deepseek.com/v1",
  openai: "https://api.openai.com/v1",
  groq: "https://api.groq.com/openai/v1",
  "amazon-bedrock": "https://bedrock-runtime.${AWS_REGION}.amazonaws.com/openai/v1",
  aihubmix: "https://aihubmix.com/v1",
  anthropic: "https://api.anthropic.com/v1",
  azure: "https://${AZURE_RESOURCE_NAME}.openai.azure.com/openai/v1",
  "azure-cognitive-services":
    "https://${AZURE_COGNITIVE_SERVICES_RESOURCE_NAME}.cognitiveservices.azure.com/openai/v1",
  cerebras: "https://api.cerebras.ai/v1",
  "cloudflare-ai-gateway":
    "https://gateway.ai.cloudflare.com/v1/${CLOUDFLARE_ACCOUNT_ID}/${CLOUDFLARE_GATEWAY_ID}/compat",
  cohere: "https://api.cohere.ai/compatibility/v1",
  deepinfra: "https://api.deepinfra.com/v1/openai",
  "merge-gateway": "https://api-gateway.merge.dev/v1/openai",
  minimax: "https://api.minimax.io/v1",
  "minimax-coding-plan": "https://api.minimax.io/v1",
  "minimax-cn": "https://api.minimax.cn/v1",
  "minimax-cn-coding-plan": "https://api.minimax.cn/v1",
  mistral: "https://api.mistral.ai/v1",
  perplexity: "https://api.perplexity.ai",
  "salad-cloud": "https://ai.salad.cloud/v1",
  thinkingmachines: "https://tinker.thinkingmachines.dev/services/tinker-prod/oai/api/v1",
  togetherai: "https://api.together.xyz/v1",
  venice: "https://api.venice.ai/api/v1",
  vercel: "https://ai-gateway.vercel.sh/v1",
  xai: "https://api.x.ai/v1",
};
// Their one address serves every model, whichever SDK the catalogue names for it.
const ONE_ADDRESS = new Set(["merge-gateway", "vercel"]);
// No plain API key, or no chat completions API.
const UNSUPPORTED = new Set([
  "github-copilot", "gitlab", "google-vertex", "google-vertex-anthropic", "perplexity-agent", "qvac", "sap-ai-core",
  "watsonx",
]);
const CHAT_SDKS = new Set([
  undefined, "@ai-sdk/openai-compatible", "@ai-sdk/alibaba", "@ai-sdk/mistral", "@openrouter/ai-sdk-provider",
]);

// Models made for something other than answering a chat message.
const OTHER_PURPOSE =
  /embed|rerank|deep-research|codex|realtime|transcri|computer-use|ocr|moderation|content-safety|safeguard|guard|lyria|gpt-audio|-image(-|$)|[-/](live|tts)(-|$)/i;

// Models that answer at once, or whose output limit has no room for thinking. Deprecated ones count
// too: they are not suggested, but may still be in use.
const direct = (model) => !OTHER_PURPOSE.test(model.id)
  && (model.reasoning === false || (model.limit?.output > 0 && model.limit.output < 8192));

// Services that take `reasoning_effort: "none"` for every model whose thinking can be switched off,
// although the catalogue only lists a switch for them.
const NONE_IS_OFF = new Set(["fireworks-ai"]);
// Thinking models that answer at once when asked with `reasoning_effort: "none"`.
const skipsThinking = (provider, model) => (model.reasoning_options ?? []).some((option) =>
  (option.type === "effort" && option.values?.includes("none"))
  || (option.type === "toggle" && NONE_IS_OFF.has(provider.id)));

const template = (url) => url.replace(/\$\{(\w+)\}/g, "{$1}").replace(/\/+$/, "");

function chats(provider, model, url) {
  if (!model.modalities?.input?.includes("text") || !model.modalities?.output?.includes("text")) return false;
  if (model.status === "deprecated" || OTHER_PURPOSE.test(model.id)) return false;
  if (ONE_ADDRESS.has(provider.id) || !model.provider) return true;
  const { npm, api, shape } = model.provider;
  return shape !== "responses" && (shape === "completions" || CHAT_SDKS.has(npm)) && (!api || template(api) === url);
}

const text = /^https?:/.test(source) ? await (await fetch(source)).text() : await readFile(source, "utf8");
const services = Object.values(JSON.parse(text)).map((provider) => {
  const entry = { id: provider.id, name: provider.name, docs_url: provider.doc };
  const address = ADDRESSES[provider.id] ?? provider.api;
  if (UNSUPPORTED.has(provider.id)) return { ...entry, base_url: "", models: [], fixed_temperature: [], direct: [], no_thinking: [] };
  if (!address) throw new Error(`${provider.id} has no address: add it to ADDRESSES or UNSUPPORTED`);
  const base_url = template(address);
  const models = Object.values(provider.models).filter((model) => chats(provider, model, base_url));
  const ids = (list) => list.map((model) => model.id).sort((a, b) => a.localeCompare(b, "en"));
  const fixed_temperature = ids(models.filter((model) => model.temperature === false));
  const answersDirectly = ids(Object.values(provider.models).filter(direct));
  const no_thinking = ids(models.filter((model) => skipsThinking(provider, model)));
  return { ...entry, base_url, models: ids(models), fixed_temperature, direct: answersDirectly, no_thinking };
});
services.sort((a, b) => a.name.localeCompare(b.name, "en", { sensitivity: "base" }) || a.id.localeCompare(b.id, "en"));
// One service per line keeps updates reviewable.
await writeFile(target, `[\n${services.map((service) => JSON.stringify(service)).join(",\n")}\n]\n`);
console.log(`${services.length} services, ${services.reduce((sum, service) => sum + service.models.length, 0)} models`);

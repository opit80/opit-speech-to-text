# AI cleanup in Opit Speech to Text

AI cleanup is optional and off by default. It edits a transcript after the local
hallucination filter and deterministic rules, without translating or summarizing.
Review important names, numbers and facts: a model can still make mistakes.

The **Clean** style restores what you said: it fixes misheard words, punctuation,
hesitation sounds and stutters, and keeps every other word in its place. The app checks
the answer and undoes edits that do not sound like the dictated words, as well as words
the model dropped, added or moved. The check does not run once you edit that style's
prompt. Formal, Casual and AI prompt may reword.

When **Reasoning effort** is empty, Clean asks for no thinking (`none`) from models that
are known to allow it, and repeats the request without it if the service refuses. In our
Turkish dictation tests, thinking was slower and changed more of the speaker's own words.
A value you set is always sent. For a model outside the list, set `none` yourself where
the service accepts it.

## Set up

Open **Settings → Services and API keys**. The second card is AI cleanup: choose a service, paste
its API key and choose **Save and use**. The key is tested in the same step; if the test succeeds,
cleanup is turned on for you. Changing to another service, or to a key-free connection (for example
a local server with **Needs an API key** off), is tested and turned on the same way. A failed test
leaves the **Use** switch as it was, and the Raw style skips the test, so it never turns cleanup on.
The **Use** switch in the card's header turns cleanup on or off immediately; it stays off until the
saved service has a working connection and key. Testing again with an already stored key does not
turn cleanup back on after you switched it off. The trash button removes the stored key.
The first-run wizard has no cleanup step and preserves existing cleanup settings.
Each transcription service also has **Apply AI cleanup** under **Advanced**, on by default; the global
setting must be enabled as well.

Baseten is the recommended fast preset:

- Base URL: `https://inference.baseten.co/v1`
- Model: `deepseek-ai/DeepSeek-V4.1-Flash-Fast`
- Key page: <https://app.baseten.co/settings/api_keys>
- Authentication: `Authorization: Bearer <API key>`

OpenRouter, Google AI Studio, DeepSeek, OpenAI, Groq, local and custom presets are
also available. **All services** opens a searchable list of every service OpenCode offers (324
at the last update). After choosing one, choose its model with **Choose…** or type any other
model name. In that list:

- Services on this computer (for example LM Studio) need no key unless you turn it on.
- A few addresses contain a part in braces, such as `{CLOUDFLARE_ACCOUNT_ID}`. Replace it with your
  own account detail; nothing is sent before that.
- Eight services stay visible but cannot be chosen, because they have no plain API key or no chat
  completions API: GitHub Copilot, GitLab Duo, Vertex, Vertex (Anthropic), Perplexity Agent, QVAC,
  SAP AI Core and watsonx.ai.

The list is built into the app and never downloaded. It comes from the MIT-licensed
[models.dev](https://models.dev) catalogue; `node scripts/update-cleanup-catalog.mjs` refreshes
`crates/core/src/cleanup/catalog.json`. It says what each service publishes; the services were not
tested one by one with this app. For models the catalogue marks as not accepting a temperature, the
app leaves that setting out.

The model is always shown. The URL and the key requirement appear for Custom and Local, for
services on this computer or with an address to complete, and when a saved key reference differs
from the service. Timeout and reasoning also appear when reasoning is set. Hidden values remain
saved and continue to apply;
changing service does not reset timeout or reasoning. Presets are starting values,
not promises of model availability or account access. Unknown model IDs
are accepted. The Google AI Studio preset uses `gemini-3.5-flash-lite` at
`https://generativelanguage.googleapis.com/v1beta/openai`; saved model selections
are kept unchanged. If the cleanup endpoint returns HTTP 404, Opit reports that
the model was not found or is unavailable and asks you to choose another model.
Reasoning effort is omitted by default for compatibility and speed;
use the lowest value the chosen service supports (for example `none`) if needed.
Models that think before they answer get 4096 extra tokens for it, so the answer is not cut off.
This applies to services from the list; for your own server, set a reasoning effort to get them.
The total timeout is 8 seconds for fresh configurations; legacy configurations without
a saved timeout retain 15 seconds. Its valid range is 1–120 seconds.
Connection establishment has its own 3-second timeout. Cleanup makes one attempt,
without entering the transcription retry ladder.

**Test cleanup** sends a fixed short example, including when cleanup is off, and
shows before/after text. Entered keys are stored before testing or saving, then
cleared from the input. When **Test cleanup** stores a newly entered key, it also saves the
connection it tested and, if the test passes, turns cleanup on. A test without a new key changes
nothing: use **Save and use** to apply other form edits.

## What is sent and retained

The configured cleanup endpoint receives the transcript after local rules, the
editing instructions, and a size-limited glossary/context from personal rules
and `rules.prompt_context`. No audio is sent to cleanup.
This is an additional request to a service that may differ from the speech
provider. Its processing, retention and pricing policies apply; text processing
may incur charges. API keys are stored separately from transcription keys, with a distinct reference per
service preset, in Windows Credential Manager or, on Linux, the Secret Service; never in
`config.json`. The key is sent as a bearer
token. Disabling cleanup prevents cleanup requests; an eligible service connection
is warmed with `GET /models` while recording, without sending transcript or audio.

Turkish speech uses Turkish editing instructions. Other languages use English
instructions that explicitly preserve the original language. Provider-detected
language wins, followed by the successful transcription profile's language and
then the interface language. A plain-text custom system prompt replaces the
built-in instructions; the glossary is appended either way. Choose the active style in
the AI cleanup card, on the Dictate page or from the tray; **Edit styles** opens the list with add
and edit actions. Each style editor puts its name and prompt first, with
model, cycling and shortcut options under **More**. Built-in styles provide
**Restore default prompt**. Overrides can change model behavior, so retain the meaning, language and instruction-isolation
requirements if writing your own prompt.

Empty, hallucinated and very short outputs (two words or fewer) skip cleanup.
After successful cleanup, a final term-casing pass preserves glossary spellings
such as `iOS` and `ox_lib` when local rules are enabled. Failed, empty, truncated
or excessively long answers keep the rules-applied transcript and show an amber
overlay with the failure kind. Escape during cleanup cancels the dictation before
paste. Cleanup time contributes to history latency.

When history is enabled, it keeps the speech provider's raw transcript and final
text, plus `cleanup_status` (`ok`, `failed`, `skipped`) and the attempted model.
Old rows have null cleanup metadata. Home and History indicate successful/failed
cleanup. History switches between raw and final text; copying uses the displayed
version. The pre-cleanup rules-applied intermediate text is not stored separately.

## Local model

Choose the local preset for an existing Ollama server at
`http://127.0.0.1:11434/v1`; select an installed chat-capable model (the preset
suggests `qwen3:4b`). For an existing llama.cpp server, change the base URL to
`http://127.0.0.1:8080/v1` and enter its served model ID. Turn **Needs API key** off
for a server without authentication. Saving the connection tests it and turns cleanup on
only if the test succeeds.
Opit does not install, download or launch local models. With a loopback endpoint,
cleanup stays on this computer; the speech provider still receives audio unless
the transcription profile also uses a local server. Prefer HTTPS for remote
endpoints. Plain HTTP sends transcript and any bearer key without transport
encryption.

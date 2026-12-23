# Gemini Transcribe in Opit Speech to Text

Choose **Settings > Services and API keys > Google Gemini**, paste a Google AI Studio key and select
**Save and use**. The key is stored in the system credential store under its own name; a Google key
saved for AI cleanup is a separate entry and is not shared.

The preset uses `provider: "gemini"`, endpoint `https://generativelanguage.googleapis.com/v1beta`,
model `gemini-transcribe-1`, Turkish (`tr`), mono WAV and plain JSON.

Requests use `POST /interactions` with the `x-goog-api-key` header and inline base64 audio:

- `language_codes` carries the selected language; **Detect automatically** omits it.
- `custom_vocabulary` carries up to 1,000 terms from the personal rules while **Send keywords** is on
  (the preset turns it on). Prompt context is not sent.
- `store: false` is always sent, because the API otherwise keeps interactions on the server.

A reply without output steps means that the audio contained no speech. Google reports a wrong key as
HTTP 400 with the reason `API_KEY_INVALID`; the app shows it as a rejected key. Response bodies never
enter errors, and redirects are refused so keys and audio stay at the configured endpoint.

**Test connection** and warm-up only perform `GET /models/<model>`; they never upload audio.

Limits: no live text, speaker labels or timestamps, so SRT export is unavailable with this service.
Google's free plan limits the requests per day, and submitted data may be used to improve Google
products; set a fallback service for the day the limit is reached. See
[pricing](https://ai.google.dev/gemini-api/docs/pricing).

API contract: [Transcription](https://ai.google.dev/gemini-api/docs/transcription).

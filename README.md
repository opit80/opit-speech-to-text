<h1 align="center">
  <img src="docs/assets/readme/hero.webp" width="100%" alt="Opit Speech to Text: open-source voice dictation for Windows and Linux. Press a shortcut, speak, and your words land at the cursor.">
</h1>

<p align="center">
  <b>Open-source voice typing for Windows and Linux, on your own API key.</b><br>
  Speak in any app and the text appears at your cursor. No account, no subscription, no telemetry.
</p>

<p align="center">
  <a href="https://github.com/opit80/opit-speech-to-text/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/opit80/opit-speech-to-text?style=flat-square&labelColor=0a0a0a&color=555555"></a>
  <a href="https://github.com/opit80/opit-speech-to-text/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/opit80/opit-speech-to-text/ci.yml?branch=main&style=flat-square&label=CI&labelColor=0a0a0a"></a>
  <img alt="Platforms: Windows and Linux" src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux-555555?style=flat-square&labelColor=0a0a0a&color=555555">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-555555?style=flat-square&labelColor=0a0a0a&color=555555"></a>
</p>

<p align="center">
  <a href="https://github.com/opit80/opit-speech-to-text/releases/latest"><b>Download</b></a> ·
  <a href="docs/guides/using-the-app.md">User guide</a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="docs/releases/0.5.1.md">What's new in 0.5.1</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/dictate-dark.webp">
    <img src="docs/assets/readme/dictate-light.webp" width="88%" alt="The Dictate page while it listens: a stop button with a live waveform, the speech service, cleanup service and style, and the latest dictations below.">
  </picture>
</p>

## How it works

1. **Press** your shortcut. A small panel shows the waveform and the elapsed time.
2. **Speak**. Music and videos in other apps are turned down until you finish.
3. **Press again**. The audio goes to the speech-to-text service you chose and the text is pasted at
   your cursor. It also stays in your local, searchable history.

## Download

| Platform | File | Notes |
|---|---|---|
| Windows 10 / 11 (x64) | `opit-speech-to-text_<version>_x64-setup.exe` | Per-user install, no admin prompt. Not code-signed yet, so SmartScreen may ask you to confirm. |
| Linux (x86_64), any distro | `opit-speech-to-text_<version>_amd64.AppImage` | `chmod +x` and run. |
| Debian / Ubuntu (amd64) | `opit-speech-to-text_<version>_amd64.deb` | `sudo apt install ./opit-speech-to-text_<version>_amd64.deb` pulls in the dependencies. |

All files are on the [latest release](https://github.com/opit80/opit-speech-to-text/releases/latest),
together with `SHA256SUMS`. The Windows installer and the AppImage update themselves from inside
the app, and only accept an update whose signature matches the key built into it; the deb is
updated by installing the newer package. A setup wizard opens on the first start and walks you
through language, provider, microphone and shortcut.

> [!NOTE]
> **Your key, your provider, your data.** Audio goes only to the transcription provider you
> pick (and its fallback, if you set one). Text goes to an AI service only when you turn on AI
> cleanup, Ask or translation. API keys live in the system credential store (Windows Credential
> Manager, or the Secret Service on Linux), never in a file. History stays on your computer.
> There is no telemetry, and the update check can be turned off.

## Features

| Feature | What it does |
|---|---|
| **Dictate anywhere** | One global shortcut for every app; toggle, or hold to talk on Windows. Paste at the cursor or keep the text on the clipboard. |
| **Choose the speech service** | ElevenLabs Scribe v2, Groq Whisper, OpenAI, Deepgram Nova-3, Google Gemini Transcribe or any OpenAI-compatible server, with an optional fallback. Offline Whisper models on Windows. |
| **AI cleanup** | Optional: fixes misheard words and punctuation, or rewrites in the style you pick. Works with the services in the models.dev catalogue, a local server such as Ollama, or your own endpoint. |
| **See what was pasted** | The panel shows the pasted text for a moment. On Windows it underlines words that the system's spell checker does not know. |
| **Voice commands** | Ask a question, dictate straight into another language or, on Windows, rewrite the selected text by voice. |
| **Audio and video files** | Transcribe recordings to text or SRT subtitles in the app or with the `opit` command line. |
| **Your dictionary** | Names, terms and corrections that are applied to every dictation. |
| **English and Turkish** | Interface in both languages, light and dark themes. Dictation works in the languages of your speech service. |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/services-dark.webp">
    <img src="docs/assets/readme/services-light.webp" width="49%" alt="Services and API keys: tiles for ElevenLabs, Groq, OpenAI, Deepgram, local and custom speech-to-text services, with the API key and model below.">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/dictionary-dark.webp">
    <img src="docs/assets/readme/dictionary-light.webp" width="49%" alt="The Dictionary page with personal terms and corrections.">
  </picture>
</p>

## Speech-to-text and AI services

| Transcription | Default model | AI cleanup | Default model |
|---|---|---|---|
| ElevenLabs Scribe v2 (recommended) | `scribe_v2` | Google AI Studio | `gemini-3.5-flash-lite` |
| Groq | `whisper-large-v3` | OpenRouter | `google/gemini-2.5-flash-lite` |
| OpenAI | `gpt-transcribe` | Groq | `llama-3.1-8b-instant` |
| Deepgram | `nova-3` | OpenAI | `gpt-4.1-mini` |
| Google Gemini | `gemini-transcribe-1` | DeepSeek, Baseten, Ollama and more | see [AI cleanup](docs/guides/ai-cleanup.md) |
| Local, offline (Windows) | `ggml-large-v3-turbo-q5_0` | | |
| Any OpenAI-compatible server | your choice | Any OpenAI-compatible server | your choice |

## Platform notes

**Windows.** Any key or combination can be the shortcut, captured by pressing it; push-to-talk
and Esc-to-cancel work everywhere. The app starts with Windows once setup is finished.

**Linux.** Shortcuts are registered with the desktop itself, so they work on Wayland without
reading your keyboard: KDE Plasma and GNOME are set up automatically from Settings, other X11
desktops use a native grab, and on other Wayland desktops you bind the shown command yourself.
Linux shortcuts toggle (there is no push-to-talk). Text is typed through the desktop's Remote
Desktop portal, with `ydotool` and the clipboard as fallbacks. Media ducking uses `pactl`.
Version 0.2.0 was tested on KDE Plasma 6 (Wayland); GNOME and X11 are implemented but not yet
verified on a real desktop. See [Linux shortcuts](docs/guides/linux-shortcuts.md).

## Command line

The `opit` tool controls the running app and works with your stored settings:

```sh
opit toggle                                   # start or stop a dictation
opit transcribe meeting.mp3 --srt -o meeting.srt
opit history list --limit 5
```

It ships with the app (`/usr/bin/opit` in the deb). See the [CLI guide](docs/guides/cli.md).

## Questions

**Is it free?** The app is free and open source. Your speech service bills you for its API according
to its own prices; offline models on Windows cost nothing.

**Does it work offline?** On Windows, yes, with a downloaded Whisper model. See
[Local transcription](docs/guides/local-transcription.md).

**Where does my voice go?** From your computer straight to the service you chose. There is no server
of ours in between.

**How do updates work?** The app looks for a new version once a day and shows a banner. It installs
when you press **Install and restart**. The deb package is updated by installing the newer one.

## Documentation

- [User guide](docs/guides/using-the-app.md): setup, pages, settings, data folders, updates and uninstalling
- [AI cleanup](docs/guides/ai-cleanup.md) · [Voice modes](docs/reference/voice-modes.md) · [File transcription](docs/guides/file-transcription.md) · [Local transcription](docs/guides/local-transcription.md)
- [Linux status](docs/development/linux-status.md) and [known issues](docs/development/known-issues.md)
- [All documentation](docs/README.md)

## Building from source

Rust 1.90+, Node 24 and Tauri CLI 2.12.0. On Linux you also need the GTK/WebKit development
packages listed in the guide.

```sh
cd ui && npm ci && cd ..
cargo tauri dev        # run with the Vite dev server
cargo test --workspace
```

Full instructions, the browser preview and the Linux gate are in
[Building](docs/development/building.md); maintainers release with
[Releasing](docs/release/RELEASING.md).

## Contributing

Issues and pull requests are welcome; read [CONTRIBUTING.md](CONTRIBUTING.md) first. Report
security problems privately as described in [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE) © opit80

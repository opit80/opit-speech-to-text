# Using Opit Speech to Text

Opit Speech to Text is a tray app for Windows 10/11 and Linux. Press a shortcut, speak, and the
transcript is pasted where your cursor is or left on the clipboard. Transcription uses your own API
key. This guide covers both platforms; [Linux differences](#linux-differences) lists what changes on
Linux.

## First run

The app puts an icon in the tray and opens its window. A setup wizard opens on the first start:

1. **Language**: the language of the app's menus and messages (English or Turkish). The language
   you dictate in is set per profile.
2. **Provider**: ElevenLabs Scribe v2 (recommended), Groq, OpenAI, Deepgram, Google Gemini,
   a local model (Windows only) or your own OpenAI-compatible server. Paste your API key and test the connection.
3. **Microphone**: pick a device and check that the level meter moves.
4. **Shortcut**: choose the dictation shortcut and, on Windows, the mode. The Windows default is
   **Right Ctrl + Right Shift**; the Linux default is `Ctrl+Shift+F9`. On Linux, **Test command**
   checks that the shortcut command reaches the running app before **Next** is enabled.
5. **Context and startup**: optionally describe what you dictate, and choose whether the app
   starts when you sign in.
6. **Try it**: dictate one sentence into a text editor, or start a test from the wizard itself.

**Skip** moves past only the current step and keeps its saved settings; unsaved provider drafts are
discarded. It never finishes setup. Use **Finish** (or **Finish without trying**) on the last step.
Until then, the wizard opens again whenever the window opens. The wizard has no AI cleanup step and
does not change saved cleanup settings.

## Dictating

Press the shortcut, speak, then press it again. On Windows you can also tap **Ctrl** alone to stop,
**Esc** cancels, and push-to-talk mode lets you hold the shortcut while you speak. A dictation
started from the app's own window goes to the clipboard instead of being pasted.

The latest dictation stays on the clipboard by default, and each new dictation replaces it. To bring
back the previous clipboard after automatic pasting, enable **Restore the clipboard after pasting**
in Settings → Text insertion.

## Pages

The sidebar has Dictate, Files, Dictionary and Settings.

| Page | What it does |
|---|---|
| Dictate | A start/stop button with the current state, a service switch when two or more transcription services exist, a style switch when AI cleanup is on, and every stored dictation below, grouped by day. Search matches Turkish letters loosely (`ı`/`i`, `ş`/`s` …). Each dictation is one line with a copy button; open it to read all of it, edit it, delete it, play its audio when audio saving is on, or select a misrecognised word and use **Add to dictionary**. Warns when the active service has no API key. |
| Files | Transcribe an audio or video file with the active service while dictation stays available. See [File transcription](file-transcription.md). |
| Dictionary | Words to spell correctly and misheard words with their correction, stored in `user.yaml`. **Replacements and silence phrases** holds the remaining rules. **Advanced** has number spelling, a text preview, the context sentence with its prompt budget, and raw YAML editing. |
| Settings | Eight pages: Shortcuts, Microphone and recording, Services and API keys, Styles and translation, Ask an agent, Text insertion, History and privacy, and General. |

Closing the window keeps the app running in the tray; open it again from the tray icon. It returns
to the size and place it had.

## Settings

Most Settings controls and the dictionary save immediately; a removed dictionary entry can be taken
back for a few seconds. AI cleanup, Ask, transcription services and the dictionary's raw YAML view
have a save button, and the app asks before you leave them with unsaved changes.

| Settings page | What it holds |
|---|---|
| Shortcuts | Every shortcut in one list, the shortcut switch and the toggle or push-to-talk mode. |
| Microphone and recording | Microphone and its test, recording limit, live text, sounds, status overlay position and other apps' sound. |
| Services and API keys | Both services a dictation passes through, one below the other. **Speech to text**: pick a service, store or remove its API key, set model and language, test the connection; address, prompt options, a fallback service and a second account are under **Advanced**. **AI cleanup**: its service, API key, on/off switch and active style. A check marks the service in use. A new speech service is used only after its key passes the test, or when you choose **Use this service**. |
| Styles and translation | The cleanup styles and the target language of **Dictate and translate**. |
| Ask an agent | The agent that answers spoken requests, its API key or CLI permissions, and where the answer goes. |
| Text insertion | How text is inserted, what happens afterwards, and per-app rules on their own page. |
| History and privacy | What is stored and for how long, clearing the history, and Usage: dictation count, recording time, written characters and average processing time. Usage counts only retained history; it is not provider billing or quota. |
| General | Interface language, theme, startup, updates and folders. |

With AI cleanup on, the dictation page also switches the cleanup service (those with a stored key) and
its style. The first entry of each list opens the page where that choice is edited.

After a paste the status overlay shows the pasted text, or its beginning, for 2 to 10 seconds
depending on its length. On Windows, words that the system's spell checker does not know in the
dictated language are underlined; English words and your dictionary entries are not. The check runs
on your computer and needs the language's spelling dictionary, which Windows installs with the language.

Style shortcuts are in each style editor's **More** section. Service forms keep format, processing and
fallback options under **Advanced**. Hidden settings retain their saved values and continue to apply.

**AI cleanup** is optional. Saving a working key turns it on; see [AI cleanup](ai-cleanup.md).

**Media while recording.** **Pause or lower media while recording** is on by default. Its mode, in
Settings → Microphone and recording, defaults to lowering (ducking) other apps' volume to 50%
of their own level; **Pause** pauses media that is playing and resumes only that afterwards.

**Number spelling.** Dictionary → Advanced → **Write numbers as words** spells standalone integers in Turkish or
English, following the profile that produced the transcript (including fallback). It defaults off,
needs the profile's **Apply rules** option, preserves the raw transcript, and leaves dates, times,
decimals, leading-zero identifiers and unsupported languages unchanged. For example, `12 kişi`
becomes `On iki kişi`; turning the switch off preserves the provider's output.

**Personal rules and silence filtering.** Corrections, replacements and terminology come only from
your personal `user.yaml`; existing files keep the same format. The app has no built-in rule packs
or in-app Guide page. Known whole-output silence hallucinations (including repeated stock phrases)
are still filtered for audio of at most six seconds when **Apply rules** is on.

## Shortcuts

**Windows.** Single letters and modifiers, navigation, punctuation, numpad, media, Windows keys and
combinations can be selected. Capture by pressing the keys, or build a chord with **Choose a key
from the list** → **Add key** → **Apply shortcut**. The keys retain their normal function in other
apps; system shortcuts can be intercepted by Windows. Hardware-only keys such as Fn are unavailable,
and Num Lock affects numpad keys. If Escape is part of the configured shortcut, cancel a dictation
from Home instead. Capture ends after 30 seconds or when focus leaves the capture field.

**Linux.** Shortcuts are registered with the desktop as commands. Pick a ready-made combination,
record one in the window or type it, then choose **Install** on KDE and GNOME (**Apply shortcut**
on other desktops). See
[Linux shortcuts](linux-shortcuts.md).

## Where settings live

| | Windows | Linux |
|---|---|---|
| Settings and data | `%APPDATA%\opit-speech-to-text\` | `$XDG_CONFIG_HOME/opit-speech-to-text/` (normally `~/.config/opit-speech-to-text/`) |
| API keys | Windows Credential Manager, entries ending in `.opit-speech-to-text` | Secret Service through `secret-tool`, with attributes `service opit-speech-to-text` and `key_ref <reference>` |

The data folder holds `config.json` (settings and profiles), `window.json` (size and place of the
window), `rules/user.yaml` (your personal
rules), `history.db`, `audio/` (only when audio saving is on) and `logs/` (7 days). On Windows,
downloaded local models are kept in `%LOCALAPPDATA%\opit-speech-to-text\local\`. On Linux, media
ducking keeps a small `media-duck.json` recovery record in the data folder so that volumes can be
restored after a crash. API keys never go into `config.json`. The logs never contain what you said
or your keys.

## Start at login

The start-at-login switch (on by default) is applied when the setup wizard is finished, never
before. Debug builds never register it.

- **Windows** (**Start with Windows**): writes
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value `Opit Speech to Text`.
- **Linux** (**Start with Linux**): writes the XDG autostart entry
  `$XDG_CONFIG_HOME/autostart/io.github.opit80.opit-speech-to-text.desktop` (normally under
  `~/.config/autostart/`). For an AppImage it points at the AppImage file, not its temporary mount.

Turning the switch off removes the entry.

## Updates

The Windows installer and the Linux AppImage update themselves. The app asks GitHub for a newer
version 20 seconds after it starts and then once a day while it runs. Settings → General
→ **Check for updates automatically** controls this; turn it off and the app never contacts GitHub
on its own (**Check now** still works).

When a newer version exists, a banner and Settings → General offer **Install and
restart**. The app downloads the update, checks its signature against the key built into it, and
installs it: on Windows it runs the installer with a small progress window, on Linux it replaces
the AppImage. It then starts again. Your settings, history, rules and API keys are kept. The button
is disabled while a dictation is recording, transcribing or pasting: finish the dictation first.

The Linux deb package and other non-AppImage Linux installs do not update themselves: Settings
shows that updates come from your package manager. On Windows you can also update by hand:
download the newer installer and run it over the old one.

## Uninstall

### Windows

Windows Settings → Apps → Installed apps → *Opit Speech to Text* → Uninstall.

The uninstaller always removes the program, its shortcuts and the "Start with Windows" entry. Tick
**Delete the application data** to also remove:

- `%APPDATA%\opit-speech-to-text\` (settings, `rules\user.yaml`, history, audio, logs),
- downloaded local models in `%LOCALAPPDATA%\opit-speech-to-text\local\`,
- the WebView data in `%LOCALAPPDATA%\io.github.opit80.opit-speech-to-text`,
- the preset and current profile API keys in Windows Credential Manager. Keys orphaned by an
  earlier configuration reset may remain; remove these manually as described below.

**Back up `rules\user.yaml` first if you want to keep your rules.**

If you uninstalled without ticking the box, the data stays for a reinstall. To remove it by hand,
delete the folders above and the Credential Manager entries whose names end in
`.opit-speech-to-text`: list them with `cmdkey /list`, then delete each one, for example
`cmdkey /delete:groq.opit-speech-to-text`.

### Linux

Before removing the app, turn off **Start with Linux** and use **Remove** on each installed
shortcut in Settings, so that Opit's autostart entry and desktop shortcut entries are removed.

- **deb**: remove the package with your package manager (for example `sudo apt remove
  opit-speech-to-text`; check the installed name with `dpkg -l | grep -i opit`).
- **AppImage**: delete the AppImage file.

Removing the app never deletes your data. To remove it by hand, delete
`~/.config/opit-speech-to-text/` (or the folder under `$XDG_CONFIG_HOME`) and clear each stored key,
for example `secret-tool clear service opit-speech-to-text key_ref groq`. **Back up
`rules/user.yaml` first if you want to keep your rules.**

## Privacy

- Recorded audio goes only to the transcription provider of the active profile, or to its fallback
  profile if you set one and the first attempt fails.
- When AI cleanup is on, the transcript (after local rules) goes to the cleanup service you
  configured. Voice edit and dictate-and-translate also send text to that cleanup connection when
  you use them. Ask sends your request to the Ask agent you configured. No audio is sent to these
  services.
- Local model downloads happen only when you ask for them. Local models are available on Windows
  only.
- The update check to GitHub can be turned off (see [Updates](#updates)).
- There is no telemetry. The logs never contain what you said or your API keys.

## Linux differences

Linux builds ship as an AppImage and a deb package. The owner has used the app on KDE Plasma
(Wayland). GNOME and X11 paths are implemented but not yet desktop-verified; see
[Linux status](../development/linux-status.md).

- **Toggle only.** Desktop command shortcuts deliver presses, not releases, so there is no
  hold-to-talk. A saved hold preference acts as toggle and is kept unchanged.
- **Cancel.** The cancel shortcut is optional and empty by default; Escape is not grabbed during
  recording. Cancel from the overlay or tray, or install a cancel shortcut.
- **Media.** Duck lowers each playing stream through `pactl` (PipeWire with pipewire-pulse, or
  PulseAudio); Pause uses `playerctl`. Missing helpers produce a warning, not a dialog.
- **Pasting.** On Wayland, Opit asks for keyboard access through the RemoteDesktop portal and types
  the paste keys through libei, then tries `ydotool`, then leaves the text on the clipboard with a
  notification. Each app launch asks for the portal permission on its first paste. On X11 it uses
  XTest. The clipboard uses `wl-clipboard` on Wayland and `xclip` on X11. The **Type** paste method
  is not offered. Results that could not be delivered stay on the Dictate page for this session.
- **Overlay.** A native GTK status panel: a layer-shell surface on Wayland compositors that support
  it, a dock window on X11. Without a supported surface, status appears as notifications.
- **Tray.** GNOME needs an AppIndicator extension for the tray icon. Without a tray, the main window
  is the access point and closing it quits the app.
- **Not available on Linux:** local models, voice edit of selected text (it refuses safely), and
  per-app rules outside X11 sessions.

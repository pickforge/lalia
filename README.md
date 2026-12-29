<p align="center">
  <img src="assets/branding/lalia-hero-plate.svg" alt="Pickforge Lalia" width="100%">
</p>

# Pickforge Lalia

Dictation for Linux and Android (formerly PickScribe). Tap Right Alt, speak, and tap it again. Lalia transcribes your speech locally on your GPU, optionally cleans the text with Claude, and pastes it into the active app. An [Android app](#android) is in development.

<p align="center">
  <img src="assets/branding/lalia-diptych-plate.svg" alt="Calliope writing on a marble tablet" width="100%">
</p>

A small capsule floats at the bottom of your screen while you dictate. It animates sound waves while listening and pulses while processing. Whisper transcribes as you speak rather than waiting for you to stop, so the capsule shows the latest words it heard. It never steals keyboard focus, and mouse clicks pass straight through.

| Shortcut | What it does |
| --- | --- |
| Right Alt | Start or stop dictation with AI cleanup. Shows ember-colored bars. |
| Shift + Right Alt | Start or stop raw dictation. Pastes the raw transcript and keeps it on your machine. Shows marble-colored bars. |
| Esc | Discard the active recording. |

Right Alt triggers only when tapped alone, so AltGr characters, Alt shortcuts and dragging with the mouse keep working. Hold Shift with Right Alt to use raw mode.

Esc still passes through to the focused app. It does nothing in Lalia while the capsule is processing.

The capsule uses the Pickforge v3 (*Marble and Ember*) colors, matching the Android app.

## Requirements

Lalia requires Wayland with wlr-layer-shell support, such as Hyprland, other wlroots compositors, or KDE. On Hyprland, Lalia reads the focused window to choose the paste shortcut and runs the focus guard. On other compositors, it always pastes with Ctrl+V and skips the focus guard.

On Arch Linux:

```bash
sudo pacman -S --needed rust cmake clang shaderc vulkan-headers vulkan-icd-loader gtk4 gtk4-layer-shell pipewire alsa-lib wl-clipboard wtype minisign libnotify
sudo usermod -aG input "$USER"
```

Log out and back in after joining the `input` group. Lalia reads Right Alt directly from the keyboard, so you do not need compositor keybindings.

You also need a Vulkan driver for your GPU, such as `vulkan-radeon` for AMD.

## Install

```sh
curl -fsSL https://pickforge.dev/lalia/install.sh | sh
```

The installer verifies the signed release manifest with `minisign` or `rsign` and checks the Linux download against its SHA-256. It downloads the Whisper large-v3-turbo model once (1.6 GB) and checks its SHA-256. It installs `~/.local/bin/lalia`, creates the `pickscribe` alias and starts `lalia.service` through your systemd user manager. It never needs `sudo`.

Desktop releases target x86_64 Linux with AVX2, FMA and F16C. They link against the system GTK4, gtk4-layer-shell and Vulkan loader. Use a current distribution such as Arch. There is no Windows or macOS desktop build.

> **Compatibility:** The `pickscribe` command alias and `pickscribe.service` systemd alias remain supported for at least two minor releases or six months (removable no earlier than `v1.0.0`). Existing settings, keys, dictionary, history, and models in `~/.config/pickscribe` and `~/.local/share/pickscribe` stay in place. Lalia never moves or deletes them silently.

To build from source instead, clone the repository and run `scripts/install.sh --from-source`. Run the same command after `git pull` to update.

## Updates

A release build checks for a new version when it starts and every hour. It never downloads one on its own. When a new version appears, Lalia sends a desktop notification if `notify-send` is available. The Omarchy widget and `lalia status` show the available version. Use `lalia update --check` for a manual check. Run `lalia update`, or use "Restart to update" in the widget. Lalia checks the release signature and the SHA-256 of the download, replaces the binary, keeps the old one as `lalia.prev`, and restarts when no dictation is running. Set `update_check = false` in `pickscribe.toml`, or `LALIA_NO_UPDATE_CHECK=1` (legacy `PICKSCRIBE_NO_UPDATE_CHECK=1` also works), to turn the check off. Builds from source never update themselves.

## Uninstall

Run `lalia uninstall --dry-run` to list the files. Finish dictation, then confirm with `lalia uninstall --yes`. This stops the user service and removes its unit, startup link, matching aliases, executable and unchanged Omarchy widget files. A custom service unit blocks removal. Settings, keys, history, dictionary, models and previous binary backups stay in place.

## AI cleanup

To enable AI cleanup, create an Anthropic API key in the [Anthropic console](https://console.anthropic.com/). Use a dedicated key with a low spend limit. Save it to `~/.config/pickscribe/env`:

```bash
mkdir -p ~/.config/pickscribe
printf 'ANTHROPIC_API_KEY=%s\n' 'sk-ant-...' >> ~/.config/pickscribe/env
chmod 600 ~/.config/pickscribe/env
```

Lalia reads the key before each dictation, so no restart is needed. Without a key, Right Alt pastes the raw transcript and the capsule says so.

## Settings

Settings live in `~/.config/pickscribe/pickscribe.toml`. Every setting is optional:

```toml
# Languages you speak. Lalia picks the most likely one for each recording.
languages = ["pt", "en"]

# Extra cleanup rules, added to the built-in ones.
cleanup_instructions = "Write numbers as digits."

cleanup_model = "claude-haiku-5-5"
# low, medium, high, xhigh, or max. xhigh and max need cleanup_thinking = true.
cleanup_effort = "low"
cleanup_thinking = false

# Recent dictations to keep. 0 keeps none.
history_limit = 500

# Look for misheard words after this many AI dictations. 0 turns it off.
review_every = 10

whisper_model = "/home/you/.local/share/pickscribe/models/ggml-large-v3-turbo.bin"
max_recording_secs = 300
# Unload the Whisper model from GPU/RAM after this many idle seconds. 0 keeps it loaded.
idle_unload_secs = 30
```

Restart the service after editing settings with `systemctl --user restart lalia`. The unit alias `systemctl --user restart pickscribe` also works.

## Dictionary

Store names and terms to spell exactly in `~/.config/pickscribe/dictionary.txt`, one per line. Write a correction as `Bitforge -> Pickforge` when Whisper hears the left side and you meant the right side. Lalia passes your terms to Whisper, replaces each correction in the transcript, and sends both to AI cleanup. Changes apply on the next dictation.

```bash
lalia dict add Pickforge
lalia dict add Pickforge --heard Bitforge
lalia dict remove Pickforge --heard Bitforge
```

AI coding agents can maintain your dictionary through `lalia mcp`, an MCP server with tools to list, add, and remove entries. Register it once:

```bash
claude mcp add --scope user lalia -- ~/.local/bin/lalia mcp
codex mcp add lalia -- ~/.local/bin/lalia mcp
```

Existing registrations pointing to `~/.local/bin/pickscribe mcp` keep working through the `pickscribe` compatibility symlink.

The MCP server asks agents to check with you when a word in your message looks misheard and record the correction only after you confirm it.

Lalia also scans for misheard words automatically. After every 10 AI dictations, it sends those transcripts and the words Whisper was unsure about to Claude to spot likely misheard names or terms. Each finding triggers a notification. Click the notification to open the Omarchy panel, where you can add the entry to your dictionary or ignore it. Nothing changes until you accept a suggestion, and ignored suggestions never return. Raw dictations are never reviewed. Outside Omarchy, run `lalia suggestions`, then `lalia suggestions accept ID` or `ignore ID`. Run `lalia review` to trigger a review now.

## History

Lalia stores recent dictations so your text survives when no text field has focus. Run `lalia history` to list entries and `lalia history copy ID` to place one back on the clipboard. Remove entries with `lalia history delete ID` or clear all history with `lalia history clear`.

## Omarchy

On Omarchy, the install script also installs a bar widget. Enable it once with `omarchy plugin enable pickforge.lalia`. Its Calliope icon pulses ember while listening and shows when Lalia is processing. Open its panel to inspect dictation history, your dictionary, suggested corrections, and recent timings.

## Android

The Android app in `mobile/` floats a bubble over the text field you type in. Tap the bubble, speak, and tap it again. Whisper Large Turbo transcribes locally on your phone, processing each segment at pauses while you speak, then inserts the final text at the cursor. You can switch to the faster Nemotron streaming model to see live text beside the bubble. The app has no AI cleanup yet.

Drag the bubble onto the X to snooze it or hide it for one app. Drop it anywhere else and it slides to the nearest screen edge so it stays off your text. Password fields never show the bubble.

Download `lalia-android-arm64-v8a.apk` from the [latest release](https://github.com/pickforge/pickscribe/releases/latest) and open it on your phone. The app checks for a new version whenever you open it. One tap downloads the update, verifies its SHA-256 hash, and opens the Android installer.

To build from source, set up the Android SDK with the NDK, CMake 4.1.2, and [fvm](https://fvm.app). Connect a phone and run:

```bash
cd mobile
fvm flutter run --release
```

On Snapdragon phones, Whisper runs about five times faster on the NPU than on the CPU. NPU builds require Qualcomm's Hexagon SDK at `HEXAGON_SDK_ROOT`. The `ghcr.io/snapdragon-toolchain/arm64-android:v0.8` image includes a copy at `/opt/hexagon/6.7.0.0`. Builds without it run Whisper on the CPU.

On first launch, the setup screen requests microphone access, the accessibility service that draws the bubble, and a model to download.

## Commands

```bash
lalia                         # run the daemon (the service does this)
lalia toggle [--raw]          # same as tapping Right Alt (or Shift + Right Alt)
lalia cancel                  # same as Esc
lalia transcribe file.wav     # transcribe a 16 kHz mono WAV and print the text
lalia transcribe --clean f.wav  # same, with AI cleanup
lalia clean [--effort low] < t.txt  # clean a transcript from stdin
lalia status                  # the daemon state as one JSON line
lalia watch                   # the same, live, one line per change
lalia update [--check]        # check for or install a new signed release and restart
lalia uninstall [--dry-run | --yes]  # preview or confirm removal and keep user data
```

### Transcribing from another program

A program running as you can send speech to the daemon and get the text back, which skips loading the model again while it is still in memory. Connect to `$XDG_RUNTIME_DIR/lalia.sock` and exchange lines:

```text
> transcribe 352000                    the size in bytes, up to 20 minutes of sound
< {"state":"ready"}
> ...                                  16 kHz mono 16-bit little-endian samples, no WAV header
< {"state":"heard","text":"..."}
```

Instead of `ready`, Lalia answers `dictating` while you dictate, `busy` while it serves another program, or `refused` for a wrong size. Your dictation always comes first: when it starts after `ready`, the request ends with `interrupted` and no text, and you can ask again later. `failed` means the transcription broke. Closing the connection cancels the request. Older versions close the connection without an answer.

Use `toggle` and `cancel` to bind other shortcuts in your compositor. View logs in the journal with `journalctl --user -u lalia`.

## Privacy

Audio never leaves your machine. With Right Alt, Lalia sends the transcript text and your dictionary to the Anthropic API for cleanup, and sends them again later for the misheard-word review. With Shift + Right Alt on either tap, transcript text never leaves your machine. In AI mode, Lalia opens the HTTPS connection to Anthropic when recording starts, before any text exists.

Release builds request the latest release manifest from GitHub at startup, every hour, and when you run `lalia update --check`. Updates download only when you ask for one. GitHub sees your IP address and Lalia version, and nothing else. Turn automatic checks off with `update_check = false` or `LALIA_NO_UPDATE_CHECK=1`.

Speech that another program sends through the control socket is transcribed on your machine with your dictionary, and the text goes back to that program only. It never reaches Anthropic, and Lalia saves neither the audio nor the text.

Recent dictations stay in `~/.local/share/pickscribe/history.jsonl`, readable only by you. Set `history_limit = 0` to keep none. Clipboard managers, such as Omarchy's clipboard history, keep their own copies of pasted text. See [SECURITY.md](SECURITY.md).

The Android app in `mobile/` keeps audio and text on the phone and never saves audio. Its network traffic is limited to the GitHub update check when you open the app, the update download when you tap it, and model downloads from Hugging Face. Whisper models come from [ggerganov/whisper.cpp](https://huggingface.co/ggerganov/whisper.cpp). NVIDIA Nemotron 3.5 ASR streaming comes from [csukuangfj2/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11](https://huggingface.co/csukuangfj2/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11) under the [OpenMDW-1.1](https://openmdw.ai/license/1-1/) license. Because the app pastes through the clipboard and leaves text there, a keyboard's clipboard history or cross-device clipboard sync may keep a copy. See [SECURITY.md](SECURITY.md#android-app).

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

For the Android app, run these checks in `mobile/`:

```bash
fvm dart format --output=none --set-exit-if-changed .
fvm flutter analyze
fvm flutter test
```

## License

MIT © 2026 Pickforge Studio

---

<p align="center">
  <a href="https://pickforge.dev">
    <img src="assets/branding/pickforge-studio-footer.svg" alt="Pickforge Studio" width="100%">
  </a>
</p>

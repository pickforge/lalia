# Security policy

Pickforge Lalia (formerly PickScribe) is a Linux dictation daemon with an Android app in development. The daemon records microphone audio while you dictate, transcribes it locally with Whisper, optionally cleans the transcript with Claude, and pastes the result into the focused app.

## What leaves the machine, and when

| Data | Leaves the machine? | When |
| --- | --- | --- |
| Microphone audio | Never | Transcribed locally. The microphone opens only while a recording runs. |
| Audio and text of a socket request | Never | A program running as you can ask for a transcription. The text goes back to that program only, with no cleanup, review, or history. |
| Transcript text | Only after Right Alt (cleanup mode) | Sent to the Anthropic Messages API for cleanup. Shift + Right Alt on either tap never sends it. |
| Dictionary | Only after Right Alt (cleanup mode) | Terms and corrections travel with the transcript to guide cleanup. |
| AI dictations (review) | Every `review_every` AI dictations | Sent again with words Whisper was unsure about to catch misheard terms. Raw dictations are never reviewed. Set `review_every = 0` to disable reviews. |
| History | Never | Stores the last `history_limit` dictations in `~/.local/share/pickscribe/history.jsonl` with mode 600. |
| API key | Only to the Anthropic API | Read from `~/.config/pickscribe/env` or `ANTHROPIC_API_KEY`. Never logged. |
| Settings | Never | `~/.config/pickscribe/pickscribe.toml` |
| Update check | Release builds, at start and every hour (or manually via `lalia update --check`) | Requests to `github.com/pickforge/lalia/releases/latest/download/` for `update.json` and its signature. GitHub sees your IP address and a `lalia/<version>` user agent. No text, audio, or settings go with it. Set `update_check = false` or `LALIA_NO_UPDATE_CHECK=1` (legacy `PICKSCRIBE_NO_UPDATE_CHECK=1` also works) to stop automatic checks. |

In AI mode, Lalia opens the HTTPS connection to Anthropic when recording starts, before any text exists. This connection sends no transcript or API key.

Lalia sends no telemetry or crash reports. Logs record errors and timings only, never transcripts. History stores text and never saves audio. Set `history_limit = 0` to keep no history.

## Updates

Release builds replace their own binary, which holds access to the keyboard and microphone. Updates install only when `update.json` carries a valid minisign (Ed25519) signature from the Pickforge update key built into Lalia. The manifest lists the version and SHA-256 hash of each file. Lalia rejects older or equal versions, re-checks the version right before installing, and keeps the previous binary as `lalia.prev`. The update key signs releases only inside the release workflow on a version tag. Builds from source never update themselves.

The Android app is signed with the Pickforge release key, so Android rejects any update signed with another key. The app verifies the manifest SHA-256 hash before launching the system installer, which asks you to confirm. This flow requires the "install unknown apps" permission.

## Local access

- Lalia reads Right Alt from `/dev/input`, which requires membership in the `input` group. Because that group can read every keystroke, Lalia tracks held keys and mouse buttons only to detect Right Alt taps and stores no keystrokes.
- Pasted text remains on the Wayland clipboard until something else replaces it. Clipboard managers, such as Omarchy's clipboard history, keep their own copies.
- The control socket lives in `$XDG_RUNTIME_DIR` with mode 600, and Lalia hangs up on programs of any other user. Its status stream emits state and timings, never text.
- Through that socket, any program running as you can have speech transcribed (`transcribe`). It sends the audio itself: this command cannot open the microphone or read your dictations. Lalia holds the audio and text in memory until it answers or the program leaves, and writes neither to disk nor to the log. A request holds at most 20 minutes of audio, runs alone, ends after four minutes, and stops when you dictate.
- The capsule shows the text heard so far while you dictate in both modes. That text stays in the daemon and on your screen, so screen shares and screen recordings capture it.
- `lalia mcp` (and legacy `pickscribe mcp`) lets registered AI agents read and edit your dictionary. It cannot read history or record audio.
- Keep `~/.config/pickscribe/env` at mode `600`. Use a dedicated Anthropic API key with a spend limit.

## Android app

The Android app in `mobile/` records and transcribes locally on your phone and never saves audio. Network access is limited to the GitHub update check and download plus Hugging Face model downloads, and none of those requests carry audio or text. The update check runs when you open the app, and the download starts only after you tap it.

Whisper models come from [ggerganov/whisper.cpp](https://huggingface.co/ggerganov/whisper.cpp). NVIDIA Nemotron 3.5 ASR streaming comes from [csukuangfj2/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11](https://huggingface.co/csukuangfj2/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11), pinned to one commit, under the [OpenMDW-1.1](https://openmdw.ai/license/1-1/) license. The app verifies every model file against its SHA-256 hash before loading it. History, the dictionary, and settings stay in the app's private storage, and Android backups exclude them.

- To insert text, the app places it on the clipboard and pastes it. As on the desktop, text stays on the clipboard until something else replaces it. Android does not let the app verify later whether the clip is still its own, so it never clears the clipboard. The clip is marked sensitive, though Android does not enforce that mark. A keyboard's clipboard history or a cross-device clipboard sync, such as Link to Windows, may keep a copy.
- With the streaming model, live text appears in a caption beside the bubble. Screenshots and screen recordings can capture it.
- Logs record app names, reasons, and timings, never text.

## Reporting a vulnerability

Report security issues privately through either channel:

- GitHub security advisories: <https://github.com/pickforge/pickscribe/security/advisories/new>
- Email: <security@pickforge.dev>

Do not open public issues for security reports. We aim to acknowledge reports within a few days.

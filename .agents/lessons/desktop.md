---
read_when: changing desktop dictation, the capsule, Rust tests or lab commands
paths:
  - "src/**/*.rs"
  - "scripts/omarchy-lab"
  - ".agents/skills/run/**"
---

# Desktop dictation

- Include the last partial audio frame. Keep cuts clear of soft speech and count only voiced samples when choosing a language.
  Silence around a short phrase can otherwise lock the wrong language for the recording.
  _Session review · PR #103 · 2026-12-06_ _Enforced:_ review
- Retry failed parts from the last successful cut. At stop, split queued audio with the same length limit used during recording.
  Reuse a cached tail only if its start matches and the difference between the two ends contains no speech.
  [PR #16 · 2026-07-07](https://github.com/pickforge/lalia/pull/16#discussion_r3538084149) _Session review · PR #103 · 2026-12-06_ _Enforced:_ review
- Close live previews before final decoding. Clear the abort flag before the final call and clear the capsule when the replacement is empty.
  Reload dictionary terms at stop so corrections made while recording reach the pasted text.
  _Session review · PR #103 · 2026-12-06_ _Enforced:_ review
- Drop the decoder state before the next recording can use the engine, including on cancellation. The state retains audio and text.
  _Session review · PR #103 · 2026-12-06_ _Enforced:_ review
- The string setter in whisper-rs 0.16 leaks a copy of the prompt. Pass prompt tokens through `set_tokens`.
  _Session review · PR #103 · 2026-12-06_ _Enforced:_ whisper-prompt-tokens
- Give each lab its own runtime directory and control socket. Stop only the process started for that run.
  [PR #36 · 2026-07-09](https://github.com/pickforge/lalia/pull/36#discussion_r3555501745) [PR #36 · 2026-07-10](https://github.com/pickforge/lalia/pull/36#discussion_r3555591093) _Enforced:_ review
- Pass settings into parallel tests or set the child process environment. Process-wide changes can affect a different test.
  [PR #7 · 2026-07-05](https://github.com/pickforge/lalia/pull/7#discussion_r3525624432) _Enforced:_ rust-process-env
- Wrap a GTK4 `Fixed` scrolling label inside a `ScrolledWindow` with `PolicyType::External` and `propagate_natural_width(false)`, and offset it with `set_child_transform` so wide text never expands the overlay or clamps negative offsets.
  _Session review · 2026-12-16_ _Enforced:_ review

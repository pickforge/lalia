---
read_when: changing Android dictation, model loading, benchmarks, History or the bubble
paths:
  - "mobile/lib/pipeline.dart"
  - "mobile/lib/history.dart"
  - "mobile/lib/live*.dart"
  - "mobile/lib/whisper.dart"
  - "mobile/lib/pauses.dart"
  - "mobile/lib/models.dart"
  - "mobile/lib/ui/models_screen.dart"
  - "mobile/lib/ui/speed_test_screen.dart"
  - "mobile/android/app/src/main/cpp/**"
  - "mobile/android/app/src/main/kotlin/**"
  - "mobile/test/**"
---

# Android dictation

- Restore the resting edge without triggering a drop action when Android interrupts a gesture with `ACTION_CANCEL`.
  Resolve the current density on resize. Compare exact centers before rounding the restored vertical position.
  _Session review · PR #102 · 2026-12-06_ _Enforced:_ review
- Stage results until the bubble acknowledges the matching ID in `delivered`. An append followed by rollback can evict older History or leave cancelled text on disk.
  _Session review · PR #106 · 2026-12-06_ _Enforced:_ review
- Pin the model path at recording start. Wait for `settled` before deleting files. Finish releasing the old engine before loading its replacement, even after a cancelled warm-up.
  Showing an idle bubble must preserve the existing unload deadline.
  _Session review · PR #106 · 2026-12-06_ _Session review · PR #117 · 2026-12-09_ _Enforced:_ review
- Apply `whisperThreads` to each decode and benchmark using current thermal status. Recheck `mounted` after awaiting that status.
  Ignore unreadable CPU capacities and use a conservative fallback when none are readable.
  _Session review · PR #106 · 2026-12-06_ _Enforced:_ review
- Handle NPU session creation failure before using the backend. Count users under the same lock and close only after the last release.
  An unsuccessful load must leave other models usable.
  _Session review · PR #115 · 2026-12-09_ _Session review · PR #117 · 2026-12-09_ _Enforced:_ review
- Check both endpoints before reusing a tail. A cut inside it makes the range reversed and can make speech appear silent.
  _Session review · PR #113 · 2026-12-09_ _Enforced:_ review
- In `dropRepeats`, preserve signs, decimal points and intentional short repeats. Only count a smaller period when it divides the whole block.
  [PR #20 · 2026-07-08](https://github.com/pickforge/lalia/pull/20#discussion_r3544031711) _Session review · PR #118 · 2026-12-09_ _Enforced:_ review
- Measure the complete displayed string, including leading ellipsis and trailing caret, when fitting bounded multi-line overlay captions so `maxLines` never clips recent words.
  _Session review · 2026-12-16_ _Enforced:_ review
- Keep keyboard focus inside the scope below `CallbackShortcuts`. Unfocus the active child, then test the shortcut again after Escape, route return and tab switches.
  A tap may leave the action unfocused. Test Escape after a tap as well as keyboard activation.
  _Session review · issues #161 and #166_ _Enforced:_ review

# Review lessons

Read the topics for the planned change. Run `lessons.py route --base origin/main` from the review-lessons skill after editing.
Read every required topic and run `lessons.py check --base origin/main` before review.

| Topic | Read when |
|---|---|
| [Desktop](desktop.md) | Editing audio capture, transcription, the capsule or desktop tests |
| [Android](android.md) | Changing dictation, models, the bubble or History |
| [Delivery](delivery.md) | Changing builds, installation or updates on either platform |

## Rules for almost any change

- Keep timing decisions tied to captured samples. A slow worker can lag behind the clock and miss the last word.
  [PR #16 · 2026-07-07](https://github.com/pickforge/lalia/pull/16#discussion_r3538084140) _Enforced:_ review

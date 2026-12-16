---
read_when: changing release builds, installation, update checks or downloads
paths:
  - ".github/workflows/release.yml"
  - "Cargo.toml"
  - "mobile/pubspec.yaml"
  - "mobile/android/app/build.gradle.kts"
  - "scripts/install.sh"
  - "src/main.rs"
  - "src/update.rs"
  - "mobile/lib/updates.dart"
  - "packaging/**"
---

# Builds and updates

- Keep the tag, Cargo version, Android version and numeric build code in sync.
  [PR #1 · 2026-06-26](https://github.com/pickforge/lalia/pull/1#discussion_r3482782377) _Enforced:_ release.yml version job
- Keep release signing keys out of pull request builds. Verify the release certificate fingerprint before uploading the APK.
  _Session review · PR #121 · 2026-12-09_ _Enforced:_ review
- Disable host CPU tuning in Linux release builds. Apply architecture and instruction checks only to the binary installation path so source builds stay portable.
  _Session review · PR #121 · 2026-12-09_ _Enforced:_ review
- Verify the signature of the update manifest, then compare the archive hash with the signed entry before extraction or execution.
  [PR #4 · 2026-07-04](https://github.com/pickforge/lalia/pull/4#discussion_r3523924621) [PR #4 · 2026-07-05](https://github.com/pickforge/lalia/pull/4#discussion_r3524067030) _Enforced:_ review
- Defer a requested restart until dictation, paste and dictionary review have finished. Gate automatic checks through `checks_enabled`.
  _Session review · PR #121 · 2026-12-09_ _Enforced:_ review
- Wait for a cancelled APK download to finish cleanup before retrying. Give each run a unique partial file and reject late progress callbacks.
  Separate filenames alone cannot prevent a previous run from clearing the shared directory.
  _Session review · PR #121 · 2026-12-09_ _Enforced:_ review

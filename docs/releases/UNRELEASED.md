# Pickforge Lalia 0.4.0

PickScribe adopts Pickforge Studio Brand v3 ("Marble and Ember") and becomes
**Pickforge Lalia** (`lalia`), with a standalone installer, signed self-update
continuity across the rename, and updated desktop and Android surfaces.

## Desktop

- **Brand v3 ("Marble and Ember") & rename to Pickforge Lalia**: Adopted the
  Brand v3 Plate artwork, studio Colophon, Calliope portraits with an orange waveform, GTK4
  Presence/Plinth overlay styling, and Omarchy bar widget (`pickforge.lalia`).
- **Seamless rename continuity**: Crate `pickforge-lalia`, binary `lalia` with
  `pickscribe` symlink/argv[0] compatibility shim, `lalia.service` with
  `Alias=pickscribe.service`, automatic legacy v0.3.x binary and unit migration
  on startup, and a transition release archive that keeps existing
  `pickforge.pickscribe` Omarchy bar placements working.
- **Standalone installer (`scripts/install.sh`)**: POSIX installer requiring no
  `sudo`, with mandatory `minisign` signature verification and exact SHA-256
  checks from the verified `update.json` manifest.

## Android

- **Brand v3 mobile refresh**: Marble and Ember theme, GFS Didot display
  typography, Calliope launcher, splash and idle bubble icons, and `CalliopeBust` artwork.
- **Display rename with in-place upgrades**: App display name updated to
  **Lalia** (`pickforge_lalia` Dart package) while keeping `applicationId`
  `dev.pickforge.pickscribe` for direct in-place updates.

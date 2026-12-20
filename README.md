# Thornvale

An isometric action adventure in the spirit of the 16-bit top-down classics.
A sage hands you an old sword; cut through bramble-choked fields, cross the
river, find the keys in the Sunken Ruins and face the Warden of the Heart.

Written in Rust with [macroquad](https://macroquad.rs). Everything you see and
hear is generated in code at start-up: tiles, characters, the icon, sound
effects and both music loops; the look is described in [ART.md](ART.md).
Builds for **macOS** (universal app in a disk image) and **Android** (APK),
plus desktop Linux for development.

## Playing

| | Keyboard | Touch |
|---|---|---|
| Move | WASD or arrow keys | Drag on the left half of the screen |
| Sword / talk / open | Space, J, Z or Enter | Tap the right half of the screen |
| Pause and settings | Esc or P | Pause button, top right; Back on Android |

- Talk to the sage to get your sword.
- Bushes are brambles: cut them for hearts and gems, and to find what they hide.
- Locked doors in the ruins each need a small key from a chest. You carry a
  torch underground; wall torches can be put out and lit again.
- The warden's bark is armour. Let it charge into a wall, then strike while it is dazed.
- Falling sends you back to the start of the area with full hearts; your progress stays.

### Saving

- **Save game** in the pause menu writes to one of three slots.
- The game also auto-saves to its own slot when you get an item, open a chest
  or door, change area or beat the warden, at least once a minute while you
  play, and when you quit or the app goes to the background. Turn it off with
  **Auto-save** in the pause menu.
- Once a save exists, the title screen offers **Continue** (the most recent
  save), **New game** and **Load game**.
- Saves are small text files in the game's data folder, under `saves/`:
  `~/Library/Application Support/Thornvale` on macOS, `~/.config/thornvale`
  on Linux and the app's private storage on Android. A boss fight is never
  saved halfway: loading puts the warden back at full strength.

## Building

### Desktop (development)

```sh
cargo run --release
```

Linux needs the ALSA headers (`libasound2-dev` on Debian and Ubuntu).

### macOS app

On a Mac with both Mac targets installed (`rustup target add aarch64-apple-darwin x86_64-apple-darwin`):

```sh
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
macos/bundle.sh 0.1.0 1 dist
```

This writes `dist/Thornvale.app` and `dist/Thornvale-0.1.0.dmg`. The app is
signed ad hoc unless `MACOS_SIGN_IDENTITY` names a signing identity, so the
first launch of a downloaded copy needs right-click → Open.

### Android APK

The `app/` Gradle module wraps the Rust crate: it builds the library for
arm64-v8a, armeabi-v7a and x86_64 with [cargo-ndk](https://github.com/bbqsrc/cargo-ndk),
and compiles miniquad's small Java activity (copied from the miniquad version
in `Cargo.lock` at build time).

Requirements: JDK 17, the Android SDK with platform 35 and NDK 27.2.12479018,
the Android Rust targets and cargo-ndk:

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk --locked
./gradlew :app:assembleDebug
```

The APK is at `app/build/outputs/apk/debug/app-debug.apk`. Native libraries are
linked for 16 KB pages (`.cargo/config.toml`), as newer Android devices require.

### Tests and lint

```sh
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
./gradlew :app:lintDebug
```

The game rules in `src/game.rs` run without a window, so the tests drive real
play: getting the sword, cutting bushes, unlocking doors, dying and
respawning, and beating the boss. Level tests check that every chest, sign,
door and the boss can be reached.

## Error and performance monitoring

Sentry reports crashes, errors and release health, and traces start-up plus
one frame every 30 seconds (with frame rate and entity count). It is on when
a DSN is supplied:

| Build | Where the DSN comes from |
|---|---|
| CI | `SENTRY_DSN` repository secret |
| Local | `SENTRY_DSN` environment variable at build time, or `sentry.dsn` in `local.properties` for Gradle |
| Any desktop build | `THORNVALE_SENTRY_DSN` environment variable at run time |

Without a DSN, Sentry is off. Players can turn **Crash reports** and
**Performance data** off separately in the pause menu; both take effect at once
and are remembered.

Tagged builds upload debug symbols (the Mac `.dSYM` files and the unstripped
Android libraries) so stack traces show file and line numbers, when a
`SENTRY_AUTH_TOKEN` secret is present. They go to the Sentry project named by
the `SENTRY_ORG` and `SENTRY_PROJECT` repository variables, `gibert/thornvale`
by default.

## CI

`.github/workflows/build.yml` runs on pushes to `main`, pull requests and `v*`
tags, in parallel jobs:

- **Unit tests**: `cargo test`.
- **Lint**: rustfmt, Clippy with warnings as errors, and Android lint.
- **Android debug APK** and **macOS app**: uploaded as workflow artifacts. On
  pull requests from this repository, one comment links both and is updated on
  each push.
- **Check release build configuration**: plans the Android release build on
  untagged pushes, to catch setup errors early.
- On `v*` tags: a signed **Android release APK**, then **Publish GitHub
  release** with the debug and release APKs and the macOS disk image.

Versions follow the tag (`v1.2.3` → `1.2.3`); other builds show the short
commit SHA, with the run number as the Android version code.

Repository secrets, all optional:

| Secret | Use |
|---|---|
| `SENTRY_DSN` | Turns Sentry on in built apps |
| `SENTRY_AUTH_TOKEN` | Uploads debug symbols on tagged builds |
| `THORNVALE_KEYSTORE_BASE64` | Base64 of the Android release keystore; without it the release APK is unsigned |
| `THORNVALE_KEYSTORE_PASSWORD`, `THORNVALE_KEY_ALIAS`, `THORNVALE_KEY_PASSWORD` | Release keystore credentials |

## Development helpers

- `F3` toggles a frame-rate counter.
- Debug builds read `THORNVALE_WARP=dungeon`, `boss`, `entrance` or `victory`
  to start a new game somewhere else.
- `THORNVALE_TOUCH=1` shows the touch controls on desktop.
- `cargo run --example art_sheet -- art 3` redraws the character lineup
  and the sprite sheets into `art/` (see [ART.md](ART.md)).
- `cargo run --example export_icons` regenerates `art/icon-1024.png` and the
  Android launcher icons from `src/icon.rs`.

## Layout

| Path | What it is |
|---|---|
| `src/game.rs` | Game rules: player, enemies, boss, items, dialogs |
| `src/map.rs`, `src/levels.rs` | Tile maps and the two hand-made levels |
| `src/iso.rs` | Isometric projection |
| `src/render.rs` | 640×360 drawing, stepped palette lighting, HUD and menus |
| `src/art/` | Every sprite and tile, drawn frame by frame at game size |
| `src/palette.rs` | The ENDESGA 32 palette, material ramps and light levels |
| `src/canvas.rs` | Paletted pixel canvas and the shared light direction |
| `src/pixelize.rs` | Turns outside pictures into palette pixel art |
| `src/input.rs` | Keyboard and touch controls |
| `src/synth.rs` | Sound effect and music synthesis |
| `src/telemetry.rs` | Sentry |
| `src/app.rs` | Main loop, scenes, audio playback |
| `app/` | Android wrapper module |
| `macos/` | App bundle template and packaging script |

# FlintScreen

A fast screenshot and annotation tool for Windows 11 that also records the screen. Recording runs in
a process of its own and must never cost screenshots any speed.
Pure Rust on Win32, Direct2D and DirectWrite, no UI framework.

- `mockup/index.html`, and `mockup/recording.html` for videos, are the reference for look and behaviour. When the app and the mockup
  disagree, the mockup is right unless `docs/plan.md` records a decision.
- `docs/plan.md` is the plan, the decisions and what is left.

## Commands

- `pwsh scripts/check.ps1`: the gate (formatting, lints, tests). Must pass before a commit.
- `pwsh scripts/release.ps1`: the gate, then `target/release/FlintScreen Setup.exe`.
- Publishing: raise the version in `Cargo.toml`, write what is new in `CHANGELOG.md`, push, then
  push the tag `vX.Y.Z`. GitHub (`.github/workflows/build.yml`) builds and publishes it. Ask first.
- `target/release/FlintScreen.exe --bench`: speed and memory on the real screen. The screen dims a
  few times; the clipboard is not touched.
- `cargo test --test looks` renders the editor to `shots/*.png` to look at.
- `cargo test --test film -- --ignored --nocapture` records the real screen for some seconds, without
  showing anything, and checks the files. Run it after touching `film.rs`, `sink.rs` or `sound.rs`.
- `python scripts/demo.py` records `docs/demo.gif` and `docs/video.gif` for the README with the real
  program. It takes over the screen and mouse for about 15 seconds each; ask first. The feature `demo`
  is only for that: without it the controls for recording can't be filmed.
- `cargo run --example icon` draws `assets/icon.ico` (the program draws the ones for the tray itself); `build.rs` puts it into the program,
  with the name and version Windows shows.

## Map

| File | What |
|---|---|
| `app.rs` | tray, hotkey, windows, message handling, moving between stages |
| `capture.rs` | copying the screen; monitors and windows on it |
| `select.rs` | choosing an area on the frozen screen |
| `chip.rs` | the little window after a capture |
| `editor.rs` | editor state and input; `ui.rs` panels and repainting; `ring.rs` radial menu |
| `model.rs`, `spline.rs`, `geom.rs` | annotations, curves, geometry, undo; no Windows calls |
| `paint.rs`, `canvas.rs`, `icons.rs` | drawing |
| `record.rs` | the process that records: its windows, its messages with `app.rs`, saving interrupted ones |
| `aim.rs`, `bar.rs` | the area before recording; the controls |
| `film.rs`, `sink.rs`, `sound.rs` | screen to video on the graphics chip; writing MP4; sound |
| `recent.rs`, `shelf.rs` | the last screenshots and all videos: files and their writer thread; the panel |
| `setup.rs` | installing, updating, uninstalling: a copy named "… Setup.exe" installs itself |
| `snipping.rs` | the Windows setting that gives PrtSc to the Snipping Tool |
| `lang.rs`, `lang/*.rs` | every text people see, one file per language |
| `update.rs` | looking for and downloading a new version, in a second process |
| `save.rs` | "Save as…": the save dialog, in a second process |
| `clip.rs`, `image.rs`, `settings.rs` | clipboard, PNG and JPG files; `FlintScreen.ini` next to the program |

## Rules

- Speed is the feature. Run `--bench` before and after touching capture, painting or the overlay.
- `editor.rs`, `select.rs`, `shelf.rs`, `chip.rs`, `aim.rs` and `bar.rs` never touch a window: tests drive them with made-up input.
- No text for people outside `lang/`. The editor, panel and setup are handed their `Texts` (`tx`),
  there is no global language. `tests/lang.rs` checks that each language fits its places. Names
  in files (`Tool::id`) are never translated.
- All coordinates are physical screen pixels. `k` is the display scale (1 at 96 dpi).
- No network in the program itself: only `--check-update` and `--get-update` copies use it. WinHTTP
  is delay-loaded, so the others don't even load it.
- Whatever changes how something looks must be in its state in `damage()`, or it won't be
  repainted. `only_what_changed_is_repainted…` catches this; extend it with new features.
- The image is on the clipboard at capture and after every edit. Only the first and the final
  copy go into the Win+V history.
- Nothing may wait for the disk between the shortcut and the clipboard. `recent.rs` writes later.
- Only files named like ours are ever deleted from `recent`, and videos only when someone asks.
- Only a process started with `--save-as` opens a file dialog: it loads whatever other programs added to
  the shell, and that never leaves a process again.
- The microphone is off at every start, and while it is on that can always be seen.
- Only a process started with `--record` or `--rescue` may load Media Foundation. It is delay-loaded.
- A recording must survive a crash: it is written in pieces to `recent/data/*.part.mp4`, and made an
  ordinary MP4 at the end.
- Never loosen a test to make it pass.

## Traps

- `--apart --feed http://127.0.0.1:port/` lets an installed "FlintScreen Test" update from a made-up
  release. Without `--apart` the feed is ignored, and must stay so.
- Installed copies depend on `latest.txt` and the name `FlintScreen-Setup.exe` in every release, and
  on setup's `--update` and `--apart`. Changing any of them strands older versions.
- Up to 0.6.1 it looks for updates at github.com/PeterSinelnikov/flint-screen, which GitHub forwards.
  A repository with that name there would end that, and could hand those copies its own setup file.
- Up to 0.2 the program was called Flint. Setup still finds and moves such an installation, which
  is why the window class is `FlintMain`.
- `target/release` may still hold the user's `flint.ini` and `recent` from before the installer.
  Don't `cargo clean` without asking.
- The installed FlintScreen is in daily use. Test next to it: `--apart` runs a second copy, and
  makes setup install as "FlintScreen Test"; `--quiet` skips the questions.
- The first encoder of a process takes 1 to 3 s, for the drivers, and longer on slow PCs. It is made
  while the area is being chosen, but recording never waits for it: pictures and sound are kept until
  it is there. Don't put anything slow before `StartCapture` in `film.rs`.
- `film.rs` must keep writing sound, silence too, or the writer waits for it and the pictures stop.
- The first Desktop Duplication frame is black (`LastPresentTime == 0`). Wait for the next one,
  and check pixels, not just timings.
- Our own Win32 calls send messages back to us. `with()` ignores them while the app is busy;
  don't hold the app across a menu or anything else that runs a message loop.
- Windows reports only the release of PrtSc (`WM_KEYUP`).
- `RegisterHotKey` says yes to PrtSc while the Snipping Tool has it, and then no press arrives.
  Check `snipping::has_prtsc()`, and register only after Windows has let go.
- Programs started by the Claude desktop app get a private copy of the registry. Test anything that
  writes Windows settings from the Terminal panel instead.

# Flint

A fast screenshot and annotation tool for Windows 11. Still pictures only, never video.
Pure Rust on Win32, Direct2D and DirectWrite, no UI framework. "Flint" is a placeholder name.

- `mockup/index.html` is the reference for look and behaviour. When the app and the mockup
  disagree, the mockup is right unless `docs/plan.md` records a decision.
- `docs/plan.md` is the plan, the decisions and what is left.

## Commands

- `pwsh scripts/check.ps1`: the gate (formatting, lints, tests). Must pass before a commit.
- `cargo build --release`, then `target/release/flint.exe`. Exit from the tray before rebuilding.
- `target/release/flint.exe --bench`: speed and memory on the real screen. The screen dims a few
  times; the clipboard is not touched.
- `cargo test --test looks` renders the editor to `shots/*.png` to look at.

## Map

| File | What |
|---|---|
| `app.rs` | tray, hotkey, windows, message handling, moving between stages |
| `capture.rs` | copying the screen; monitors and windows on it |
| `select.rs` | choosing an area on the frozen screen |
| `editor.rs` | editor state and input; `ui.rs` panels and repainting; `ring.rs` radial menu |
| `model.rs`, `spline.rs`, `geom.rs` | annotations, curves, geometry, undo; no Windows calls |
| `paint.rs`, `canvas.rs`, `icons.rs` | drawing |
| `recent.rs`, `shelf.rs` | the last screenshots: files and their writer thread; the panel |
| `clip.rs`, `image.rs`, `settings.rs` | clipboard, PNG files; `flint.ini` next to the program |

## Rules

- Speed is the feature. Run `--bench` before and after touching capture, painting or the overlay.
- `editor.rs`, `select.rs` and `shelf.rs` never touch a window: tests drive them with made-up input.
- All coordinates are physical screen pixels. `k` is the display scale (1 at 96 dpi).
- Whatever changes how something looks must be in its state in `damage()`, or it won't be
  repainted. `only_what_changed_is_repainted…` catches this; extend it with new features.
- The image is on the clipboard at capture and after every edit. Only the first and the final
  copy go into the Win+V history.
- Nothing may wait for the disk between the shortcut and the clipboard. `recent.rs` writes later.
- Only files named like ours are ever deleted from `recent`.
- Never loosen a test to make it pass.

## Traps

- `target/release` holds the user's `flint.ini` and `recent` when they run it from there. Don't
  `cargo clean`, and test with a copy elsewhere: `flint.exe --apart` runs next to another one.
- The first Desktop Duplication frame is black (`LastPresentTime == 0`). Wait for the next one,
  and check pixels, not just timings.
- Our own Win32 calls send messages back to us. `with()` ignores them while the app is busy;
  don't hold the app across a menu or anything else that runs a message loop.
- Windows reports only the release of PrtSc (`WM_KEYUP`).

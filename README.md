# FlintScreen

A lightning-fast screenshot, annotation and screen recording tool for Windows 11. Press PrtSc, pick a window or an
area, and it is on the clipboard before you let go of the mouse. Every edit after that is too.

![Capturing part of a chart, adding an arrow and a note, and pasting it into a chat](docs/demo.gif)

- **Fast**: the frozen screen shows in about 30 ms, and copying takes a few milliseconds. No
  framework underneath, about 1 MB in size and 30 MB of memory while it waits.
- **Edits in place**: arrows, curves, shapes, highlighter, text, numbered steps, pixelation and
  crop. Hold the right button for a ring with all tools and styles.
- **Save as** a PNG or JPG wherever you like. The one that can still be edited stays with the recent ones.
- **Videos too**: press R after PrtSc to record an area, a window or a whole screen, with the sound of
  the computer and your microphone. Small MP4 files, copied and ready to paste when you stop. Recording
  runs in a separate process, so it costs screenshots nothing.
- **Recent screenshots**: press PrtSc twice for the last 50, to copy, open or go on editing.
- **English and Russian** (from version 0.4): follows Windows, or choose in the tray menu.
- **Updates**: offered in the tray menu, and installed only when you click.
- Your screenshots and videos never leave your computer.

![Recording how to export a chart, stopping, and pasting the small video into a chat](docs/video.gif)

![Annotating a screenshot in place](docs/editor.png)

## Install

Download [FlintScreen-Setup.exe](https://github.com/Peter-Sine/flint-screen/releases/latest/download/FlintScreen-Setup.exe)
and run it. It installs for your account only, without an administrator, and running a newer one
updates it. Uninstall it from the list of installed apps in Windows.

From version 0.4 on, GitHub builds the file from the code here, which
`gh attestation verify FlintScreen-Setup.exe -R Peter-Sine/flint-screen` confirms. It is not
signed, so Windows may warn that it doesn't know the publisher. To go on, choose "More info", then
"Run anyway".

Windows 11 opens its own Snipping Tool with PrtSc. Setup offers to use the key for FlintScreen
instead; Win+Shift+S still opens Snipping Tool, and uninstalling gives PrtSc back. If you said no,
FlintScreen uses Ctrl+PrtSc, and "Use PrtSc instead of Snipping Tool" in the tray menu changes it.

If another program uses PrtSc, FlintScreen starts with a different shortcut and takes PrtSc over
once it is free. "Change shortcut…" in the tray menu sets another one.

## Updates

Once a day FlintScreen asks GitHub for the number of the newest version. Like with any download,
GitHub sees your IP address; nothing about you, your computer or your screenshots is sent. "Check
for updates daily" in the tray menu turns it off. Versions before 0.5 don't have this and need the
newer setup file once.

## Keys

| Key | What |
|---|---|
| PrtSc | capture; twice for recent screenshots; stops a recording |
| R | picture or video, while choosing what to capture |
| Enter, S, M, Esc | record, computer sound, microphone, cancel, before recording a video |
| A S R H T N B C | arrow, curve, shape, highlight, text, step, pixelate, crop |
| Right button | ring with tools, or styles on an annotation |
| Scroll, Shift+scroll | size, opacity |
| Double-click | change a text, or the number of a step |
| Ctrl+Z, Ctrl+Y | undo, redo |
| Ctrl+S | save as a file |
| Enter | copy and close |

## Development

It needs [Rust](https://rustup.rs) with the MSVC tools, and PowerShell 7. `pwsh scripts/check.ps1`
runs formatting, lints and tests; `pwsh scripts/release.ps1` does that and makes the setup file in
`target\release`.

[CLAUDE.md](CLAUDE.md) has a map of the code and its rules, [docs/plan.md](docs/plan.md) the
decisions, [CHANGELOG.md](CHANGELOG.md) what is new, and
[mockup/index.html](mockup/index.html) the interactive mockup it was built from.

To add a language, copy `src/lang/en.rs`, translate it and add it in `src/lang.rs`. The compiler
finds what is missing, and the tests find what is too long.

## License

[MIT](LICENSE). It is built with Microsoft's [windows](https://github.com/microsoft/windows-rs)
crates, which are under MIT or Apache 2.0.

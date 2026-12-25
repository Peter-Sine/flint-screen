# FlintScreen

A lightning-fast screenshot and annotation tool for Windows 11. Press PrtSc, pick a window or an
area, and it is on the clipboard before you let go of the mouse. Every edit after that is too.

![Annotating a screenshot in place](docs/editor.png)

- **Fast**: the frozen screen shows in about 30 ms, and copying takes a few milliseconds. No
  framework underneath, about 1 MB in size and 30 MB of memory while it waits.
- **Edits in place**: arrows, curves, shapes, highlighter, text, numbered steps, pixelation and
  crop. Hold the right button for a ring with all tools and styles.
- **Recent screenshots**: press PrtSc twice for the last 50, to copy, open or go on editing.
- Still pictures only, no video. Nothing leaves your computer.

## Install

There is no download yet, so build the setup file. It needs [Rust](https://rustup.rs) with the
MSVC tools and PowerShell 7:

```powershell
pwsh scripts/release.ps1
```

Then run `target\release\FlintScreen Setup.exe`. It installs for your account only, without an
administrator, and running a newer one updates it. If another program uses PrtSc, FlintScreen
starts with a different shortcut and takes PrtSc over once it is free.

## Keys

| Key | What |
|---|---|
| PrtSc | capture; twice for recent screenshots |
| A S R H T N B C | arrow, curve, shape, highlight, text, step, pixelate, crop |
| Right button | ring with tools, or styles on an annotation |
| Scroll, Shift+scroll | size, opacity |
| Ctrl+Z, Ctrl+Y | undo, redo |
| Ctrl+S | save as a file |
| Enter | copy and close |

## Development

`pwsh scripts/check.ps1` runs formatting, lints and tests. [CLAUDE.md](CLAUDE.md) has a map of the
code and its rules, [docs/plan.md](docs/plan.md) the decisions, and
[mockup/index.html](mockup/index.html) the interactive mockup it was built from.

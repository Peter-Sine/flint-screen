# Plan

## Done

- [x] Mockup agreed: compact toolbar, in-place editing, radial menu, few curve handles
- [x] Capture with Desktop Duplication, GDI as fallback
- [x] Choose a window or an area, with loupe; straight to the clipboard
- [x] "Copied" chip, second PrtSc or a click opens the editor
- [x] Editor: arrows, curves, shapes, highlight, text, steps, pixelate, crop, styles, undo
- [x] Radial menu, keyboard shortcuts, PNG to Pictures\Screenshots
- [x] Text on a light box or a box in its color
- [x] Recent screenshots: copy, edit, open, delete
- [x] Tray icon, choosing the shortcut, start with Windows, one instance

## Left

- [ ] Daily use for a while; collect annoyances here
- [ ] Try two monitors with different scales
- [x] Program icon for FlintScreen.exe
- [x] Installer
- [x] Russian
- [x] GitHub builds the releases
- [x] Offer updates in the tray menu

## Decisions

- **GPU copy over GDI** (2026-12-25): about 15 ms against 30, and identical pixels. It costs
  roughly 20 MB of memory while idle, for the graphics driver: 28 MB in all, 35 after use,
  where the original aim was under 20.
- **Software drawing**: Direct2D draws into plain memory, so there is no graphics card to pick on
  laptops with two.
- **24-bit bitmap on the clipboard**: every program can paste it. No PNG format next to it.
- **Unsigned program**, PrtSc can be reassigned: both fine for the user.
- **PrtSc in use by another program**: FlintScreen starts with a free stand-in, says which one, and
  switches to PrtSc within 3 seconds of it becoming free.
- **PrtSc and Snipping Tool**: setup changes the Windows setting, but only with a box that says so,
  ticked by default. Updates from inside the program ask nothing, so there a click on the message or
  in the tray menu does it. Uninstalling undoes it if FlintScreen did it. No keyboard hook: it would
  see every key, and security software may distrust that.
- **Name and icon**: FlintScreen, after the PrintScreen key; flint is the stone that strikes a
  spark. It was called Flint up to 0.2, and setup moves an old installation over. The icon is a
  bolt between two crop marks, on yellow so it shows on light and dark taskbars.
- **Installer**: FlintScreen itself, named `FlintScreen Setup.exe`. Installs for the current user,
  without an administrator, in `%LOCALAPPDATA%\Programs\FlintScreen`. An update replaces only the
  program.
- **Languages**: follows Windows, or what is chosen in the tray menu. Texts are plain Rust, one
  file per language, so a missing one does not compile and nothing is read or looked up at run
  time. The mockup stays in English.
- **Russian**: opacity is "Плотность", as "Непрозрачность" is too long for the ring, and "Copy and
  close" is "Готово", so the toolbar stays as short as in English.
- **Releases** are built by GitHub from a tag, with a certificate of origin (attestation). The
  part that may publish runs none of the code that was built.
- **Updates**: a second copy of the program looks and downloads, so the one that captures has no
  network code loaded and can't be slowed down. It looks once a day, never during a capture or an
  edit, and installs only on a click. Failing to look is silent, failing to update is not.
- **Trust in updates** rests on HTTPS and the GitHub account: `latest.txt` has the SHA-256 of the
  setup file, which finds damage but not a stolen account. A signing key of our own would, but
  losing it would cut off every installed copy.
- **Loupe**: 4 times, 31 pixels wide. At 8 times it lost the surroundings and jumped about.
- **Recent screenshots**: the shortcut pressed twice, or a click on the tray icon. It opens at the
  cursor, so right above the tray from the icon. Clicking one copies it. The last 50 are kept
  (`recent = 50` in `FlintScreen.ini`, 0 turns it off) in `recent` next to the program, not in
  Pictures, which may be synced to a cloud.
- **Deleting** a recent screenshot asks nothing but can be undone, also after closing the panel.
  The last 20 deleted ones wait in `recent\deleted` and are gone when FlintScreen exits.
- **Size** of text and steps is shown as letters, badges and real pixels, never as a line width.
- **Annotations stay editable** in recent screenshots. For that the original is kept next to the
  finished picture, including what was pixelated.
- **Losing focus while editing** closes the editor and shows the chip, which reopens it.

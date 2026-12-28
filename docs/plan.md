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
- [x] Try two monitors with different scales, on different graphics chips
- [x] Screen recording: area or monitor, computer sound, microphone, small files
- [ ] While recording, a window that is always on top covers the controls after a click in it
- [ ] Record a Teams call, an hour of a large screen, and on a PC with an AMD or no graphics encoder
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
  bolt between two crop marks, on yellow. In the tray it is only the lines, white or black like the
  icons of Windows next to it, with a red dot while recording.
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
- **Steps** count by themselves: each is one more than the highest before it. A double-click on one gives it
  another number. That way the first can be 5, a few can be left out, and a number used twice, for the
  same step in two places, leaves the others alone. There is no field for where to start, no
  second list from 1, and no letters or 1.1.
- **Annotations stay editable** in recent screenshots. For that the original is kept next to the
  finished picture, including what was pixelated.
- **Recording** (2026-12-26): for the cases of every day, so that nobody needs Snipping Tool for short
  videos and OBS for sound. No webcam, streaming, scenes, editing, countdown or 120 pictures a second.
- **Recording is a process of its own**, started when Video is chosen and gone when the video is saved.
  The one that captures stays as fast and small as before.
- **No countdown**: Snipping Tool has one, which also hides how long the encoder takes to load. Here
  recording starts at once, and what comes before the encoder waits in memory, up to 400 MB. On a very
  slow PC the first seconds are less smooth, but complete.
- **PrtSc always starts with Picture**; the switch, R or "Record video…" in the tray menu change it. While
  recording, PrtSc stops.
- **Small files**: H.264 by the graphics chip with constant quality, 30 pictures a second, or 60 with a
  tick in the tray menu. H.265 would be smaller, but many programs and browsers can't play it. Without a
  usable chip Windows encodes with the processor, with larger files.
- **Sound** is all the computer plays, and the microphone that Windows uses, also when that changes in
  the middle. There is no list to choose from: Windows has one. The microphone is off at every start.
- **Own windows are not in the video.** Over a whole monitor the controls shrink to the time, and to a red
  microphone if that is on.
- **A window is recorded as a fixed area**: it doesn't follow when the window moves.
- **Videos** are with the recent screenshots, but are never deleted by themselves and don't count towards
  the 50. With `recent = 0` they go to the Videos folder. They are copied as a file, to paste into a chat.
  There is no "Open" next to "Play", as it would do the same.
- **Losing focus while editing** closes the editor and shows the chip, which reopens it.
- **Save as** (2026-12-28) writes a finished picture; the one that can still be edited stays with the recent
  ones. There is no file format of our own and nothing is associated with the program: such a file
  would contain what was pixelated, and no other program could open it. The dialog is that of Windows,
  which remembers the folder. PNG is always offered first, as JPG blurs text a little.
- **The chip** closes with its cross, a right click, after 5 seconds, or with a click anywhere else, since that
  means that work goes on. Not with Esc: it doesn't have the keyboard, so that Ctrl+V reaches the
  program below, and Esc would do something there too.

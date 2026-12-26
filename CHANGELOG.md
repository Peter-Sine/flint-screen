# Changelog

## 0.5.2

- Notifications, Task Manager and file properties now say "FlintScreen", not "FlintScreen.exe". After an update, Windows may show the old name once more.

## 0.5.1

- PrtSc works right after installing. Windows 11 gives the key to its Snipping Tool, and setup now offers to change that with one ticked box. Win+Shift+S still opens Snipping Tool.
- FlintScreen no longer says it has PrtSc while the key opens Snipping Tool. It uses Ctrl+PrtSc until then, and one click on its message or in the tray menu takes PrtSc.
- Switching the key off in Windows settings is noticed within seconds, without choosing the shortcut again.
- Uninstalling gives PrtSc back to Snipping Tool.

## 0.5.0

- Looks for a new version once a day and offers it in the tray menu. One click updates; nothing is installed unasked.
- The check runs in a separate process that lives for a moment, so it never slows anything down. "Check for updates daily" in the tray menu turns it off.

## 0.4.0

- In Russian too. FlintScreen follows the language of Windows; "Language" in the tray menu sets another one.
- Releases are now built by GitHub from the public code.

## 0.3.0

- The first public version, and the first one called FlintScreen.

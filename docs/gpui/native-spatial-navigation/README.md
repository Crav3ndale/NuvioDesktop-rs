# Native directional navigation

The arrows and the gamepad lead through every page, as `desktopSpatialNav.ts` does. Everything that can be pressed
says where it is while it is drawn (`Reach` in `src/desktop/spatial/draw.rs`), and an arrow goes to the nearest one
that way. Rows and pages scroll along. The focus is the window's own, so Tab and the arrows share it.

| File | Role |
| --- | --- |
| `spatial.rs` | what is on the page, the focus of each page, and coming back to it |
| `spatial/engine.rs` | which one is next |
| `spatial/draw.rs` | `reach`, `reach_in`, `steer`, and `modal`, which keeps the focus in a dialog |
| `spatial/input.rs` | the arrows, the gamepad's buttons, Ctrl+Tab, Ctrl+K, Ctrl+B and the menu key |
| `spatial/keyboard.rs` | the keyboard on screen, which the gamepad types with |
| `spatial/hints.rs` | the bar with the buttons of each page, while a gamepad is used |

- A new button takes `.reach(cx)` instead of `.tab_index(0)`, once. A dialog is passed through `modal(…)`.
- The pointer hides while the arrows lead, and the ring shows only then.
- In Settings, up and down do not choose another category on the way, unlike the release.
- Sounds of moving, choosing and going back are the release's (`controller_sound.rs`), and can be turned off.

## The keyboard on screen

A on a text field opens it, and so does Y, which leads to the search. It is drawn in the page and never has the focus:
the field keeps that, and the gamepad's buttons go to the keyboard while it is open. So it does not depend on the touch
keyboard of Windows. The idea and the buttons are those of NuvioDeck's `InAppOsk.kt` (GPL-3.0).

| Button | Does |
| --- | --- |
| A, B | types the chosen key, closes the keyboard |
| X, Y | deletes a letter, types a space |
| LB, RB | move the caret |
| LT, left stick pressed | symbols, capitals (once, locked, off) |
| Menu | searches or sends; in other fields it only closes the keyboard |

With the keyboard closed, X in the search field clears it.

Passwords, PINs and keys still need a real keyboard. A press on a real keyboard closes the one on screen.

## The gamepad

It is on for everyone, with the release's own setting to turn it off. Linux gilrs and Windows XInput are the existing
drivers, now shared through the GTK-free `nuvio-controller` crate. The existing
Tauri/Linux wrapper keeps its GTK foreground probe and previous input behavior.

The native worker does not exclusively grab a device or inject OS keys. Queued
messages are bounded, expire after 300 ms, and carry the foreground epoch sampled by the driver.
The GPUI window must still be the same active main window and profile at
delivery; a focus loss invalidates old queued commands. A held button or
direction is suppressed on startup/hotplug or when regaining foreground.
The native shell uses d-pad/left-stick directions, A and B. During playback,
the existing guarded controls also accept seek, volume, pause, Back, Audio,
Subtitles, Episodes, and Sources mappings where their UI state permits.
Editing/credential screens, inactive windows, and detached picture-in-picture
do not accept shell commands.

Linux packaging declares `libudev1` when the selected ELF links `libudev.so.1`.
macOS has no physical backend in this repository; the desktop directional
keyboard controls remain available. No physical device was available on the
test host. Hardware pairing, device permissions, mapping, hotplug,
latency, on-device Windows runtime, and physical Linux X11/Wayland behavior
remain unverified. No fake production devices were used.

## Checks

On 2026-12-23 the Windows app was used with the keyboard and with made-up button presses: rows, the banner, the
sidebar, a title's page, the episodes, sources, Settings, dialogs and menus. No gamepad was connected. The tests of
`spatial` cover which control is next. The fixture `real_desktop_spatial_keyboard_and_controller` runs on Linux.

### Controller transport verification

- The locked native GPUI package passed all-targets type checking on Linux
  with the offscreen fixture feature. Three device-free GPUI policy tests
  passed (default-off/profile opt-in, focus epoch invalidation, and distinct
  shell/player mapping). The real simulated-input native fixture was rerun
  after the bridge was linked and passed in 2.54 seconds.
- The extracted controller crate passed 14 Linux tests, including the
  pre-existing directional repeat, foreground, and JSON contract tests plus
  the new held-at-opt-in case. Its Windows XInput Rust target passed an offline
  `x86_64-pc-windows-gnu` type check. That crate check did not build or run
  the full current Windows GPUI binary.
- The locked Linux normal-dependency graph for the controller crate contains
  gilrs/libudev but no GTK/GLib; the native package metadata tests also passed.
- The existing Tauri platform wrapper passed a locked/offline Linux type check
  with its original exported controller API and GTK foreground binding.

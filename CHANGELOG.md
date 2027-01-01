# Changelog

Sapling 1.0.0 is a fork of Canopy 0.5.5. Entries below 1.0.0 are [Canopy's](https://github.com/ChrisZo11/Canopy) own.

## [1.0.1] - Unreleased

- Check for and install updates from the launcher, under System. Sapling also checks on its own unless you turn that off.
- Sapling starts faster: the menu bar appears while the taskbar, open apps and Dock icons are still loading.
- Spotlight, Control Center and call detection no longer wait on slow icon, power mode and audio lookups.
- Drawing is faster, and Sapling repaints less when nothing visible changes.
- A hidden Dock checks the mouse less often while you are away from the bottom edge.
- Lower memory use: fonts load only the parts in use, and a minimized launcher frees its window buffers.
- The first click after closing a panel is no longer slow, because Sapling waits before it frees memory.
- A broken config.json no longer resets your settings while Sapling runs. Sapling copies it to config.json.bak before saving over it.
- A double-click in a panel now counts as two clicks, not three.
- Force Quit keeps your selection on a refresh, unless the list of apps has changed.
- The menu bar volume icon follows the volume keys, and battery details refresh when you plug in or unplug.
- Quick changes to settings such as brightness and Wi-Fi now apply in the order you make them.
- Cleaned up and simplified the code.

## [1.0.0] - 2026-12-31

- Dock: icons bounce while an app starts, running apps keep their place, and magnification follows the mouse without lag.
- Menu bar: the app name opens a menu (Hide, Hide Others, Quit), open titles stay highlighted, and moving along the bar switches between open menus and panels.
- App switcher: mouse, arrow keys and H; Alt+` goes through all windows of an app.
- Spotlight learns what you pick for the text you type.
- Animations stop when "Animation effects" is off in Windows; the taskbar's auto-hide is set again after Explorer restarts; the dock and notch follow scale changes.
- Renamed to Sapling, with its own data folder, icon and startup entry; automatic updates off.
- Added notifications under the calendar and the current song in the menu bar.
- Lyrics lookups are limited to songs; versioned app installs share their pin's Dock icon.

## [0.5.5] - 2026-12-28

- Detects Chrome-based and Firefox-based browser profiles, including Guest and Private. Pin a profile to the Dock with its own badged icon.
- Notch: drag-and-drop File Shelf, Quick Timer, call card, disk and network stats, usage graphs, resizable lyrics drawer and a pinned status plugin.
- Dock: one to three dots show how many windows an app has, clicks cycle through them, and stray popup windows no longer appear.
- Safer taskbar recovery: --restore always brings the taskbar back, and crash recovery survives a damaged state file.
- The app switcher no longer swallows Ctrl+Alt+Shift+Q.
- Menu bar, Notch and Dock follow display and scale changes.
- Settings save safely, Notch and Dock edits no longer overwrite each other, and extreme values are limited.
- Security: updates must pass a checksum, redirects cannot drop HTTPS, and system files load only from Windows folders.
- Fixed clipboard handling, app indexing recovery and the optional tweaks script.
- Media seek, late album art updates, a more compact Control Center and faster profile icons.

## [0.5.0] - 2026-12-23

- Added the Notch, a top-center island with Notch, Pill and auto-hide styles, adjustable size and accent color from album art.
- Notch media: play controls, seek bar, audio visualizer, synced lyrics, media source list and audio controls. Works with desktop video players too.
- Notch tools: system stats, power mode, status plugins, wallpaper cycling, screen snip, microphone mute and system mute.
- Notch popups for volume, brightness, battery, notices and active calls. Menu bar items move aside for it.
- Added a Notch tab to Settings.
- Smoother Dock animations and magnification.
- No CPU wakeups when idle, and less memory use.
- Fixed command line handling when a process ID is missing or invalid.

## [0.4.0] - 2026-12-22

- Pin system tray apps to the menu bar, with monochrome or original icons, custom icons and reordering in Settings.
- Added status menu plugins with popovers, built-in icons and management in Settings.
- Removed the separate app tray button in favor of pinned tray apps.

## [0.3.2] - 2026-12-22

- Dock auto-hide.
- Drag apps or files onto the Dock to pin or open them. Shift-click works on running apps.
- Enter Wi-Fi passwords, switch audio output and connect or disconnect Bluetooth devices from the panels.
- Added an About popup and an update dialog.
- Spotlight, app switcher and menus follow the light or dark theme, and the menu bar adapts to the wallpaper.

## [0.3.1] - 2026-12-22

- Menu bar and Dock come back reliably after fullscreen apps.
- Launcher: smoother sliders, scrolling and switches, and fixed slider click areas.

## [0.3.0] - 2026-12-15

- Added an updater that checks, downloads, verifies and installs new versions.
- Custom Dock icons.
- New icon for the app, installer and tray.
- Microsoft Store apps group correctly and show sharp icons.

## [0.2.0] - 2026-12-14

- Added a settings launcher with run on startup, shell controls, Dock, menu bar and shortcut settings and taskbar recovery.
- Battery panel shows health, capacity, power, temperature and manufacture date.
- Renamed MacShell to Canopy and moved old settings over.

## [0.1.2] - 2026-12-14

- More reliable Wi-Fi: connect to saved and open networks and see a connecting status.
- Sharper system tray icons that read well in light and dark.

## [0.1.1] - 2026-12-14

- Apps and files open in the background.
- More reliable window switching and positioning.
- Dock magnification no longer sticks after dragging outside.
- Turning off taskbar hiding keeps the Dock and menu bar space.

## [0.1.0] - 2026-12-14

- Hides the Windows taskbar and restores it on exit or crash.
- Dock with pinned and running apps, magnification, drag to reorder or unpin, tooltips and right-click menus.
- Menu bar with system menu, app menus and clock.
- Panels for Control Center, Wi-Fi, Bluetooth, volume, battery, calendar and system tray.
- Spotlight search (Alt+Space) for apps and settings, with calculator, web search and history.
- App switcher (Alt+Tab and Alt+`), with quit and cancel keys.
- Optional, reversible Windows tweaks and a PowerShell profile.
- Portable exe and per-user installer.

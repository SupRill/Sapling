# How macOS and its Windows lookalikes work (researched 2026-12-31)

Only what matters for Sapling. "Unsourced" means known behaviour with no Apple document found for it.

## Facts worth keeping

- Magnification, Dock easing, bounce height, blur and shadow values: Apple publishes none. Numbers online are guesses, and so are Sapling's.
- Dock: attention bounce lasts about 1 s, or until focus if critical ([Apple](https://developer.apple.com/documentation/appkit/nsapplication/requestuserattention(_:))). Folders open as fan, grid or list ([Apple](https://support.apple.com/guide/mac-help/mchlp2209/mac)).
- Menu bar: 24 pt tall, extras up to 22 pt ([Bjango](https://bjango.com/articles/designingmenubarextras/)). Unavailable items are greyed, not hidden ([HIG](https://developer.apple.com/design/human-interface-guidelines/the-menu-bar)). Hover switching between open menus is unsourced.
- Type: body 13 pt, smallest 10 pt ([HIG](https://developer.apple.com/design/human-interface-guidelines/typography)). Default spring: response 0.55, damping 1.0 ([Apple](https://developer.apple.com/documentation/swiftui/animation/default)).
- Spotlight in Tahoe: Apps, Files, Actions and Clipboard modes ([MacRumors](https://www.macrumors.com/how-to/do-more-with-spotlight-in-macos-tahoe/)).
- [Boring Notch](https://github.com/TheBoredTeam/boring.notch): opens after 0.3 s of hover, spring 0.42/0.8 to open and 0.45/1.0 to close. Sapling: 0.12 s, about 0.30/1.0.
- [WinMac](https://github.com/Asteski/WinMac) is a bundle of other tools (Windhawk, StartAllBack, PowerToys, AutoHotkey, Nexus) with its own menu and launcher.
- "MacDock" has no single match; most likely [MyDockFinder](https://store.steampowered.com/app/1787090/MyDockFinder/) (closed source; previews, progress bars, several monitors).
- Seelen UI is AGPL: do not copy its code into this MIT project.

## Not done yet, best value first

1. Second monitor: `taskbar.rs` hides the taskbar on every screen, but the dock and bar are only on the main one.
2. Full-screen video on the main screen: focusing the second monitor probably brings the dock and bar back over it (`tracker.rs`, `is_primary_monitor_fullscreen`).
3. Icon bounce when an app wants attention (`RegisterShellHookWindow`, `HSHELL_FLASH`).
4. Fade and soft shadow for panels, Spotlight and the switcher.
5. Dock, bar and panels ignore the Windows transparency and high-contrast settings.
6. Windows' own volume popup probably shows next to the notch one.
7. Folders in the dock, window previews, closing single notifications, reordering status icons.
8. Spotlight: percentages, units, files, clipboard.
9. Text below 10 pt in about 59 places; round corners are plain arcs.

Settings that exist but do nothing: hot corners, Quick Look, `genie`, `showRecents`, `downloadsStack`.

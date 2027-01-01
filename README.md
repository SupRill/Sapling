<div align="center">

<img src="assets/readme/icon.svg" width="84" alt="Sapling icon">

# Sapling

A macOS-style dock, menu bar, notch, Spotlight and Alt+Tab for Windows 11.<br>
One small native app. Nothing to install alongside it.

![Release v1.0.1](https://img.shields.io/badge/release-v1.0.1-f0723a)
![Windows 11 x64](https://img.shields.io/badge/Windows-11%20x64-0078d4)
[![License MIT](https://img.shields.io/badge/license-MIT-2fd158)](LICENSE)

[**Download**](https://github.com/SupRill/Sapling/releases/latest)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/hero-night.svg">
  <img src="assets/readme/hero-day.svg" width="100%" alt="Sapling: a Mac-style dock, menu bar and notch for Windows 11, grown from Canopy. A young tree grows out of the dock, under a forest canopy that forms the menu bar.">
</picture>

[**Plant it**](#plant-it) · [**Walk the forest**](#walk-the-forest) · [**Shortcuts**](#shortcuts) · [**Make it yours**](#make-it-yours) · [**Growth rings**](#growth-rings)

</div>

A sapling is a young tree that starts out under the canopy. This one began from a friend's app, [Canopy](https://github.com/ChrisZo11/Canopy), and is growing into its own thing.

It replaces the Windows taskbar with a dock, a menu bar and a notch, and adds Spotlight and a Mac-style <kbd>Alt</kbd> <kbd>Tab</kbd>. It is one exe of about 3 MB, written in Rust, and when you quit it the taskbar comes back.

<img src="assets/readme/desktop.png" width="100%" alt="Sapling running: the menu bar across the top with Control Center open, and the dock at the bottom">

## Walk the forest

Look at the screen from top to bottom, the way you would look at a tree.

### The canopy: menu bar

The bar along the top belongs to whichever app is in front, with File, Edit, View and Window menus beside its name.

- Wi-Fi, battery, clock, and the song that is playing, with artwork and controls
- Control Center: Wi-Fi, Bluetooth, dark mode, power mode, brightness and sound
- A calendar with your Windows notifications under it
- Tray icons you pin, and small [status plugins](#status-plugins) you write yourself

### The clearing: notch

A gap in the leaves at the top centre. Rest the mouse on it and it opens.

<img src="assets/readme/notch.webp" width="100%" alt="Clip: the mouse touches the notch, it opens into a music player with live PC stats, and synced lyrics slide out">

- Media controls, seeking and synced lyrics
- A shelf to drop files on, and a countdown timer
- A call card with microphone mute
- CPU, memory, disk and network
- Volume, brightness and battery changes, shown as they happen

### The understory: Spotlight and the switcher

What appears between the bar and the dock when you call for it.

<table>
<tr>
<td width="50%"><img src="assets/readme/spotlight.webp" alt="Clip: Spotlight works out 365 times 24, then finds the Bluetooth settings page"></td>
<td width="50%"><img src="assets/readme/switcher.webp" alt="Clip: the mouse moves across the app switcher and picks each app in turn"></td>
</tr>
<tr>
<td><b>Spotlight</b> opens apps and Windows settings, does sums, searches the web, and learns what you pick.</td>
<td><b>The switcher</b> shows apps instead of windows. Pick with the mouse or the arrow keys.</td>
</tr>
</table>

### The forest floor: dock

Everything grows from here.

<img src="assets/readme/dock.webp" width="100%" alt="Clip: the mouse slides along the dock and the icons grow under it, each with its name">

- Icons grow under the mouse and bounce while an app starts
- One to three dots show how many windows an app has open
- Drag to reorder, drag off to remove, drop a file on an app to open it
- Browser profiles can have their own icon
- Auto-hide, if you want the whole screen

### The roots: getting your taskbar back

Hiding the taskbar is the risky part, so a second small process watches the first. If Sapling crashes or is killed, the watchdog brings the taskbar back.

> [!TIP]
> While Sapling runs, <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>Shift</kbd> <kbd>Q</kbd> quits it and brings the taskbar back. If the taskbar stays hidden after Sapling has gone, run `sapling.exe --restore`.

## Plant it

Get it from the [latest release](https://github.com/SupRill/Sapling/releases/latest): `Sapling-Setup.exe` installs it, `sapling.exe` runs on its own. The files are not signed, so Windows may warn you the first time: choose **More info**, then **Run anyway**.

Open it and press **Start Sapling**, and the dock appears. To update later, open the settings window and go to **System**, then **Software Update**.

<details>
<summary><b>Build it yourself</b></summary>

<br>

You need Windows 11 and [Rust](https://rustup.rs).

```powershell
git clone https://github.com/SupRill/Sapling.git
cd Sapling
cargo build --release
.\target\release\sapling.exe
```

</details>

<img src="assets/readme/settings.webp" width="100%" alt="Clip: a tour of the settings window, through General, Dock, Menu Bar, Notch and Shortcuts">

<details>
<summary><b>Command line</b></summary>

<br>

| Command | What it does |
|---|---|
| `sapling.exe` | Opens the settings window |
| `sapling.exe --shell` | Starts the dock, bar and notch directly |
| `sapling.exe --restore` | Brings the Windows taskbar back |
| `sapling.exe --demo spotlight` | Opens one view. Also `notch`, `switcher`, `controlcenter`, `wifi`, `calendar`, `battery`, `about`, `launcher` |

</details>

## Shortcuts

| Keys | Action |
|---|---|
| <kbd>Alt</kbd> <kbd>Space</kbd> | Spotlight |
| <kbd>Alt</kbd> <kbd>Tab</kbd> | App switcher |
| <kbd>←</kbd> <kbd>→</kbd> · <kbd>H</kbd> · <kbd>Q</kbd> · <kbd>Esc</kbd> | In the switcher: move, minimize, quit the app, cancel |
| <kbd>Alt</kbd> <kbd>`</kbd> | Next window of the same app |
| <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>Shift</kbd> <kbd>Q</kbd> | Quit Sapling and bring the taskbar back |

The switcher stays out of the way in full-screen apps, where <kbd>Alt</kbd> <kbd>Tab</kbd> is Windows' own.

## Make it yours

Most things have a switch in the settings window. Everything is stored in `%APPDATA%\Sapling\config.json`, and changes to that file apply within a couple of seconds.

<details>
<summary><b>Settings people change first</b></summary>

<br>

| Setting | Default | |
|---|---|---|
| `theme` | `"auto"` | `"dark"`, `"light"`, or follow Windows |
| `dock.iconSize` | `56` | Icon size |
| `dock.magnify` | `1.75` | How far icons grow under the mouse |
| `dock.autoHide` | `false` | Hide the dock until you reach for it |
| `menuBar.clockFormat` | `"ddd d MMM  HH:mm"` | Clock text |
| `spotlight.hotkey` | `"Alt+Space"` | Also `"Win+Space"` or `"Ctrl+Space"` |
| `notch.idleStyle` | `"notch"` | Also `"pill"` or `"autoHide"` |

</details>

<details id="status-plugins">
<summary><b>Status plugins</b></summary>

<br>

A plugin is a folder with a `plugin.json`. This one shows "Hi" in the menu bar.

`%APPDATA%\Sapling\plugins\hello\plugin.json`

```json
{ "name": "Hello", "mode": "file", "stateFile": "state.json" }
```

`%APPDATA%\Sapling\plugins\hello\state.json`

```json
{ "bar": { "text": "Hi" } }
```

Use `"mode": "poll"` with a `"command"` list to run a program that prints the same JSON. Plugins run with your own permissions, so only add ones you trust.

</details>

<details>
<summary><b>What goes online</b></summary>

<br>

Song title and artist go to [lrclib.net](https://lrclib.net) to find lyrics, only while lyrics are switched on and the lyrics drawer is open. Browser video titles are filtered out where Sapling can recognise them. Web searches open in your browser when you ask for one. Sapling checks GitHub for new versions automatically and does not install them by itself. You can change both in the settings window, under **System**, then **Software Update**. Plugins you add can do their own networking.

</details>

## Growth rings

A tree keeps every year it has lived. The heartwood here is Canopy; the green ring is what Sapling has grown since.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/rings-night.svg">
  <img src="assets/readme/rings-day.svg" width="100%" alt="Tree rings. From the centre: Canopy 0.1 and 0.2, the first dock and menu bar, then the launcher. Canopy 0.3, dock auto-hide and panels. Canopy 0.4, tray apps and plugins. Canopy 0.5, the notch and lyrics. Outer ring: Sapling 1.0, notifications, the song in the menu bar, one icon per app.">
</picture>

**Next ring:** a dock and bar on the second monitor, icons that bounce when an app wants you, folders in the dock, and window previews. Every change is in the [changelog](CHANGELOG.md).

> [!NOTE]
> Sapling is young. For now the dock and bar only show on the main screen, while the taskbar is hidden on all of them.

<details>
<summary><b>Finding your way around the code</b></summary>

<br>

| Part | Files in `src/` |
|---|---|
| Menu bar and its panels | `menubar` `appmenu` `applemenu` `flyout` `systray` |
| Notch | `notch` `notch_lyrics` `notch_tools` |
| Spotlight and switcher | `spotlight` `appindex` `switcher` `hooks` |
| Dock | `dock` `tracker` `activate` `browser_profiles` |
| Taskbar safety | `taskbar` `watchdog` `crash` `runtime` |
| Settings window and updates | `launcher_ui` `config` `startup` `updater` |
| System state and notifications | `sysctrl` `notifications` |
| Status plugins | `plugins` |
| About and Force Quit | `about` `forcequit` |
| Core and shared helpers | `main` `launcher` `tray` `msg` `logger` `frameclock` |
| Drawing | `gfx/` `theme` |

Run the tests with `cargo test`.

</details>

## Credit

Sapling is a fork of [Canopy](https://github.com/ChrisZo11/Canopy) v0.5.5 by [ChrisZo11](https://github.com/ChrisZo11). Most of what you see here started there. Both are under the [MIT license](LICENSE).

Not affiliated with Apple or Microsoft. The clips are real recordings of Sapling, trimmed, with the artwork as wallpaper and a silent stand-in track; the first screenshot is put together from separate captures.

<img src="assets/readme/roots.svg" width="100%" alt="Roots spreading through the soil">

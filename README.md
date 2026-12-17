# Notch

A Dynamic Island for Windows laptops. It sits at the top center of the screen as a small black pill, grows to show what is happening (music, charging, a timer, volume) and opens into a panel you can control without switching windows.

See [PLAN.md](PLAN.md) for the design direction, states, animations, features and milestones. Section 12 tracks progress.

## What works now

- **Idle:** a black pill with a status dot and three bars. The dot is green and pulses while the laptop charges, red and pulsing while an app uses the microphone or camera, and red and still when the battery is low. Otherwise the pill breathes slowly. Pauses in battery saver, after 10 minutes away, or when turned off in settings.
- **Open it:** push the cursor to the top center of the screen (or click it, if you choose "On click" in settings). Everywhere else the window is click-through.
- **Now playing:** artwork, title, artist, play/pause, previous, next, seek, and a waveform driven by the real output level. Works with any app that shows in the Windows media flyout (Spotify, browsers, Media Player).
- **Volume and brightness:** a short view when either changes, and sliders in the System tab. Brightness covers the built-in display; the row is hidden where Windows offers no brightness control.
- **Battery:** charging and unplugged views, a low-battery alert at 20% and 10%, and time left in the System tab.
- **Caps Lock:** a short on/off view.
- **Timer:** 5, 15, 25 and 50 minute presets, a countdown in the pill and an alert with a chime when it ends.
- **Shelf:** drop files on the island to keep them; drag them out into any app, click to open. The shelf keeps paths (not copies) and survives a restart.
- **Clipboard history:** the last 20 text and image items, kept in memory only. Click one to copy it again. Content that password managers mark as private is not recorded, and turning the module off forgets everything.
- **Downloads:** files arriving in the Downloads folder from Chrome, Edge or Firefox show in the pill with size and speed, and an alert offers to open the file or keep it on the shelf when it finishes.
- **Microphone and camera:** a short view when an app starts using either, and a row in the System tab naming the apps.
- **Bluetooth audio:** an alert when headphones or speakers connect or disconnect, with battery level when Windows reports it.
- **Notifications:** new Windows notifications appear as an alert. Windows may require the packaged (MSIX) build for this; if it refuses access, settings says so.
- **App search:** press Ctrl+K anywhere and the island turns into a search box over every app in the Start menu. Type a few letters or the initials ("vsc"), then Enter: an app that is already open comes to the front, any other starts. Ctrl+Enter starts a new window. Recent and open apps are listed first, and a pane on the right shows the chosen app. Change or turn off the shortcut in settings; it is let go while the island is hidden, so fullscreen apps keep their keys.
- **Split:** two activities at once (music and a timer, say) share the island, the second in a small bubble.
- **Settings:** gear icon in the open island, or Settings in the tray menu. Hover or click to open, idle animation, start with Windows, and which modules show.
- Hides while a fullscreen game, video or presentation runs. Tray icon with Settings, Pause and Quit. Only one copy runs at a time; launching it again opens settings.

## Run it

Requirements: Windows 10 or 11 with the WebView2 runtime (built in on Windows 11), Node.js 20+, pnpm, and Rust. Either Rust toolchain works: MSVC (with the Visual Studio C++ build tools) or GNU (with MinGW-w64 on PATH).

```sh
pnpm install
pnpm app          # run in development
pnpm app:build    # build an installer
```

### Preview the design in a browser

`pnpm dev`, then open `http://localhost:1420/?view=media` with sample data. The views are listed in `src/lib/demo.ts`: `idle`, `idle-recording`, `media`, `expanded`, `palette`, `launch`, `system`, `timer-panel`, `timer`, `split`, `shelf`, `shelf-empty`, `clipboard`, `settings`, `download`, `volume`, `brightness`, `charging`, `caps`, `privacy`, `alert`, `notification`, `download-done` and `device`.

## Structure

```
src-tauri/src/
  island.rs                window placement, click-through, hover, pause and fullscreen hiding
  bus.rs                   events to the UI, with a snapshot for late listeners
  settings.rs              settings file and the Windows Run key for autostart
  hotkey.rs                the global app search shortcut (RegisterHotKey)
  shelf.rs                 file shelf: drops, saved list, native drag out
  sources/media.rs         Windows media sessions (SMTC)
  sources/audio.rs         volume, mute, output peak level
  sources/brightness.rs    built-in display brightness (WMI)
  sources/system.rs        battery, Caps Lock, fullscreen apps, time away, mic and camera in use
  sources/clipboard.rs     clipboard history
  sources/downloads.rs     partial files in the Downloads folder
  sources/devices.rs       Bluetooth audio devices
  sources/notifications.rs Windows notifications
src/
  island/             the island shell, morph, idle loop, tabs, motion settings
  modules/            Now playing, Timer, Shelf, Clipboard, Downloads, System, Settings, short-lived views
  store/island.ts     state and the priority rules for what the island shows
  styles/tokens.css   colors, type and radii
```

## Credits

- Idle animation after the [Dynamic Island Loader](https://21st.dev/@su2491251/components/dynamic-island) by su2491251.
- App search after the command palettes by [aloksivastava1025](https://21st.dev/@aloksivastava1025/components/pixel-perfect-command-palette) (structure and keyboard), [emiralbayrak038](https://21st.dev/@emiralbayrak038/components/command-palette) (motion and matching) and [vovalopuh13](https://21st.dev/@vovalopuh13/components/command-palette) (the preview pane).
- Design rules from [unslop](https://github.com/heydamir/unslop) by Damir Sokolovsky.

# Notch

A Dynamic Island for Windows laptops. It sits at the top center of the screen as a small black pill, grows to show what is happening (music, charging, a timer, volume) and opens into a panel you can control without switching windows.

See [PLAN.md](PLAN.md) for the design direction, states, animations, features and milestones. Section 12 tracks progress.

## What works now

- **Idle:** a black pill with a status dot and three bars. The dot pulses and the bars move while the laptop charges; otherwise the pill breathes slowly. Pauses in battery saver and after 10 minutes away.
- **Hover to open:** push the cursor to the top center of the screen. Everywhere else the window is click-through.
- **Now playing:** artwork, title, artist, play/pause, previous, next, seek, and a waveform driven by the real output level. Meant for any app that shows in the Windows media flyout (Spotify, browsers, Media Player); not yet tested against a real player.
- **Volume:** a volume view when it changes, and a slider with mute in the System tab.
- **Battery:** charging and unplugged views, a low-battery alert at 20% and 10%, and time left in the System tab.
- **Caps Lock:** a short on/off view.
- **Timer:** 5, 15, 25 and 50 minute presets, a countdown in the pill, a split bubble when music also plays, and an alert with a chime when it ends.
- Hides while a fullscreen game, video or presentation runs. Tray icon with Quit. Only one copy runs at a time.

## Run it

Requirements: Windows 10 or 11 with the WebView2 runtime (built in on Windows 11), Node.js 20+, pnpm, and Rust. Either Rust toolchain works: MSVC (with the Visual Studio C++ build tools) or GNU (with MinGW-w64 on PATH).

```sh
pnpm install
pnpm app          # run in development
pnpm app:build    # build an installer
```

### Preview the design in a browser

`pnpm dev`, then open `http://localhost:1420/?view=media` with sample data. The views are `idle`, `media`, `expanded`, `system`, `timer-panel`, `timer`, `split`, `volume`, `charging`, `caps` and `alert`.

## Structure

```
src-tauri/src/
  island.rs           window placement, click-through, hover detection
  bus.rs              events to the UI, with a snapshot for late listeners
  sources/media.rs    Windows media sessions (SMTC)
  sources/audio.rs    volume, mute, output peak level
  sources/system.rs   battery, Caps Lock, fullscreen apps, time away
src/
  island/             the island shell, morph, idle loop, tabs, motion settings
  modules/            Now playing, Timer, System, short-lived views
  store/island.ts     state and the priority rules for what the island shows
  styles/tokens.css   colors, type and radii
```

## Credits

- Idle animation after the [Dynamic Island Loader](https://21st.dev/@su2491251/components/dynamic-island) by su2491251.
- Design rules from [unslop](https://github.com/heydamir/unslop) by Damir Sokolovsky.

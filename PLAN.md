# Notch: plan

A Dynamic Island for Windows laptops. It sits at the top center of the screen as a small black pill, grows to show what is happening (music, charging, a timer, a download) and opens into a panel you can control without switching windows.

This document is the plan. Progress is tracked in section 12.

---

## 1. Direction

Written with the [unslop](https://github.com/heydamir/unslop) skill's five-line direction. Every design decision below follows from it.

| | |
|---|---|
| **Product** | A status strip at the top of a Windows laptop screen that shows what is playing, charging, counting down or arriving, and controls it in place |
| **Character** | Quiet, quick, exact |
| **World** | The black bezel and camera cutout of a laptop at night: ink, glass, one small status light |
| **Moments** | Album art in Now Playing, with its color carried into the progress bar; the charging ring as it fills |
| **Signature** | The live dot: one 6px dot at the left of the pill that is lit only while something is live. It is green for live audio or charging and red for low battery. It never appears anywhere else in the app. |

Template check: if you swap the name for another product, the screen should no longer fit. The live dot, the bezel-black surface and the album-art moment are what tie it to this product.

---

## 2. Stack

| Layer | Choice | Why |
|---|---|---|
| Shell | **Tauri v2** (Rust) | Small binary, uses about 40 to 80 MB RAM on WebView2 versus about 150 MB or more for Electron, and gives direct access to WinRT and Win32 through the `windows` crate |
| UI | **React 19 + TypeScript + Vite** | The idle reference and the transition patterns are React and Motion code |
| Animation | **Motion** (`motion/react`, formerly framer-motion) | Spring layout morphs, `layoutId` shared elements, `AnimatePresence` |
| Styling | **Tailwind CSS v4** with CSS-variable tokens | Tokens live in one file (section 4) |
| Icons | **lucide-react** | One set, 16px, stroke 1.5 |
| Type | **Geist** + **Geist Mono** | Fits "precise, calm"; mono with tabular figures for times and percentages |
| State | **Zustand** | Small store for the activity queue |

C# WPF was the other candidate. Tauri won because the design references are React and Motion code, and morph animations are much easier to get right in Motion.

---

## 3. Island states

```
            hover / click                     click outside / Esc
  ┌──────┐ ───────────────▶ ┌───────────┐ ───────────────────▶ ┌──────┐
  │ Idle │                  │ Expanded  │                      │ Idle │
  └──┬───┘ ◀─────────────── └───────────┘                      └──────┘
     │      activity starts      ▲
     ▼                           │ hover
  ┌─────────┐ ───────────────────┘
  │ Compact │  (music playing, timer running, charging toast…)
  └─────────┘
```

| State | Size (w × h) | Radius | Content |
|---|---|---|---|
| **Idle** | 96 × 32 | 16 (full pill) | Live dot and a three-bar waveform (see section 5) |
| **Compact** | 288 × 36 | 18 (full pill) | Leading item (art, icon, dot) on the left, trailing item (waveform, time, %) on the right, nothing over the camera area in the middle |
| **Split** | 288 × 36 plus a 36 × 36 bubble | 18 | Two persistent activities, for example music in the main pill and a timer in the bubble |
| **Expanded** | 400 × 184 | 28 | Full controls, with a tab row when more than one module is available |
| **Alert** | 360 × 72 | 28 | Short-lived: notification, low battery, timer done, device connected |

All sizes are on the 4px grid. Inner radius = outer radius minus padding (for example, expanded is 28 with 20 padding, so album art is 8, the floor is 4).

### Activity priority

When several things happen at once, the store chooses what the island shows:

1. Alert (notification, low battery, timer finished): shown for 4 s, then the island returns to whatever was underneath
2. Transient OSD (volume, brightness, Caps Lock): 1.5 s after the last change
3. Charging plugged or unplugged: 3 s
4. Persistent: Now Playing, running timer, download in progress (two at once use the split state)
5. Idle

---

## 4. Design tokens (unslop, ink ramp)

```css
/* surface: the island is true black so it blends into the bezel */
--island:        #000000;
--raised:        #11141c;   /* tab row, slider track, file chips */
--raised-2:      #1a1e28;   /* hover */
--hairline:      rgb(238 240 245 / 0.08);

/* text: three roles only */
--text:          #eef0f5;
--text-2:        #a3a9b8;
--text-muted:    #7a8296;

/* meaning, used rarely */
--live:          #4cc38a;   /* the live dot, charging, the one accent */
--danger:        #e5484d;   /* low battery, mic in use */

/* motion */
--ease:          cubic-bezier(0.22, 1, 0.36, 1);
--t-feedback:    140ms;     /* hover, press */
--t-swap:        200ms;     /* content cross-fade */
--t-enter:       360ms;     /* alerts entering */
```

Rules carried over from unslop:

- No gradients on surfaces, no glows, no colored shadows. Depth comes from `--raised` steps and hairlines.
- One accent (`--live`). The only rich color is the album art and the progress bar tinted from it, which is the moment.
- No emoji anywhere in the UI. Icons are lucide at 16px with stroke 1.5, in `--text-2`.
- Sentence case. No exclamation marks. Labels have no trailing periods. For example: "Charging · 64%", "Timer done", "AirPods connected".
- Numbers use `font-variant-numeric: tabular-nums` and Geist Mono for time and percentages.
- Weights are 400 and 500 only. Hierarchy comes from size and color.
- Type sizes are 12, 13, 14 and 16 only.
- Animate `transform` and `opacity` only, with one exception: the island's own width, height and radius are animated directly by the morph spring. A transform-based (FLIP) morph stretches the content inside during the spring, and the island is a handful of nodes in its own window, so the layout cost is negligible. Every loop and every element inside the island still uses transform and opacity only.

---

## 5. Idle animation

This is based on the [Dynamic Island Loader](https://21st.dev/@su2491251/components/dynamic-island) by su2491251: a black pill whose width gently breathes, a pulsing green dot, and three waveform bars.

What the reference does:

| Part | Reference values |
|---|---|
| Pill | `width: [80, 110, 80]`, 2.2 s, ease-in-out, loops forever |
| Dot | 6px emerald, `opacity: [0.4, 1, 0.4]`, 1.1 s loop |
| Bars | 3 × 2px wide, `height: [3, 8, 3]`, 0.8 s loop, staggered 0.15 s |

How we adapt it:

1. **No layout animation in the loop.** The reference animates `width` and `height`, which causes layout work on every frame. We animate a background layer with `scaleX` (1 to 1.12 while live, the reference's ratio; 1 to 1.06 when calm) while the content stays still, and the bars use `scaleY` with `transform-origin: center`.
2. **One low-rate timer, not CSS keyframes.** The first build used CSS keyframes, expecting them to be nearly free on the compositor. Measured in the app, they were not: in a transparent WebView2 window Chromium redraws at the display's full frame rate while any CSS animation runs, which cost about 15% of one core (stepped timing did not help). The loop now runs from one shared 15 fps timer (`src/lib/ticker.ts`) that writes a few transforms, so a frame is drawn only when something changed. Measured in the dev build: 0.2% of one core with no loop, about 7% with the breath running, against about 20% with CSS keyframes. Motion is used only for state changes.
3. **The loop means something.** unslop forbids pulsing on things that are not live, so the dot pulses only while something is live. In idle that means charging below 100%; a laptop sitting plugged in at 100% is not live. When nothing is live, the dot is static at `--text-muted` and the bars rest at their lowest. The pill keeps a slower breath (3.2 s, ±6%) so the island still feels alive, which is the idle look you asked for.
4. **Stops when it should.** The loop pauses when Windows "reduce animations" is on (`prefers-reduced-motion`), in battery saver, while a fullscreen app runs, and after 10 minutes with no input. A setting to turn it off is still to come (M5).

Colors are mapped to tokens: `bg-zinc-950` becomes `--island`, `emerald-500` becomes `--live`, and `zinc-300` becomes `--text-2`.

---

## 6. Transitions

Your message mentioned a reference for the transition animation, but no link came through. The plan below uses the standard Dynamic Island pattern. Send the link and this section will be updated to match it.

### 6a. Morphing between states (idle to compact to expanded)

- The pill is one `motion.div` with `layout`. Its size and radius change with a spring: `{ type: "spring", visualDuration: 0.42, bounce: 0.18 }`.
  - unslop prefers no bounce. A small amount (0.18) is kept for the shape only, because the iPhone-style morph is the product's identity. Everything else uses `--ease` with no overshoot.
- Content inside is wrapped in `AnimatePresence mode="popLayout"`. Outgoing content fades out and scales to 0.96 over 120 ms. Incoming content fades in and scales from 0.96 to 1 over 200 ms, with a 60 ms delay so it lands after the shape.
- An optional 4px blur on the outgoing content (small blurs only, per unslop) gives the iOS "melt".
- Shared elements keep their identity across states with `layoutId`. For example, the album art in compact (20px) grows into the expanded artwork (64px) instead of fading.

### 6b. Moving between tabs or items (inside the expanded panel)

The panel has a tab row (Media, Timer, Shelf, Clipboard), shown only when more than one module is active.

- **Active indicator:** one `motion.div` with `layoutId="tab-indicator"` slides under the active tab on a `--raised` surface step with a hairline. It uses the same spring as the morph with bounce 0.
- **Directional content slide:** the direction is +1 or -1 depending on the tab index. Outgoing content moves 12px the other way and fades out. Incoming content starts 12px on its side and fades in. Durations: 200 ms in, 140 ms out.
- **Height follows content:** the panel is `layout`, so switching from Media (184 tall) to Clipboard (240 tall) resizes smoothly instead of snapping.
- **Keyboard:** Left and Right arrows switch tabs. The scroll wheel over the tab row does the same. Focus rings are visible.
- **List items** (clipboard entries, shelf files) use a hover surface that slides between rows with its own `layoutId`, so the highlight moves instead of blinking.

---

## 7. Features

### Phase 1: core

| Feature | Compact | Expanded | Windows source |
|---|---|---|---|
| **Now Playing** | Art (20px) on the left, live waveform on the right, driven by real audio peak levels | Art 64px, title, artist, scrubber, previous, play/pause, next | `GlobalSystemMediaTransportControlsSessionManager` (WinRT SMTC); peaks from `IAudioMeterInformation` |
| **Volume and brightness** | Icon with a thin level bar for 1.5 s | Sliders in the expanded panel | `IAudioEndpointVolume` callback; brightness via WMI `WmiMonitorBrightness` |
| **Battery** | On plug-in: "Charging · 64%" with a ring that fills; below 20%: red dot and "Battery low · 18%" | Percentage and time remaining | `GetSystemPowerStatus`, plus `RegisterPowerSettingNotification` for change events |
| **Caps Lock** | "Caps Lock on" or "Caps Lock off" for 1.2 s | none | Low-level keyboard hook (`WH_KEYBOARD_LL`) |

### Phase 2: productivity

| Feature | What it does |
|---|---|
| **Timer and Pomodoro** | Presets of 5, 25 and 50 minutes. Compact shows a countdown ring and mm:ss in mono. Shows an alert when done. |
| **File shelf** | Drop files on the island to keep them there; drag them out into any app. The shelf survives a restart. |
| **Clipboard history** | The last 20 text and image items; click one to copy it again. `AddClipboardFormatListener` |
| **Download progress** | Watches the Downloads folder for `.crdownload` and `.part` files and shows a ring with the file name |

### Phase 3: system

| Feature | Source |
|---|---|
| **Notifications** | `UserNotificationListener`. This needs package identity, so the app ships as MSIX or a sparse package (see risks) |
| **Mic and camera in use** | Registry `CapabilityAccessManager\ConsentStore` "LastUsedTimeStop == 0" |
| **Bluetooth audio connected** | Device name and battery via `Windows.Devices.Bluetooth` |
| **Next calendar event** | Outlook or Google Calendar, later and optional |

### Phase 4: storage

| Feature | What it does |
|---|---|
| **Storage cleanup** | Finds the caches and build folders on this device, shows their sizes and clears them. Adapts to each person's PC through a rule catalog. See section 13. |

### Always on

- Hides automatically while a fullscreen game, video or presentation runs (`SHQueryUserNotificationState`)
- Tray icon with Settings, Pause and Quit
- Starts with Windows (optional)
- Settings: which modules are on, idle animation on or off, light-touch mode (click to open instead of hover)

---

## 8. Architecture

```
notch/
├─ src-tauri/
│  ├─ src/
│  │  ├─ main.rs            app setup, tray, autostart
│  │  ├─ window.rs          top-center placement, DPI, always-on-top, click-through
│  │  ├─ fullscreen.rs      hide while a fullscreen app runs
│  │  └─ sources/           each source emits typed events to the UI
│  │     ├─ media.rs        SMTC sessions, art, play state, commands
│  │     ├─ audio.rs        volume, mute, peak meter
│  │     ├─ power.rs        battery, AC plug events
│  │     ├─ keys.rs         Caps Lock / Num Lock
│  │     ├─ clipboard.rs
│  │     ├─ downloads.rs
│  │     ├─ notifications.rs
│  │     └─ storage.rs      cleanup: detect, measure, clean (section 13)
│  ├─ cleanup-rules.json    the rule catalog (section 13)
│  └─ tauri.conf.json       transparent, no decorations, skipTaskbar
└─ src/
   ├─ styles/tokens.css     section 4
   ├─ store/activities.ts   priority queue (section 3)
   ├─ island/
   │  ├─ Island.tsx         shell, layout morph, hover and click handling
   │  ├─ Idle.tsx           section 5
   │  ├─ motion.ts          shared springs and variants (section 6)
   │  └─ Tabs.tsx           layoutId indicator, directional slide
   └─ modules/
      ├─ NowPlaying/   Volume/   Battery/   Timer/
      └─ Shelf/        Clipboard/   Notifications/
```

**Window model.** One transparent, borderless window of a fixed size (480 × 280) at the top center of the primary display. The pill animates inside it, so the OS window never resizes, which avoids flicker. By default the window ignores the mouse. Rust watches the cursor (`GetCursorPos` at 30 Hz, only while the cursor is in the top 300px band) and turns mouse input on only when the cursor is over the pill's rectangle, which the UI reports. Everything around the pill stays click-through.

**Events.** Rust sources push events (`media://update`, `power://plug`…) with `app.emit`. The UI sends commands back through `invoke` (`media_toggle`, `set_volume`…). The UI never polls.

---

## 9. Milestones

| # | Milestone | Done when |
|---|---|---|
| M0 | Project setup | Tauri v2, Vite, React, TS, Tailwind v4, Motion, Geist and lucide build and run; tokens file in place |
| M1 | Island shell | Window placed and click-through works; idle animation matches section 5; hovering morphs to an empty expanded panel and back; reduced motion respected |
| M2 | Now Playing | Spotify, a YouTube tab in Edge or Chrome, and the Media Player app all show and can be controlled; art morphs between compact and expanded |
| M3 | Volume, brightness, battery, Caps Lock | Each change appears within 100 ms; the priority queue resolves overlaps correctly |
| M4 | Tabs, Timer, Shelf, Clipboard | Tab transitions match section 6b; drag in and out of the shelf works with Explorer and the browser |
| M5 | Fullscreen hide, settings, tray, autostart, notifications | Hides while a fullscreen game or video runs; settings persist |
| M6 | Polish and release | unslop audit pass with an empty list; performance budget met; signed installer on GitHub Releases |
| M7 | Storage cleanup | Rule catalog loads; only rules that match the device appear; dry run shows sizes; cleaning frees space without touching anything on the never list; tested on a PC with and one without Docker, Node and Python |

### Performance budget

- Idle: under 1% CPU and under 100 MB RAM for the whole process tree
- Morph animations hold 60 fps on integrated graphics
- Time from launch to visible pill: under 1 s

---

## 10. Risks

| Risk | Plan |
|---|---|
| Hiding the Windows 11 volume flyout is not officially supported | Show the island's volume view alongside it. Hiding the native flyout is a stretch goal researched in M3. |
| `UserNotificationListener` needs package identity | Ship as MSIX, or as a sparse package next to the NSIS installer; notifications come last (M5) |
| Some players don't publish to SMTC | List the ones that work in the README; a fallback is out of scope |
| WebView2 transparency and click-through edge cases | Built into M1 so problems surface first |
| An all-day idle loop costs battery | CSS compositor animation, plus the pause rules in section 5 |
| Cleanup deletes something a person needed | Clean only folders that a rule names, never follow links or junctions, keep a hard-coded never list that no rule can override, dry run before every clean, log every deletion (section 13) |

---

## 11. Open questions

1. **Transition reference:** the link for the tab and item transition style did not come through. Send it and section 6 will be updated to match.
2. **Hover or click to expand:** the plan defaults to hover with a 150 ms intent delay, with click available in settings.
3. **Laptop with a notch or camera bump on top?** If so, the compact layout can leave a gap in the middle to wrap around it.

---

## 12. Progress

| # | Milestone | Status |
|---|---|---|
| M0 | Project setup | Done. Tauri 2.13, React 19, Vite 8, Tailwind 4, Motion, Geist, lucide |
| M1 | Island shell | Done. Placement, click-through with hover from Rust, the morph, idle loop, pause rules |
| M2 | Now Playing | Built, not yet tested with a real player: SMTC session picking, artwork, controls, seek, live waveform from the output peak meter, art-tinted progress bar |
| M3 | Volume, brightness, battery, Caps Lock | Done. Brightness through WMI events (no polling), slider in System, OSD on change |
| M4 | Tabs, Timer, Shelf, Clipboard | Done. Tabs became icons with the active label (five did not fit as text). Shelf with drop in, native drag out (`drag` crate) and a saved list; clipboard history with image thumbnails and private-content skipping; downloads from partial files |
| M5 | Fullscreen hide, settings, tray, autostart, notifications | Done. Settings view and JSON file, tray Settings / Pause / Quit, autostart through the HKCU Run key, notifications through `UserNotificationListener` (access was granted unpackaged on the dev machine; other Windows builds may need MSIX). Also mic and camera in use, Bluetooth audio connect and battery |
| M6 | Polish and release | Not started |
| M7 | Storage cleanup | Built (section 13). Catalog of 21 rules, project scan grouped by git repository, growth watch, never list and log in code, undo pill before every clean, flux progress bar, one admin prompt for system files, Docker disk compaction. Dry run tested on the dev PC (Node, Python, Rust, Docker installed, Docker not running). Not yet tested: a PC without Docker, Node and Python, a real system-files clean through the admin prompt, and compaction |

Not built: the optional calendar module (section 7, phase 3).

Tested in the running app (Dec 2026): brightness read and set, clipboard text and image capture and copy back, download progress and the finished alert, shelf add, save and clear, settings saved and autostart detected. Not yet tested by hand: dropping files from Explorer onto the island, dragging shelf files out, a Bluetooth device connecting, an app starting to use the microphone, and a live notification.

### Measured performance (release build, 12-core laptop, Dec 2026)

| | Measured | Budget |
|---|---|---|
| CPU, idle loop off | 0.2% of one core | |
| CPU, calm idle loop at 15 fps | 4.5 to 30% of one core across samples, usually 5 to 15% (about 0.4 to 1.3% of total CPU) | under 1% of total |
| CPU, with CSS keyframes (first build, replaced) | about 20% of one core | |
| Memory, private, all processes | about 266 MB, most of it WebView2 | under 100 MB |
| Release executable | 3.7 MB | |

The CPU budget is borderline and the memory budget was not realistic for WebView2, which alone takes 150 to 250 MB. Options to cut idle CPU further: run the calm breath only for a short time after each activity, or make it a setting.

---

## 13. Storage cleanup

Notch finds what is filling the disk on this PC, shows the sizes and clears it. Every PC has different tools installed, so the cleanup list is data, not code. A rule catalog ships with the app. On each device Notch checks which rules apply, measures them, and the person decides what gets cleaned.

### 13a. The rule catalog

Each rule says how to recognise an item, where it lives and how to clean it. The catalog lives in `src-tauri/cleanup-rules.json` and is built into the app. Supporting a new app means adding a rule, not writing code.

```json
{
  "id": "npm-cache",
  "name": "npm cache",
  "tier": "safe",
  "detect": { "command": "npm" },
  "location": { "ask": "npm config get cache", "fallback": "%LOCALAPPDATA%\\npm-cache" },
  "clean": { "run": "npm cache clean --force" }
}
```

A rule with conditions, for a browser:

```json
{
  "id": "chrome-cache",
  "name": "Chrome cache",
  "tier": "safe",
  "detect": { "folder": "%LOCALAPPDATA%\\Google\\Chrome\\User Data" },
  "location": { "glob": "%LOCALAPPDATA%\\Google\\Chrome\\User Data\\*\\{Cache,Code Cache,GPUCache}" },
  "clean": { "delete": "contents" },
  "when": { "appClosed": "chrome.exe" }
}
```

| Field | Meaning |
|---|---|
| `detect` | Whether this device has the item: a command on PATH, a folder, a registry key or a running process. A rule that does not match never appears, so a PC without Docker never sees the Docker rule. |
| `location` | Where the item is. Ask the tool when it can say (`npm config get cache`, `uv cache dir`, `pip cache dir`, `yarn cache dir`, `pnpm store path`), because people move their caches. Otherwise a fallback path with environment variables. |
| `clean` | The tool's own clean command where one exists, so the tool cleans itself properly. Otherwise delete the files inside the location, with an optional "older than N days" filter. |
| `when` | Conditions: the app must be closed (browsers), a service must be running (Docker), admin is needed (system folders). |
| `tier` | `safe` cleans without asking, `ask` shows a prompt, `never` only reports the size. The tier is the default until the person chooses (13d). |

BleachBit's CleanerML and the community `winapp2.ini` already describe hundreds of apps this way. Use them as references for paths, and check their licenses before copying any rules.

### 13b. Clear all of it, no size limit

A cache is only a copy of something that can be downloaded or rebuilt again, so a clean clears every real cache completely, whatever its size. There is no minimum size per item.

The cost is time and data, not lost work: the next install, build or Docker pull downloads everything again, and games stutter briefly while their shader cache rebuilds. On mobile data that matters, so a full clean does not run at every sign-in. It runs:

- when free space falls below 10% of the drive,
- on a weekly schedule, if the person turns it on,
- or when the person presses Clean.

### 13c. Starting catalog (Windows)

| Item | Tier | How to clean | Notes |
|---|---|---|---|
| npm cache | safe | `npm cache clean --force` | |
| Yarn cache | safe | `yarn cache clean` | Yarn 2+ exception: some projects run straight from the cache. Detect it and skip or warn, see 13f |
| pnpm store | safe | `pnpm store prune` | |
| uv cache | safe | `uv cache clean` | |
| pip cache | safe | `pip cache purge` | |
| Cargo registry cache | safe | delete `~\.cargo\registry\cache` | |
| Gradle caches | safe | delete `~\.gradle\caches` | Only while no Gradle daemon runs |
| Docker build cache | safe | `docker builder prune -a -f` | Only while Docker runs |
| Unused Docker images | safe | `docker image prune -a -f` | Removes only images no container uses |
| User Temp | safe | delete files in `%TEMP%` | Skip files in use |
| NVIDIA and AMD shader caches | safe | delete `NVIDIA\DXCache`, `GLCache`, `AMD\DxCache` | Games rebuild them |
| Browser caches (Chrome, Edge, Brave, Firefox) | safe | delete only `Cache`, `Code Cache`, `GPUCache` in each profile | Only while that browser is closed. Never the profile folder itself |
| Editor caches (VS Code, Cursor and similar) | safe | delete only `Cache`, `CachedData`, `GPUCache` | Never `User` or `globalStorage` |
| Windows Update downloads | safe, admin | delete `C:\Windows\SoftwareDistribution\Download` | Behind the "clean system files" button, 13f |
| Windows Temp | safe, admin | delete files in `C:\Windows\Temp` | Same button |
| Project build folders | ask | delete the folder | Found by the scan in 13e |
| Docker disk compaction | ask, admin | prune, stop Docker, `wsl --shutdown`, `diskpart` `compact vdisk` | Docker's disk file never shrinks by itself. Manual button only |

### 13d. Each person's choices

For each rule the person picks always clean, ask me or never, and the choice is saved with the other settings (`settings.rs`). A new rule starts at its tier. Notch never changes a choice the person made.

### 13e. Finding what no rule names

**Project build folders.** Rules cannot list everyone's projects, so Notch scans the user's folders for build output, recognised by a marker file next to it:

| Folder | Marker next to it |
|---|---|
| `node_modules`, `.next`, `.turbo`, `dist`, `build` | `package.json` |
| `target` | `Cargo.toml` |
| `.gradle`, `build` | `build.gradle` or `settings.gradle` |
| `venv`, `.venv`, `__pycache__` | `pyproject.toml`, `requirements.txt` or a `.py` file |

These are in the `ask` tier, and each one shows when its project was last changed, so "not touched for 30 days" is the obvious pick. A project whose app is running from that folder is skipped.

**Growth watch.** Notch saves the size of each large folder at every scan. When a folder that no rule names grows fast, for example by 20 GB in a week, Notch reports it with its path and never deletes it. This is how an app caching a copy of another PC's `pagefile.sys` was found during testing.

### 13f. Safety rules

These live in the cleaning code, not in the catalog, so no rule can override them.

- **Dry run first.** Every clean starts by measuring and showing what will be removed.
- **Stay inside the rule.** Delete only inside the folder a rule names. Never follow links or junctions.
- **Skip what is in use.** A locked file is skipped, never forced.
- **Apps must be closed** where a rule says so. If the app is open, the item waits for the next clean.
- **Yarn 2+:** if any project has `.yarnrc.yml` with the global cache on, warn before clearing the Yarn cache. Those projects need `yarn install` afterwards.
- **One admin prompt.** Items that need admin are grouped behind a single "clean system files" button and never run in the background.
- **Never list**, whatever the catalog says: Docker containers and volumes, browser profile folders (logins and cookies), editor `User` and `globalStorage` folders (settings and chat history), Documents, Desktop, Pictures, Downloads, and Windows `Prefetch` (it speeds up app starts and frees almost nothing).
- **Not a cleanup task:** the page file. Notch can point out when Windows has made it large and link to the setting, but it never deletes or resizes it.
- **Log** every deletion with its path, size and time (`cleanup.log` in the app's data folder, one line per folder cleaned).

### 13g. Privacy

Scanning, measuring and cleaning all happen on the device. Folder paths and sizes are never sent anywhere. If the catalog is later updated over the network, updates are signed, so nobody can push a harmful rule.

### 13h. In the island

| State | What it shows |
|---|---|
| **Alert** | "Storage low · 8% free" when free space falls below 10%, with a Clean button |
| **Expanded, System tab** | A "Clean up 23.4 GB" row. Opening it lists each item with its size and a switch, project folders under their own heading |
| **Compact** | While cleaning, the amount freed so far and a small flux bar |
| **Alert, after** | "Freed 12.4 GB", plus a short note for any item that was skipped because its app was open |

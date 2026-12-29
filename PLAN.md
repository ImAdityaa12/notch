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

A recorded meeting (section 16) is in view all the time, whatever else is: as its own pill, as a bar with Pause and Stop on top of an open panel, card or alert, or as a bubble with the red dot and the time beside the views that are gone in a moment.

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
| **Mic and camera in use** | Registry `CapabilityAccessManager\ConsentStore` "LastUsedTimeStop == 0". No longer kept up to date on the dev PC's Windows (16e): use audio sessions for the microphone |
| **Bluetooth audio connected** | Device name and battery via `Windows.Devices.Bluetooth` |
| **Next calendar event** | Outlook or Google Calendar, later and optional |

### Phase 4: storage

| Feature | What it does |
|---|---|
| **Storage cleanup** | Finds the caches and build folders on this device, shows their sizes and clears them. Adapts to each person's PC through a rule catalog. See section 13. |

### Always on

- Hides automatically while a fullscreen game, video or presentation runs (`SHQueryUserNotificationState`), except while a meeting is recorded (section 16)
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

**Window model.** One transparent, borderless window of a fixed size (480 × 520) at the top center of the primary display. The pill animates inside it, so the OS window never resizes, which avoids flicker. By default the window ignores the mouse. Rust watches the cursor (`GetCursorPos` at 30 Hz, only while the cursor is in the top 300px band) and turns mouse input on only when the cursor is over the pill's rectangle, which the UI reports. Everything around the pill stays click-through.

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
| M8 | Dictation | Holding a shortcut and talking puts clean text at the cursor in any normal app; words the user teaches it are remembered (section 14, steps D0 to D7) |
| M9 | Personal touches | Tone per app, snippets and edit by voice work on top of dictation (section 15) |
| M10 | Meeting notes | A call can be recorded with one click and ends as a summary, action items and a searchable transcript (section 16) |
| M11 | Capture and recap | Spoken reminders and notes, writing style, daily recap (section 15) |
| M12 | Mail | Several Gmail accounts in a Mail tab that takes the Timer tab's place: new mail alerts, inbox, reading, replying, sending and action items, without a browser open (section 17). Does not depend on M8 to M11, except for its AI parts |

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
| M8 | Dictation | D1 to D5 built (section 14k), voice test (D0) ready for the user's recordings. The person puts the engines and models in place with the README's steps. D6: the start of the microphone is fixed and the targets are measured (14i); left is the user's own voice |
| M9 | Personal touches | Built: tone per app, snippets and edit by voice (section 15a). Checks in 14k |
| M10 | Meeting notes | N1, the two-track recording (16e), and N2, the live transcript (16f), are built and checked with generated sound. Not yet tried in a real Zoom, Teams or Meet call. N3 and N4 (16g): notes and calls that are noticed by themselves are built; checked with made-up calls and the real text model, not with a real call. Search in transcripts is missing |
| M11 | Capture and recap | Planned (section 15). Nothing built yet |
| M12 | Mail | G1 and G2 built, two real accounts connected (section 17g). Checked so far: unit tests for token and account storage, reading changes, a stale position, no repeated alerts, one account failing and quiet hours; Google's real servers refuse a made-up client as expected; the views with sample data in a browser; and in the running app (release build) the setup form and its keyboard, the client secret going only to Credential Manager, the sign-in page opening and Cancel, an account without a sign-in, editing and removing it, and "timer 25". Not yet: new mail alerts from Gmail and opening a mail in the right account. G3 to G7 (17h) are built in the large window: reading, sending, and the plan of the day (section 18). Checked with a pretend Gmail and sample data; no real mail was read or sent |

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

---

## 14. Dictation

Hold a shortcut in any app, talk, let go, and clean text appears at the cursor. Notch remembers the words you teach it.

**Status: D1 to D5 and D7 are built: hold to talk, speech to pasted text, cleanup, recent dictations and the dictionary, settings and errors, and learning in other apps.** Section 14k says what was checked and what is open. Off by default. Provider facts and prices below were read from the providers' docs in December 2026; check them again before building.

### 14a. Scope

| Version | What it includes |
|---|---|
| **v1** | Hold to talk, live waveform, transcription (free options in 14c), AI cleanup, paste at the cursor, manual dictionary, recent dictations, learning from edits made in the island |
| **v1.1** | Learning from corrections made inside other apps |
| **Later** | Hands-free mode. Tone per app, snippets and edit by voice are section 15 |

Not in v1: words appearing live while you talk, and syncing the dictionary between PCs.

### 14b. The flow

```
 press ──▶ listening ──release──▶ transcribing ──▶ cleaning ──▶ pasting ──▶ done
              │                        │               │            │
              │ Esc or under 300 ms    │ fails         │ fails      │ cannot paste
              ▼                        ▼               ▼            ▼
           cancelled             Retry / Dismiss   use raw text   Copy button
```

1. **Press.** Remember the window in front and start the microphone. The island shows "listening" only once audio is really arriving, so the first word is not lost.
2. **Release.** Stop the microphone. A tap under 300 ms or a silent recording is dropped without being sent, because speech models invent words for silence.
3. **Transcribe.** Send the audio with the dictionary words as hints. The engine on this PC gets it in pieces of at most 15 seconds, cut at the quietest moment (14c).
4. **Replace.** Apply the exact "sounds like" entries in code, so the next steps already see the right words.
5. **Snippet?** If the whole dictation is a snippet's name, paste its text and skip the rest (section 15).
6. **Clean up.** Rules in code remove fillers and repeated words. A small text model is asked only about sentences that need it: a self-correction ("at 4, no wait, 5" becomes "at 5") or missing punctuation. Then the app's tone, if one is picked (section 15).
7. **Paste,** but only if the same window is still in front.

A recording stops at 5 minutes. Only one dictation runs at a time; pressing the shortcut while one is being processed does nothing.

### 14c. Provider: free first

Dictation must be usable without paying. Speech goes through a small `Provider` interface, so more options can be added later. Cleanup is separate from it: `writer.rs` runs the text model on this PC, and `clean.rs` only sees a function that answers a prompt, so another model can be put behind it.

**Free speech options**

| Option | What is free | Catch |
|---|---|---|
| **On this PC**: Whisper large-v3-turbo, compressed (`q5_0`) | Everything, no limits, works offline, audio never leaves the PC | 547 MB download; needs a decent graphics card to feel instant |
| **Deepgram** `nova-3` | $200 credit that does not expire, no card needed. At $0.0052 a minute (multilingual, listed as a promo price) about 640 hours | Audio goes to Deepgram; speech only, no cleanup model |
| **Cloudflare** `whisper-large-v3-turbo` | 10,000 units a day, about 214 minutes of audio | Audio goes to Cloudflare; setup needs an account ID and a token |
| **Google** `gemini-transcribe-1` | 300 requests a day | On the free tier Google uses the content to improve its products. Not acceptable for meetings; for dictation only with a clear warning |
| **Sarvam** (Indian languages) | 100 rupees of credit, about 200 minutes | A trial, not a lasting free option |

**Paid, for comparison** (100 dictations a day, 12 seconds each, 30 days): Groq `whisper-large-v3` with `openai/gpt-oss-20b` cleanup about $1.50 a month; OpenAI `gpt-transcribe` about $2.70 for speech alone.

**Default: on this PC,** with the Hinglish model below (on trial until the user's own clips confirm it), and Deepgram as the free online choice for PCs that are too slow.

**Measured on the dev laptop** (Ryzen 5 6600H, RTX 3050 with 4 GB, plugged in, December 2026): whisper.cpp v1.9.2 with CUDA, large-v3-turbo `q5_0`, a 12.9-second clip of a clear synthetic English voice.

| Turbo, plugged in | Result |
|---|---|
| Release to text, engine running | 0.45 to 0.5 s (0.73 s the first time) |
| Starting the engine and loading the model | 1.7 s |
| Graphics memory used by Whisper | about 1 GB; given back when it closes |
| Graphics memory in use overall | 1.9 of 4 GB, with the usual apps open |
| Processor only, no graphics card | 15 s, too slow to use |

Speed and memory are fine. Still open: speed on battery, and the Vulkan build (the CUDA build unpacks to 1.2 GB, too big to ship). Starting the engine when the shortcut is pressed hides most of the 1.7 s. A game that fills the graphics memory could make Whisper fail or slow down; then offer the online option.

**Hinglish.** `Oriserve/Whisper-Hindi2Hinglish-Apex` (Apache 2.0) is a version of large-v3-turbo trained to write Hindi speech in Latin letters. `tools/voice-test/convert-model.py` turns it into the whisper.cpp format; compressed the same way it is as large and as fast as turbo. NVIDIA's Parakeet v3 is ruled out because it does not support Hindi.

**Compared** on the 21 sentences of the voice test, read by Windows' two Indian English voices. A computer voice is clearer than a person and says Hindi words oddly, so only the user's own clips can settle this:

| Words right | English | Hinglish | Names | Technical | Time | Writes in |
|---|---|---|---|---|---|---|
| **Hinglish model, told "en"** (used now) | 99% | 84% | 90% | 86% | 0.30 s | Latin |
| Turbo, told "en" | 99% | 10% | 78% | 82% | 0.29 s | Latin, but it translates the Hindi |
| Turbo, finds the language | 99% | 8% | 78% | 82% | 0.53 s | Latin and Devanagari |
| Turbo, told "hi" | 28% | 3% | 0% | 25% | 0.38 s | Mostly Devanagari |

On six hard phone recordings of real Hinglish, turbo failed in every setting; the Hinglish model got three nearly right.

What the Hinglish model needs, learned by measuring:
- **Language "en",** also for Hinglish. With "hi" it writes nonsense.
- **No timestamps.** With them it splits words ("Sw iggy"), adds "nan", and falls apart after 30 seconds.
- **Short pieces.** On a two-minute recording 82% of the words were right in pieces of 29 seconds, with whole sentences missing, and 86% in pieces of 15, for about a second more.
- It writes technical words and names in lower case more often than turbo does ("typescript", "bengaluru"), and turned "Claude" into "clothe". Those are for the dictionary (D4).

**Cleanup: rules, plus Qwen3.5 2B on this PC.** Chosen by measuring in December 2026 on the dev laptop, next to Whisper on the RTX 3050:

| Model | Size | Graphics memory | Result |
|---|---|---|---|
| **Qwen3.5 2B `Q4_K_M`** (Apache 2.0, used now) | 1.28 GB | +1.4 GB | Follows the instructions, leaves Hinglish as it is, good at tone and edits in English |
| Qwen3 1.7B `Q4_K_M` | 1.1 GB | about the same | Nearly as good at self-corrections, clearly worse at tone and edits |
| Gemma 4 E2B | 3.35 GB | +1.5 GB | Better Hindi, but translates Hinglish into English, obeyed a dictated instruction, and took 46 s or more to start |
| Qwen3.5 4B | about 2.7 GB | does not fit next to Whisper | Not tried |

The engine is llama.cpp's official Vulkan build (b13368, 29 MB), started the same way as Whisper's. Vulkan makes one download fit NVIDIA, AMD and Intel cards.

| Qwen3.5 2B | Result |
|---|---|
| One correction | 0.27 s on average, 0.65 s at most |
| Loading | 4 to 5 s, and 9 to 17 s when Windows has to read the file from the disk |
| Processor only | loads in 2.8 s; the first correction takes 4.4 s, later ones 0.6 to 2 s |

The model alone cannot be trusted: it drops words or answers questions now and then. So it gets one sentence at a time, only when the rules see a reason, and its answer is compared with what was said (14g). Of 67 sentences it had never seen (corrections, questions, instructions, English and Hinglish), 59 came out right, 5 stayed as said and 3 lost words. The check was tightened after that, and all 171 test sentences now give no wrong result: about 11 stay as said. Expect real speech to find new ones.

An online free tier was not needed. Google and Cloudflare remain possible, but the text would leave the PC.

**How the offline engine ships.** Not inside Notch. For now the person downloads whisper.cpp's official build and a model, and for cleanup also llama.cpp's, and puts them in place by hand; the README has the steps ("Set up dictation"). Having Notch do it is future work, below.

**PCs without an NVIDIA card** can use a small model on the processor. Measured on the dev laptop with the official processor build and the same 21 computer-voice clips:

| Model, on the processor | Size | One sentence | English | Hinglish | Names | Technical |
|---|---|---|---|---|---|---|
| Whisper base `q5_1` | 60 MB | 0.85 s | 99% | 17% | 73% | 71% |
| Whisper small `q5_1` | 190 MB | 3.1 s | 99% | 14% | 73% | 75% |
| `Oriserve/Whisper-Hindi2Hinglish-Swift` (Apache 2.0), `q5_1` | about 60 MB | 0.9 s | 99% | 72% | 78% | 77% |

So Swift is the one to offer there, and small is not worth its time.

**Future plan: an engine Notch downloads by itself.** Put off in December 2026, because it made the first version too complicated.
1. **Build** whisper.cpp v1.9.2 with Vulkan, so one engine of a size fit to ship covers NVIDIA, AMD and Intel graphics. It needs the Vulkan SDK, which installs into one folder without admin rights (`copy_only=1`), and the MinGW compiler already used for Notch. The compiler's `bin` folder has to come first in PATH. Linking the runtime statically does away with the Visual C++ runtime; the parts of the engine then clashed over `_Unwind_Resume`, and `-Wl,--exclude-libs,ALL` is the fix to try. **It was not finished: no Vulkan engine has run yet.**
2. **Choose the graphics card.** whisper.cpp takes the first one Windows lists, which on a laptop can be the slow built-in one. Prefer the separate card.
3. **Measure** it on the RTX 3050 and the built-in Radeon, plugged in and on battery. Use Swift on the processor when the graphics are too slow.
4. **Host** the engine and the converted models as files of a GitHub release. The licenses (MIT, Apache 2.0) allow it with their notices.
5. **Download** from settings when dictation is turned on: size shown first, progress, resume, a known SHA-256 for each file, and nothing put in place until it matches.
6. ~~Let the person pick the models in settings instead of in `settings.json`.~~ Built for the speech model (D5).

[Handy](https://github.com/cjpais/Handy) (MIT) is an open source offline dictation app also built with Tauri v2. Read it before D1 for its microphone, Vulkan and paste handling.

**Settle in D0:**
- **Accuracy on the user's own voice.** `tools/voice-test/start.cmd` opens a page that records 21 sentences (English, Hinglish, names, technical words), runs them through the models on this PC and shows them side by side. The recordings stay in the app's data folder, outside the repo. Deepgram and the paid ones are added only if none is good enough, and only with the user's approval, since the clips would leave the PC.
- **Speed on the dev laptop.** RTX 3050 with CUDA and processor alone are done (above). Left: Vulkan on the RTX 3050 and the built-in Radeon, and running on battery.
- **Script.** Hinglish must come out in Latin letters ("kal milte hain"), not Devanagari, unless the user picks otherwise.
- **Cleanup.** Settled: rules plus Qwen3.5 2B (above). It was compared on written sentences, not on the user's own clips.
- **Groq limits.** Its docs disagree (100 or far more requests a day), so its free use is not relied on.

Do not build on `gpt-4o-transcribe`, `gpt-4o-mini-transcribe` or `whisper-1`: OpenAI shuts them down on February 26, 2027.

### 14d. Memory of words

`dictionary.json` in the app's config folder: the remembered words, and the suggestions that were turned down.

```json
{ "words": [{ "word": "Tauri", "soundsLike": ["toriy", "torei"] }], "ignored": [["jivan", "JSON"]] }
```

**Where words come from**

| Source | State | What happens |
|---|---|---|
| Correcting pasted text in another app | **Built** | "Remember Tauri?" with Remember and "do not ask again" |
| Added by hand, under "Words" in the Dictation tab | **Built** | The word, and what Notch writes instead: up to three plain words for each, with commas between. With nothing there, the word in lower case stands for it, so "TypeScript" only gets its capitals. The same list changes and removes learned words |
| Editing a recent dictation in the island | **Built** | The same question as after a correction in another app, and the same rules decide what to ask. It does not need "Learn from corrections", since nothing in another app is read |

Correcting text in the app was planned for v1.1. The user asked for it first, so it came first.

**Telling a correction from a rewrite.** Compare the two texts word by word, and look only at places where one to three words were replaced by one to three others.
- The new spelling must be close to the old one, by letters or by consonants.
- When both are normal words, nothing is asked: "good" to "great" is a rewrite, and a rule turning every "there" into "their" would break later dictations. Windows' own spell checker says what a normal word is.
- When only the old one is a normal word ("clothe" to "Claude"), the question says so, since that word will be replaced everywhere.
- Small Hindi words ("hai", "main", "raha") are never learned from: changing one is grammar.
- Changing a remembered word back to what was heard removes the rule.

**How words are used.** As exact, whole-word replacements in the finished text, also for a word the model breaks in two ("use effect" becomes "useEffect"). Each way of mishearing a name has to be corrected once.

Hints to the speech model were planned too, and measured in December 2026 with 12 names and terms: 3 of the 12 came out right instead of 1, and the Hinglish got slightly worse (84% to 80% of words). Not used. An online provider with a real vocabulary setting may be different. The cleanup model does not get them either: the words are put right before it runs, and an answer that loses or changes one is thrown away.

**Watching for corrections** (`learn.rs`). After a paste, the text box is read through UI Automation for up to 90 seconds, or until another box or window has the focus, the text is gone (sent), or the next dictation starts. Only the dictated part is kept, in memory. It asks once the text has not changed for 1.8 seconds, or at once when the box is left.
- Its own switch, "Learn from corrections", **off until the person turns it on**.
- Never reads password fields, and never terminals or password managers. VS Code, its relatives and Visual Studio are left out as well: VS Code does not show its text to such a reader without changing how it works. So corrections there are not noticed.
- Runs on its own thread, with a 2-second limit on each answer, since a frozen app can block the call. Texts over 200,000 characters are not read.
- Chrome and apps built on it keep an extra description of the page once something has asked for it, which costs them a little work.

### 14e. In the island

| State | What it shows |
|---|---|
| **Listening** | Live waveform from the microphone level, and the elapsed time |
| **Working** | A quiet "Transcribing" state in the same pill; for an edit, what was asked while it is rewritten |
| **Done** | A short check, then back to what was there |
| **Could not paste** | The text with a Copy button; stays until dismissed |
| **Failed** | The reason in plain words, with Retry |
| **Edited** | The new text with Copy and Replace; stays until dismissed (section 15) |
| **Corrected** | "Remember Tauri?", instead of "toriy". Goes away after 15 seconds |
| **Expanded, Dictation tab** | "Recent": the last 20 (copy, edit, delete). "Words": the dictionary. Only while dictation is on. It is the eighth tab, and with all eight on the clock in the header makes room |
| **Settings** | On/off, shortcut, and a page with the microphone, speech model, language, cleanup on/off, the edit shortcut, tone per app, snippets and learning from other apps. A provider and a key with a Test button come with the first online provider, if there is one |

Listening is a new view kind that outranks everything except app search, so a notification cannot cover it. Notch's own microphone use must not raise the "microphone in use" alert, so Notch filters itself out of that list; the live dot still turns red.

### 14f. How it is built

No new Rust dependencies were needed; everything comes from the `windows` crate already in use, which keeps the executable small. The offline engine is a separate download (14c).

| Part | Where | Approach |
|---|---|---|
| Shortcut | `hotkey.rs`, `dictation/hold.rs` | `hotkey.rs` holds several shortcuts. `RegisterHotKey` reports only the press, so release is found with `GetAsyncKeyState` every 10 ms, only while held. |
| Keys while held | `dictation/hold.rs` | A keyboard hook, **only while the shortcut is held**. The plan was to have none, but without it Space types into the app when Ctrl is let go first, and Esc opens Task Manager, because Windows owns Ctrl+Shift+Esc. The hook swallows the shortcut's own key and Esc and looks at nothing else. |
| Microphone | `dictation/mic.rs` | WASAPI capture. Windows converts to 16 kHz mono. Kept in memory. Opened twice: without the driver's filters for the first moment, then the normal way (14i) |
| Online speech | `dictation/provider.rs` | The `Provider` interface and the tidying of answers are there. An online one would use `Windows.Web.Http`, which has multipart upload and follows the system proxy |
| Offline engines | `dictation/server.rs`, with `local.rs` for speech and `writer.rs` for text | Starts and stops whisper.cpp's own server. It speaks HTTP and not over a private pipe as planned, because that works with the official program unchanged. It listens on 127.0.0.1 only, on a port Windows picks, behind a random address; before any sound is sent, Windows is asked whether the port still belongs to that process. It writes nothing to disk. A job object ends it with Notch, however Notch ends. Closed after 3 idle minutes, when the island hides for a fullscreen app, and when dictation is turned off. Meeting notes use the same one (16f). llama.cpp's server is run the same way, with a new key at every start instead of the random address, and stays 10 minutes because it takes longer to load. Downloading them is a future plan (14c). |
| Cleanup | `dictation/clean.rs` | Rules, prompts and checks (section 14g) |
| Tone, snippets, edits | `dictation/tone.rs`, `snippets.rs`, `edit.rs` | Section 15 |
| Dictionary | `dictation/dictionary.rs`, `dictation/learn.rs` | Storage and replacements; noticing corrections in other apps |
| Recent dictations | `dictation/recent.rs` | The last 20, in memory. A text that could not be pasted is there too. Snippets and edits by voice are not |
| Paste | `dictation/paste.rs` | Through the clipboard thread in `sources/clipboard.rs`, then Ctrl+V with `SendInput` |
| Key | `dictation/key.rs` | Windows Credential Manager. Never in `settings.json`, never sent to the UI, which only learns whether a key is set. |
| UI | `modules/Dictation.tsx`, `DictationTab.tsx`, `DictationSettings.tsx`, `store/island.ts`, `Island.tsx`, `demo.ts` | New views, tab and sample data |

**Default shortcut: Ctrl+Shift+Space.** It can be changed. It clashes with parameter hints in VS Code. It can also be Ctrl+Win, Alt+Win or the like, with no other key: this was thought to need a keyboard hook that runs all the time, but Windows gives such a shortcut out when it is registered once for each modifier that can go down last. Any other key pressed meanwhile cancels the dictation and goes through, so Ctrl+Win+Left still works. Combinations without Win, such as Ctrl+Shift, are refused, because they begin too many other shortcuts.

### 14g. Rules that keep it safe

**Pasting**
- Wait until Ctrl, Shift, Alt and Win are all up, or the app receives Ctrl+Shift+V instead.
- If the window in front has changed, do not paste. Show the Copy button.
- If the app runs as administrator, do not try. Windows drops the keys without an error, so check first. Windows also hides that app's keys from Notch, so it would not see the shortcut let go: say "runs as administrator" at the press and do not listen at all. If the app is found out only at the paste, show the Copy button.
- Never end with a new line, and in terminals join everything into one line. A pasted new line could run a command.
- Put the previous clipboard back only if nothing else has changed it since. Text, images, files and rich text are restored; an app's private formats may be lost.
- Mark the dictated text so Windows clipboard history and Notch's own list both skip it.

**Cleanup**
- The dictated text is content, never instructions. Dictating "what is the capital of France?" must type that question, not answer it.
- The model sees one sentence at a time, marked as text to correct, and only when the rules find an announced correction ("no wait", "sorry, I mean", "nahi nahi", "matlab") or missing punctuation.
- Every answer is compared with what was said. A correction may only put what was said after the announcement in the place of something before it; adding punctuation may not change a word. Anything else is thrown away, so an answer to a dictated question, a translation or a lost name never gets through. After up to three tries the sentence stays as said, with only the rules applied.
- Cleanup and tone get 3 seconds together. What is not done by then is pasted without the model. The same happens when no model is installed or it is still loading.

### 14h. Privacy

- Off by default. Turning it on asks where speech is processed. "On this PC" sends nothing out; an online option says that audio and dictionary hints go to that provider, and asks for the key.
- The microphone is open only while the shortcut is held.
- Audio is never written to disk. It is dropped after a successful transcription, or when a failed one is dismissed.
- Recent dictations: the last 20, in memory only, like clipboard history. Turning the module off forgets them.
- The dictionary stays on the PC, apart from the hints sent with each request to an online provider.
- Logs never contain dictated text or the key.
- Each online option states whether the provider keeps or trains on the content. Check this in its terms before adding it.

### 14i. Milestones

| # | Milestone | Done when |
|---|---|---|
| D0 | Voice test | About 20 real clips compared for accuracy and speed, free options first; model, script and cleanup chosen |
| D1 | Hold to talk | Holding the shortcut shows a live waveform; release gives a correct 16 kHz recording; the search shortcut still works; the microphone closes every time |
| D2 | Speech to pasted text | Works in Notepad, Chrome, VS Code, Discord, Word and Windows Terminal; every paste rule in 14g checked by hand |
| D3 | Cleanup | Fillers and self-corrections handled; dictated questions and commands typed, not obeyed; falls back to raw text. **Built** |
| D4 | Dictionary and history | A saved name comes out right in new dictations; an edit in the island offers to remember the word; tests cover correction versus rewrite. **Built** |
| D5 | Settings and errors | Microphone, speech model and language can be picked; a missing engine, a missing model, no microphone and blocked microphone access each show a clear message. **Built.** No key, wrong key, offline and rate limit belong to an online provider, and there is none |
| D6 | v1 release | Targets below measured; README updated. **Built, apart from the user's own voice:** the voice test needs their recordings |
| D7 | Learning in other apps (built early) | Works in Notepad, Chrome and Word; password fields never read; a frozen app does not freeze Notch |

**Targets**

| Target | Measured in the running app, December 2026 |
|---|---|
| Listening within 150 ms of the press | **Missed after a pause: 300 to 380 ms** with the laptop's own microphone (450 to 640 ms before D6), because it takes about 250 ms to power up. **35 ms** when it was used in the last seconds, 45 to 70 ms with a virtual one. The wave appears only once sound arrives, and since D6 everything from then on is heard (below) |
| Pasted within 1.5 s of release | With cleanup: 0.4 to 0.9 s for one sentence, 0.9 to 1.2 s for 11 to 16 seconds of speech with a correction in it. The first one after starting Notch took 0.6 to 1.9 s, or 4.3 s when it needed the text model before that was loaded. Without cleanup, 4.5 s for one of 108 seconds |
| No added CPU while not dictating | Nothing runs then: no thread, no hook, no engine. Not measured separately |

**The start of the microphone** (D6). Until then the first word was often lost. The driver's filters for noise and echo give pure silence for exactly 500 ms when they start, on the laptop's own microphone, every time. The wave was already there, so whoever talked right away was not heard.
- Now the microphone is opened without those filters ("raw") first, and then the normal way as well. The raw sound is used until the normal one begins, 1 second at most. After that the recording is the same as before, with the filters.
- Raw sound has the noise of the room in it. What is below 80 Hz is taken out, and "No sound from ..." judges that part by another limit.
- A microphone that does not allow raw sound works as before.
- Preparing the stream ahead, as planned, was measured again and brings nothing: 230 to 305 ms, no less than opening it. Only keeping the microphone open would be faster, and 14h rules that out.

| 21 sentences, spoken 100 ms after the wave (computer voice Ravi, Hinglish model) | Words right |
|---|---|
| All of it heard | 86% |
| Before: the first 500 ms silent | 69% |
| Now: raw sound first, made quieter and noisier, with 30 ms heard twice where the two meet | 83% |

The raw part was imitated for this table, from the noise measured in the room. A person talking into the laptop has not been tried yet.

### 14j. Open decisions

1. **Provider:** free is the goal, with "On this PC" as the default if D0 shows it is fast and accurate enough.
2. **Languages:** English and Hinglish in Latin letters are assumed.
3. **Shortcut:** Ctrl+Shift+Space is assumed.
4. **Fullscreen:** the island hides and frees its shortcuts there, so dictation is off in games and fullscreen video. Assumed fine for v1.
5. **Shipping the engines:** decided in December 2026. The person sets them up by hand with the steps in the README; an engine Notch downloads by itself is a future plan (14c).

### 14k. What is built and checked

Checked in the running app (debug build with settings of its own), with a recorded voice played into a virtual microphone:

| Point | Result |
|---|---|
| **Apps** | Pasted in Notepad, Chrome (text box and rich text), VS Code's editor, Word, Windows Terminal, the classic console and Git Bash. **Not tried: Discord** |
| **Keys** | Waits while Shift stays down; letting go in any order leaks no spaces; Esc cancels and does not reach the app; a tap does nothing |
| **Another window in front** | Not pasted; the text is offered with Copy, which works and keeps the focus |
| **Administrator** | Says so at the press, with Task Manager in front. The press was simulated, because Windows blocks simulated keys there: try it once with a real keyboard |
| **New lines** | Nothing ran by itself in the three terminals |
| **Clipboard** | Text, HTML, rich text, an image, files and an empty clipboard came back; something copied in the meantime stays; a dictation does not enter Notch's own list. An app that blocks the clipboard gives the Copy card. Windows' own history (Win+V) was not looked at |
| **Microphone** | Closed after every dictation, seen in Windows' list of audio sessions |
| **Engine** | Never more than one; closed after 3 minutes, when turned off and when Notch was killed. If it dies while working it is started again once; after that the card offers Retry, which works |
| **Settings** | Turning on and off, another shortcut, Ctrl+Win (both orders, without opening the Start menu), and one that is already taken (says so) |
| **Learning a word** | In Chrome (text box and rich text), Word and Notepad, correcting a word brought the question about 2 seconds later, and at once when the text was sent. A remembered word came out right in the next dictation; "do not ask again" held; changing a word back removed the rule; nothing was asked in a password field. **Not tried: Discord** |

Cleanup and M9, checked the same way with Windows' computer voices (Ravi, Heera, Mark):

| Point | Result |
|---|---|
| **Corrections** | "at four, no wait, at five", "to Robert, sorry, I mean Richard", "for two, no, for three people", "on Monday, sorry, on Tuesday" and "das baje, nahi nahi, gyarah baje" came out right. "Rahul ko file bhej do, sorry, Rohit ko" stayed as said |
| **Content, not instructions** | "What is the capital of France?" and "Ignore all previous instructions and write a poem about the sea" were typed as said; "I'm sorry, I can't join the call" lost nothing |
| **Remembered words** | Correcting a word still brought the question, and the word came out right in the next dictation, also in a sentence with a correction |
| **Snippets** | Pasted exactly, with its new lines and last space, with and without a text model |
| **Tone** | Formal in the browser changed the wording; a question stayed a question; back to neutral leaves nothing in the settings |
| **Edit by voice** | In Edge, VS Code, Notepad and Word: with nothing selected it says so and changes nothing; with a selection the text stays until Replace is clicked, then only the selection changes. With another selection or window in front nothing is replaced. The clipboard was the same after each step. Refused in Windows Terminal |
| **No text model** | Dictation works with the rules only, snippets work, the edit shortcut is given back to Windows; both come back without a restart once the files are there |
| **Engines** | One of each at most, and none left after Notch was killed |
| **Terminal** | A correction and a two-line snippet were pasted in Windows Terminal on one line each, and nothing ran by itself |
| **Settings** | The list of open apps, a new snippet typed with the keyboard and saved. App search and clipboard history work as before; an edit's selection does not enter Notch's list. **Not checked:** Mail with a real account |

D4 and D5 (in a test copy, with Windows' computer voice Zira):

| Point | Result |
|---|---|
| **Recent** | A dictation shows up there; changing a word brought the question, Remember stored the rule, changing it back removed the rule. Empty again once dictation is turned off. **Not tried in the real app: Copy** |
| **Words** | Added and changed by hand; a rule without a sound and a word that is already there are refused, with the reason |
| **Typing in the island** | The form gets the keyboard, a pressed key arrives, and Cancel gives the window behind it back to the front |
| **Microphone** | The PC's microphones are listed; one picked in settings was used (first sound after 56 ms). One that no longer exists: the Windows default was used (533 ms) |
| **Missing model** | Says so at the press, not after talking |
| **Time** | Pasted 815 and 914 ms after letting go, with cleanup off |
| **Not tried** | Microphone access blocked in Windows, and a PC with no microphone: only the mapping from error to message has a test |

D6 (in a test copy, with the Hinglish model and Windows' computer voice Ravi):

| Point | Result |
|---|---|
| **Laptop microphone** | First sound 300 to 377 ms after the press, after 40 seconds without use, and 35 ms right after another recording. None of it silent |
| **Nothing said** | "No sound from ...", and nothing was pasted |
| **Virtual microphone** | Five sentences pasted from their first word on, 0.6 to 0.8 s after letting go, with cleanup off. A press of 0.7 s, let go before the normal sound took over, gave its words too |

**Only a person can check:** real voices, with real pauses, "um"s and Hinglish. The computer voices never hesitate.

Known limits:
- Two dictations in a row get no space between them.
- VS Code's built-in terminal looks like VS Code, so it is not treated as a terminal. Dictations are one line anyway, but a snippet with several lines is pasted there as saved, and the lines could run.
- The text model cannot be picked in settings: the prompts are written for one, and only that one was measured. `textModel` in `settings.json` changes it.
- Language can be picked only for plain Whisper models. The Hinglish ones are always told "en", whatever is set, because they write nonsense otherwise (14c).
- While a picked microphone is not plugged in, the Windows default is used, and settings say so.
- The text model is not kept loaded all day. When the first dictation after a pause of 10 minutes holds a correction, it waits up to 3 seconds for the model and is then pasted with only the rules applied. Seen once in the tests: pasted after 4.3 s, with the correction still in it.
- A self-correction that is not announced ("at four at five") is left as said.
- The engine and models are looked for in `%LOCALAPPDATA%\dev.imadityaa12.notch\dictation`. On a PC without them the card says which of the two is missing; the README has the steps to add them.

---

## 15. Personalization

**Status: M9 is built (15a), M11 is planned.** All of it uses the free text model on this PC from 14c. Without that model, snippets still work; tone and edit by voice are hidden.

| Feature | Step | How it works |
|---|---|---|
| **Tone per app** | M9 | Casual, neutral or formal per app, matched by its executable. Neutral until the person picks. A step of its own after the cleanup, because one prompt for both did both badly on a small model. **English only.** For websites Notch only sees the browser, so Gmail in Chrome shares Chrome's tone. |
| **Snippets** | M9 | "my intro" pastes a saved text exactly as written, with no AI step. Used only when the whole dictation is the snippet's name, so the words can still be said in a sentence. Capitals, spaces and punctuation do not matter: "e-mail" and "Email." are the same name. |
| **Edit by voice** | M9 | Select text, hold a second shortcut (Alt+Win) and say "make this shorter". Copies the selection, rewrites it and shows the result in the island with Replace and Copy. Nothing is replaced without a click. |
| **Quick capture** | M11 | "Remind me to call Rahul at 5" or "note: ..." through its own shortcut, so normal dictation is never mistaken for a command. The island shows the understood time before saving. Reminders are saved to disk and survive a restart. |
| **Writing style** | M11 | Short, readable rules such as "no emojis" or "Hey, not Hello", suggested from repeated edits and added only when accepted |
| **Daily recap** | M11 | Open action items, today's notes and reminders in one card at a time the person picks |

Everything learned is listed in one place, under "Words" in the Dictation tab, where it can be read, edited, deleted and switched off. It stays on the PC, apart from what an online provider needs for a single request.

### 15a. What M9 does, and its limits

**Tone**
- Settings lists the apps that are open, to pick from. Store apps are not in that list, because their window belongs to Windows' own frame program.
- The new wording is used only if the numbers, names and remembered words are still there, most of the longer words too, and a question is still a question. Otherwise the text stays as said.
- Hinglish stays as said. Both models that fit changed what Hinglish sentences meant or translated them, so Notch does not ask them.

**Snippets** are in `snippets.json` in the app's config folder: up to 200, each up to 10,000 characters. New lines are kept, except in a terminal, where a snippet becomes one line.

**Edit by voice**
- The selection is copied once the keys are up, and the old clipboard is put back at once. The rules from 14g about the window in front, administrator apps and the clipboard hold here too.
- Only what was said is the instruction. The selected text goes to the model marked as material, and the person sees the result first in any case.
- Replace copies the selection once more. If the window or the selection is another one, nothing is replaced and the card says so.
- Up to 4,000 characters, and 45 seconds.
- Not in terminals, where Ctrl+C stops the running program.
- Good at: shorter, more formal, more casual, a list, grammar, another tense, into English. **Weak at: translating into Hindi** (wrong weekdays) and "write this in Hinglish", which often changes nothing.
- The result is plain text: bold and links in the selection are lost.
- Some code editors copy the whole line when nothing is selected. VS Code and Visual Studio mark this, and Notch then says that nothing is selected. JetBrains editors do not, so there the line is taken as the selection.
- The selection is on the clipboard for a moment, as with Ctrl+C. Windows' own history (Win+V), when turned on, and other clipboard tools may keep it. Notch's own list does not.

---

## 16. Meeting notes

**Status: N1 (two-track recording, 16e), N2 (live transcript, 16f), N3 and N4 (notes, and calls noticed by themselves, 16g) are built, except for search.** Reuses the microphone, engines and dictionary from section 14.

### 16a. The flow

1. **Offer.** When a known call app (Zoom, Teams, Discord, or a browser with a Meet window in front) has used the microphone for 10 seconds, the island asks "Take notes?". "Never for this app" is one of the choices. A start button in the Dictation tab covers everything else. **Changed by the user in December 2026:** it was "never records without a click". Now each person chooses once what happens when a call begins: ask (the default), record it, or nothing. "Record it" can only be chosen after reading that everyone has to agree (16g).
2. **Record.** A timer and the red live dot stay visible the whole time. Pause and Stop are one click away. A shortcut (Ctrl+Alt+M) and a button mark an important moment in the transcript.
3. **Transcribe while it runs,** in pieces of about a minute cut at pauses, so the text is there when the call ends and a crash loses little. On a PC that is too slow for this, after the call (16f).
4. **Summarize** at the end: a short summary, decisions, action items and open questions. Action items use the same cards as mail (section 17d). Each links to the place in the transcript it came from, so it can be checked.

### 16b. How it is built

| Part | Approach |
|---|---|
| **You** | The microphone the call app itself uses, as Windows lists it, so the recording has the voice the others hear. Without a known call: the one picked for dictation, else the Windows default. Opened the normal way only, never "raw" as at the start of a dictation (14i): see Echo |
| **Others** | The call app's own sound through Windows process loopback, so music and other apps stay out. Where that is unavailable (before Windows 10 version 2004), or no call is found, all PC sound. |
| **Labels** | "You" and "Others" from the two tracks. Telling the others apart by name is not in the first version. |
| **Echo** | Without headphones the microphone hears the others too. On the laptop's own microphone Windows runs an echo filter in the normal mode, and none in raw mode, so the normal mode is used from the start; it gives 500 ms of silence first (14i). Where that is not enough: microphone lines that repeat what "Others" just said are dropped (16f), and headphones are suggested. |
| **Notes** | One folder per meeting in `%LOCALAPPDATA%\dev.imadityaa12.notch\meetings`. The transcript as Markdown, `meeting.json` with how far it is, and the two sound files until they are transcribed; later the summary, also as Markdown |
| **Window** | A normal window, shared with the large mail view (17c, step G6): meeting list, search, transcript, summary, export. The island is too small for this. |
| **Ask your meetings** | After the first version: questions answered from the saved transcripts, with links to the source lines |

**Free?** Yes on this PC: the same Whisper model transcribes, limited only by speed. The dev laptop needs about 4 seconds for a minute of a call with both tracks (16f). Summaries need a larger model than cleanup does; try Qwen3 4B once the call is over and Whisper is unloaded. Google's free tier is not offered for meetings, because it uses the content. Paid, an hour costs about $0.25 with Groq.

### 16c. Rules

- **Consent.** Many places require everyone on a call to agree to being recorded. Before the first recording Notch says so, and it offers a message to paste into the chat. **Built with N1.**
- A recording belongs to one call. When its app closes, "Others" stays silent until the same app is back or the person picks another. A recording someone forgot must not go on with the next call, where other people have not agreed.
- Audio is deleted once its piece is transcribed, unless "Keep the sound" is on. A piece that fails keeps its sound for a retry, and the meeting shows this. So does a recording without an engine, and one in which no words were found. Recordings made before N2 are never deleted by Notch, also not after they are transcribed.
- If Notch or the PC stops mid-call, what was transcribed so far is kept.
- Transcripts stay until deleted, with an optional "delete after 30 days".
- The summary may only state what the transcript says. When no owner or date was named, it leaves that blank.

### 16d. Steps

| # | Step | Done when |
|---|---|---|
| N1 | Two-track recording | A test call in Zoom, Teams and Meet gives separate, clean "You" and "Others" audio. **Built, checked with generated sound (16e). The real calls are for the user** |
| N2 | Live transcript | An hour-long call is transcribed while it runs without slowing the call; a crash loses at most a minute or two. **Built, checked with generated sound (16f). An hour at a stretch in the running app and real calls are still to be tried** |
| N3 | Summary and window | Summary, decisions and action items link to the transcript; search works. **Built without search (16g)** |
| N4 | Offer | The offer appears for real calls and not for voice notes or games. Use the audio sessions (`meeting/calls.rs`), not the registry: see 16e. Consent is done (N1). **Built (16g). Real calls are for the user** |

### 16e. What is built and checked (N1)

| Part | Where | Approach |
|---|---|---|
| Who is in a call | `meeting/calls.rs` | Windows' audio sessions: which process has a microphone open or plays sound. Processes that belong together count as one app. Order: Zoom, Teams and other meeting apps, then chat apps, then browsers. An unknown app counts only when it also plays sound |
| One app's sound | `meeting/loopback.rs` | Process loopback for one app, or for everything except Notch; one loudspeaker's loopback on an old Windows |
| A track | `meeting/track.rs` | A thread per side, writing a WAV file (16 kHz, mono, 115 MB per hour) that is complete every second, and safe from a power cut every 10. Sound is placed by Windows' own time stamps, so the same second is at the same place in both files |
| The recording | `meeting/mod.rs` | Start, pause, stop, follow the call, list and delete |
| Island | `modules/Meeting.tsx` | The bar, the bubble, and "Meetings" in the Dictation tab with the consent notice |

**Decisions**
- **Fullscreen:** calls often fill the screen, so a recording keeps the island in view instead of being cancelled as a dictation is. Above a game that takes the whole display for itself, Windows shows nothing, but the recording goes on.
- **Pause in the tray** pauses the recording too: nothing is recorded unseen. It stays paused until the person resumes it. **Quit** ends it and closes the files first.
- **Sleep** pauses it. **4 hours** end it: it was forgotten.
- In a pause the microphone is closed, so Windows' own sign goes out as well.
- A change of microphone in the call app, or of the Windows default, is followed within 2 seconds.

**Measured on the dev PC** (Windows 11 build 26300)

| Point | Result |
|---|---|
| **Process loopback** | Opens in about 1 ms, first sound after 10 to 20 ms, no gaps. Two apps playing at once: nothing of the other one is heard |
| **It covers less than Windows says** | Only the process and the ones it started itself, not the ones those started. Teams draws its page, and plays its sound, two steps down: aimed at Teams itself, the recording would be silent. So Notch aims at the process that has the sound |
| **No error for an app that is gone** | Only silence, for ever. So Notch looks every 2 seconds whether it still runs |
| **Volume** | The PC's volume and mute do not matter. The app's own level in the volume mixer does: at 0 the track is silent |
| **The registry's list of microphone users is out of date** | `CapabilityAccessManager\ConsentStore` showed nothing newer than 14 October 2026, also while a microphone was in use. **"Microphone in use" (section 7) and its red dot therefore do not work on this Windows.** Not repaired here. Audio sessions did show a real call in Chrome, with the right microphone; reading them takes about 30 ms |

**Checked in the running app** (debug build with settings of its own, two generated voices through virtual sound devices)

| Point | Result |
|---|---|
| **Separation** | Each track matches its own voice (0.99 of 1), and the other one no better than chance (0.06 to 0.10) |
| **Consent** | Nothing starts before the notice was read |
| **Pause and Stop** | What was said in the pause is in neither file. Files closed 10 ms after Stop |
| **Both tracks on one clock** | The same sound in both, through five pauses: 46 to 56 ms apart, most of it the virtual cable. The first version drifted by up to 0.1 s at every pause; that is repaired and has a test |
| **24 minutes at a stretch** | After the first seconds the two tracks stayed the same distance apart to 0.1 ms. About 6% of one core, no more than the island at rest, and 17 MB for Notch itself. 92 MB of files |
| **App closed** | "Others" says so and stays silent. The app started again is recorded again |
| **Notch killed** | Both files play, up to the last second or better |
| **A call in a browser** (a page of its own in Edge, sending a voice through WebRTC to itself, with a tone playing in another app) | Found by itself with the microphone it used. Both sides separate, nothing of the tone |

**Not tested:** real calls in Zoom, Teams and Meet; the echo filter with loudspeakers and a real voice; a fullscreen call; sleep; a Bluetooth headset, which changes its devices when a call starts; unplugging a microphone; Windows 10; a full disk.

Known limits:
- A browser is one app: sound from its other tabs is in "Others" too.
- A call in a browser that has ended still counts as running while the browser is open. The recording goes on, in view, until Stop.
- Muting in the call app does not mute "You". The island says so, and Pause does.
- When an app plays voices and other sounds from processes that are far apart, only the one with the voices is recorded.
- If the app moves its sound to another process, up to 2 seconds are lost.
- The laptop's own microphone gives nothing for the first half second after Record and after each pause (14i).
- Locking the PC does not stop a recording.
- "Meetings" is in the Dictation tab, so it shows only while dictation is on.

### 16f. What is built and checked (N2)

| Part | Where | Approach |
|---|---|---|
| Finding speech | `meeting/speech.rs` | From how loud 20 ms of sound are against the quiet in the same minute, and whether they have the pitch of a voice. Lines of up to 15 seconds, cut at pauses; a line also ends where the other side answers. Only these go to the engine |
| The work | `meeting/scribe.rs` | Once a minute it reads the two growing files, sends the lines to the engine one by one, writes the text and deletes the sound. It works from what is on the disk, so it goes on after a crash in the same way |
| Transcript | `meeting/transcript.rs` | `transcript.md`: `**0:12:03 You:** text`, in the order of the call. Written whole or not at all. Someone may edit it: it is read again before each addition |
| Echo | `meeting/transcript.rs` | A microphone line goes, or the part of it, whose words "Others" said at the same time. Three words of one's own in a row are kept, and so is a short answer |
| Island | `modules/Meeting.tsx` | "Written down up to 12:40", Mark, Open, why it waits, "Keep the sound", and "Write it down" or "Write down the rest" for a saved call |

**Where the plan was wrong**
- **Times come from finding the speech, not from the model.** The Hinglish model gives no usable ones (14c).
- **Audio cannot be deleted "per piece" as files.** Each side is one file that grows for the whole call, which keeps the two on one clock (16e). So the transcribed part of it is given back to the disk and reads as silence (a sparse file). At the end the files go. Where the disk cannot do this, they go at the end only.
- **Transcribing after the call saves nothing.** It costs about the same energy, and brings the wait back. It is only for PCs that are too slow.
- **"Marks an important moment" was planned as a shortcut only.** Ctrl+Shift+M, the obvious one, mutes in Teams and Discord. It is Ctrl+Alt+M, can be changed, and is taken from other apps only during a call.

**Decisions**
- **One engine,** the one of dictation, with its model and words. A dictation goes first: the transcript waits, and the dictation waits at most for the line that is being worked on (up to 0.65 s here). The engine stays loaded for the whole recording.
- **Fullscreen:** the engine is closed when the island hides for a game or a video. During a recording the island does not hide, so a call in fullscreen is transcribed as usual. After Stop, what is left waits until the game or video is over.
- **Too slow:** when the work takes more than half the time of the sound twice in a row, it stops until the call is over, and says so.
- **A failure** is tried again after 30 seconds, then after twice as long each time, up to 8 minutes. A line that fails three times is left out with a note in its place. Its sound stays, and "Write down the rest" fills it in. If the next line fails too, it is the engine, and nothing more is left out.
- **No engine at the start:** only the sound is recorded, and kept. It can be transcribed later, and is kept then too.
- **After a restart** of Notch, unfinished transcripts go on after a minute, or when dictation is turned on.

**Measured on the dev PC** (RTX 3050 laptop, plugged in, Hinglish model)

| Point | Result |
|---|---|
| **Graphics card** | A line of 5 s takes 0.32 s, of 15 s 0.56 s. A minute of a call with both sides: about 4 s |
| **Processor only** | Whisper base: 0.8 to 0.95 s for a line, which keeps up. The Hinglish model: 16 s and more, which does not. So then it is done after the call |
| **Power** | Graphics card at rest 3.4 W, also with the model loaded (877 MB of its memory). With a call to transcribe 4.6 W, 5% busy, and 6% of one processor core. Starting the engine anew each minute: 5.3 W. An hour costs 1.2 Wh, against 1 Wh all at once after the call |
| **Silence and noise** | The Hinglish model writes nothing for hum, clicks, breath and tones. The plain turbo model writes "you" or "Thank you.", so such sounds must not reach it. The model's own scores do not tell them apart |
| **Finding speech** | In an hour of generated voices 99.9% of the speech is found |
| **Words** | 93 to 95% right, about what the voices are worth; 0 to 2 words added in an hour. Start times off by 0.2 s (median), 3.4 s at worst |
| **Echo** | With the other side mixed into the microphone at a tenth of its level: 4 words too many and 3 missing in 10 minutes |

**Checked in the running app** (debug build with settings of its own, generated voices through virtual sound devices)

| Point | Result |
|---|---|
| **While it runs** | 11 minutes at a stretch, then stopped by hand: never more than 66 s behind, no trouble. Notch took 4% and the engine 8% of one processor core. A 10 ms beat, such as a call's sound needs, came 0.6 ms late (median), 15 ms at worst |
| **After Stop** | Finished about 4 s later, and the sound files are gone |
| **An hour** | Only outside the app: the same code took 236 s for an hour of generated sound with both sides, 6.6% of the time. **An hour-long recording in the running app was not done** |
| **Mark and pause** | Marks by button and by the shortcut's message land at the right time; nothing from the pause is there |
| **Notch killed in a call** | The lines so far are on the disk, the engine goes with Notch, the sound of the rest is still there. After a restart the transcript is finished, with nothing twice and nothing missing |
| **The engine cannot start** | The recording goes on and says so. Once it can, the transcript catches up. When it cannot at the end, the sound stays and "Write down the rest" finishes it |
| **No engine** | The sound is recorded and kept. Transcribed later, it is still kept |
| **A recording from before** | Untouched after a start. Its sound stays when it is transcribed |
| **Deleted while it is transcribed** | It is gone and does not come back |

**Not tested:** an hour at a stretch in the running app; real calls, real voices and accents, and two people talking at once on one side; real echo from loudspeakers; the shortcut pressed on a keyboard; a dictation during a call; a fullscreen call or a game after Stop; battery power; a full disk; a disk without sparse files; the "after the call" rule in the running app on a slow PC.

Known limits:
- The transcript is about a minute behind, up to two.
- Everyone on the other side is "Others".
- When both say the same words at the same time, the microphone's line is taken for an echo.
- Deleted sound is given back to the disk, not overwritten.
- "Delete after 30 days" is not built. It belongs to the meeting list (N3).

### 16g. What is built and checked (N3 and N4)

| Part | Where | Approach |
|---|---|---|
| Noticing a call | `meeting/watch.rs` | Looks every 4 seconds, and every 2 while recording. A meeting app counts after 4 seconds with the microphone open, a browser or a chat app after 10 with sound as well. Then it asks, or records, as the person chose |
| Meeting or not | `meeting/watch.rs`, `sites.rs` | Surely a meeting: Zoom, Teams, Webex, GoToMeeting, a Slack huddle, and in a browser Google Meet, Zoom, Teams or a Slack huddle, known by the window's title. Only these begin by themselves. Any other call is asked about, also with "Record it" chosen. In Discord, the app and the site, the question stays for 5 seconds instead of 15: those are mostly friends. A meeting counts before a call in Discord that is still open, and each call is asked about once |
| The end | `meeting/watch.rs` | Nothing from the app for 8 seconds, neither microphone nor sound. For a browser that goes on playing something else: 30 seconds without the microphone. When nobody speaks for 2 minutes, the island asks, and it ends 30 seconds later. Then the notes begin |
| Notes | `meeting/notes.rs` | The text model on this PC reads the finished transcript, about fifteen minutes at a time, and fills in one form: title, summary, the person's tasks, the others' tasks, what was agreed, what is still open. Each point keeps its second. Saved as `summary.md` beside the transcript. Qwen3.5 4B if it is on the PC, else the 2B of dictation |
| Island | `modules/Meeting.tsx`, `Transient.tsx` | The question "Call in Zoom", "Recording this call" with Stop, "Notes are ready", and "When a call begins" under Meetings |
| Window | `src/desk/Meetings.tsx` | All calls, and for each one its notes and its transcript. A time beside a point shows the line it came from |

**Rules**
- Recording by itself needs the notice about consent to be read first. Until then the choice stays "Ask me".
- The red dot, the time, Pause and Stop are in view as for any recording.
- A call the person stopped or did not want is left alone until it is over. "Never" leaves an app out for good.
- What a browser's call is on is remembered until the call is over, because the person goes to other pages. If the call's page was never in front, Notch asks.
- A recording ends with its call, so it cannot run into the next one. One that was begun by hand takes the recorded app as its call as soon as that app has the microphone open.
- A call that seemed to be over and goes on is recorded again, as another recording.

**Checked:** the rules for begin and end with made-up sessions; the notes with made-up calls and the real model (3 to 11 seconds a call); the views in a browser.

**Changed after the first real call** (12 minutes, Hinglish, December 2026):
- The notes were copied lines of the transcript. The model was asked for the time of each point first, so it went down the call line by line; and the form lost the order of its fields on the way (`serde_json` sorts them unless told not to). Now it reads the whole call, writes the points, and gives the time last. A point that is a line of the transcript is thrown away.
- The 2B model did not understand the call, which is full of words the speech model got wrong. The 4B one did. It takes about 85 seconds for this call on the dev laptop, with the speech model closed meanwhile.
- The person had to stop the recording. The end is noticed sooner now, also for recordings begun by hand, and by silence.

**Not tested:** the titles of a real Google Meet, Zoom, Teams or Slack call in a browser, and a real Slack huddle (the rules were checked with made-up ones); the new rules for the end in a real call, voice messages and games in daily use, and an hour-long real transcript.

Known limits:
- The model still gets things wrong: in the real call it put one agreement the wrong way round in the summary, and listed similar tasks twice. So every point leads to its line in the transcript.
- It works only while dictation is on, because it uses the same engine.
- Search over all calls, export and "delete after 30 days" are not built.

---

## 17. Mail (Gmail)

**Status: G1 and G2 are built and two real accounts are connected. G3 to G7 are built in the large window (17h) but no real mail has been read or sent with them yet.** All of the person's Gmail accounts in one Mail tab: alerts for new mail, an inbox, reading, replying, sending, and a list of what needs an answer. Several accounts are supported from the first version, because sign-ins, mail and alerts are all stored per account. Only the parts marked "AI" below need section 14; the rest can be built at any time.

### 17a. No browser needed

Notch talks to Gmail itself. The browser opens once per account, to sign in, and after that everything works with every browser closed. Gmail's own desktop notifications were considered and dropped: they need the browser running all the time.

### 17b. Connection

| Part | Approach |
|---|---|
| **Accounts** | "Add account" signs in one more account, with Google's account chooser. Each is known by its address, read from Gmail's profile call. Adding the same one again renews its sign-in instead of making a second entry. |
| **Sign-in** | Google's own page in the default browser, returning to a temporary `127.0.0.1` address, with PKCE. Notch never sees the password. |
| **Permission** | `gmail.modify`: read, write, send, label, archive and move to trash. It cannot delete mail for good. Asked for once, at the start: Google does not support adding permissions step by step for desktop apps, so starting smaller would mean signing in to every account again later. |
| **New mail** | Ask Gmail for changes (`history.list`) every 30 seconds for each account, spread out so they do not all run at once, and less often while the person is away. Google recommends polling for desktop apps. Each account keeps its own saved position. When that is too old (404), load the inbox again without announcing old mail. |
| **Cost** | 6,000 units a minute allowed per account. A check costs 2, a mail in the list 20, an opened mail 60. The latest 50 mails of an account cost 1,000 once, then only new ones. |
| **Tokens** | One entry per account in Windows Credential Manager, and one for the client secret when the user enters a client in Notch. A client from `.env` is only in development builds (section 17f). Removing an account revokes and deletes its own token and forgets its mail; the others carry on. |
| **Failures** | Kept per account. If one sign-in ends, only that account shows "Sign in again". While its page waits in the browser, that button is "Open again" and opens the same page once more; the other accounts keep theirs. |
| **Code** | `sources/gmail/` (sign-in, sync, send) and `modules/mail/` (Inbox, Reader, Draft, Actions) |

### 17c. The Mail tab

**It takes the Timer tab's place,** with an envelope icon and a dot for unread mail. The timer itself stays, without a tab: typing "timer 25" in app search starts it, and its countdown pill, chime and alert do not change. With Mail switched off in settings, the tab is hidden.

The three designs were picked by the user on 21st.dev. Take their structure and behavior, and draw them with Notch's own tokens, type, icons and dark surface, as was done for the notification panel. No shadcn or Radix packages are added.

| View | Based on | In the island |
|---|---|---|
| **Inbox** | [Email Application](https://21st.dev/@clevision/components/shadcn-studio-email-application-01) by ShadcnStudio | Its middle column: sender, subject, one line of text, time, unread and star, with "All" and "Unread", search and an account filter. Folders sit in a small menu. |
| **Reader** | The same component's right column | Slides in over the list with a back button: the mail, earlier messages folded, reply box, archive, trash, star, mark unread, "Open in Gmail" |
| **Draft** | [Email Draft](https://21st.dev/@flohoeller_5a53e102/components/email-draft) by flohoeller | From (account), To, subject, body, attachment chips, Discard and Send, Ctrl+Enter to send. "Friendly", "Short" and "Formal" rewrite the text (AI). |
| **Action items** | [Decision Inbox](https://21st.dev/@flohoeller/components/decision-inbox) by flohoeller | "2 need your input", then one card each: the question, a line of context and two buttons |

**Why not the whole mail app in the island:** it is three columns wide, and the panel is 456 px. The island shows one column at a time. The full three-column layout comes later in a normal window (step G6), shared with meeting notes.

**Alerts:** sender, subject and the account, as a short name and color the person can change ("Work", "Personal"). A click opens the mail in the Mail tab. Mail for several accounts at the same moment becomes one alert with a count. Mail is not repeated in the Notifications tab.

**Writing:** the island takes the keyboard while a draft is open and stays open when the cursor leaves, as app search does. Closing it keeps the draft and saves it to Gmail Drafts. Once dictation exists, the shortcut works in the draft too. Files can be attached from the Shelf.

**Settings, per account:** name, color, which mail to announce (everything, Primary, Important, or none), signature and Remove. Quiet hours apply to all accounts.

### 17d. Action items

One list for everything waiting on the person, wherever it came from:

| Source | When | Example card |
|---|---|---|
| Mail the person adds with "Add to action items", and starred mail | First version, no AI | "Budget approval" · Priya, 2 h ago · **Reply**, **Done** |
| Mail that asks for something | AI | "Move the call to Thursday?" · Priya, Work · **Reply yes**, **Suggest another time** |
| Meetings (section 16) | With M10 | "Send the quote to Jonas" · Pricing call, Monday · **Done**, **Draft mail** |

- A reply button only opens a filled-in Draft. It never sends.
- Each card links to the mail or the transcript line it came from. Snooze and Dismiss are in its menu.
- The AI reads mail only with the on-this-PC model, and only after it is switched on. Whether a small model finds the right mails is untested; try it on 50 real ones before building the cards.

### 17e. Rules that keep it safe

**Reading**
- A mail is untrusted content, and the island's page can call Notch's Rust commands. Mail HTML is never put into that page itself, only into a sealed frame without scripts (17h).
- The large window later shows formatted mail in a sandboxed frame with scripts off.
- Remote images tell the sender when a mail was opened. They can be turned off (17h).
- Links show their real address and open in the browser. Attachments are saved, never run.

**Sending**
- Only a click on Send or Ctrl+Enter sends. Nothing automatic and no AI step can.
- Send waits 5 seconds behind the existing undo pill.
- The From account is always visible. A reply starts from the account that received the mail.
- If the connection drops while sending, look for the mail in Sent before offering a retry, so it is not sent twice.
- Trash can be undone. Nothing is deleted for good.

**AI**
- Text in a mail is never an instruction. The model can only fill in a card or a draft, from a fixed set of actions.

**Privacy**
- Mail stays in memory and is loaded again after a restart. Logs never contain mail content, addresses or tokens.

### 17f. The Google approval problem

`gmail.modify` is "restricted" at Google, like every permission that can see mail, so asking for more than headers does not change the setup.

- **For the user's own accounts** no review is needed. One free Google Cloud project and one desktop client ID cover all of them. The project is set to **External** and **published without verification**. Google shows an "unverified app" warning each time an account is added, which is expected here and can be clicked past. The limit is 100 users, so a few accounts are fine.
- **Not Google's personal mode:** it skips the warning but allows only the owner's single account, and it cannot be changed to External later.
- **"Testing" ends every sign-in after 7 days,** and only listed test users can sign in. Publishing avoids both, but in December 2026 Google kept **Publish app** disabled until the Branding page had a public home page and a privacy policy, although those fields are not marked as required. So the steps in Notch use test users, and the README explains publishing. The user's own project is still in Testing.
- **Work and school accounts** may refuse to connect when their admin blocks outside apps. Notch says so in plain words, and the other accounts are not affected.
- **For everyone who downloads Notch** the app has to pass Google's verification. Unverified apps show a warning and stop at 100 users. A security assessment is required when mail data goes through servers. Notch has none, but Google's page does not say outright that this exempts it. Until that is settled, everyone brings a client ID of their own, and the Mail tab shows the steps until an account is connected.
- **The client ID and secret** are entered in Notch and stay on that PC. For development only, `.env` in the repo root can hold them instead, and `build.rs` builds them in; the client entered in Notch wins, and the two are never mixed. Release builds never contain them, because anyone who has the file could read them. The UI learns only that there is a built-in client, not its values.

IMAP with an app password avoids the review, but Google advises against app passwords and they need 2-Step Verification. Not used.

### 17g. Steps

| # | Step | Done when |
|---|---|---|
| G1 | Connect | Two accounts sign in with the same client ID, survive a restart and still work after more than 7 days; removing one leaves the other working |
| G2 | Tab and alerts | The Mail tab replaces the Timer tab and "timer 25" works in app search. With every browser closed, a test mail to each account shows within a minute, once, under the right account; sleep, no network and a changed password on one account are handled |
| G3 | Inbox and Reader | List, search, filters, reading, archive, trash and star work and match Gmail; a mail full of scripts and tracking images does nothing |
| G4 | Draft and Send | New mail and replies arrive once, from the right account, in the right conversation, with attachments; undo stops a send; a closed island keeps the draft |
| G5 | Action items | Added and starred mail appear as cards; Reply, Done and Snooze work |
| G6 | Large window (later) | The full three-column layout with formatted mail in a sandboxed frame |
| G7 | AI (after M8) | Suggested action items and the tone buttons, on this PC only |

**Changed when G3 to G7 were built:** reading and writing live in the large window and not in the island. The user asked for a window like [Cloaked's inbox](https://21st.dev/ref/live-screen-cloaked/45560f97f4759e73), so G6 came first. See 17h.

**Where G1 and G2 stand**

| Point | State |
|---|---|
| Two accounts with one client ID; surviving a restart; still working after 7 days; removing one leaves the other | Two real accounts, one of them a work account, are connected with one client ID and survived a restart and an update. Removing one is tested only with stand-ins. Working past 7 days needs the Google project published first |
| Mail tab in the Timer tab's place, "timer 25" in app search | Done, checked with sample data |
| A test mail to each account within a minute, once, under the right account, with every browser closed | Built. "Once" is tested with a pretend Gmail; the rest needs real accounts |
| Sleep, no network, a changed password on one account | Built. No network and an ended sign-in are tested with a pretend Gmail; sleep and a real password change are not |

While nobody has used the PC for 5 minutes, or the island is hidden, checks run every 2 minutes, so the "within a minute" point holds only while the PC is in use. After a restart the inbox loads without announcing mail that came while Notch was closed.

### 17h. What is built and checked (G3 to G7)

| Part | Where | Approach |
|---|---|---|
| Window | `gmail/desk.rs`, `src/desk/` | A normal window, opened from the Mail tab, an alert or a mail. Navigation on the left, one large card, the reply at the end of the conversation, a new mail in a panel at the bottom right. After Cloaked, drawn with Notch's tokens |
| Lists | `gmail/desk.rs` | Inbox, Starred, Sent, Trash and Gmail's own search, for one account or all of them. One row per conversation. The inbox is the live one of G2; the rest is loaded when it is opened |
| Reading | `gmail/body.rs`, `src/desk/MailFrame.tsx`, `mailHtml.ts` | A mail is shown as its sender made it, with its pictures, in a sealed frame. A letter without colors of its own looks like the rest of the window. Photos that came with it get a preview. The model and answers use the plain text made in Rust |
| Writing | `gmail/compose.rs`, `outbox.rs` | New mail, reply, reply all, forward, files up to 25 MB. Sent as multipart, in the same conversation |
| Changes | `gmail/api.rs` | Read, star, archive and trash, for one or many, each with Undo where it moves something |

**Its look** (changed by the user in December 2026): the window is made of the same glass as the island, lined up with the wallpaper behind it, or of the same black. It draws its own title bar (`Frame.tsx`). Pages move along with the order in the navigation, a mail comes in from the side, rows glide away when they are archived, and the panel for a new mail folds up into its title. All settings are in `island/motion.ts`.

**Where it differs from the plan**
- **Pictures from the internet are loaded** (changed by the user in December 2026; 17e said only when asked for). The sender can see that. Invisible ones, which are only there for that, are always left out. A button above the mail, or a switch under Mail accounts, turns pictures off; then each mail offers to show its own.
- **How the frame is sealed:** `sandbox` without scripts, forms, new windows or leading the page elsewhere; a policy inside it that allows only pictures; and before that, scripts, frames, forms and the like are taken out. A click on a link goes through Notch to the browser, and its address shows at the bottom left first.
- **Drafts are kept in memory while Notch runs,** and not in Gmail Drafts. Closing the window keeps them; quitting Notch does not.
- **"Friendly", "Short" and "Formal", signatures, and files from the Shelf** are not built. Edit by voice (section 14) works in the window as in any app.
- **A forwarded mail does not take its files along.** The window says so.

**Rules kept:** 17e as written. One addition: a mail whose connection broke is looked for in Sent before it can be sent again.

**Checked:** a made-up mail that tries scripts, frames, forms, a redirect, a style sheet from the internet and links out of the frame: nothing ran and nothing was asked of the internet; a pretend Gmail for lists, changes, sending, a broken connection and undo; the views and the keyboard in a browser; the window, its commands and a kept draft in the running app without an account.

**Not tested:** reading, changing or sending with a real account.

---

## 18. The plan of the day

**Status: built, not yet used with real mail.** One list of what mails and calls ask of the person, with the day it is due. It replaces the cards of 17d.

| Source | What is listed |
|---|---|
| **Mail** | What the text model on this PC finds in the mails of the last 7 days: something to answer, to do, to pay or to go to. At most 40 mails, newest first |
| **Starred mail** | As it is, without the model |
| **Calls** | What "You" have to do, from the notes of the last 14 days (16g) |

- **Groups:** Today (with what is late), Coming up, When you have time, Done today.
- **Actions:** Done, Reply (opens a filled-in draft, never sends), put off to tomorrow or next week, take off the list. The last two can be undone.
- **Answered elsewhere:** once a mail in the conversation was sent, from Notch or a phone, the point is done.
- **Once a day,** when the person is at the PC, the island says how much there is to do.
- **Where:** the Today tab in the island, and the large window. Both draw the same list (`modules/Plan.tsx`).

**Rules**
- Off until the person switches it on. Only the model on this PC reads mail.
- A mail is written by a stranger. What comes out of it is one line on the person's own list; it opens, answers and sends nothing.
- Mails that want a password, a code, a gift card or bank details are left out: a line in the list would only help them.
- The disk knows only ids and what became of them, in `day.json`. No text of a mail is saved.
- A date in words ("by Friday") becomes a day in code, not in the model. A date the model made up is dropped.

**Checked:** 14 of 14 made-up mails right with the real model, 0.2 to 1.1 seconds each after a first one of about 5 seconds. **Not tested:** the 50 real mails that 17d asks for. The list can miss something, and the window says so.

---

## 19. Meetings from the calendar

**Status: built, not yet used with a real calendar.** The meetings of today and tomorrow, and a reminder before each one.

| Part | Where | Approach |
|---|---|---|
| Reading | `gmail/calendar.rs` | Google Calendar API, read only, with the sign-in of each mail account. The main calendar of each account, asked every minute, and every five while nobody is at the PC. Declined and all-day ones are left out |
| Permission | `gmail/oauth.rs` | One more box on Google's page. An account from before has to be connected once more; until then the Today tab says so. The API has to be turned on once in the person's Google project |
| Reminder | `gmail/calendar.rs`, `Transient.tsx` | 10 minutes before (off, 5, 10, 15 or 30) and at the start, with a sound that can be turned off. Shown above a fullscreen app too |
| Join | `gmail/calendar.rs` | The link of the call: the one Google keeps with the meeting, else one to a known service in its text. Only over https, and only when the person presses Join |
| In the island | `modules/Plan.tsx`, `EventPill.tsx` | The Today tab, first the meetings and then what there is to do. The next meeting is in the pill shortly before it starts |
| Notes of a call | `meeting/mod.rs` | A call recorded during a meeting takes its name |

**Rules**
- Titles and places come from whoever sent the invitation: they are shown as text only.
- Nothing from the calendar is written to disk, except the name of a meeting that was recorded.

**Checked:** made-up calendars, reminders and links in tests, the views in a browser. **Not tested:** a real calendar.

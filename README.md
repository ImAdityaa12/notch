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
- **Mail:** recent inbox mail from all your Gmail accounts in one tab, with every browser closed. Filter by account or unread; a click opens the mail in Gmail, in the right account. New mail shows an alert that names the account. Each account has its own name, color and choice of what to announce (everything, Primary, Important or none), and quiet hours cover them all. Bring your own Google client ID: Notch comes without one, and the Mail tab shows the steps until an account is connected (also below).
- **Timer:** type "timer 25" in app search (also "timer 90 s" or "timer 1h 30m") for a countdown in the pill and an alert with a chime when it ends. Type "timer" to pause or stop it.
- **Shelf:** drop files on the island to keep them; drag them out into any app, click to open. The shelf keeps paths (not copies) and survives a restart.
- **Clipboard history:** the last 20 text and image items, kept in memory only. Click one to copy it again. Content that password managers mark as private is not recorded, and turning the module off forgets everything.
- **Downloads:** files arriving in the Downloads folder from Chrome, Edge or Firefox show in the pill with size and speed, and an alert offers to open the file or keep it on the shelf when it finishes.
- **Microphone and camera:** a short view when an app starts using either, and a row in the System tab naming the apps.
- **Bluetooth audio:** an alert when headphones or speakers connect or disconnect, with battery level when Windows reports it.
- **Notifications:** new Windows notifications appear as an alert. Windows may require the packaged (MSIX) build for this; if it refuses access, settings says so.
- **App search:** press Ctrl+K anywhere and the island turns into a search box over every app in the Start menu. Type a few letters or the initials ("vsc"), then Enter: an app that is already open comes to the front, any other starts. Ctrl+Enter starts a new window. Recent and open apps are listed first, and a pane on the right shows the chosen app. Change or turn off the shortcut in settings; it is let go while the island is hidden, so fullscreen apps keep their keys.
- **Dictation** (early version, off until you turn it on in settings): hold Ctrl+Shift+Space in any app, wait for the wave, talk and let go. The text is pasted at the cursor. Esc cancels. The shortcut can be changed in settings, also to Ctrl+Win. Speech is turned into text on this PC and nothing is sent anywhere. It understands English and Hinglish, written in Latin letters. The speech engine is not part of the installer yet, so it works only on a PC where it has been put in place. With "Learn from corrections" on, Notch notices when you correct a word right after dictating and offers to remember it, so the next dictation gets it right.
- **Storage cleanup:** the System tab shows "Clean up 23.4 GB". Open it for every cache on this PC with its size: npm, Yarn, pnpm, uv, pip, Cargo, Gradle, Docker build cache and unused images, Temp, shader caches, Chrome, Edge, Brave and Firefox caches, VS Code, Cursor and Windsurf caches. Only what is installed shows up. Project build folders (`node_modules`, `.next`, `target`, `venv` and others, found next to their `package.json`, `Cargo.toml` or similar) are listed per repository with how long since it changed. Flip a switch per item, or press Free all; an undo pill counts down 5 seconds before anything is deleted, then a progress bar shows what is being cleared. Each cache can be set to Auto, Ask or Never, and "Clean caches weekly" in settings cleans the Auto ones in the background. Windows Update downloads and Windows Temp sit behind one "Clean system files" admin prompt; Docker's disk can be compacted from its own button. Below 10% free space an alert offers to clean. Folders that grow fast and no rule names are reported, never deleted. Every deletion is logged to `cleanup.log` in Notch's data folder, and browser profiles, editor settings, Docker volumes, personal folders, Prefetch and the page file are never touched, whatever the catalog says.
- **Split:** two activities at once (music and a timer, say) share the island, the second in a small bubble.
- **Settings:** gear icon in the open island, or Settings in the tray menu. Hover or click to open, idle animation, start with Windows, and which modules show.
- Hides while a fullscreen game, video or presentation runs. Tray icon with Settings, Pause and Quit. Only one copy runs at a time; launching it again opens settings.

## Set up Mail

Google requires a client ID for apps that read mail. Notch comes without one, so you make your own once, for free, and it covers all your accounts. It stays on your PC. The Mail tab shows the same steps, with buttons that open each page, until an account is connected.

1. [Create a project](https://console.cloud.google.com/projectcreate). Any name works, such as Notch.
2. [Open the Gmail API](https://console.cloud.google.com/apis/library/gmail.googleapis.com) with that project selected and press **Enable**.
3. [Open Google Auth Platform](https://console.cloud.google.com/auth/overview) and press **Get started**. Enter an app name and your email, and choose **External**.
4. On the [Audience page](https://console.cloud.google.com/auth/audience), under **Test users**, press **Add users**, enter each Gmail address you want to connect and save. Google ends these sign-ins after 7 days, and Notch then asks you to sign in again. To avoid that, press **Publish app** on the same page. Google may first ask for a public home page and a privacy policy on the Branding page. You do not need to submit the app for verification.
5. On the [Clients page](https://console.cloud.google.com/auth/clients), press **Create client**, choose **Desktop app**, and create it. Copy the client ID and the client secret right away: Google shows the whole secret only once.
6. In Notch, open the Mail tab, paste both under the steps and press **Save**.
7. In Mail, press **Add account** for each Gmail account.

To use another client later, open Mail accounts and press **Change** next to "Google client ID". Each account then has to sign in again.

**For development:** copy `.env.example` to `.env` and fill in both values, and `pnpm app` starts with them. Installers never contain them, even when `.env` is there. A development build does (under `src-tauri/target/debug`), so do not share one. Git ignores `.env`; never commit it.

While you sign in, Google warns that it has not verified the app. That is expected, since the app is your own: choose **Advanced**, then the link to continue. A work or school account may refuse if its admin blocks outside apps; the other accounts are not affected.

Sign-ins and the client secret are kept in Windows Credential Manager. Mail stays in memory and is never written to disk or to a log. Removing an account deletes its sign-in and ends Notch's access at Google.

## Voice test

`tools\voice-test\start.cmd` opens a page that records 21 sentences and compares the speech models on this PC with your voice: accuracy, speed and script. It needs Node.js and the speech engine. Recordings stay in `%LOCALAPPDATA%\dev.imadityaa12.notch\dictation\voice-test`, and a button there deletes them. To compare again without the page: `node tools/voice-test/server.mjs --compare`.

## Run it

Requirements: Windows 10 or 11 with the WebView2 runtime (built in on Windows 11), Node.js 20+, pnpm, and Rust. Either Rust toolchain works: MSVC (with the Visual Studio C++ build tools) or GNU (with MinGW-w64 on PATH).

```sh
pnpm install
pnpm app          # run in development
pnpm app:build    # build an installer
```

### Preview the design in a browser

`pnpm dev`, then open `http://localhost:1420/?view=media` with sample data. The views are listed in `src/lib/demo.ts`: `idle`, `idle-recording`, `media`, `expanded`, `palette`, `launch`, `system`, `palette-timer`, `timer`, `split`, `shelf`, `shelf-empty`, `clipboard`, `settings`, `download`, `volume`, `brightness`, `charging`, `caps`, `privacy`, `alert`, `notification`, `download-done`, `device`, `cleanup`, `cleanup-pending`, `cleanup-cleaning`, `cleaning`, `storage-low`, `storage-freed`, `mail`, `mail-trouble`, `mail-empty`, `mail-setup`, `mail-connect`, `mail-built-in`, `mail-add`, `mail-accounts`, `mail-new`, `mail-several`, and `dictation` with `-working`, `-done`, `-silent`, `-kept`, `-failed`, `-word`, `-word-common` and `-settings`.

## Structure

```
src-tauri/src/
  island.rs                window placement, click-through, hover, pause and fullscreen hiding
  bus.rs                   events to the UI, with a snapshot for late listeners
  settings.rs              settings file and the Windows Run key for autostart
  hotkey.rs                the global shortcuts: app search and dictation (RegisterHotKey)
  dictation/               hold to talk: keys, microphone, speech engine, pasting
  shelf.rs                 file shelf: drops, saved list, native drag out
  sources/media.rs         Windows media sessions (SMTC)
  sources/audio.rs         volume, mute, output peak level
  sources/brightness.rs    built-in display brightness (WMI)
  sources/system.rs        battery, Caps Lock, fullscreen apps, time away, mic and camera in use
  sources/clipboard.rs     clipboard history
  sources/downloads.rs     partial files in the Downloads folder
  sources/devices.rs       Bluetooth audio devices
  sources/notifications.rs Windows notifications
  sources/gmail/           Gmail accounts: sign-in, tokens in Credential Manager, new mail checks, alerts
  sources/storage/         storage cleanup: rule catalog, project scan, growth watch, safe delete, admin helper
cleanup-rules.json         the cleanup rule catalog (in src-tauri/)
src/
  island/             the island shell, morph, idle loop, tabs, motion settings
  modules/            Now playing, Mail, Timer, Shelf, Clipboard, Downloads, System, Dictation, Settings, short-lived views
  store/island.ts     state and the priority rules for what the island shows
  styles/tokens.css   colors, type and radii
tools/voice-test/     voice test page, and the converter for speech models
```

## Credits

- Idle animation after the [Dynamic Island Loader](https://21st.dev/@su2491251/components/dynamic-island) by su2491251.
- App search after the command palettes by [aloksivastava1025](https://21st.dev/@aloksivastava1025/components/pixel-perfect-command-palette) (structure and keyboard), [emiralbayrak038](https://21st.dev/@emiralbayrak038/components/command-palette) (motion and matching) and [vovalopuh13](https://21st.dev/@vovalopuh13/components/command-palette) (the preview pane).
- Cleanup progress after the [Progressive Flux Loader](https://21st.dev/@ruixen.ui/components/progressive-flux-loader) by Ruixen UI, and the undo countdown after the [Undo Pill](https://21st.dev/@arihantcodes_1f7b8c4d/components/undo-pill) by arihantcodes (Spectrum UI).
- Mail list after the [Email Application](https://21st.dev/@clevision/components/shadcn-studio-email-application-01) by ShadcnStudio.
- Speech to text by [whisper.cpp](https://github.com/ggml-org/whisper.cpp) (MIT) with [Whisper-Hindi2Hinglish-Apex](https://huggingface.co/Oriserve/Whisper-Hindi2Hinglish-Apex) by Oriserve (Apache 2.0).
- Design rules from [unslop](https://github.com/heydamir/unslop) by Damir Sokolovsky.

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
- **Mail:** recent inbox mail from all your Gmail accounts in one tab, with every browser closed. Filter by account or unread; a click opens the mail in a [large window](#the-large-window). New mail shows an alert that names the account. Each account has its own name, color and choice of what to announce (everything, Primary, Important or none), and quiet hours cover them all. Bring your own Google client ID: Notch comes without one, and the Mail tab shows the steps until an account is connected (also below).
- <a id="the-large-window"></a>**The large window:** opened with the button in the Mail tab, or by clicking a mail. Read conversations, search all mail, star, archive, move to trash, reply, forward and write new mail with files. Send waits 5 seconds, so you can take it back. Mail looks as its sender made it, with pictures and photo previews, but it cannot run anything. Loading pictures can tell a sender that you opened the mail: the picture button above a mail turns that off. Invisible tracking pictures are never loaded, and a link shows where it leads before you click. Keys: C writes, R replies, A replies to all, E archives, / searches, Esc goes back, Ctrl+Enter sends.
- **Meetings from your calendar:** the meetings of today and tomorrow from the main Google calendar of every connected account, in the Today tab. Notch reminds you 10 minutes before one starts (5 to 30, or off) and again when it starts, with a **Join** button for Google Meet, Zoom, Teams and other links. The next one also shows in the pill with the minutes left. Notch only reads the calendar. An account that was connected before this existed has to be connected once more, see [Set up Mail](#set-up-mail).
- **Plan of the day:** in the Today tab, below the meetings, and in the large window: what your mails and calls ask of you, with the day it is due. Tick things off, put them off, or reply from there. Once a day the island tells you how much there is. It is off until you switch it on, and needs the [text model](#add-the-text-model), which reads your mail on this PC only. It can miss things, so look through the inbox too.
- **Timer:** type "timer 25" in app search (also "timer 90 s" or "timer 1h 30m") for a countdown in the pill and an alert with a chime when it ends. Type "timer" to pause or stop it.
- **Shelf:** drop files on the island to keep them; drag them out into any app, click to open. The shelf keeps paths (not copies) and survives a restart.
- **Clipboard history:** the last 20 text and image items, kept in memory only. Click one to copy it again. Content that password managers mark as private is not recorded, and turning the module off forgets everything.
- **Downloads:** files arriving in the Downloads folder from Chrome, Edge or Firefox show in the pill with size and speed, and an alert offers to open the file or keep it on the shelf when it finishes.
- **Microphone and camera:** a short view when an app starts using either, and a row in the System tab naming the apps.
- **Bluetooth audio:** an alert when headphones or speakers connect or disconnect, with battery level when Windows reports it.
- **Notifications:** new Windows notifications appear as an alert. Windows may require the packaged (MSIX) build for this; if it refuses access, settings says so.
- **App search:** press Ctrl+K anywhere and the island turns into a search box over every app in the Start menu. Type a few letters or the initials ("vsc"), then Enter: an app that is already open comes to the front, any other starts. Ctrl+Enter starts a new window. Recent and open apps are listed first, and a pane on the right shows the chosen app. Change or turn off the shortcut in settings; it is let go while the island is hidden, so fullscreen apps keep their keys.
- **Dictation** (early version, off until you turn it on in settings): hold Ctrl+Shift+Space in any app, wait for the wave, talk and let go. The text is pasted at the cursor. Esc cancels. The shortcut can be changed in settings, also to Ctrl+Win. Speech is turned into text on this PC and nothing is sent anywhere. It understands English and Hinglish, written in Latin letters. The speech engine is not part of the installer: you add it once, see [Set up dictation](#set-up-dictation). With "Learn from corrections" on, Notch notices when you correct a word right after dictating and offers to remember it, so the next dictation gets it right.
- **Dictation tab:** the last 20 dictations, in memory only. Click one to copy it again, or put a word right there and Notch offers to remember it. Under "Words" are the words it remembers: add names and terms by hand, change them or take them out. It shows while dictation is on.
- **Cleanup, snippets, tone and edits** (part of dictation, under "Dictation options" in settings):
  - **Cleanup** removes "um" and "uh", and turns "at 4, no wait, 5" into "at 5". English and Hinglish.
  - **Snippets:** save a text under a name such as "my address". Dictate only that name and the text is pasted exactly as saved.
  - **Tone per app:** casual, neutral or formal for each app. English only; Hinglish stays the way you said it. All websites share the browser's tone.
  - **Edit by voice:** select text, hold Alt+Win and say "make this shorter". The new text appears in the island, and nothing is replaced until you press Replace.

  Removing "um" and snippets work right away. The rest needs a small language model on this PC, which you also add once: see [Add the text model](#add-the-text-model). It is free, works offline and sends nothing anywhere.
- **Meeting notes** (early version, under "Meetings" in the Dictation tab): records a call and writes down what is said while it runs, about a minute behind, as "You" and "Others". The transcript is a Markdown file in the meeting's folder. Calls in Zoom, Teams, Slack, a browser and other chat apps are found by themselves; you can also pick another app or all PC sound. When a call begins, Notch asks whether to record it. Under "When a call begins" you can choose **Record it** instead: then meetings (Zoom, Teams, Slack huddles and Google Meet) start by themselves and the notes are written when the call is over. For a call that may not be a meeting, such as one in WhatsApp or on a page Notch does not know, it still asks. In Discord it asks for 5 seconds only, because people mostly talk to friends there. "Do nothing" and leaving out single apps are there too. Before the first recording it asks you to get everyone's agreement, with a message to paste into the chat. A red dot, the time, Pause and Stop stay in view until it ends, also above a fullscreen call.
  - **It ends by itself:** about 10 seconds after the call app let go of the microphone and went silent, or after 30 seconds when the browser goes on playing something else. When nobody speaks for 2 minutes, Notch asks whether the call is over and stops half a minute later. This also goes for a recording you started yourself. If the call was not over, it is recorded again as a new one.
  - **Notes:** after the call, a summary, your tasks, what the others do, what was agreed and what is still open, in plain English also for a call in Hinglish. Each point leads to the place it came from. This needs the [text model](#add-the-text-model), and it reads what a machine heard, so check what matters. The [larger model](#a-larger-model-for-the-notes-of-calls) makes much better notes. Your own tasks also show up in the plan of the day.
  - **Mark a moment** with Ctrl+Alt+M or the Mark button, and it stands out in the transcript. The shortcut is taken only during a call.
  - **The sound** of your microphone and of the call app is kept only until it is transcribed. What could not be transcribed keeps its sound, and the meeting offers to try again. Turn on "Keep the sound" to keep all of it, about 230 MB per hour. Recordings made before there were transcripts stay as they are.
  - It uses the speech engine and model of dictation, so nothing leaves this PC. On a PC that is too slow to do this during a call, it is done after the call. Without an engine, the sound is recorded and kept, and can be transcribed later.
  - Muting yourself in the call does not mute the recording, so press Pause for that. In a browser, sound from its other tabs is recorded too. Without headphones the microphone hears the others as well; lines that only repeat them are left out.
- **Storage cleanup:** the System tab shows "Clean up 23.4 GB". Open it for every cache on this PC with its size: npm, Yarn, pnpm, uv, pip, Cargo, Gradle, Docker build cache and unused images, Temp, shader caches, Chrome, Edge, Brave and Firefox caches, VS Code, Cursor and Windsurf caches. Only what is installed shows up. Project build folders (`node_modules`, `.next`, `target`, `venv` and others, found next to their `package.json`, `Cargo.toml` or similar) are listed per repository with how long since it changed. Flip a switch per item, or press Free all; an undo pill counts down 5 seconds before anything is deleted, then a progress bar shows what is being cleared. Each cache can be set to Auto, Ask or Never, and "Clean caches weekly" in settings cleans the Auto ones in the background. Windows Update downloads and Windows Temp sit behind one "Clean system files" admin prompt; Docker's disk can be compacted from its own button. Below 10% free space an alert offers to clean. Folders that grow fast and no rule names are reported, never deleted. Every deletion is logged to `cleanup.log` in Notch's data folder, and browser profiles, editor settings, Docker volumes, personal folders, Prefetch and the page file are never touched, whatever the catalog says.
- **Split:** two activities at once (music and a timer, say) share the island, the second in a small bubble.
- **Settings:** gear icon in the open island, or Settings in the tray menu. Hover or click to open, idle animation, start with Windows, and which modules show.
- Hides while a fullscreen game, video or presentation runs, unless a meeting is being recorded. Tray icon with Settings, Pause and Quit. Only one copy runs at a time; launching it again opens settings.

## Set up Mail

Google requires a client ID for apps that read mail. Notch comes without one, so you make your own once, for free, and it covers all your accounts. It stays on your PC. The Mail tab shows the same steps, with buttons that open each page, until an account is connected.

1. [Create a project](https://console.cloud.google.com/projectcreate). Any name works, such as Notch.
2. [Open the Gmail API](https://console.cloud.google.com/apis/library/gmail.googleapis.com) with that project selected and press **Enable**. For meetings, do the same with the [Google Calendar API](https://console.cloud.google.com/apis/library/calendar-json.googleapis.com).
3. [Open Google Auth Platform](https://console.cloud.google.com/auth/overview) and press **Get started**. Enter an app name and your email, and choose **External**.
4. On the [Audience page](https://console.cloud.google.com/auth/audience), under **Test users**, press **Add users**, enter each Gmail address you want to connect and save. Google ends these sign-ins after 7 days, and Notch then asks you to sign in again. To avoid that, press **Publish app** on the same page. Google may first ask for a public home page and a privacy policy on the Branding page. You do not need to submit the app for verification.
5. On the [Clients page](https://console.cloud.google.com/auth/clients), press **Create client**, choose **Desktop app**, and create it. Copy the client ID and the client secret right away: Google shows the whole secret only once.
6. In Notch, open the Mail tab, paste both under the steps and press **Save**.
7. In Mail, press **Add account** for each Gmail account. On Google's page, tick the boxes for mail and for the calendar.

To use another client later, open Mail accounts and press **Change** next to "Google client ID". Each account then has to sign in again.

**For development:** copy `.env.example` to `.env` and fill in both values, and `pnpm app` starts with them. Installers never contain them, even when `.env` is there. A development build does (under `src-tauri/target/debug`), so do not share one. Git ignores `.env`; never commit it.

While you sign in, Google warns that it has not verified the app. That is expected, since the app is your own: choose **Advanced**, then the link to continue. A work or school account may refuse if its admin blocks outside apps; the other accounts are not affected.

Sign-ins and the client secret are kept in Windows Credential Manager. Mail stays in memory and is never written to disk or to a log. Removing an account deletes its sign-in and ends Notch's access at Google.

## Set up dictation

Dictation turns speech into text on your own PC, with a free program (whisper.cpp) and a speech model. Neither is in the installer, so you put them in place once. After that it works offline.

**1. Pick your files.** Task Manager, Performance tab, shows whether you have an NVIDIA card.

| Your PC | Engine | Model for English | Text appears after |
|---|---|---|---|
| NVIDIA card with 4 GB or more | [whisper-cublas-12.4.0-bin-x64.zip](https://github.com/ggml-org/whisper.cpp/releases/download/v1.9.2/whisper-cublas-12.4.0-bin-x64.zip) (671 MB) | [ggml-large-v3-turbo-q5_0.bin](https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin) (574 MB) | about 0.3 s |
| Any other PC | [whisper-bin-x64.zip](https://github.com/ggml-org/whisper.cpp/releases/download/v1.9.2/whisper-bin-x64.zip) (8 MB) | [ggml-base-q5_1.bin](https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin) (60 MB) | about 1 s |

The times are for one sentence on a Ryzen 5 6600H laptop with an RTX 3050. The large model needs the NVIDIA card: without one a sentence takes about 15 seconds.

**2. Make the folders.** Press Win+R, paste `%LOCALAPPDATA%\dev.imadityaa12.notch` and press Enter. Make a folder `dictation` there, with two folders in it, `engine` and `models`.

**3. Put the files in.** Open the zip and copy everything from its `Release` folder into `engine`. Put the model into `models`. It should look like this:

```
dictation\
  engine\whisper-server.exe     (and the other files next to it)
  models\ggml-base-q5_1.bin     (or the model you picked)
```

**4. Install the [Microsoft Visual C++ runtime](https://aka.ms/vs/17/release/vc_redist.x64.exe),** if you do not have it. The engine needs it.

**5. Tell Notch which model you picked.** Open Notch's settings, turn on **Dictation**, press **Open** next to "Dictation options" and pick it next to "Speech model". The microphone can be picked there too; without that, Notch uses the Windows default.

Now hold Ctrl+Shift+Space in any app, wait for the wave, talk and let go.

### Hinglish

The models above understand English, but not Hindi mixed with English. For that there are two models by Oriserve, which also do English just as well. You convert them yourself, once. You need [Python](https://www.python.org/downloads/) and steps 2 to 4 done, including the English model.

Open PowerShell in an empty folder and paste this. On a PC **without** an NVIDIA card (290 MB download):

```powershell
$dictation = "$env:LOCALAPPDATA\dev.imadityaa12.notch\dictation"
pip install numpy
curl.exe -LO https://raw.githubusercontent.com/ImAdityaa12/notch/v0.1.11/tools/voice-test/convert-model.py
curl.exe -LO https://huggingface.co/Oriserve/Whisper-Hindi2Hinglish-Swift/resolve/main/model.safetensors
curl.exe -LO https://huggingface.co/Oriserve/Whisper-Hindi2Hinglish-Swift/resolve/main/vocab.json
python convert-model.py . "$dictation\models\ggml-base-q5_1.bin" big.bin
& "$dictation\engine\whisper-quantize.exe" big.bin "$dictation\models\ggml-hindi2hinglish-swift-q5_1.bin" q5_1
```

Then pick "English and Hinglish, small" as the model in step 5.

**With** an NVIDIA card, for the more accurate one (1.6 GB download):

```powershell
$dictation = "$env:LOCALAPPDATA\dev.imadityaa12.notch\dictation"
pip install numpy
curl.exe -LO https://raw.githubusercontent.com/ImAdityaa12/notch/v0.1.11/tools/voice-test/convert-model.py
curl.exe -LO https://huggingface.co/Oriserve/Whisper-Hindi2Hinglish-Apex/resolve/main/model.safetensors
curl.exe -LO https://huggingface.co/Oriserve/Whisper-Hindi2Hinglish-Apex/resolve/main/vocab.json
python convert-model.py . "$dictation\models\ggml-large-v3-turbo-q5_0.bin" big.bin
& "$dictation\engine\whisper-quantize.exe" big.bin "$dictation\models\ggml-hindi2hinglish-apex-q5_0.bin" q5_0
```

This is the model Notch looks for by default, so step 5 is only turning Dictation on. If you picked another model before, pick "English and Hinglish" now.

Afterwards you can delete the folder you worked in.

### Add the text model

This is for corrections ("at 4, no wait, 5"), tone per app, edit by voice, the notes of a call and the plan of the day. Dictation and snippets work without it. It needs steps 1 to 5 done, and a graphics card with 4 GB if it should run next to the large speech model.

1. Download the engine, [llama-b13368-bin-win-vulkan-x64.zip](https://github.com/ggml-org/llama.cpp/releases/download/b13368/llama-b13368-bin-win-vulkan-x64.zip) (29 MB). The same file fits NVIDIA, AMD and Intel graphics.
2. Download the model, [Qwen3.5-2B-Q4_K_M.gguf](https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/main/Qwen3.5-2B-Q4_K_M.gguf) (1.3 GB).
3. Press Win+R, paste `%LOCALAPPDATA%\dev.imadityaa12.notch\dictation` and press Enter. Make a folder `llama` there and copy everything from the zip into it. Put the model into `models`, next to the speech model:

```
dictation\
  engine\whisper-server.exe
  llama\llama-server.exe          (and the other files next to it)
  models\Qwen3.5-2B-Q4_K_M.gguf   (keep this name)
```

4. Open Notch's settings and press **Open** next to "Dictation options". It no longer says that the text model is missing.

#### A larger model for the notes of calls

The model above is made for short texts. For the notes of calls, also put [Qwen3.5-4B-Q4_K_M.gguf](https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf) (2.7 GB, keep this name) into `models`. Notch then uses it for calls by itself. It needs one to two minutes for a call of a quarter of an hour, after the call, and gives its memory back when it is done.

The model takes 5 to 15 seconds to load and closes after 10 minutes without use. So a correction in the first dictation after a pause may take about 4 seconds and still be in the text.

### If it does not work

- **"The speech engine is not on this PC":** `whisper-server.exe` is not directly inside `engine`.
- **"No speech model is picked":** open "Dictation options" in settings and pick one next to "Speech model". The list shows the `ggml-….bin` files in `models`.
- **"No sound from …":** another microphone is picked than the one you talk into. Change it in "Dictation options".
- **"The speech engine stopped":** double-click `whisper-server.exe` in `engine`. If Windows names a missing file such as `VCRUNTIME140.dll`, do step 4.
- **Very slow:** the large model is running without the NVIDIA card. Update the NVIDIA driver, or use the files for other PCs.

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

`pnpm dev`, then open `http://localhost:1420/?view=media` with sample data. The views are listed in `src/lib/demo.ts`: `idle`, `idle-recording`, `media`, `expanded`, `palette`, `launch`, `system`, `palette-timer`, `timer`, `split`, `shelf`, `shelf-empty`, `clipboard`, `settings`, `download`, `volume`, `brightness`, `charging`, `caps`, `privacy`, `alert`, `notification`, `download-done`, `device`, `cleanup`, `cleanup-pending`, `cleanup-cleaning`, `cleaning`, `storage-low`, `storage-freed`, `mail`, `mail-trouble`, `mail-empty`, `mail-setup`, `mail-connect`, `mail-built-in`, `mail-add`, `mail-accounts`, `mail-new`, `mail-several`, `dictation` with `-working`, `-done`, `-silent`, `-kept`, `-failed`, `-word`, `-word-common`, `-settings`, `-options`, `-options-no-model`, `-recent`, `-recent-empty`, `-words` and `-words-empty`, `edit` with `-working`, `-done`, `-moved` and `-nothing`, and `meeting` with `-paused`, `-volume`, `-alert`, `-dictation`, `-expanded`, `-trouble`, `-ready`, `-empty`, `-consent`, `-saved`, `-half`, `-failed`, `-marked`, `-later`, `-no-engine`, `-writing` and `-sound-only`, `call`, `call-begun`, `call-quiet`, `call-over`, `notes`, `day`, `today`, `today-off`, `today-connect`, `today-empty`, `event`, `event-now`, `event-soon` and `mail-failed`. Add `&black` for the theme without glass. The large window is at `?desk`, with the views in `src/desk/demo.ts`, such as `?desk&view=thread`.

## Structure

```
src-tauri/src/
  island.rs                window placement, click-through, hover, pause and fullscreen hiding
  bus.rs                   events to the UI, with a snapshot for late listeners
  settings.rs              settings file and the Windows Run key for autostart
  hotkey.rs                the global shortcuts: app search, dictation, edit by voice and marking a moment (RegisterHotKey)
  dictation/               hold to talk: keys, microphone, engines, cleanup, tone, snippets, edits, pasting
  meeting/                 meeting notes: who is in a call, one app's sound, two tracks on one clock, the transcript, noticing calls, notes
  day/                     the plan of the day, from mails and calls
  shelf.rs                 file shelf: drops, saved list, native drag out
  sources/media.rs         Windows media sessions (SMTC)
  sources/audio.rs         volume, mute, output peak level
  sources/brightness.rs    built-in display brightness (WMI)
  sources/system.rs        battery, Caps Lock, fullscreen apps, time away, mic and camera in use
  sources/clipboard.rs     clipboard history
  sources/downloads.rs     partial files in the Downloads folder
  sources/devices.rs       Bluetooth audio devices
  sources/notifications.rs Windows notifications
  sources/gmail/           Gmail accounts: sign-in, tokens in Credential Manager, new mail checks, alerts, reading, changing and sending, and the calendar
  sources/storage/         storage cleanup: rule catalog, project scan, growth watch, safe delete, admin helper
cleanup-rules.json         the cleanup rule catalog (in src-tauri/)
src/
  island/             the island shell, morph, idle loop, tabs, motion settings
  desk/               the large window: mail, the plan of the day, calls
  modules/            Now playing, Mail, Timer, Shelf, Clipboard, Downloads, System, Dictation, Meeting, Settings, short-lived views
  store/island.ts     state and the priority rules for what the island shows
  styles/tokens.css   colors, type and radii
tools/voice-test/     voice test page, and the converter for speech models
```

## Credits

- Idle animation after the [Dynamic Island Loader](https://21st.dev/@su2491251/components/dynamic-island) by su2491251.
- App search after the command palettes by [aloksivastava1025](https://21st.dev/@aloksivastava1025/components/pixel-perfect-command-palette) (structure and keyboard), [emiralbayrak038](https://21st.dev/@emiralbayrak038/components/command-palette) (motion and matching) and [vovalopuh13](https://21st.dev/@vovalopuh13/components/command-palette) (the preview pane).
- Cleanup progress after the [Progressive Flux Loader](https://21st.dev/@ruixen.ui/components/progressive-flux-loader) by Ruixen UI, and the undo countdown after the [Undo Pill](https://21st.dev/@arihantcodes_1f7b8c4d/components/undo-pill) by arihantcodes (Spectrum UI).
- The meeting card after the [Event Card](https://21st.dev/@aadixc0de/components/event-card) by aadixc0de, and the box to tick after the [Task Checkbox](https://21st.dev/@arihantcodes_1f7b8c4d/components/task-checkbox) by arihantcodes.
- The large window after [Cloaked's inbox](https://21st.dev/ref/live-screen-cloaked/45560f97f4759e73).
- Mail list after the [Email Application](https://21st.dev/@clevision/components/shadcn-studio-email-application-01) by ShadcnStudio.
- Speech to text by [whisper.cpp](https://github.com/ggml-org/whisper.cpp) (MIT) with [Whisper-Hindi2Hinglish-Apex](https://huggingface.co/Oriserve/Whisper-Hindi2Hinglish-Apex) and [Swift](https://huggingface.co/Oriserve/Whisper-Hindi2Hinglish-Swift) by Oriserve (Apache 2.0).
- Cleanup, tone and edits by [llama.cpp](https://github.com/ggml-org/llama.cpp) (MIT) with [Qwen3.5 2B](https://huggingface.co/Qwen/Qwen3.5-2B), and [4B](https://huggingface.co/Qwen/Qwen3.5-4B) for calls, by the Qwen team (Apache 2.0), in the format made by [Unsloth](https://huggingface.co/unsloth/Qwen3.5-2B-GGUF).
- Design rules from [unslop](https://github.com/heydamir/unslop) by Damir Sokolovsky.

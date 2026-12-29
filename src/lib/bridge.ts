// Connects Rust events to the store, and UI actions to Rust commands.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  useIsland,
  type AppEntry,
  type AppProgram,
  type Calendar,
  type CalendarEvent,
  type CallApp,
  type Choice,
  type CleanProgress,
  type Clip,
  type Day,
  type Device,
  type Dictation,
  type Remembered,
  type WordOffer,
  type Snippet,
  type Download,
  type HotkeyName,
  type Mail,
  type MailAccount,
  type MailState,
  type Media,
  type Meeting,
  type MeetingDone,
  type Microphone,
  type Notice,
  type NoticedCall,
  type Outgoing,
  type Power,
  type Privacy,
  type QuietHours,
  type Recent,
  type SavedMeeting,
  type Settings,
  type ShelfItem,
  type ScreenFrame,
  type SpeechFiles,
  type Storage,
  type Stats,
  type Wallpaper,
  type Volume,
} from "../store/island";

export const inApp = isTauri();

/* ---------- Commands ---------- */

function call(cmd: string, args?: Record<string, unknown>) {
  if (!inApp) return;
  invoke(cmd, args).catch(() => {});
}

/** Stand-ins for `pnpm dev` in a browser. */
const demoPrograms: AppProgram[] = [
  { exe: "chrome.exe", name: "Google Chrome" },
  { exe: "notepad.exe", name: "Notepad" },
  { exe: "slack.exe", name: "Slack" },
];

const demoMicrophones: Microphone[] = [
  { id: "a", name: "Microphone Array (Realtek(R) Audio)" },
  { id: "b", name: "Headset (Pixel Buds Pro)" },
];

const demoCalls: CallApp[] = [
  { pid: 4120, name: "Zoom", call: true },
  { pid: 9004, name: "Spotify", call: false },
];

/** One line of a transcript. `at` is in seconds; no text: a part is missing. */
export type Said = { at: number; who: "you" | "others" | "mark"; text: string };

const demoSaid: Said[] = [
  { at: 4, who: "others", text: "Morning. Can everyone hear me?" },
  { at: 9, who: "you", text: "Yes, loud and clear. Shall we start with the budget?" },
  { at: 31, who: "others", text: "The hall wants the deposit by Thursday, or they give the date away." },
  { at: 44, who: "you", text: "Then I will send it on Wednesday, and copy you in." },
  { at: 52, who: "mark", text: "" },
  { at: 71, who: "others", text: "" },
  { at: 96, who: "others", text: "Good. We go with the smaller van, it saves us two hundred a day." },
  { at: 118, who: "you", text: "Do we know yet who does the lights in Bergen?" },
];

type DeepPartial<T> = { [K in keyof T]?: T[K] extends unknown[] ? T[K] : T[K] extends object ? DeepPartial<T[K]> : T[K] };

/** Where the large window opens. */
export type DeskPlace =
  | { at: "today" }
  | { at: "inbox" }
  | { at: "write" }
  | { at: "mail"; account: string; thread: string; subject: string; reply?: boolean }
  | { at: "meetings"; id?: string };

export const commands = {
  media: (action: "toggle" | "next" | "prev") => call("media_command", { action }),
  seek: (ms: number) => call("media_seek", { ms }),
  setVolume: (level: number) => call("set_volume", { level }),
  toggleMute: () => call("toggle_mute"),
  setMeter: (on: boolean) => call("set_meter", { on }),
  setBrightness: (level: number) => call("set_brightness", { level }),
  setHitRect: (x: number, y: number, w: number, h: number) =>
    call("set_hit_rect", { x, y, w, h }),
  dragIsland: () => call("island_drag"),
  /** WebView2 trims its memory while low; normal while the island is open. */
  islandMemory: (low: boolean) => call("island_memory", { low }),
  /** Let the island take the keyboard (a text field is in use), or give it
   *  back to the app that had it. With `restore` off, focus stays with
   *  whatever the island just brought up. */
  islandKeyboard: (on: boolean, restore = true) =>
    // The large window has the keyboard like any other.
    inApp && !isDesk ? invoke("island_keyboard", { on, restore }).catch(() => {}) : Promise.resolve(),

  setSettings: (patch: DeepPartial<Settings>) => {
    // Show the change at once; Rust publishes the saved result.
    const s = useIsland.getState();
    const cur = s.settings;
    s.set({
      settings: {
        ...cur,
        ...patch,
        modules: { ...cur.modules, ...patch.modules },
        mail: { ...cur.mail, ...patch.mail },
        calendar: { ...cur.calendar, ...patch.calendar },
        meeting: { ...cur.meeting, ...patch.meeting },
        dictation: {
          ...cur.dictation,
          ...patch.dictation,
          tones: { ...cur.dictation.tones, ...patch.dictation?.tones },
        },
      } as Settings,
    });
    call("set_settings", { patch });
  },
  /** Wait for a new shortcut, or stop waiting (null). Meanwhile Notch lets go
   *  of its own shortcuts, so the page sees every key. */
  recordHotkey: (name: HotkeyName | null) => {
    const s = useIsland.getState();
    if (s.recordingHotkey === name) return;
    s.set({ recordingHotkey: name });
    call("hotkey_record", { on: name !== null });
  },

  /* Dictation (PLAN.md section 14). */
  dictationCopy: () => call("dictation_copy"),
  dictationRetry: () => call("dictation_retry"),
  dictationDismiss: () => call("dictation_dismiss"),
  /** The answer to "Remember this word?". No: do not ask again. */
  dictationRemember: ({ heard, word }: WordOffer, yes: boolean) => call("dictation_remember", { heard, word, yes }),
  dictationForget: (word: string) => {
    const s = useIsland.getState();
    s.set({ remembered: s.remembered.filter((w) => w.word !== word) });
    call("dictation_forget", { word });
  },
  /** Add a word, or change the one written `old`. Gives back what is wrong
   *  with it, or null. */
  wordSave: async (old: string | null, word: string, sounds: string[]): Promise<string | null> => {
    if (inApp) return invoke<string | null>("dictation_word_save", { old, word, sounds }).catch(() => "failed");
    const s = useIsland.getState();
    const heard = sounds.map((x) => x.trim().toLowerCase()).filter(Boolean);
    const next = { word: word.trim(), soundsLike: heard.length ? heard : [word.trim().toLowerCase()] };
    s.set({
      remembered: old === null ? [next, ...s.remembered] : s.remembered.map((w) => (w.word === old ? next : w)),
    });
    return null;
  },
  recentCopy: (id: number) => call("recent_copy", { id }),
  recentEdit: (id: number, text: string) => {
    const s = useIsland.getState();
    s.set({ recent: s.recent.map((r) => (r.id === id ? { ...r, text: text.trim() } : r)) });
    call("recent_edit", { id, text });
  },
  recentDelete: (id: number) => {
    const s = useIsland.getState();
    s.set({ recent: s.recent.filter((r) => r.id !== id) });
    call("recent_delete", { id });
  },
  recentClear: () => {
    useIsland.getState().set({ recent: [] });
    call("recent_clear");
  },
  microphones: async (): Promise<Microphone[]> =>
    inApp ? invoke<Microphone[]>("dictation_microphones").catch(() => []) : demoMicrophones,
  /** Put the changed text in the place of the selected one. */
  dictationReplace: () => call("dictation_replace"),
  /** See again whether the engines and models are on this PC. */
  dictationCheck: () => call("dictation_check"),
  /** The open apps a tone can be picked for. */
  dictationApps: async (): Promise<AppProgram[]> =>
    inApp ? invoke<AppProgram[]>("dictation_apps").catch(() => []) : demoPrograms,
  /** Add a snippet, or change the one called `old`. Gives back what is wrong
   *  with it, or null. */
  snippetSave: async (old: string | null, name: string, text: string): Promise<string | null> => {
    if (inApp) return invoke<string | null>("snippet_save", { old, name, text }).catch(() => "failed");
    const s = useIsland.getState();
    const next = { name: name.trim(), text };
    s.set({
      snippets: old === null ? [next, ...s.snippets] : s.snippets.map((x) => (x.name === old ? next : x)),
    });
    return null;
  },
  snippetDelete: (name: string) => {
    const s = useIsland.getState();
    s.set({ snippets: s.snippets.filter((x) => x.name !== name) });
    call("snippet_delete", { name });
  },

  /* Meeting notes (PLAN.md section 16). */
  /** The apps "Others" can be, calls first. */
  meetingApps: async (): Promise<CallApp[]> =>
    inApp ? invoke<CallApp[]>("meeting_apps").catch(() => []) : demoCalls,
  /** `pick`: an app's process, 0 for all PC sound, null for the call Notch
   *  finds. `told`: the person has just read that the others have to agree. */
  meetingStart: (pick: number | null, told = false) => {
    if (inApp) return call("meeting_start", { pick, told });
    demoMeeting("recording");
  },
  meetingPause: (on: boolean) => {
    if (inApp) return call("meeting_pause", { on });
    demoMeeting(on ? "paused" : "recording");
  },
  meetingStop: () => {
    if (inApp) return call("meeting_stop");
    demoMeeting("off");
  },
  /** Nobody speaks, but the call is not over. */
  meetingGoOn: () => call("meeting_go_on"),
  /** Leave this call alone, or (`never`) every call in this app. */
  meetingIgnore: (name: string, never = false) => {
    useIsland.getState().set({ noticedCall: null });
    call("meeting_ignore", { name, never });
  },
  /** What was said in a call. */
  meetingRead: async (id: string): Promise<Said[]> =>
    inApp ? invoke<Said[]>("meeting_read", { id }).catch(() => []) : demoSaid,
  /** Write the notes of a call again. */
  meetingNotes: (id: string) => call("meeting_notes", { id }),
  /** Record another app as "Others", from now on. */
  meetingPick: (pick: number | null) => {
    const s = useIsland.getState();
    s.set({ meeting: { ...s.meeting, pick } });
    call("meeting_pick", { pick });
  },
  /** Mark this moment as important, in the transcript. */
  meetingMark: () => {
    if (inApp) return call("meeting_mark");
    const s = useIsland.getState();
    s.set({ meeting: { ...s.meeting, marks: s.meeting.marks + 1 } });
  },
  /** Open the transcript of a recording, or of the one that runs. */
  meetingOpen: (id: string | null) => call("meeting_open", { id }),
  /** Transcribe what is missing, or a recording that never was. */
  meetingTranscribe: (id: string) => {
    const s = useIsland.getState();
    s.set({ savedMeetings: s.savedMeetings.map((m) => (m.id === id ? { ...m, transcript: "working" } : m)) });
    call("meeting_transcribe", { id });
  },
  meetingCopy: (text: string) => call("meeting_copy", { text }),
  meetingDelete: (id: string) => {
    const s = useIsland.getState();
    s.set({ savedMeetings: s.savedMeetings.filter((m) => m.id !== id) });
    call("meeting_delete", { id });
  },

  shelfAdd: (paths: string[]) => call("shelf_add", { paths }),
  shelfRemove: (path: string) => {
    const s = useIsland.getState();
    s.set({ shelf: s.shelf.filter((i) => i.path !== path) });
    call("shelf_remove", { path });
  },
  shelfClear: () => {
    useIsland.getState().set({ shelf: [] });
    call("shelf_clear");
  },
  shelfDrag: (paths: string[]) => call("shelf_drag", { paths }),
  openPath: (path: string) => call("open_path", { path }),
  revealPath: (path: string) => call("reveal_path", { path }),

  clipCopy: (id: number) => call("clipboard_copy", { id }),
  clipRemove: (id: number) => {
    const s = useIsland.getState();
    s.set({ clips: s.clips.filter((c) => c.id !== id) });
    call("clipboard_remove", { id });
  },
  clipClear: () => {
    useIsland.getState().set({ clips: [] });
    call("clipboard_clear");
  },

  notificationDismiss: (id: number) => {
    const s = useIsland.getState();
    s.set({ notifications: s.notifications.filter((n) => n.id !== id) });
    call("notification_dismiss", { id });
  },
  notificationsClear: () => {
    useIsland.getState().set({ notifications: [] });
    call("notifications_clear");
  },

  appLaunch: (id: string) => {
    // Get out of the way of the app that is starting.
    useIsland.getState().set({ open: false });
    call("app_launch", { id });
  },
  /** Like a taskbar click: start the app, bring its window to the front,
   *  or (with `toggle`) minimize it when it already is in front. */
  appActivate: (id: string, toggle = true) => {
    useIsland.getState().set({ open: false });
    if (inApp) invoke("app_activate", { id, toggle }).catch(() => call("app_launch", { id }));
  },
  appsRefresh: () => call("apps_refresh"),

  /* Storage cleanup (PLAN.md section 13). */
  storageScan: () => call("storage_scan"),
  /** Measure again if the last scan is older than `ms`. */
  storageRefresh: (ms = 2 * 60_000) => {
    const s = useIsland.getState().storage;
    if (!s || (!s.scanning && Date.now() - (s.scannedAt ?? 0) > ms)) commands.storageScan();
  },
  storageStop: () => call("storage_stop"),
  /** Look again at which apps are open (a browser just closed). */
  storageRecheck: () => call("storage_recheck"),
  /** Ask to clean: the undo pill counts down, then the clean starts. The
   *  countdown lives here, not in the pill, so closing the island does not
   *  lose it. */
  cleanRequest: (ids: string[], bytes: number, label: string, system = false) => {
    if (ids.length === 0) return;
    clearTimeout(pendingTimer);
    const id = ++pendingSeq;
    useIsland.getState().set({
      cleanPending: { id, ids, system, bytes, label, endsAt: Date.now() + UNDO_MS, remainingMs: UNDO_MS },
      cleanResult: null,
    });
    pendingTimer = setTimeout(() => commitClean(id), UNDO_MS);
  },
  cleanUndo: () => {
    clearTimeout(pendingTimer);
    useIsland.getState().set({ cleanPending: null });
  },
  /** Hold the countdown while the pointer or focus is on the pill. */
  cleanHold: (on: boolean) => {
    const s = useIsland.getState();
    const p = s.cleanPending;
    if (!p) return;
    if (on && p.endsAt !== null) {
      clearTimeout(pendingTimer);
      s.set({ cleanPending: { ...p, endsAt: null, remainingMs: Math.max(0, p.endsAt - Date.now()) } });
    } else if (!on && p.endsAt === null) {
      s.set({ cleanPending: { ...p, endsAt: Date.now() + p.remainingMs } });
      pendingTimer = setTimeout(() => commitClean(p.id), p.remainingMs);
    }
  },
  setCleanupChoice: (id: string, choice: Choice) => {
    const s = useIsland.getState();
    const cur = s.settings;
    const cleanup = { ...cur.cleanup, choices: { ...cur.cleanup.choices, [id]: choice } };
    s.set({ settings: { ...cur, cleanup } });
    call("set_settings", { patch: { cleanup: { choices: { [id]: choice } } } });
  },
  setCleanupWeekly: (weekly: boolean) => {
    const s = useIsland.getState();
    const cur = s.settings;
    s.set({ settings: { ...cur, cleanup: { ...cur.cleanup, weekly } } });
    call("set_settings", { patch: { cleanup: { weekly } } });
  },

  /* Mail (PLAN.md section 17). */
  /** Save the Google client; no ID goes back to the built-in one. Resolves to
   *  what is wrong with it, or null. */
  mailSetClient: async (id: string, secret: string): Promise<string | null> => {
    if (!inApp) return null;
    return invoke("mail_set_client", { id, secret }).then(
      () => null,
      (e) => String(e),
    );
  },
  /** Google's page opens in the browser: for a new account, or for `email`. */
  mailSignIn: (email?: string) => call("mail_sign_in", { email }),
  mailSignInCancel: () => call("mail_sign_in_cancel"),
  mailAccountSet: (email: string, patch: Partial<Omit<MailAccount, "email">>) => {
    const s = useIsland.getState();
    const { mail } = s.settings;
    const accounts = mail.accounts.map((a) => (a.email === email ? { ...a, ...patch } : a));
    s.set({ settings: { ...s.settings, mail: { ...mail, accounts } } });
    call("mail_account_set", { email, ...patch });
  },
  /** Resolves to "ok", "revoke" (removed here, but Google was not told) or
   *  "failed". */
  mailRemove: async (email: string): Promise<"ok" | "revoke" | "failed"> => {
    if (!inApp) return "ok";
    return invoke<boolean>("mail_remove", { email }).then(
      (told) => (told ? "ok" : "revoke"),
      () => "failed",
    );
  },
  mailQuiet: (patch: Partial<QuietHours>) => {
    const s = useIsland.getState();
    const { mail } = s.settings;
    s.set({ settings: { ...s.settings, mail: { ...mail, quiet: { ...mail.quiet, ...patch } } } });
    call("set_settings", { patch: { mail: { quiet: patch } } });
  },
  mailCheck: () => call("mail_check"),
  /** Open the large window, at this place. */
  desk: (at: DeskPlace) => {
    useIsland.getState().set({ open: false });
    call("desk_open", { at });
  },
  /** Tick something off, take it off the list, or put it off. */
  dayMark: (id: string, what: "done" | "dropped" | "later" | "open", until?: number) => {
    const s = useIsland.getState();
    const items =
      what === "dropped" || what === "later"
        ? s.day.items.filter((i) => i.id !== id)
        : s.day.items.map((i) => (i.id === id ? { ...i, done: what === "done" } : i));
    s.set({ day: { ...s.day, items } });
    call("day_mark", { id, what, until });
  },

  /* Meetings from the calendar (PLAN.md section 19). */
  /** Open its call, in its app or the browser. */
  calendarJoin: (id: string) => {
    const s = useIsland.getState();
    s.set({ open: false, calendar: { ...s.calendar, soon: s.calendar.soon === id ? null : s.calendar.soon } });
    call("calendar_join", { id });
  },
  /** Do not remind of it any more. */
  calendarClose: (id: string) => {
    const s = useIsland.getState();
    s.set({ calendar: { ...s.calendar, soon: s.calendar.soon === id ? null : s.calendar.soon } });
    call("calendar_close", { id });
  },
  calendarCheck: () => call("calendar_check"),

  /** Open a mail in Gmail, in the browser. */
  mailOpen: (m: Pick<Mail, "account" | "id">) => {
    useIsland.getState().set({ open: false });
    call("mail_open", { email: m.account, id: m.id });
  },
  mailHelp: (page: "project" | "api" | "calendar-api" | "consent" | "publish" | "client" | "permissions") =>
    call("mail_help", { page }),

  /** Open app search. It takes the keyboard once it shows. */
  paletteOpen: () => {
    const s = useIsland.getState();
    if (s.palette) return;
    s.set({ palette: true, alert: null });
    // Catch apps installed since the list was read.
    if (Date.now() - appsReadAt > APPS_STALE) {
      appsReadAt = Date.now();
      commands.appsRefresh();
    }
  },
  /** Close app search. `restore` gives focus back to the app that had it;
   *  `collapse` closes the island too, not just the search. */
  paletteClose: (restore = true, collapse = false) => {
    const s = useIsland.getState();
    if (!s.palette) return;
    s.set(collapse ? { palette: false, open: false } : { palette: false });
    void commands.islandKeyboard(false, restore);
  },
  /** Start, pause or stop the timer from search. The island closes to the
   *  countdown pill. */
  paletteTimer: (run: () => void) => {
    run();
    commands.paletteClose(true, true);
  },
  /** Bring an app up from search: its window when it has one, else start
   *  it. `fresh` always starts a new copy. Focus goes to the app, not back. */
  paletteRun: (app: AppEntry, fresh: boolean, running: boolean) => {
    const s = useIsland.getState();
    const switched = running && !fresh;
    s.set({ palette: false, open: false, launch: { id: app.id, name: app.name, switched } });
    s.flash("launch", switched ? 1100 : 1800);
    if (!inApp) return;
    const done = () => void commands.islandKeyboard(false, false);
    (fresh
      ? invoke("app_launch", { id: app.id })
      : invoke("app_activate", { id: app.id, toggle: false })
    ).then(done, done);
  },
};

/** How long the undo pill waits before a clean starts. */
export const UNDO_MS = 5000;
let pendingTimer: ReturnType<typeof setTimeout> | undefined;
let pendingSeq = 0;

function commitClean(id: number) {
  const s = useIsland.getState();
  const p = s.cleanPending;
  if (!p || p.id !== id) return;
  // Show the bar at once; Rust's progress follows.
  s.set({
    cleanPending: null,
    cleanResult: null,
    cleaning: { active: true, label: "", freed: 0, total: p.bytes, done: 0, count: p.ids.length },
  });
  if (!inApp) return demoClean(p.bytes);
  call(p.system ? "storage_clean_system" : "storage_clean", { ids: p.ids });
}

/** In the browser preview, pretend to clean so the bar can be seen. */
function demoClean(total: number) {
  const labels = ["npm cache", "Chrome cache", "Temporary files", "Shader caches"];
  let freed = 0;
  const step = setInterval(() => {
    const s = useIsland.getState();
    freed = Math.min(total, freed + total / 24);
    const done = Math.min(labels.length, Math.floor((freed / total) * labels.length));
    if (freed >= total) {
      clearInterval(step);
      s.set({ cleaning: { active: false, label: "", freed, total, done, count: labels.length } });
      finished({ freed, skipped: [{ name: "Edge cache", reason: "Edge was open" }], auto: false, cancelled: false });
      return;
    }
    s.set({ cleaning: { active: true, label: labels[done] ?? "", freed, total, done, count: labels.length } });
  }, 160);
}

type CleanDone = {
  freed: number;
  skipped: { name: string; reason: string }[];
  auto: boolean;
  cancelled: boolean;
};

function finished(d: CleanDone) {
  const s = useIsland.getState();
  s.set({ cleanResult: { freed: d.freed, skipped: d.skipped, cancelled: d.cancelled, atMs: Date.now() } });
  // The list shows the result itself while it is open.
  const watching = s.open && s.panel === "cleanup";
  if (d.auto && d.freed === 0 && d.skipped.length === 0) return;
  if (!watching || d.auto) s.raise({ kind: "storage-freed", freed: d.freed, skipped: d.skipped }, 6000);
}

/** In the browser preview, only the clock runs. */
function demoMeeting(phase: Meeting["phase"]) {
  const s = useIsland.getState();
  const { meeting } = s;
  const length = meeting.phase === "recording" ? Date.now() - meeting.sinceMs : meeting.lengthMs;
  s.set({ meeting: { ...meeting, phase, sinceMs: Date.now() - length, lengthMs: phase === "off" ? 0 : length } });
}

/** When the app list was last read; Rust reads it once at startup. */
let appsReadAt = Date.now();
const APPS_STALE = 2 * 60_000;

/** Keep `running` up to date for these app ids while the returned function
 *  is not called. With `onChange`, report to it instead of the store. */
export function watchRunning(ids: string[], onChange?: (running: string[]) => void) {
  if (!inApp || ids.length === 0) return () => {};
  let live = true;
  let last = "";
  const check = () =>
    invoke<string[]>("apps_running", { ids })
      .then((running) => {
        if (!live) return;
        const key = running.join("|");
        if (onChange) {
          if (key !== last) onChange(running);
          last = key;
          return;
        }
        const s = useIsland.getState();
        if (key !== s.running.join("|")) s.set({ running });
      })
      .catch(() => {});
  check();
  const timer = setInterval(check, 1500);
  return () => {
    live = false;
    clearInterval(timer);
  };
}

const iconRequests = new Set<string>();

/** Fetch icons for these app ids once; they land in the store. */
export function loadAppIcons(ids: string[]) {
  loadIcons("app_icons", "ids", ids);
}

/** Icons of executables, by full path (top apps in Stats). */
export function loadExeIcons(paths: string[]) {
  loadIcons("exe_icons", "paths", paths);
}

function loadIcons(cmd: string, arg: string, keys: string[]) {
  if (!inApp) return;
  const have = useIsland.getState().appIcons;
  const want = keys.filter((k) => !have[k] && !iconRequests.has(k));
  if (want.length === 0) return;
  want.forEach((k) => iconRequests.add(k));
  invoke<Record<string, string>>(cmd, { [arg]: want })
    .then((found) => {
      const s = useIsland.getState();
      s.set({ appIcons: { ...s.appIcons, ...found } });
    })
    .catch(() => want.forEach((id) => iconRequests.delete(id)));
}

/* ---------- Stats: collected only while someone watches ---------- */

let statsWatchers = 0;

/** Turn the Rust stats collector on while the returned function is not
 *  called. */
export function watchStats() {
  if (statsWatchers++ === 0) call("set_stats", { on: true });
  return () => {
    if (--statsWatchers === 0) call("set_stats", { on: false });
  };
}

/* ---------- Peak level: too frequent for the store ---------- */

const peakListeners = new Set<(peak: number) => void>();

/** Subscribe to the live peak level. The Rust meter runs only while at least
 *  one subscriber exists. */
export function onPeak(fn: (peak: number) => void) {
  peakListeners.add(fn);
  if (peakListeners.size === 1) commands.setMeter(true);
  return () => {
    peakListeners.delete(fn);
    if (peakListeners.size === 0) commands.setMeter(false);
  };
}

const voiceListeners = new Set<(level: number) => void>();

/** A new reading, from Rust or the browser preview. */
export const heard = (level: number) => voiceListeners.forEach((fn) => fn(level));

/** Subscribe to the microphone's level, which comes only while listening. */
export function onVoice(fn: (level: number) => void) {
  voiceListeners.add(fn);
  return () => {
    voiceListeners.delete(fn);
  };
}

export type Levels = [you: number, others: number];
const levelListeners = new Set<(levels: Levels) => void>();

/** New readings of both sides of a call, 0 to 1. */
export const measured = (levels: Levels) => levelListeners.forEach((fn) => fn(levels));

/** Subscribe to them. They come only while a call is recorded. */
export function onLevels(fn: (levels: Levels) => void) {
  levelListeners.add(fn);
  return () => {
    levelListeners.delete(fn);
  };
}

/* ---------- State events (also kept in the Rust snapshot) ---------- */

const BATTERY_LOW = [20, 10];

/** The latest artwork from `media://art`. */
let mediaArt: string | null = null;

type Handlers = Record<string, (payload: unknown, initial: boolean) => void>;

const store = () => useIsland.getState();

const handlers: Handlers = {
  // The artwork comes on its own, only when it changes (it is a large data
  // URL); the state comes whenever the player reports.
  "media://state": (p) => store().set({ media: { ...(p as Omit<Media, "art">), art: mediaArt } }),
  "media://art": (p) => {
    mediaArt = (p as string | null) ?? null;
    const s = store();
    if (s.media && s.media.art !== mediaArt) s.set({ media: { ...s.media, art: mediaArt } });
  },

  "audio://volume": (p, initial) => {
    const s = store();
    const next = p as Volume;
    const prev = s.volume;
    s.set({ volume: next });
    if (!initial && prev && (prev.level !== next.level || prev.muted !== next.muted)) {
      s.flash("volume", 1500);
    }
  },

  "brightness://level": (p, initial) => {
    const s = store();
    const prev = s.brightness;
    s.set({ brightness: p as number });
    if (!initial && prev !== null && prev !== p) s.flash("brightness", 1500);
  },

  "power://status": (p, initial) => {
    const s = store();
    const next = p as Power;
    const prev = s.power;
    s.set({ power: next });
    if (initial || !prev || !next.hasBattery) return;
    if (prev.charging !== next.charging) {
      s.flash(next.charging ? "charging" : "unplugged", next.charging ? 3000 : 2400);
    }
    const crossed = BATTERY_LOW.some((t) => prev.percent > t && next.percent <= t);
    if (crossed && !next.charging) s.raise({ kind: "battery-low" });
  },

  "keys://caps": (p, initial) => {
    const s = store();
    s.set({ caps: p as boolean });
    if (!initial) s.flash("caps", 1200);
  },

  "privacy://state": (p, initial) => {
    const s = store();
    const next = p as Privacy;
    const prev = s.privacy;
    s.set({ privacy: next });
    const started =
      next.mic.some((a) => !prev.mic.includes(a)) ||
      next.camera.some((a) => !prev.camera.includes(a));
    if (!initial && started) s.flash("privacy", 2400);
  },

  "settings://state": (p) => store().set({ settings: p as Settings }),
  "shelf://items": (p) => store().set({ shelf: p as ShelfItem[] }),
  "clipboard://items": (p) => store().set({ clips: p as Clip[] }),
  "downloads://state": (p) => store().set({ downloads: p as Download[] }),
  "devices://list": (p) => store().set({ devices: p as Device[] }),
  "notifications://access": (p) => store().set({ notificationAccess: p as string }),
  "notifications://list": (p, initial) => {
    const list = (p as Notice[]).map((n) => ({ ...n, title: n.title.trim(), body: n.body.trim() }));
    const s = store();
    // What was there at launch counts as seen; only new ones get the dot.
    if (initial && s.notificationsSeenMs === 0) {
      const newest = list[0]?.atMs ?? Date.now();
      s.set({
        notifications: list,
        notificationsSeenMs: newest,
        notices: { ...s.notices, readMs: newest },
      });
    } else s.set({ notifications: list });
  },
  "apps://list": (p) => store().set({ apps: p as AppEntry[] }),
  "palette://hotkey-status": (p) => store().set({ hotkey: p as { key: string; ok: boolean } }),
  "dictation://hotkey-status": (p) => store().set({ dictationHotkey: p as { key: string; ok: boolean } }),
  "dictation://edit-hotkey-status": (p) => store().set({ editHotkey: p as { key: string; ok: boolean } }),
  "dictation://writer": (p) => store().set({ writerInstalled: p as boolean }),
  "dictation://snippets": (p) => store().set({ snippets: p as Snippet[] }),
  "dictation://installed": (p) => store().set({ speech: p as SpeechFiles }),
  "dictation://recent": (p) => store().set({ recent: p as Recent[] }),
  "dictation://learn": (p) => store().set({ wordOffer: p as WordOffer | null }),
  "dictation://words": (p) => store().set({ remembered: p as Remembered[] }),
  "meeting://mark-hotkey-status": (p) => store().set({ markHotkey: p as { key: string; ok: boolean } }),
  "meeting://state": (p) => store().set({ meeting: p as Meeting }),
  "meeting://saved": (p) => store().set({ savedMeetings: p as SavedMeeting[] }),
  "meeting://call": (p) => store().set({ noticedCall: p as NoticedCall | null }),
  "day://state": (p) => store().set({ day: p as Day }),
  "calendar://state": (p) => store().set({ calendar: p as Calendar }),
  "dictation://state": (p) => store().set({ dictation: p as Dictation }),
  "stats://snapshot": (p) => store().set({ stats: p as Stats }),
  "glass://wallpaper": (p) => store().set({ wallpaper: p as Wallpaper }),
  "glass://frame": (p) => store().set({ screenFrame: p as ScreenFrame }),
  "storage://state": (p) => store().set({ storage: p as Storage }),
  "mail://state": (p) => store().set({ mail: p as MailState }),
  "mail://outbox": (p, initial) => {
    const next = p as Outgoing[];
    const before = store().outgoing;
    store().set({ outgoing: next });
    // Said in the island too: the window may be closed by now.
    const failed = next.find((o) => o.state === "failed" && before.find((b) => b.id === o.id)?.state === "sending");
    if (!initial && failed && !isDesk) {
      store().raise({ kind: "mail-failed", to: failed.to[0] ?? "", reason: failed.reason ?? "" }, 10_000);
    }
  },
  "storage://progress": (p) => store().set({ cleaning: p as CleanProgress }),
  "system://fullscreen": (p) => store().set({ fullscreen: p as boolean }),
  "system://away": (p) => store().set({ away: p as boolean }),
};

/* ---------- One-off events (not replayed on load) ---------- */

type Done = { name: string; path: string; bytes: number };
type DeviceChange = { id: string; name: string; connected: boolean };

const events: Record<string, (payload: never) => void> = {
  "island://hover": (on: boolean) => store().set({ hover: on }),
  "island://dragging": (on: boolean) => store().set({ moving: on }),

  // The search shortcut: Rust has already given the island the keyboard.
  "palette://hotkey": () => {
    // Pressed in the moment before Rust let go of it for recording.
    if (store().recordingHotkey) return commands.recordHotkey(null);
    if (store().palette) commands.paletteClose(true, true);
    else commands.paletteOpen();
  },

  // Opened from the tray or a second launch.
  "island://settings": () => store().set({ open: true, panel: "settings", alert: null }),

  "shelf://drag": (on: boolean) => {
    const s = store();
    if (on && !s.dragOver) s.set({ dragOver: true, open: true, panel: "tabs", tab: "shelf", alert: null });
    if (!on && s.dragOver) s.set({ dragOver: false });
  },

  "downloads://done": (d: Done) =>
    store().raise({ kind: "download-done", name: d.name, path: d.path, bytes: d.bytes }, 6000),

  "devices://change": (d: DeviceChange) =>
    store().raise(
      { kind: "device", deviceId: d.id, name: d.name, connected: d.connected },
      d.connected ? 4000 : 2400,
    ),

  "storage://low": (d: { percent: number; free: number }) => {
    if (store().settings.modules.storage) store().raise({ kind: "storage-low", percent: d.percent, free: d.free }, 8000);
  },
  "storage://done": (d: CleanDone) => finished(d),

  "meeting://done": (d: MeetingDone) => store().raise({ kind: "meeting", ...d }, 8000),
  // Mostly friends in Discord: a short question is enough.
  "meeting://ask": (c: NoticedCall) => store().raise({ kind: "call", ...c }, (c.site ?? c.name) === "Discord" ? 5000 : 15_000),
  "meeting://quiet": (on: boolean) => {
    const s = store();
    if (on) s.raise({ kind: "call-quiet" }, 60_000);
    else if (s.alert?.kind === "call-quiet") s.dismissAlert();
  },
  "meeting://begun": (c: NoticedCall) => store().raise({ kind: "call-begun", name: c.site ?? c.name }, 6000),
  "meeting://notes": (n: { id: string; title: string; app: string | null; yours: number }) =>
    store().raise({ kind: "notes", call: n.id, title: n.title || (n.app ?? "Call"), yours: n.yours }, 10_000),
  "calendar://remind": (r: { now: boolean; event: CalendarEvent; more: number }) =>
    store().raise({ kind: "event", ...r }, r.now ? 30_000 : 15_000),
  "day://ready": (d: { today: number; all: number }) => store().raise({ kind: "day", ...d }, 10_000),

  // Mail that comes while a mail alert is up joins it.
  "mail://new": (mails: Mail[]) => {
    const s = store();
    if (!s.settings.modules.mail) return;
    const before = s.alert?.kind === "mail" ? s.alert.mails : [];
    s.raise({ kind: "mail", mails: [...before, ...mails] }, 6000);
  },

  "notifications://new": (n: Notice) =>
    store().raise(
      {
        kind: "notification",
        app: n.app,
        appId: n.appId,
        title: n.title.trim(),
        body: n.body.trim(),
        icon: n.icon,
      },
      5000,
    ),
};

/** This page is the large window, not the island. */
export const isDesk = inApp ? getCurrentWindow().label === "desk" : new URLSearchParams(location.search).has("desk");

/** What the large window shows. It raises no alerts: the island does. */
const DESK = ["settings://state", "mail://state", "mail://outbox", "day://state", "calendar://state", "glass://wallpaper", "meeting://state", "meeting://saved", "dictation://installed", "dictation://writer"];

let connected: Promise<void> | null = null;

/** Attach the listeners and replay the snapshot. Once: React's StrictMode
 *  runs the effect that calls this twice in development, and a second set
 *  of listeners would run every toggle twice (Ctrl+K would open app search
 *  and close it again at once). */
export function connect() {
  connected ??= attach();
  return connected;
}

async function attach() {
  if (!inApp) return;
  const wanted = Object.entries(handlers).filter(([event]) => !isDesk || DESK.includes(event));
  await Promise.all([
    ...wanted.map(([event, fn]) => listen(event, (e) => fn(e.payload, false))),
    ...Object.entries(isDesk ? {} : events).map(([event, fn]) => listen(event, (e) => fn(e.payload as never))),
    listen<number>("audio://peak", (e) => peakListeners.forEach((fn) => fn(e.payload))),
    listen<number>("dictation://level", (e) => heard(e.payload)),
    listen<Levels>("meeting://levels", (e) => measured(e.payload)),
  ]);
  // Anything sent before the listeners were attached.
  const snapshot = await invoke<Record<string, unknown>>("snapshot");
  for (const [event, fn] of wanted) {
    if (event in snapshot) fn(snapshot[event], true);
  }
}

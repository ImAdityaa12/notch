import { create } from "zustand";

export type Media = {
  hasSession: boolean;
  app: string;
  title: string;
  artist: string;
  album: string;
  playing: boolean;
  positionMs: number;
  durationMs: number;
  updatedAtMs: number;
  art: string | null;
  canPrev: boolean;
  canNext: boolean;
  canSeek: boolean;
};

export type Power = {
  hasBattery: boolean;
  percent: number;
  charging: boolean;
  secondsLeft: number | null;
  saver: boolean;
};

export type Volume = { level: number; muted: boolean };

export type ShelfItem = { path: string; name: string; dir: boolean; size: number; ext: string };

export type Clip = {
  id: number;
  kind: "text" | "image";
  text: string | null;
  thumb: string | null;
  width: number;
  height: number;
  atMs: number;
};

export type Download = { id: string; name: string; bytes: number; speed: number };
export type Device = { id: string; name: string; battery: number | null };
export type Privacy = { mic: string[]; camera: string[] };

/** A notification still in the Windows notification center. */
export type Notice = {
  id: number;
  app: string;
  /** The sending app's AppUserModelID, when Windows gives one. */
  appId?: string | null;
  title: string;
  body: string;
  atMs: number;
  /** PNG data URL of the app's logo, when Windows has one. */
  icon: string | null;
};

export type Gpu = { name: string; usage: number; temp: number | null; memUsed: number; memTotal: number };
export type Proc = { name: string; path: string | null; count: number; cpu: number; ram: number; gpu: number };
/** The desktop picture of the island's monitor. */
export type Wallpaper = {
  /** A small copy of the picture (at most 768 px on its longest side). */
  src: string | null;
  /** The original picture's pixel size. */
  w: number;
  h: number;
  fit: "cover" | "contain" | "stretch" | "center" | "tile";
  color: string;
};

/** Where the island's window sits on its monitor, and the monitor's size,
 *  in CSS px. */
export type ScreenFrame = { x: number; y: number; w: number; h: number };

export type Stats = {
  cpu: number;
  cpuMhz: number | null;
  cpuTemp: number | null;
  cores: number;
  ramUsed: number;
  ramTotal: number;
  gpus: Gpu[];
  diskActive: number;
  disks: { name: string; used: number; total: number }[];
  netDown: number;
  netUp: number;
  top: Proc[];
};

/** One line in the cleanup list (PLAN.md section 13). */
export type StorageItem = {
  id: string;
  name: string;
  group: "dev" | "docker" | "temp" | "gpu" | "browser" | "editor" | "system" | "project";
  tier: "safe" | "ask" | "never";
  /** Null when it cannot be measured right now (Docker not running). */
  size: number | null;
  path: string | null;
  /** How many folders it covers. */
  count: number;
  note: string | null;
  /** Why it cannot be cleaned right now. */
  blocked: string | null;
  warn: string | null;
  admin: boolean;
  /** Only from its own button, never in Free all. */
  manual: boolean;
  ageDays: number | null;
  /** What the tool's own clean keeps because it is still in use (pnpm keeps
   *  the packages projects use). Not part of `size`. */
  kept?: number | null;
};

/** A folder no rule names that grew fast. Reported, never deleted. */
export type Growth = { path: string; size: number; grew: number; days: number };

export type Storage = {
  scanning: boolean;
  scannedAt: number | null;
  items: StorageItem[];
  growth: Growth[];
  /** Free and total bytes on the system drive. */
  free: number;
  total: number;
};

export type CleanProgress = {
  active: boolean;
  label: string;
  freed: number;
  total: number;
  done: number;
  count: number;
};

/** A clean waiting out its undo pill. */
export type CleanPending = {
  id: number;
  ids: string[];
  system: boolean;
  bytes: number;
  label: string;
  /** Set while counting down; null while held (hovered). */
  endsAt: number | null;
  remainingMs: number;
};

export type CleanResult = { freed: number; skipped: { name: string; reason: string }[]; cancelled: boolean; atMs: number };

export type Choice = "always" | "ask" | "never";

/** A mail in the inbox list. Sender and subject come from strangers: plain
 *  text only, never HTML. */
export type Mail = {
  /** The account's address, as in settings. */
  account: string;
  id: string;
  /** The conversation it is in. */
  thread: string;
  from: string;
  address: string;
  /** The first people it went to, for the Sent folder. */
  to: string;
  subject: string;
  /** The first words of the text. */
  snippet: string;
  atMs: number;
  unread: boolean;
  starred: boolean;
  /** Very likely has files with it. */
  files: boolean;
};

/** A mail on its way out (PLAN.md section 17e). */
export type Outgoing = {
  id: number;
  account: string;
  to: string[];
  subject: string;
  /** "waiting": can still be taken back, until `endsMs`. */
  state: "waiting" | "sending" | "sent" | "failed";
  endsMs: number;
  reason: string | null;
};

/** Something to do, from a mail or a call (PLAN.md section 18). */
export type DayItem = {
  id: string;
  source: "mail" | "star" | "call";
  kind: "reply" | "do" | "pay" | "attend";
  title: string;
  /** Until when, in the words it was said. */
  due: string;
  /** The day those words mean, "2026-12-31", and the minute of it. */
  day: string | null;
  minute: number | null;
  from: string;
  atMs: number;
  /** Empty for a call. */
  account: string;
  thread: string;
  mail: string;
  subject: string;
  /** The recording, and the second in it. Empty for a mail. */
  call: string;
  second: number;
  done: boolean;
};
export type Day = {
  /** Mails are read for it. */
  on: boolean;
  /** How many are not read yet. */
  left: number;
  /** "model": the text model is not on this PC. Else why mail cannot be read. */
  trouble: string | null;
  items: DayItem[];
};

/** An appointment (PLAN.md section 19). Its words can come from a stranger. */
export type CalendarEvent = {
  id: string;
  account: string;
  title: string;
  startMs: number;
  endMs: number;
  place: string;
  /** Where its call is: "Google Meet". Null: it has none to join. */
  call: string | null;
  /** How many are invited, with the person. */
  people: number;
  /** An invitation the person has not answered. */
  open: boolean;
};
export type Calendar = {
  /** By account. "signin": this permission is missing. */
  status: Record<string, MailStatus>;
  /** Today's and tomorrow's that are not over, the first one first. */
  events: CalendarEvent[];
  /** The one that begins soon, or just did. */
  soon: string | null;
};

/** How an account is doing. "signin", "client" and "blocked" wait for the
 *  person; the rest are tried again by themselves. */
export type MailStatus = "loading" | "ok" | "offline" | "signin" | "client" | "api" | "blocked" | "busy";

export type MailState = {
  status: Record<string, MailStatus>;
  /** Every account's latest inbox mails, newest first. */
  mails: Mail[];
  /** The secret of the user's own client is saved. It stays in Rust. */
  hasSecret: boolean;
  /** This development build has a Google client of its own, from `.env`. */
  builtIn: boolean;
  /** `email` is the account it is for, null when adding one. */
  signIn: { waiting: boolean; email: string | null; error: string | null };
};

export const MAIL_COLORS = ["sky", "amber", "violet", "teal", "rose", "lime"] as const;
export type MailColor = (typeof MAIL_COLORS)[number];
export type MailAnnounce = "all" | "primary" | "important" | "none";
export type MailAccount = { email: string; name: string; color: MailColor; announce: MailAnnounce };
/** Local "HH:MM"; may run past midnight. */
export type QuietHours = { on: boolean; from: string; to: string };

/** What dictation shows (PLAN.md section 14e). The words are here only while
 *  they wait to be copied ("kept") or looked at ("edited"). */
export type Dictation = {
  phase: "off" | "starting" | "listening" | "working" | "done" | "silent" | "kept" | "edited" | "failed";
  text: string | null;
  /** The shortcut for changing the selected text, not the one for dictating. */
  edit: boolean;
  /** What was asked for, once it is known. */
  request: string | null;
  reason: string | null;
  /** The microphone nothing was heard from. */
  device: string | null;
  /** Failed, with the recording still there to try again. */
  retry: boolean;
};

/** "Remember this word?", after a correction. `common`: what was heard is a
 *  normal word too. */
export type WordOffer = { heard: string; word: string; common: boolean };
/** A word dictation remembers, and what the speech model writes for it. */
export type Remembered = { word: string; soundsLike: string[] };
/** Something said a while ago. In memory only. */
export type Recent = { id: number; text: string; atMs: number };
/** What the Dictation tab shows. */
export type DictationView = "recent" | "words" | "meetings";

/** One side of a recorded call. */
export type MeetingSide = {
  /** The microphone, or the app. Null: all PC sound. */
  name: string | null;
  /** Why there is no sound from it now. */
  trouble: string | null;
  /** There has been sound, at least once. */
  heard: boolean;
};
/** A call being recorded (PLAN.md section 16). */
export type Meeting = {
  phase: "off" | "recording" | "paused";
  /** While recording: when it would have begun without the pauses. */
  sinceMs: number;
  /** While paused: how long it is. */
  lengthMs: number;
  you: MeetingSide;
  others: MeetingSide;
  /** The app picked for "Others": its process, 0 for all PC sound, or null for
   *  the call Notch finds. */
  pick: number | null;
  /** The app being recorded. */
  app: number | null;
  /** How far the transcript is. Null: only the sound is recorded. `trouble`:
   *  why it waits, "later" for after the call. */
  transcript: { upToMs: number; trouble: string | null } | null;
  /** How many moments were marked. */
  marks: number;
  /** It ends by itself, with the call in this app. */
  call: string | null;
};
/** A call Notch noticed. `site`: what it is on, when the app is a browser. */
export type NoticedCall = { pid: number; name: string; site: string | null };
/** What came out of a call. `at` is in seconds. */
export type DigestItem = {
  at: number;
  kind: "task" | "decision" | "question";
  text: string;
  /** "You", a name, "Others" or empty. */
  who: string;
  due: string;
};
export type Digest = { title: string; summary: string; items: DigestItem[] };
/** An app "Others" can be. `call`: it has the microphone open. */
export type CallApp = { pid: number; name: string; call: boolean };
/** A recording on this PC. */
export type SavedMeeting = {
  id: string;
  path: string;
  app: string | null;
  /** What it was in the calendar. */
  event: string | null;
  atMs: number;
  lengthMs: number;
  /** "none": never asked for. "left": some of it is missing. "empty": no words
   *  were found. */
  transcript: "none" | "working" | "left" | "empty" | "done";
  /** How much is not transcribed. */
  leftMs: number;
  /** The sound is still there. */
  sound: boolean;
  /** The notes are being written. */
  writing: boolean;
  digest: Digest | null;
};
/** How a recording ended. "over": with its call. "quiet": nobody spoke any
 *  more. */
export type MeetingDone = {
  end: "stopped" | "over" | "quiet" | "limit" | "disk" | "folder";
  path: string | null;
  lengthMs: number;
  you: boolean;
  others: boolean;
  app: string | null;
  /** A transcript is being made of it. */
  transcript: boolean;
};
/** The speech engine and the models (by file name) that are on this PC. */
export type SpeechFiles = { engine: boolean; models: string[] };
export type Microphone = { id: string; name: string };
/** Say its name alone, and its text is pasted. */
export type Snippet = { name: string; text: string };
export type ToneName = "casual" | "neutral" | "formal";
/** An open app, by its program: "slack.exe". */
export type AppProgram = { exe: string; name: string };

/** An app from the Start menu's All apps list. */
export type AppEntry = { id: string; name: string };

export type Modules = {
  media: boolean;
  timer: boolean;
  shelf: boolean;
  clipboard: boolean;
  downloads: boolean;
  notifications: boolean;
  devices: boolean;
  privacy: boolean;
  storage: boolean;
  mail: boolean;
  /** Off until the user turns it on: it uses the microphone. */
  dictation: boolean;
};

export type Theme = "classic" | "glass";

export const THEMES: { id: Theme; label: string }[] = [
  { id: "classic", label: "Classic" },
  { id: "glass", label: "Glass" },
];

export type IdleText = "time" | "text" | "none";

export type Settings = {
  openOn: "hover" | "click";
  idleAnimation: boolean;
  /** What the idle pill says: the time, the user's own words, or nothing. */
  idleText: IdleText;
  idleCustom: string;
  /** Glass is lit by the wallpaper; classic is the solid black island. */
  theme: Theme;
  autostart: boolean;
  modules: Modules;
  /** App ids on the home panel. Null until the user picks: then defaults. */
  pinnedApps: string[] | null;
  /** The shortcut that opens app search from anywhere ("Ctrl+K"); empty is
   *  off. */
  paletteHotkey: string;
  /** Where the user dragged the island; null is the top center. */
  position: { monitor: string; x: number; y: number } | null;
  /** Storage cleanup: each rule's choice (absent: its tier) and the weekly
   *  clean. */
  cleanup: { choices: Record<string, Choice>; weekly: boolean; lastAuto?: number | null };
  /** Gmail accounts and the user's own Google client ID. */
  mail: {
    clientId: string;
    accounts: MailAccount[];
    quiet: QuietHours;
    /** The text model on this PC reads new mails for the plan of the day. */
    plan: boolean;
    /** Load the pictures a mail has on the internet. */
    pictures: boolean;
  };
  /** `remind`: how many minutes ahead. It is said again when it begins. */
  calendar: { on: boolean; remind: number; sound: boolean };
  dictation: DictationSettings;
  /** `told`: the person has read that everyone in a call has to agree.
   *  `keepSound`: also once it is transcribed. `auto`: what to do when a call
   *  begins; "on" still asks when it may be no meeting. `never`: apps whose
   *  calls are left alone. */
  meeting: {
    told: boolean;
    keepSound: boolean;
    markHotkey: string;
    auto: "ask" | "on" | "off";
    never: string[];
    summary: boolean;
  };
};

/** The shortcuts are held while talking; empty is off. */
export type DictationSettings = {
  hotkey: string;
  /** A Windows device id. Null: the default one. */
  microphone: string | null;
  /** The speech model's file name. */
  model: string;
  /** "en", "hi" or "auto". */
  language: string;
  learn: boolean;
  cleanup: boolean;
  snippets: boolean;
  editHotkey: string;
  /** By program. Asking for "neutral" takes an app out. */
  tones: Record<string, { name: string; tone: ToneName }>;
};

export const defaultSettings: Settings = {
  openOn: "hover",
  idleAnimation: true,
  idleText: "time",
  idleCustom: "",
  theme: "glass",
  autostart: false,
  modules: {
    media: true,
    timer: true,
    shelf: true,
    clipboard: true,
    downloads: true,
    notifications: true,
    devices: true,
    privacy: true,
    storage: true,
    mail: true,
    dictation: false,
  },
  pinnedApps: null,
  paletteHotkey: "Ctrl+K",
  position: null,
  cleanup: { choices: {}, weekly: false },
  mail: { clientId: "", accounts: [], quiet: { on: false, from: "22:00", to: "07:00" }, plan: false, pictures: true },
  calendar: { on: true, remind: 10, sound: true },
  dictation: {
    hotkey: "Ctrl+Shift+Space",
    microphone: null,
    model: "ggml-hindi2hinglish-apex-q5_0.bin",
    language: "en",
    learn: false,
    cleanup: true,
    snippets: true,
    editHotkey: "Alt+Win",
    tones: {},
  },
  meeting: { told: false, keepSound: false, markHotkey: "Ctrl+Alt+M", auto: "ask", never: [], summary: true },
};

/** The shortcuts Settings can change. */
export type HotkeyName = "palette" | "dictation" | "edit" | "mark";

/** Short-lived views that replace the island's content for a moment. */
export type TransientKind =
  | "volume"
  | "brightness"
  | "charging"
  | "unplugged"
  | "caps"
  | "privacy"
  | "launch";

/** An app just started or brought to the front from app search. */
export type Launch = { id: string; name: string; switched: boolean };

/** Alerts carry what they need to show, since the thing they describe may
 *  be gone by the time they render (a notification, a finished download). */
export type Alert =
  | { kind: "battery-low"; id: number }
  | { kind: "timer-done"; id: number }
  | { kind: "notification"; id: number; app: string; appId?: string | null; title: string; body: string; icon: string | null }
  | { kind: "download-done"; id: number; name: string; path: string; bytes: number }
  | { kind: "device"; id: number; deviceId: string; name: string; connected: boolean }
  | { kind: "storage-low"; id: number; percent: number; free: number }
  | { kind: "storage-freed"; id: number; freed: number; skipped: { name: string; reason: string }[] }
  | { kind: "mail"; id: number; mails: Mail[] }
  | { kind: "mail-failed"; id: number; to: string; reason: string }
  | { kind: "day"; id: number; today: number; all: number }
  | { kind: "event"; id: number; now: boolean; event: CalendarEvent; more: number }
  | ({ kind: "call"; id: number } & NoticedCall)
  | { kind: "call-begun"; id: number; name: string }
  | { kind: "call-quiet"; id: number }
  | { kind: "notes"; id: number; call: string; title: string; yours: number }
  | ({ kind: "meeting"; id: number } & MeetingDone);

type AlertInput = Alert extends infer A ? (A extends Alert ? Omit<A, "id"> : never) : never;

export type Tab = "home" | "today" | "notifications" | "stats" | "mail" | "shelf" | "clipboard" | "dictation" | "system";

export type Timer = {
  durationMs: number;
  /** Set while running. */
  endsAt: number | null;
  /** Kept while paused. */
  remainingMs: number;
};

type State = {
  media: Media | null;
  power: Power | null;
  volume: Volume | null;
  /** 0 to 1, or null when the display has no brightness control. */
  brightness: number | null;
  caps: boolean;
  privacy: Privacy;
  shelf: ShelfItem[];
  clips: Clip[];
  downloads: Download[];
  devices: Device[];
  /** "allowed", "denied", "unavailable" (no package identity) or null. */
  notificationAccess: string | null;
  notifications: Notice[];
  /** Newest notification time the user has seen in the panel. */
  notificationsSeenMs: number;
  /** Read state in the panel, for this session: everything up to readMs is
   *  read, plus `read`, minus `unread`. Archived ones are hidden from the
   *  inbox but stay in the Windows notification center. */
  notices: { readMs: number; read: number[]; unread: number[]; archived: number[] };
  apps: AppEntry[];
  /** Quick app ids that have a window open, checked while the dock shows. */
  running: string[];
  /** Icons by app id or executable path. */
  appIcons: Record<string, string>;
  /** Live only while the Stats tab is open. */
  stats: Stats | null;
  /** What the glass island is lit by. */
  wallpaper: Wallpaper | null;
  screenFrame: ScreenFrame | null;
  settings: Settings;
  /** The search shortcut, and whether Windows let Notch have it. */
  hotkey: { key: string; ok: boolean } | null;
  /** The same for hold to talk. */
  dictationHotkey: { key: string; ok: boolean } | null;
  /** And for hold to edit. */
  editHotkey: { key: string; ok: boolean } | null;
  /** Known only while a call is recorded. */
  markHotkey: { key: string; ok: boolean } | null;
  dictation: Dictation;
  /** Null until Rust has looked. */
  speech: SpeechFiles | null;
  /** The text model and its engine are on this PC. */
  writerInstalled: boolean;
  snippets: Snippet[];
  wordOffer: WordOffer | null;
  remembered: Remembered[];
  recent: Recent[];
  dictationView: DictationView;
  meeting: Meeting;
  savedMeetings: SavedMeeting[];
  /** The call the person is in, while it could be recorded. */
  noticedCall: NoticedCall | null;
  /** The Meetings view shows what to know before the first recording. */
  meetingAsk: boolean;
  /** The last storage scan. */
  storage: Storage | null;
  /** Null until Rust reports, or with no account. */
  mail: MailState | null;
  mailView: "all" | "unread";
  outgoing: Outgoing[];
  day: Day;
  calendar: Calendar;
  /** The clean that is running, or the last one. */
  cleaning: CleanProgress | null;
  cleanPending: CleanPending | null;
  /** How the last clean from the list went, shown under it. */
  cleanResult: CleanResult | null;

  hover: boolean;
  open: boolean;
  /** What the open panel shows: the tabs, settings, the cleanup list, the
   *  mail accounts, or what dictation does with your words. */
  panel: "tabs" | "settings" | "cleanup" | "mail" | "dictation";
  /** App search is up. It has the keyboard while it is. */
  palette: boolean;
  launch: Launch | null;
  /** Settings is waiting for a new shortcut, this one. */
  recordingHotkey: HotkeyName | null;
  /** Files are being dragged over the island. */
  dragOver: boolean;
  /** A file dialog opened from the island is up, or a text field in it is
   *  in use: stay open with the cursor elsewhere. */
  picking: boolean;
  /** The island itself is being moved. */
  moving: boolean;
  fullscreen: boolean;
  away: boolean;
  transient: { kind: TransientKind; id: number } | null;
  alert: Alert | null;
  timer: Timer;
  tab: Tab;
  /** Opened to show this tab (a mail alert), so music does not switch to
   *  home. Until the island closes. */
  tabAsked: boolean;
};

type Actions = {
  set: (patch: Partial<State>) => void;
  flash: (kind: TransientKind, ms: number) => void;
  raise: (alert: AlertInput, ms?: number) => void;
  dismissAlert: () => void;
  timerStart: () => void;
  timerPause: () => void;
  timerReset: () => void;
  /** Start a new timer now, in place of any other. */
  timerRun: (ms: number) => void;
};

let seq = 0;

/** Alerts about what can be looked up later just as well. */
const LISTED = new Set<Alert["kind"]>(["notification", "mail", "day", "notes", "download-done", "device", "storage-low", "storage-freed"]);

export const useIsland = create<State & Actions>()((set, get) => ({
  media: null,
  power: null,
  volume: null,
  brightness: null,
  caps: false,
  privacy: { mic: [], camera: [] },
  shelf: [],
  clips: [],
  downloads: [],
  devices: [],
  notificationAccess: null,
  notifications: [],
  notificationsSeenMs: 0,
  notices: { readMs: 0, read: [], unread: [], archived: [] },
  apps: [],
  running: [],
  appIcons: {},
  stats: null,
  wallpaper: null,
  screenFrame: null,
  settings: defaultSettings,
  hotkey: null,
  dictationHotkey: null,
  editHotkey: null,
  markHotkey: null,
  dictation: { phase: "off", text: null, edit: false, request: null, reason: null, device: null, retry: false },
  speech: null,
  writerInstalled: false,
  snippets: [],
  wordOffer: null,
  remembered: [],
  recent: [],
  dictationView: "recent",
  meeting: {
    phase: "off",
    sinceMs: 0,
    lengthMs: 0,
    you: { name: null, trouble: null, heard: false },
    others: { name: null, trouble: null, heard: false },
    pick: null,
    app: null,
    transcript: null,
    marks: 0,
    call: null,
  },
  savedMeetings: [],
  noticedCall: null,
  meetingAsk: false,
  storage: null,
  mail: null,
  mailView: "all",
  outgoing: [],
  day: { on: false, left: 0, trouble: null, items: [] },
  calendar: { status: {}, events: [], soon: null },
  cleaning: null,
  cleanPending: null,
  cleanResult: null,

  hover: false,
  open: false,
  panel: "tabs",
  palette: false,
  launch: null,
  recordingHotkey: null,
  dragOver: false,
  picking: false,
  moving: false,
  fullscreen: false,
  away: false,
  transient: null,
  alert: null,
  timer: { durationMs: 25 * 60_000, endsAt: null, remainingMs: 25 * 60_000 },
  tab: "home",
  tabAsked: false,

  set: (patch) => set(patch),

  flash: (kind, ms) => {
    const id = ++seq;
    set({ transient: { kind, id } });
    setTimeout(() => {
      if (get().transient?.id === id) set({ transient: null });
    }, ms);
  },

  raise: (alert, ms = 4000) => {
    // A meeting is not missed for a word about something that stays listed.
    if (get().alert?.kind === "event" && LISTED.has(alert.kind)) return;
    const id = ++seq;
    set({ alert: { ...alert, id } as Alert });
    setTimeout(() => {
      if (get().alert?.id === id) set({ alert: null });
    }, ms);
  },

  dismissAlert: () => set({ alert: null }),

  timerStart: () => {
    const t = get().timer;
    if (t.endsAt) return;
    const remaining = t.remainingMs > 0 ? t.remainingMs : t.durationMs;
    set({ timer: { ...t, remainingMs: remaining, endsAt: Date.now() + remaining } });
  },

  timerPause: () => {
    const t = get().timer;
    if (!t.endsAt) return;
    set({ timer: { ...t, endsAt: null, remainingMs: Math.max(0, t.endsAt - Date.now()) } });
  },

  timerReset: () => {
    const t = get().timer;
    set({ timer: { ...t, endsAt: null, remainingMs: t.durationMs } });
  },

  timerRun: (ms) => set({ timer: { durationMs: ms, endsAt: Date.now() + ms, remainingMs: ms } }),
}));

/* ---------- What the island shows (PLAN.md section 3) ---------- */

export type Persistent = "meeting" | "cleaning" | "event" | "media" | "download" | "timer";

export type ViewKind =
  | "idle"
  | "expanded"
  | "palette"
  | "alert"
  | "dictation"
  | "dictation-card"
  | "dictation-word"
  | TransientKind
  | Persistent;

export type View = { kind: ViewKind; bubble: Persistent | null };

/** Persistent activities in priority order. */
export function persistent(s: State): Persistent[] {
  const m = s.settings.modules;
  const out: Persistent[] = [];
  // Nothing may hide that a call is being recorded.
  if (recordingMeeting(s)) out.push("meeting");
  // A clean the person started: shown first, and only for its length.
  if (s.cleaning?.active) out.push("cleaning");
  if (soonEvent(s)) out.push("event");
  if (m.media && s.media?.hasSession && s.media.playing) out.push("media");
  if (m.downloads && s.downloads.length > 0) out.push("download");
  if (m.timer && s.timer.endsAt !== null) out.push("timer");
  return out;
}

/** Highest priority wins: app search (the user asked for it and is typing),
 *  dictation (nothing may cover that the microphone is on), alerts, the open
 *  panel, transient OSDs, persistent activities, idle. Alerts come first so hovering one does not cover it;
 *  clicking it dismisses it and reveals the panel. Two persistent activities
 *  share the island (split). A meeting recording is in view whatever else is:
 *  in the bubble beside a short view, and on top of a panel or card (see
 *  Island). */
export function pickView(s: State): View {
  const beside = recordingMeeting(s) ? "meeting" : null;
  if (s.palette) return { kind: "palette", bubble: null };
  const { phase } = s.dictation;
  if (phase !== "off") {
    const card = phase === "kept" || phase === "edited" || phase === "failed";
    return card ? { kind: "dictation-card", bubble: null } : { kind: "dictation", bubble: beside };
  }
  // Asked right after a correction, and gone by itself soon after.
  if (s.wordOffer) return { kind: "dictation-word", bubble: null };
  if (s.alert) return { kind: "alert", bubble: null };
  if (s.open) return { kind: "expanded", bubble: null };
  if (s.transient) return { kind: s.transient.kind, bubble: beside };
  const [main, second] = persistent(s);
  if (main) return { kind: main, bubble: second ?? null };
  return { kind: "idle", bubble: null };
}

/** The meeting that begins soon. Once it has begun and the person is in a call,
 *  there is nothing left to remind of. */
export function soonEvent(s: Pick<State, "calendar" | "noticedCall" | "meeting">) {
  const { events, soon } = s.calendar;
  const e = soon === null ? undefined : events.find((e) => e.id === soon);
  if (!e || (e.startMs <= Date.now() && (s.noticedCall || recordingMeeting(s)))) return null;
  return e;
}

export function availableTabs(s: Pick<State, "settings">): Tab[] {
  const m = s.settings.modules;
  const tabs: Tab[] = ["home"];
  if (m.mail) tabs.push("today");
  if (m.notifications) tabs.push("notifications");
  tabs.push("stats");
  if (m.mail) tabs.push("mail");
  if (m.shelf) tabs.push("shelf");
  if (m.clipboard) tabs.push("clipboard");
  if (m.dictation) tabs.push("dictation");
  tabs.push("system");
  return tabs;
}

/** Whether dictation can run: "engine" or "model" says what is missing. */
export function speechReady(s: Pick<State, "speech" | "settings">): "ok" | "engine" | "model" {
  if (!s.speech) return "ok";
  if (!s.speech.engine) return "engine";
  const model = s.settings.dictation.model.toLowerCase();
  return s.speech.models.some((m) => m.toLowerCase() === model) ? "ok" : "model";
}

/** The person's choice for a cleanup rule, or its tier's default. */
export function choiceOf(settings: Settings, item: Pick<StorageItem, "id" | "tier">): Choice {
  const c = settings.cleanup?.choices?.[item.id];
  if (c) return c;
  return item.tier === "safe" ? "always" : item.tier === "never" ? "never" : "ask";
}

/** Can be cleaned from the list now: measured, not blocked, not the
 *  person's "never", not behind the admin prompt or its own button. */
export function cleanable(settings: Settings, i: StorageItem) {
  return !i.admin && !i.manual && !i.blocked && (i.size ?? 0) > 0 && choiceOf(settings, i) !== "never";
}

/** A call is being recorded, or that is paused. */
export function recordingMeeting(s: Pick<State, "meeting">) {
  return s.meeting.phase !== "off";
}

/** Something is using the microphone or camera right now. */
export function recording(p: Privacy) {
  return p.mic.length > 0 || p.camera.length > 0;
}

/** How many of the listed mails are unread. */
export function unreadMail(s: Pick<State, "mail">) {
  return s.mail?.mails.filter((m) => m.unread).length ?? 0;
}

/** Notifications newer than the last time the panel showed them. */
export function unseen(s: Pick<State, "notifications" | "notificationsSeenMs">) {
  return s.notifications.filter((n) => n.atMs > s.notificationsSeenMs).length;
}

/** Finds the app a notification came from: by its AppUserModelID, which is
 *  the app id for packaged apps and most desktop ones, else by name. */
export function noticeApps(apps: AppEntry[]) {
  const byId = new Map(apps.map((a) => [a.id.toLowerCase(), a]));
  const byName = new Map(apps.map((a) => [a.name.toLowerCase(), a]));
  const prefixMatch = (appId: string) => {
    const lower = appId.toLowerCase();
    let best: AppEntry | undefined;
    for (const a of apps) {
      const id = a.id.toLowerCase();
      if (
        id &&
        (lower.startsWith(`${id}.`) || lower.startsWith(`${id}_`) || lower.startsWith(`${id}!`)) &&
        (!best || id.length > best.id.length)
      ) {
        best = a;
      }
    }
    return best;
  };
  return (n: Pick<Notice, "app" | "appId">): AppEntry | undefined =>
    (n.appId ? byId.get(n.appId.toLowerCase()) ?? prefixMatch(n.appId) : undefined) ??
    byName.get(n.app.toLowerCase());
}

// Browser-only preview data, so the design can be checked without the app.
// Open http://localhost:1420/?view=media. The views are listed in VIEWS.
import { commands, heard, isDesk, measured } from "./bridge";
import { dayText } from "../modules/day";
import { useIsland, type Calendar, type CalendarEvent, type Clip, type Day, type DayItem, type Mail, type MailAccount, type MailState, type Media, type Meeting, type SavedMeeting, type ShelfItem, type Storage, type Wallpaper } from "../store/island";

export const VIEWS = [
  "idle",
  "idle-recording",
  "media",
  "expanded",
  "palette",
  "launch",
  "home-empty",
  "notifications",
  "stats",
  "system",
  "palette-timer",
  "timer",
  "split",
  "shelf",
  "shelf-empty",
  "clipboard",
  "settings",
  "download",
  "volume",
  "brightness",
  "charging",
  "caps",
  "privacy",
  "alert",
  "notification",
  "download-done",
  "device",
  "cleanup",
  "cleanup-pending",
  "cleanup-cleaning",
  "cleaning",
  "storage-low",
  "storage-freed",
  "mail",
  "mail-trouble",
  "mail-empty",
  "mail-setup",
  "mail-connect",
  "mail-built-in",
  "mail-add",
  "mail-accounts",
  "mail-new",
  "mail-several",
  "dictation",
  "dictation-working",
  "dictation-done",
  "dictation-silent",
  "dictation-kept",
  "dictation-failed",
  "dictation-word",
  "dictation-word-common",
  "dictation-settings",
  "dictation-options",
  "dictation-options-no-model",
  "dictation-recent",
  "dictation-recent-empty",
  "dictation-words",
  "dictation-words-empty",
  "edit",
  "edit-working",
  "edit-done",
  "edit-moved",
  "edit-nothing",
  "meeting",
  "meeting-paused",
  "meeting-volume",
  "meeting-alert",
  "meeting-dictation",
  "meeting-expanded",
  "meeting-marked",
  "meeting-later",
  "meeting-no-engine",
  "meeting-trouble",
  "meeting-ready",
  "meeting-empty",
  "meeting-writing",
  "meeting-sound-only",
  "meeting-consent",
  "meeting-saved",
  "meeting-half",
  "meeting-failed",
  "today",
  "today-off",
  "today-connect",
  "today-waiting",
  "today-empty",
  "event",
  "event-now",
  "event-soon",
  "mail-failed",
  "day",
  "call",
  "call-begun",
  "call-quiet",
  "call-over",
  "notes",
] as const;

const GB = 1024 ** 3;
const MB = 1024 ** 2;
const item = (over: Partial<Storage["items"][number]> & Pick<Storage["items"][number], "id" | "name" | "group">) => ({
  tier: "safe" as const,
  size: 0,
  path: null,
  count: 1,
  note: null,
  blocked: null,
  warn: null,
  admin: false,
  manual: false,
  ageDays: null,
  ...over,
});

const storage: Storage = {
  scanning: false,
  scannedAt: Date.now(),
  free: 41.2 * GB,
  total: 476 * GB,
  items: [
    item({ id: "chrome-cache", name: "Chrome cache", group: "browser", size: 5.1 * GB, count: 28 }),
    item({ id: "cursor-cache", name: "Cursor cache", group: "editor", size: 1.7 * GB, count: 4, blocked: "Close Cursor first" }),
    item({ id: "pnpm-store", name: "pnpm store", group: "dev", size: 0, kept: 971 * MB, path: "C:\\Users\\me\\AppData\\Local\\pnpm\\store" }),
    item({ id: "pip-cache", name: "pip cache", group: "dev", size: 675 * MB, path: "C:\\Users\\me\\AppData\\Local\\pip\\Cache" }),
    item({ id: "yarn-cache", name: "Yarn cache", group: "dev", size: 312 * MB, warn: "2 projects run from this cache and will need yarn install" }),
    item({ id: "user-temp", name: "Temporary files", group: "temp", size: 172 * MB }),
    item({ id: "docker-build-cache", name: "Docker build cache", group: "docker", size: null, blocked: "Start Docker to measure and clean" }),
    item({ id: "gpu-shader-cache", name: "Shader caches", group: "gpu", size: 15 * MB, note: "Games rebuild them" }),
    item({ id: "project:a", name: "10xlms-platform", group: "project", tier: "ask", size: 33.4 * GB, ageDays: 0, note: ".next, node_modules" }),
    item({ id: "project:b", name: "local-kvm-switcher", group: "project", tier: "ask", size: 1.2 * GB, ageDays: 41, note: "target" }),
    item({ id: "project:c", name: "notch", group: "project", tier: "ask", size: 17.2 * GB, ageDays: 0, note: "node_modules, target", blocked: "Its app is running" }),
    item({ id: "windows-update-downloads", name: "Windows Update downloads", group: "system", size: 1.4 * GB, admin: true }),
    item({ id: "windows-temp", name: "Windows temporary files", group: "system", size: 13 * MB, admin: true }),
    item({ id: "docker-disk", name: "Docker disk", group: "system", tier: "ask", size: 4.2 * GB, admin: true, manual: true, note: "Docker's disk file never shrinks by itself. Compacting stops Docker and WSL" }),
  ],
  growth: [{ path: "C:\\Users\\me\\AppData\\Local\\RemoteSync", size: 38 * GB, grew: 21 * GB, days: 6 }],
};

const media: Media = {
  hasSession: true,
  app: "Spotify",
  title: "Harbor Lights",
  artist: "Low Tide Collective",
  album: "Night Ferry",
  playing: true,
  positionMs: 84_000,
  durationMs: 214_000,
  updatedAtMs: Date.now(),
  art: artwork(),
  canPrev: true,
  canNext: true,
  canSeek: true,
};

const shelf: ShelfItem[] = [
  { path: "C:\\Users\\me\\Desktop\\Quarterly review.pdf", name: "Quarterly review.pdf", dir: false, size: 2_412_000, ext: "pdf" },
  { path: "C:\\Users\\me\\Pictures\\harbor.jpg", name: "harbor.jpg", dir: false, size: 3_820_000, ext: "jpg" },
  { path: "C:\\Users\\me\\Downloads\\assets.zip", name: "assets.zip", dir: false, size: 48_300_000, ext: "zip" },
  { path: "C:\\Users\\me\\Projects\\notch", name: "notch", dir: true, size: 0, ext: "" },
  { path: "C:\\Users\\me\\Music\\demo take 3.wav", name: "demo take 3.wav", dir: false, size: 21_000_000, ext: "wav" },
];

const now = Date.now();
const clips: Clip[] = [
  { id: 5, kind: "text", text: "https://github.com/heydamir/unslop", thumb: null, width: 0, height: 0, atMs: now - 20_000 },
  { id: 4, kind: "image", text: null, thumb: artwork(), width: 1920, height: 1080, atMs: now - 4 * 60_000 },
  { id: 3, kind: "text", text: "Meet at the ferry terminal at 7:40, gate B", thumb: null, width: 0, height: 0, atMs: now - 18 * 60_000 },
  { id: 2, kind: "text", text: "pnpm app:build", thumb: null, width: 0, height: 0, atMs: now - 2 * 3600_000 },
  { id: 1, kind: "text", text: "Low Tide Collective — Night Ferry", thumb: null, width: 0, height: 0, atMs: now - 26 * 3600_000 },
];

const mailAccounts: MailAccount[] = [
  { email: "sam.reyes@example.com", name: "Personal", color: "sky", announce: "primary" },
  { email: "sam@lowtide.example", name: "Work", color: "amber", announce: "all" },
  { email: "bookings@lowtide.example", name: "Bookings", color: "violet", announce: "important" },
];
const mailItem = (id: number, account: number, minutes: number, unread: boolean, from: string, subject: string, snippet = "", more: Partial<Mail> = {}): Mail => ({
  id: id.toString(16),
  account: mailAccounts[account].email,
  from,
  address: `${from.toLowerCase().replace(/[^a-z]+/g, ".")}@example.com`,
  subject,
  atMs: now - minutes * 60_000,
  unread,
  thread: `t${id.toString(16)}`,
  to: "Sam Reyes",
  snippet,
  starred: false,
  files: false,
  ...more,
});
const mail: MailState = {
  status: Object.fromEntries(mailAccounts.map((a) => [a.email, "ok" as const])),
  hasSecret: true,
  builtIn: false,
  signIn: { waiting: false, email: null, error: null },
  mails: [
    mailItem(1, 1, 0, true, "Priya Shah", "Budget approval for the spring tour", "Can you look over the numbers and say yes or no by five today? The van is the big one"),
    mailItem(2, 0, 7, true, "Mira Okafor", "Photos from Sunday", "Here are the best ones. The last two are from the pier", { files: true }),
    mailItem(3, 2, 42, true, "Harbour Hall", "Is 14 March still free? We would need the full backline and an early load-in", "We had another request for the same evening, so please tell us by Thursday whether you still want it", { files: true }),
    mailItem(4, 1, 95, false, "Jonas Weber", "Re: Stems for Night Ferry", "The second verse is louder now, have a listen when you get to it", { starred: true }),
    // Markup in a mail is only text.
    mailItem(5, 0, 180, false, "<b>Prize</b> team", "<img src=x onerror=alert(1)> You won"),
    mailItem(6, 1, 60 * 6, false, "GitHub", "[notch] Release 0.1.9 is out", "What changed: a call is recorded as two tracks"),
    mailItem(7, 0, 60 * 26, false, "no-reply@trains.example", ""),
    mailItem(8, 2, 60 * 50, false, "Festival Office", "Contract, signed copy attached", "Both signatures are on it. The deposit is due at the end of the month", { files: true }),
  ],
};

const later = (days: number) => dayText(new Date(now + days * 24 * 3600_000));
const dayItem = (id: string, mail: Mail | null, over: Partial<DayItem> & Pick<DayItem, "title">): DayItem => ({
  id,
  source: "mail",
  kind: "do",
  due: "",
  day: null,
  minute: null,
  from: mail?.from ?? "Zoom",
  atMs: mail?.atMs ?? now,
  account: mail?.account ?? "",
  thread: mail?.thread ?? "",
  mail: mail?.id ?? "",
  subject: mail?.subject ?? "Spring tour planning",
  call: "",
  second: 0,
  done: false,
  ...over,
});
const day: Day = {
  on: true,
  left: 0,
  trouble: null,
  items: [
    dayItem("a", mail.mails[0], { kind: "reply", title: "Approve the budget for the spring tour", due: "today", day: later(0), minute: 17 * 60 }),
    dayItem("b", mail.mails[2], { kind: "reply", title: "Tell Harbour Hall whether 14 March is still free", due: "by yesterday", day: later(-1) }),
    dayItem("c", null, { source: "call", title: "Send the deposit to the hall", due: "Wednesday", day: later(2), call: "2026-05-04 15-00-12", second: 44 }),
    dayItem("d", mail.mails[7], { kind: "pay", title: "Pay the deposit of 400 euros", due: "by the end of the month", day: later(3) }),
    dayItem("e", mail.mails[3], { source: "star", kind: "do", title: "Listen to the new stems for Night Ferry" }),
    dayItem("f", mail.mails[1], { kind: "reply", title: "Thank Mira for the photos", done: true }),
  ],
};

const event = (id: string, minutes: number, long: number, title: string, more: Partial<CalendarEvent> = {}): CalendarEvent => ({
  id,
  account: mailAccounts[1].email,
  title,
  startMs: now + minutes * 60_000,
  endMs: now + (minutes + long) * 60_000,
  place: "",
  call: "Google Meet",
  people: 4,
  open: false,
  ...more,
});
const calendar: Calendar = {
  status: Object.fromEntries(mailAccounts.map((a) => [a.email, "ok" as const])),
  soon: null,
  events: [
    event("e1", 8, 30, "Spring tour planning"),
    event("e2", 95, 45, "Sound check with Harbour Hall", { call: null, place: "Harbour Hall, stage door", people: 3, account: mailAccounts[2].email }),
    event("e3", 26 * 60, 60, "Weekly review", { call: "Zoom", people: 6 }),
  ],
};

/** A picture for the glass to blur. */
const wallpaper: Wallpaper = { src: scenery(), w: 1536, h: 864, fit: "cover", color: "#25303c" };

const heardFrom = (name: string | null, trouble: string | null = null, heard = true) => ({ name, trouble, heard });
const meeting: Meeting = {
  phase: "recording",
  sinceMs: now - 754_000,
  lengthMs: 754_000,
  you: heardFrom("Microphone Array (Realtek(R) Audio)"),
  others: heardFrom("Zoom"),
  pick: null,
  app: 4120,
  transcript: { upToMs: 700_000, trouble: null },
  marks: 0,
  call: "Zoom",
};
const savedMeetings: SavedMeeting[] = [
  { id: "2026-05-04 15-00-12", path: "C:\\meetings\\2026-05-04 15-00-12", app: "Zoom", event: null, atMs: now - 2 * 3600_000, lengthMs: 2_714_000, transcript: "done", leftMs: 0, sound: false, writing: false, digest: {
    title: "Spring tour planning",
    summary: "The hall wants its deposit by Thursday. The smaller van was chosen because it is cheaper. Who does the lights in Bergen is not settled.",
    items: [
      { at: 44, kind: "task", text: "Send the deposit to the hall", who: "You", due: "Wednesday" },
      { at: 71, kind: "task", text: "Ask Priya for the numbers of last year's tour", who: "You", due: "" },
      { at: 88, kind: "task", text: "Book the smaller van for 12 to 28 March", who: "Priya", due: "Friday" },
      { at: 96, kind: "decision", text: "The tour takes the smaller van", who: "", due: "" },
      { at: 118, kind: "question", text: "Who does the lights in Bergen", who: "", due: "" },
    ],
  } },
  { id: "2026-05-03 10-30-41", path: "C:\\meetings\\2026-05-03 10-30-41", app: "Google Chrome", event: "Design review", atMs: now - 28 * 3600_000, lengthMs: 4_502_000, transcript: "left", leftMs: 132_000, sound: true, writing: false, digest: null },
  { id: "2026-05-01 18-05-03", path: "C:\\meetings\\2026-05-01 18-05-03", app: null, event: null, atMs: now - 75 * 3600_000, lengthMs: 611_000, transcript: "none", leftMs: 0, sound: true, writing: false, digest: null },
];

const demoModels = ["ggml-hindi2hinglish-apex-q5_0.bin", "ggml-large-v3-turbo-q5_0.bin", "ggml-base-q5_1.bin"];

/** Accounts, mails, the plan and calls: what both windows show. */
export function demoData() {
  const s = useIsland.getState();
  s.set({
    mail,
    day,
    calendar,
    wallpaper,
    // As if it was in the middle of a laptop's screen, or at its top.
    screenFrame: isDesk ? { x: 178, y: 42, w: 1536, h: 864 } : { x: Math.round((1536 - innerWidth) / 2), y: 0, w: 1536, h: 864 },
    savedMeetings,
    writerInstalled: true,
    speech: { engine: true, models: demoModels },
    settings: {
      ...s.settings,
      theme: new URLSearchParams(location.search).has("black") ? "classic" : "glass",
      modules: { ...s.settings.modules, dictation: isDesk },
      mail: { ...s.settings.mail, clientId: "1234-demo.apps.googleusercontent.com", accounts: mailAccounts, plan: true },
    },
  });
}

export function seedDemo() {
  const view = new URLSearchParams(location.search).get("view") ?? "idle";
  const s = useIsland.getState();
  // Stand-in for a desktop wallpaper behind the transparent window.
  document.body.style.background = `url("${wallpaper.src}") 50% 0 / 1536px 864px no-repeat #25303c`;
  const paused = { ...media, playing: false };
  demoData();
  s.set({
    media: view === "idle" || view === "idle-recording" ? null : media,
    power: { hasBattery: true, percent: 64, charging: view === "charging", secondsLeft: 11_520, saver: false },
    volume: { level: 0.62, muted: false },
    brightness: 0.48,
    caps: true,
    shelf: view === "shelf-empty" ? [] : shelf,
    clips,
    devices: [{ id: "bt1", name: "Pixel Buds Pro", battery: 80 }],
    notificationAccess: "allowed",
    storage,
    apps: [
      { id: "chrome", name: "Google Chrome" },
      { id: "spotify", name: "Spotify" },
      { id: "explorer", name: "File Explorer" },
      { id: "code", name: "Visual Studio Code" },
      { id: "slack", name: "Slack" },
      { id: "terminal", name: "Terminal" },
      { id: "settings", name: "Settings" },
      { id: "calc", name: "Calculator" },
    ],
    running: ["chrome", "code", "explorer"],
    notifications: [
      { id: 3, app: "Slack", title: "Mira Okafor", body: "Pushed the new build, can you check the tray menu?", atMs: now - 60_000, icon: null },
      { id: 2, app: "Google Chrome", title: "Calendar", body: "Design review in 15 minutes", atMs: now - 14 * 60_000, icon: null },
      { id: 1, app: "Settings", title: "Updates are ready", body: "Restart to finish installing.", atMs: now - 3 * 3600_000, icon: null },
    ],
  });

  switch (view) {
    case "idle-recording":
      s.set({ privacy: { mic: ["Zoom"], camera: [] } });
      break;
    case "expanded":
      s.set({ open: true, tab: "home" });
      break;
    case "palette":
      s.set({ palette: true });
      break;
    case "launch":
      s.set({ launch: { id: "spotify", name: "Spotify", switched: false } });
      s.flash("launch", 1e9);
      break;
    case "home-empty":
      s.set({ open: true, tab: "home", media: null });
      break;
    case "stats":
      s.set({
        open: true,
        tab: "stats",
        media: paused,
        stats: {
          cpu: 24, cpuMhz: 3826, cpuTemp: 64, cores: 12,
          ramUsed: 14.2 * 1024 ** 3, ramTotal: 15.2 * 1024 ** 3,
          gpus: [
            { name: "RTX 3050 Laptop GPU", usage: 9, temp: 46, memUsed: 1.1 * 1024 ** 3, memTotal: 3.9 * 1024 ** 3 },
            { name: "Radeon 660M", usage: 18, temp: 51, memUsed: 0.45 * 1024 ** 3, memTotal: 0.47 * 1024 ** 3 },
          ],
          diskActive: 5, disks: [{ name: "C:", used: 403 * 1024 ** 3, total: 476 * 1024 ** 3 }],
          netDown: 107_000, netUp: 4_000,
          top: [
            { name: "Google Chrome", path: null, count: 18, cpu: 5, ram: 1.04 * 1024 ** 3, gpu: 6.7 },
            { name: "Microsoft Edge WebView2", path: null, count: 27, cpu: 2.5, ram: 220 * 1024 ** 2, gpu: 9.1 },
            { name: "Desktop Window Manager", path: null, count: 1, cpu: 1.6, ram: 59 * 1024 ** 2, gpu: 7.9 },
            { name: "Memory Compression", path: null, count: 1, cpu: 1.6, ram: 423 * 1024 ** 2, gpu: 0 },
            { name: "Cursor", path: null, count: 16, cpu: 0.4, ram: 1.01 * 1024 ** 3, gpu: 0 },
          ],
        },
      });
      break;
    case "notifications":
      s.set({ open: true, tab: "notifications", media: paused });
      break;
    case "system":
      s.set({ open: true, tab: "system", media: paused, privacy: { mic: ["Zoom"], camera: ["Zoom"] } });
      break;
    case "palette-timer":
      s.set({ palette: true, media: paused });
      setTimeout(() => demoType("timer 25"), 300);
      break;
    case "mail":
      s.set({ open: true, tab: "mail", media: paused });
      break;
    case "today":
      s.set({ open: true, tab: "today", media: paused });
      break;
    case "today-empty":
      s.set({ open: true, tab: "today", media: paused, day: { ...day, items: [] }, calendar: { ...calendar, events: [] } });
      break;
    case "today-connect":
      s.set({ open: true, tab: "today", media: paused, calendar: { events: [], soon: null, status: { [mailAccounts[0].email]: "api", [mailAccounts[1].email]: "signin" } } });
      break;
    case "today-waiting":
      s.set({
        open: true,
        tab: "today",
        media: paused,
        mail: { ...mail, signIn: { waiting: true, email: mailAccounts[1].email, error: null } },
        calendar: { events: [], soon: null, status: { [mailAccounts[0].email]: "signin", [mailAccounts[1].email]: "signin" } },
      });
      break;
    case "event":
      s.raise({ kind: "event", event: calendar.events[0], now: false, more: 0 }, 1e9);
      break;
    case "event-now":
      s.raise({ kind: "event", event: event("e1", 0, 30, "Spring tour planning"), now: true, more: 0 }, 1e9);
      break;
    case "event-soon":
      s.set({ calendar: { ...calendar, soon: "e1" }, media: null });
      break;
    case "call-quiet":
      s.set({ meeting });
      s.raise({ kind: "call-quiet" }, 1e9);
      break;
    case "call-over":
      s.raise({ kind: "meeting", end: "over", path: savedMeetings[0].path, lengthMs: 2_714_000, you: true, others: true, app: "Google Chrome", transcript: true }, 1e9);
      break;
    case "today-off": {
      const { settings } = useIsland.getState();
      s.set({ open: true, tab: "today", media: paused, day: { on: false, left: 0, trouble: null, items: [] }, settings: { ...settings, mail: { ...settings.mail, plan: false } } });
      break;
    }
    case "mail-failed":
      s.raise({ kind: "mail-failed", to: "priya.shah@example.com", reason: "offline" }, 1e9);
      break;
    case "day":
      s.raise({ kind: "day", today: 2, all: 5 }, 1e9);
      break;
    case "call":
      s.raise({ kind: "call", pid: 4120, name: "Chrome", site: "Google Meet" }, 1e9);
      break;
    case "call-begun":
      s.set({ meeting });
      s.raise({ kind: "call-begun", name: "Zoom" }, 1e9);
      break;
    case "notes":
      s.raise({ kind: "notes", call: savedMeetings[0].id, title: "Spring tour planning", yours: 1 }, 1e9);
      break;
    case "mail-trouble":
      s.set({
        open: true,
        tab: "mail",
        media: paused,
        mail: { ...mail, status: { ...mail.status, [mailAccounts[1].email]: "signin", [mailAccounts[2].email]: "offline" } },
      });
      break;
    case "mail-empty":
    case "mail-setup":
    case "mail-connect":
    case "mail-built-in":
    case "mail-add": {
      const settings = useIsland.getState().settings;
      s.set({
        open: true,
        tab: "mail",
        panel: view === "mail-empty" || view === "mail-connect" ? "tabs" : "mail",
        media: paused,
        mail: { ...mail, mails: [], status: {}, hasSecret: view === "mail-add", builtIn: view === "mail-built-in", signIn: { waiting: view === "mail-add", email: null, error: null } },
        settings: { ...settings, mail: { ...settings.mail, accounts: [], clientId: view === "mail-add" || view === "mail-connect" ? settings.mail.clientId : "" } },
      });
      break;
    }
    case "mail-accounts":
      s.set({ open: true, tab: "mail", panel: "mail", media: paused });
      commands.mailQuiet({ on: true });
      break;
    case "mail-new":
      s.raise({ kind: "mail", mails: mail.mails.slice(0, 1) }, 1e9);
      break;
    case "mail-several":
      s.raise({ kind: "mail", mails: mail.mails.slice(0, 3) }, 1e9);
      break;
    case "dictation":
    case "dictation-working":
    case "dictation-done":
    case "dictation-silent":
    case "dictation-kept":
    case "dictation-failed": {
      const none = { text: null, edit: false, request: null, reason: null, device: null, retry: false };
      const phase = view === "dictation" ? "listening" : (view.slice(10) as "working" | "done" | "silent" | "kept" | "failed");
      const more = {
        listening: {},
        working: {},
        done: {},
        silent: { reason: "silent", device: "Microphone Array (Realtek(R) Audio)" },
        kept: { reason: "moved", text: "Can we move the review to 5 in the evening? I will send the new build before that, aur tum bhi ek baar dekh lena." },
        failed: { reason: "engine", retry: true },
      }[phase];
      s.set({ media: paused, dictation: { ...none, ...more, phase } });
      if (phase === "listening") {
        // Syllables, roughly.
        setInterval(() => heard(Math.max(0, Math.sin(performance.now() / 130)) * Math.random() * 0.16), 50);
      }
      break;
    }
    case "edit":
    case "edit-working":
    case "edit-done":
    case "edit-moved":
    case "edit-nothing": {
      const none = { text: null, edit: true, request: null, reason: null, device: null, retry: false };
      const done = {
        phase: "edited" as const,
        request: "Make this shorter and turn it into a list",
        text: "- The build is ready\n- The export button moved to the right\n- Rohan checks it on Thursday",
      };
      const views = {
        edit: { phase: "listening" as const },
        "edit-working": { phase: "working" as const, request: done.request },
        "edit-done": done,
        "edit-moved": { ...done, reason: "moved" },
        "edit-nothing": { phase: "failed" as const, reason: "nothing" },
      };
      s.set({ media: paused, dictation: { ...none, ...views[view] } });
      break;
    }
    case "dictation-options":
    case "dictation-options-no-model": {
      const { settings } = useIsland.getState();
      s.set({
        open: true,
        panel: "dictation",
        media: paused,
        writerInstalled: view === "dictation-options",
        speech: { engine: true, models: view === "dictation-options" ? demoModels : [] },
        settings: {
          ...settings,
          modules: { ...settings.modules, dictation: true },
          dictation: {
            ...settings.dictation,
            learn: true,
            tones: { "outlook.exe": { name: "Outlook", tone: "formal" }, "discord.exe": { name: "Discord", tone: "casual" } },
          },
        },
        snippets: [
          { name: "my address", text: "221B Baker Street\nLondon NW1 6XE" },
          { name: "email sign off", text: "Best regards,\nMiles" },
        ],
        remembered: [{ word: "Claude", soundsLike: ["clothe", "clod"] }, { word: "Tauri", soundsLike: ["toriy"] }],
      });
      break;
    }
    case "dictation-recent":
    case "dictation-recent-empty":
    case "dictation-words":
    case "dictation-words-empty": {
      const { settings } = useIsland.getState();
      const empty = view.endsWith("-empty");
      s.set({
        open: true,
        tab: "dictation",
        dictationView: view.startsWith("dictation-words") ? "words" : "recent",
        media: paused,
        settings: { ...settings, modules: { ...settings.modules, dictation: true } },
        recent: empty
          ? []
          : [
              { id: 4, text: "Can we move the review to 5 in the evening?", atMs: now - 30_000 },
              { id: 3, text: "Kal subah ten baje milte hain, aur tum bhi ek baar build dekh lena before the call, because the export button moved to the right and Rohan wants to check it on Thursday.", atMs: now - 6 * 60_000 },
              { id: 2, text: "Ask clothe to write the tests.", atMs: now - 42 * 60_000 },
              { id: 1, text: "Thanks, that works for me.", atMs: now - 3 * 3600_000 },
            ],
        remembered: empty
          ? []
          : [
              { word: "Claude", soundsLike: ["clothe", "clod"] },
              { word: "Tauri", soundsLike: ["toriy"] },
              { word: "TypeScript", soundsLike: ["typescript"] },
            ],
      });
      break;
    }
    case "dictation-word":
      s.set({ media: paused, wordOffer: { heard: "toriy", word: "Tauri", common: false } });
      break;
    case "dictation-word-common":
      s.set({ media: paused, wordOffer: { heard: "clothe", word: "Claude", common: true } });
      break;
    case "dictation-settings": {
      const { settings } = useIsland.getState();
      s.set({ open: true, panel: "settings", media: paused, settings: { ...settings, modules: { ...settings.modules, dictation: true }, dictation: settings.dictation } });
      break;
    }
    case "meeting":
    case "meeting-paused":
    case "meeting-volume":
    case "meeting-alert":
    case "meeting-dictation":
    case "meeting-expanded":
    case "meeting-marked":
    case "meeting-later":
    case "meeting-no-engine":
    case "meeting-trouble":
    case "meeting-ready":
    case "meeting-empty":
    case "meeting-writing":
    case "meeting-sound-only":
    case "meeting-consent": {
      const { settings } = useIsland.getState();
      const off = ["ready", "empty", "writing", "sound-only", "consent"].some((v) => view === `meeting-${v}`);
      const panel = off || ["expanded", "later", "no-engine", "trouble"].some((v) => view === `meeting-${v}`);
      s.set({
        open: panel,
        tab: "dictation",
        dictationView: "meetings",
        media: paused,
        settings: { ...settings, modules: { ...settings.modules, dictation: true }, meeting: { ...settings.meeting, told: view !== "meeting-consent" } },
        speech: { engine: view !== "meeting-sound-only", models: demoModels },
        savedMeetings:
          view === "meeting-empty"
            ? []
            : view === "meeting-writing"
              ? savedMeetings.map((m, i) => ({ ...m, transcript: i ? "empty" : "working" }))
              : savedMeetings,
        meeting: {
          ...meeting,
          ...(off && { phase: "off" }),
          ...(view === "meeting-paused" && { phase: "paused" }),
          ...(view === "meeting-later" && { transcript: { upToMs: 118_000, trouble: "later" } }),
          ...(view === "meeting-no-engine" && { transcript: null }),
          ...(view === "meeting-trouble" && { transcript: { upToMs: 430_000, trouble: "engine" }, you: heardFrom("Headset (Pixel Buds Pro)", null, false), others: heardFrom("Zoom", "gone"), app: null }),
        },
      });
      if (view === "meeting-volume") s.flash("volume", 1e9);
      if (view === "meeting-alert") {
        s.raise({ kind: "notification", app: "Slack", title: "Mira Okafor", body: "Pushed the new build, can you check the tray menu?", icon: null }, 1e9);
      }
      if (view === "meeting-dictation") {
        s.set({ dictation: { phase: "listening", text: null, edit: false, request: null, reason: null, device: null, retry: false } });
      }
      // Again and again: it goes away by itself.
      if (view === "meeting-marked") setInterval(commands.meetingMark, 1400);
      if (view === "meeting-consent") setTimeout(() => demoPress("Record"), 300);
      // One side talks, then the other.
      if (!off && view !== "meeting-paused" && view !== "meeting-trouble") {
        const talk = (on: boolean) => (on ? 0.35 + Math.random() * 0.5 : 0);
        setInterval(() => {
          const mine = Math.floor(performance.now() / 3000) % 2 === 0;
          measured([talk(mine), talk(!mine)]);
        }, 150);
      }
      break;
    }
    case "meeting-saved":
    case "meeting-half":
      s.raise({ kind: "meeting", end: "stopped", path: savedMeetings[0].path, lengthMs: 2_714_000, you: true, others: view === "meeting-saved", app: "Zoom", transcript: true }, 1e9);
      break;
    case "meeting-failed":
      s.raise({ kind: "meeting", end: "disk", path: savedMeetings[0].path, lengthMs: 611_000, you: true, others: true, app: "Zoom", transcript: true }, 1e9);
      break;
    case "timer":
      s.set({ media: paused });
      s.timerStart();
      break;
    case "split":
      s.timerStart();
      break;
    case "shelf":
    case "shelf-empty":
      s.set({
        open: true,
        tab: "shelf",
        media: paused,
        downloads: [{ id: "d1", name: "night-ferry-stems.zip", bytes: 184_500_000, speed: 6_200_000 }],
      });
      break;
    case "clipboard":
      s.set({ open: true, tab: "clipboard", media: paused });
      break;
    case "settings":
      s.set({ open: true, panel: "settings", media: paused });
      break;
    case "download":
      s.set({
        media: paused,
        downloads: [{ id: "d1", name: "night-ferry-stems.zip", bytes: 184_500_000, speed: 6_200_000 }],
      });
      break;
    case "volume":
    case "brightness":
    case "charging":
    case "caps":
      s.flash(view, 1e9);
      break;
    case "privacy":
      s.set({ privacy: { mic: ["Zoom"], camera: [] } });
      s.flash("privacy", 1e9);
      break;
    case "alert":
      s.raise({ kind: "battery-low" }, 1e9);
      break;
    case "notification":
      s.raise({ kind: "notification", app: "Slack", title: "Mira Okafor", body: "Pushed the new build, can you check the tray menu?", icon: null }, 1e9);
      break;
    case "download-done":
      s.raise({ kind: "download-done", name: "night-ferry-stems.zip", path: "C:\\Users\\me\\Downloads\\night-ferry-stems.zip", bytes: 412_000_000 }, 1e9);
      break;
    case "device":
      s.raise({ kind: "device", deviceId: "bt1", name: "Pixel Buds Pro", connected: true }, 1e9);
      break;
    case "cleanup":
      s.set({ open: true, panel: "cleanup", media: paused });
      break;
    case "cleanup-pending":
      s.set({ open: true, panel: "cleanup", media: paused });
      commands.cleanRequest(["chrome-cache", "pnpm-store"], 6.1 * GB, "Freeing 6.1 GB");
      commands.cleanHold(true);
      break;
    case "cleanup-cleaning":
      s.set({
        open: true,
        panel: "cleanup",
        media: paused,
        cleaning: { active: true, label: "Chrome cache", freed: 2.4 * GB, total: 6.1 * GB, done: 1, count: 4 },
      });
      break;
    case "cleaning":
      s.set({ media: paused, cleaning: { active: true, label: "Chrome cache", freed: 2.4 * GB, total: 6.1 * GB, done: 1, count: 4 } });
      break;
    case "storage-low":
      s.raise({ kind: "storage-low", percent: 8.4, free: 40 * GB }, 1e9);
      break;
    case "storage-freed":
      s.raise({ kind: "storage-freed", freed: 12.4 * GB, skipped: [{ name: "Edge cache", reason: "Edge was open" }] }, 1e9);
      break;
  }
}

/** Type into the search box, as a person would. */
function demoType(text: string) {
  const input = document.querySelector<HTMLInputElement>("input[role=combobox]");
  if (!input) return;
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, text);
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

/** Press a button by its text. */
function demoPress(text: string) {
  [...document.querySelectorAll("button")].find((b) => b.textContent === text)?.click();
}

/** Hills in the evening, for a desktop. */
function scenery() {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="768" height="432"><defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#27506e"/><stop offset=".55" stop-color="#c98a5e"/><stop offset="1" stop-color="#e6b483"/></linearGradient></defs><rect width="768" height="432" fill="url(#s)"/><circle cx="560" cy="210" r="38" fill="#ffe2b0"/><path d="M0 270 140 190l150 90 130-70 170 90 178-80v202H0z" fill="#3a4a63"/><path d="M0 330 190 260l210 80 180-60 188 60v92H0z" fill="#1e2a3a"/></svg>`;
  return `data:image/svg+xml;base64,${btoa(svg)}`;
}

/** A soft two-tone square standing in for album art. */
function artwork() {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#1f4f63"/><stop offset="1" stop-color="#0c2230"/></linearGradient></defs><rect width="96" height="96" fill="url(#g)"/><circle cx="66" cy="34" r="12" fill="#e9b872"/><rect y="62" width="96" height="34" fill="#0a1a24"/></svg>`;
  return `data:image/svg+xml;base64,${btoa(svg)}`;
}

// Connects Rust events to the store, and UI actions to Rust commands.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  useIsland,
  type AppEntry,
  type Clip,
  type Device,
  type Download,
  type Media,
  type Notice,
  type Power,
  type Privacy,
  type Settings,
  type ShelfItem,
  type ScreenFrame,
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

type DeepPartial<T> = { [K in keyof T]?: T[K] extends object ? DeepPartial<T[K]> : T[K] };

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
    inApp ? invoke("island_keyboard", { on, restore }).catch(() => {}) : Promise.resolve(),

  setSettings: (patch: DeepPartial<Settings>) => {
    // Show the change at once; Rust publishes the saved result.
    const s = useIsland.getState();
    const cur = s.settings;
    s.set({ settings: { ...cur, ...patch, modules: { ...cur.modules, ...patch.modules } } as Settings });
    call("set_settings", { patch });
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
  "stats://snapshot": (p) => store().set({ stats: p as Stats }),
  "glass://wallpaper": (p) => store().set({ wallpaper: p as Wallpaper }),
  "glass://frame": (p) => store().set({ screenFrame: p as ScreenFrame }),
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
    // Pressed while settings records a new one: it is the current shortcut
    // (Windows keeps it from the page), so keep it.
    if (store().recordingHotkey) return store().set({ recordingHotkey: false });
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

export async function connect() {
  if (!inApp) return;
  await Promise.all([
    ...Object.entries(handlers).map(([event, fn]) =>
      listen(event, (e) => fn(e.payload, false)),
    ),
    ...Object.entries(events).map(([event, fn]) => listen(event, (e) => fn(e.payload as never))),
    listen<number>("audio://peak", (e) => peakListeners.forEach((fn) => fn(e.payload))),
  ]);
  // Anything sent before the listeners were attached.
  const snapshot = await invoke<Record<string, unknown>>("snapshot");
  for (const [event, payload] of Object.entries(snapshot)) {
    handlers[event]?.(payload, true);
  }
}

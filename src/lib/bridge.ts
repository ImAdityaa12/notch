// Connects Rust events to the store, and UI actions to Rust commands.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useIsland, type Media, type Power, type Volume } from "../store/island";

export const inApp = isTauri();

/* ---------- Commands ---------- */

function call(cmd: string, args?: Record<string, unknown>) {
  if (!inApp) return;
  invoke(cmd, args).catch(() => {});
}

export const commands = {
  media: (action: "toggle" | "next" | "prev") => call("media_command", { action }),
  seek: (ms: number) => call("media_seek", { ms }),
  setVolume: (level: number) => call("set_volume", { level }),
  toggleMute: () => call("toggle_mute"),
  setMeter: (on: boolean) => call("set_meter", { on }),
  setHitRect: (x: number, y: number, w: number, h: number) =>
    call("set_hit_rect", { x, y, w, h }),
};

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

/* ---------- Events ---------- */

const BATTERY_LOW = [20, 10];

type Handlers = Record<string, (payload: unknown, initial: boolean) => void>;

const handlers: Handlers = {
  "media://state": (p) => useIsland.getState().set({ media: p as Media }),

  "audio://volume": (p, initial) => {
    const s = useIsland.getState();
    const next = p as Volume;
    const prev = s.volume;
    s.set({ volume: next });
    if (!initial && prev && (prev.level !== next.level || prev.muted !== next.muted)) {
      s.flash("volume", 1500);
    }
  },

  "power://status": (p, initial) => {
    const s = useIsland.getState();
    const next = p as Power;
    const prev = s.power;
    s.set({ power: next });
    if (initial || !prev || !next.hasBattery) return;
    if (prev.charging !== next.charging) {
      s.flash(next.charging ? "charging" : "unplugged", next.charging ? 3000 : 2400);
    }
    const crossed = BATTERY_LOW.some((t) => prev.percent > t && next.percent <= t);
    if (crossed && !next.charging) s.raise("battery-low");
  },

  "keys://caps": (p, initial) => {
    const s = useIsland.getState();
    s.set({ caps: p as boolean });
    if (!initial) s.flash("caps", 1200);
  },

  "system://fullscreen": (p) => useIsland.getState().set({ fullscreen: p as boolean }),
  "system://away": (p) => useIsland.getState().set({ away: p as boolean }),
};

export async function connect() {
  if (!inApp) return;
  await Promise.all([
    ...Object.entries(handlers).map(([event, fn]) =>
      listen(event, (e) => fn(e.payload, false)),
    ),
    listen<boolean>("island://hover", (e) => useIsland.getState().set({ hover: e.payload })),
    listen<number>("audio://peak", (e) => peakListeners.forEach((fn) => fn(e.payload))),
  ]);
  // Anything sent before the listeners were attached.
  const snapshot = await invoke<Record<string, unknown>>("snapshot");
  for (const [event, payload] of Object.entries(snapshot)) {
    handlers[event]?.(payload, true);
  }
}

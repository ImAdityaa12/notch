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

/** Short-lived views that replace the island's content for a moment. */
export type TransientKind = "volume" | "charging" | "unplugged" | "caps";
export type AlertKind = "battery-low" | "timer-done";
export type Tab = "media" | "timer" | "system";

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
  caps: boolean;
  hover: boolean;
  open: boolean;
  fullscreen: boolean;
  away: boolean;
  transient: { kind: TransientKind; id: number } | null;
  alert: { kind: AlertKind; id: number } | null;
  timer: Timer;
  tab: Tab;
};

type Actions = {
  set: (patch: Partial<State>) => void;
  flash: (kind: TransientKind, ms: number) => void;
  raise: (kind: AlertKind, ms?: number) => void;
  dismissAlert: () => void;
  timerStart: () => void;
  timerPause: () => void;
  timerReset: () => void;
  timerPreset: (minutes: number) => void;
};

let seq = 0;

export const useIsland = create<State & Actions>()((set, get) => ({
  media: null,
  power: null,
  volume: null,
  caps: false,
  hover: false,
  open: false,
  fullscreen: false,
  away: false,
  transient: null,
  alert: null,
  timer: { durationMs: 25 * 60_000, endsAt: null, remainingMs: 25 * 60_000 },
  tab: "system",

  set: (patch) => set(patch),

  flash: (kind, ms) => {
    const id = ++seq;
    set({ transient: { kind, id } });
    setTimeout(() => {
      if (get().transient?.id === id) set({ transient: null });
    }, ms);
  },

  raise: (kind, ms = 4000) => {
    const id = ++seq;
    set({ alert: { kind, id } });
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

  timerPreset: (minutes) => {
    const ms = minutes * 60_000;
    set({ timer: { durationMs: ms, endsAt: null, remainingMs: ms } });
  },
}));

/* ---------- What the island shows (PLAN.md section 3) ---------- */

export type ViewKind =
  | "idle"
  | "expanded"
  | "alert"
  | TransientKind
  | "media"
  | "timer";

export type View = { kind: ViewKind; bubble: "timer" | null };

/** Highest priority wins: alerts, the open panel, transient OSDs, persistent
 *  activities, idle. Alerts come first so hovering one does not cover it;
 *  clicking it dismisses it and reveals the panel. Two persistent activities
 *  share the island (split). */
export function pickView(s: State): View {
  if (s.alert) return { kind: "alert", bubble: null };
  if (s.open) return { kind: "expanded", bubble: null };
  if (s.transient) return { kind: s.transient.kind, bubble: null };
  const playing = !!s.media?.hasSession && s.media.playing;
  const timing = s.timer.endsAt !== null;
  if (playing) return { kind: "media", bubble: timing ? "timer" : null };
  if (timing) return { kind: "timer", bubble: null };
  return { kind: "idle", bubble: null };
}

export function availableTabs(s: Pick<State, "media">): Tab[] {
  return s.media?.hasSession ? ["media", "timer", "system"] : ["timer", "system"];
}

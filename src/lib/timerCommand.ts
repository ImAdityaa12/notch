// Timer commands typed into app search: "timer 25", "timer 90 s",
// "timer 1h 30m". The timer has no tab, so pausing and stopping are here too.
import type { Timer } from "../store/island";

export type TimerCommand =
  | { kind: "start"; ms: number }
  | { kind: "pause" }
  | { kind: "resume" }
  | { kind: "stop" };

export type TimerRow = { id: string; name: string; command: TimerCommand };

const PRESETS = [5, 15, 25, 50];
const MAX_MS = 24 * 3600_000;

/** "25 min", "1 h 30 min", "90 s" as "1 min 30 s". */
export function timerLabel(ms: number) {
  const total = Math.round(ms / 1000);
  const [h, m, s] = [Math.floor(total / 3600), Math.floor((total % 3600) / 60), total % 60];
  return [h && `${h} h`, m && `${m} min`, s && `${s} s`].filter(Boolean).join(" ") || "0 s";
}

/** A length in ms. A bare number is minutes. */
function length(text: string): number | null {
  if (/^\d+([.,]\d+)?$/.test(text)) return check(parseFloat(text.replace(",", ".")) * 60_000);
  let ms = 0;
  const rest = text.replace(/(\d+)\s*(hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)(?![a-z])\s*/g, (_, n, unit) => {
    ms += Number(n) * (unit[0] === "h" ? 3600_000 : unit[0] === "m" ? 60_000 : 1000);
    return "";
  });
  return rest.trim() ? null : check(ms);
}

const check = (ms: number) => (ms >= 1000 && ms <= MAX_MS ? Math.round(ms / 1000) * 1000 : null);

/** The timer rows for what was typed. `first` puts them above the apps, so
 *  Enter runs them. */
export function timerRows(query: string, timer: Timer): { rows: TimerRow[]; first: boolean } {
  const q = query.trim().toLowerCase();
  const none = { rows: [], first: false };
  if (q.length < 3) return none;
  const typed = /^timer\s+(\S.*)$/.exec(q);
  const start = (ms: number): TimerRow => ({
    id: `timer:${ms}`,
    name: `Start a ${timerLabel(ms)} timer`,
    command: { kind: "start", ms },
  });
  const control = (kind: "pause" | "resume" | "stop", name: string): TimerRow => ({
    id: `timer:${kind}`,
    name,
    command: { kind },
  });
  const running = timer.endsAt !== null;
  const paused = !running && timer.remainingMs < timer.durationMs;
  const controls = running
    ? [control("pause", "Pause the timer"), control("stop", "Stop the timer")]
    : paused
      ? [control("resume", "Resume the timer"), control("stop", "Stop the timer")]
      : [];

  if (typed) {
    const ms = length(typed[1]);
    if (ms) return { rows: [start(ms)], first: true };
    // "timer stop"
    const rows = controls.filter((r) => r.id.slice(6).startsWith(typed[1]));
    return rows.length ? { rows, first: true } : none;
  }
  if (!"timer".startsWith(q)) return none;
  return { rows: [...controls, ...PRESETS.map((m) => start(m * 60_000))], first: q === "timer" };
}

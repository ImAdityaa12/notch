import { Timer as TimerIcon } from "lucide-react";
import { useEffect } from "react";
import { Button, Chip, icon } from "../island/ui";
import { countdown, timeOfDay } from "../lib/format";
import { useNow } from "../lib/hooks";
import { useIsland, type Timer } from "../store/island";

const PRESETS = [5, 15, 25, 50];

function remaining(t: Timer, now: number) {
  return t.endsAt ? Math.max(0, t.endsAt - now) : t.remainingMs;
}

/** Ends the timer on time, raises the alert and plays a short chime. */
export function useTimerEngine() {
  const endsAt = useIsland((s) => s.timer.endsAt);
  useEffect(() => {
    if (!endsAt) return;
    const id = setInterval(() => {
      if (Date.now() < endsAt) return;
      const s = useIsland.getState();
      s.set({ timer: { ...s.timer, endsAt: null, remainingMs: s.timer.durationMs } });
      s.raise({ kind: "timer-done" }, 6000);
      chime();
    }, 250);
    return () => clearInterval(id);
  }, [endsAt]);
}

function chime() {
  try {
    const ctx = new AudioContext();
    [
      [0, 784],
      [0.18, 1046.5],
    ].forEach(([at, freq]) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      const t = ctx.currentTime + at;
      osc.type = "sine";
      osc.frequency.value = freq;
      gain.gain.setValueAtTime(0.0001, t);
      gain.gain.exponentialRampToValueAtTime(0.12, t + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.0001, t + 0.5);
      osc.connect(gain).connect(ctx.destination);
      osc.start(t);
      osc.stop(t + 0.55);
    });
    setTimeout(() => ctx.close(), 1200);
  } catch {
    // No audio device: the alert is enough.
  }
}

export function TimerRing({ size, stroke }: { size: number; stroke: number }) {
  const timer = useIsland((s) => s.timer);
  const now = useNow(250, !!timer.endsAt);
  const frac = timer.durationMs ? remaining(timer, now) / timer.durationMs : 0;
  const r = (size - stroke) / 2;
  const c = 2 * Math.PI * r;
  return (
    <svg width={size} height={size} className="-rotate-90" aria-hidden>
      <circle
        cx={size / 2}
        cy={size / 2}
        r={r}
        fill="none"
        stroke="var(--color-raised-3)"
        strokeWidth={stroke}
      />
      <circle
        cx={size / 2}
        cy={size / 2}
        r={r}
        fill="none"
        stroke="var(--color-fg)"
        strokeWidth={stroke}
        strokeLinecap="round"
        strokeDasharray={c}
        strokeDashoffset={c * (1 - frac)}
        className="transition-[stroke-dashoffset] duration-300 ease-linear"
      />
    </svg>
  );
}

export function TimerCompact() {
  const timer = useIsland((s) => s.timer);
  const now = useNow(250, !!timer.endsAt);
  return (
    <div className="flex h-full items-center justify-between px-3">
      <TimerRing size={16} stroke={2} />
      <span className="font-mono text-14 text-fg tabular">{countdown(remaining(timer, now))}</span>
    </div>
  );
}

export function TimerPanel() {
  const timer = useIsland((s) => s.timer);
  const { timerStart, timerPause, timerReset, timerPreset } = useIsland.getState();
  const now = useNow(250, !!timer.endsAt);
  const running = timer.endsAt !== null;
  const paused = !running && timer.remainingMs < timer.durationMs;
  const minutes = Math.round(timer.durationMs / 60_000);

  const caption = running
    ? `Ends at ${timeOfDay(new Date(timer.endsAt!))}`
    : paused
      ? "Paused"
      : `${minutes} min timer`;

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-3">
          <div className="grid size-14 place-items-center rounded-xl bg-raised">
            {running || paused ? (
              <TimerRing size={32} stroke={3} />
            ) : (
              <TimerIcon {...icon} className="text-fg-2" />
            )}
          </div>
          <div>
            <div className="font-mono text-32 font-medium text-fg tabular">
              {countdown(remaining(timer, now))}
            </div>
            <div className="mt-1 text-12 text-fg-muted">{caption}</div>
          </div>
        </div>
        <div className="flex gap-2">
          <Button onClick={timerReset} disabled={!running && !paused}>
            Reset
          </Button>
          <Button variant="primary" onClick={running ? timerPause : timerStart}>
            {running ? "Pause" : paused ? "Resume" : "Start"}
          </Button>
        </div>
      </div>
      <div className="flex gap-1">
        {PRESETS.map((m) => (
          <Chip
            key={m}
            selected={minutes === m}
            disabled={running}
            onClick={() => timerPreset(m)}
          >
            {m} min
          </Chip>
        ))}
      </div>
    </div>
  );
}

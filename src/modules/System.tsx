import {
  Battery,
  BatteryCharging,
  BatteryFull,
  BatteryLow,
  BatteryMedium,
  Volume1,
  Volume2,
  VolumeX,
} from "lucide-react";
import { useRef, useState, type KeyboardEvent, type PointerEvent, type WheelEvent } from "react";
import { IconButton, icon } from "../island/ui";
import { commands } from "../lib/bridge";
import { cn, duration } from "../lib/format";
import { useIsland, type Power, type Volume } from "../store/island";

export function VolumeIcon({ volume }: { volume: Volume | null }) {
  if (!volume || volume.muted || volume.level === 0) return <VolumeX {...icon} />;
  return volume.level < 0.5 ? <Volume1 {...icon} /> : <Volume2 {...icon} />;
}

export function BatteryIcon({ power }: { power: Power }) {
  if (power.charging) return <BatteryCharging {...icon} className="text-live" />;
  if (power.percent <= 20) return <BatteryLow {...icon} className="text-danger" />;
  if (power.percent >= 90) return <BatteryFull {...icon} />;
  if (power.percent >= 40) return <BatteryMedium {...icon} />;
  return <Battery {...icon} />;
}

export function batteryDetail(power: Power) {
  if (power.charging) return power.percent >= 100 ? "Fully charged" : "Charging";
  if (power.secondsLeft) return `${duration(power.secondsLeft)} left`;
  return "On battery";
}

export function SystemPanel() {
  const volume = useIsland((s) => s.volume);
  const power = useIsland((s) => s.power);

  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center gap-3">
        <IconButton label={volume?.muted ? "Unmute" : "Mute"} onClick={commands.toggleMute}>
          <VolumeIcon volume={volume} />
        </IconButton>
        <VolumeSlider volume={volume} />
        <span className="w-8 text-right font-mono text-12 text-fg-2 tabular">
          {volume ? Math.round(volume.level * 100) : "–"}
        </span>
      </div>
      {power?.hasBattery && (
        <div className="flex h-8 items-center gap-3">
          <span className="grid size-8 place-items-center text-fg-2">
            <BatteryIcon power={power} />
          </span>
          <span className="text-14 text-fg tabular">{power.percent}%</span>
          <span className="text-13 text-fg-2">{batteryDetail(power)}</span>
          {power.saver && <span className="ml-auto text-12 text-fg-muted">Battery saver on</span>}
        </div>
      )}
    </div>
  );
}

function VolumeSlider({ volume }: { volume: Volume | null }) {
  const [drag, setDrag] = useState<number | null>(null);
  const frame = useRef(0);
  const value = drag ?? volume?.level ?? 0;

  const send = (v: number) => {
    cancelAnimationFrame(frame.current);
    frame.current = requestAnimationFrame(() => commands.setVolume(v));
  };

  const at = (e: PointerEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    return Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
  };

  const nudge = (delta: number) => {
    const v = Math.min(1, Math.max(0, value + delta));
    useIsland.getState().set({ volume: { level: v, muted: volume?.muted ?? false } });
    commands.setVolume(v);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "ArrowRight" || e.key === "ArrowUp") nudge(0.02);
    if (e.key === "ArrowLeft" || e.key === "ArrowDown") nudge(-0.02);
  };

  const onWheel = (e: WheelEvent) => nudge(e.deltaY < 0 ? 0.02 : -0.02);

  return (
    <div
      role="slider"
      aria-label="Volume"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(value * 100)}
      tabIndex={0}
      className="relative flex h-8 flex-1 touch-none items-center"
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        const v = at(e);
        setDrag(v);
        send(v);
      }}
      onPointerMove={(e) => {
        if (drag === null) return;
        const v = at(e);
        setDrag(v);
        send(v);
      }}
      onPointerUp={() => setDrag(null)}
      onPointerCancel={() => setDrag(null)}
      onKeyDown={onKeyDown}
      onWheel={onWheel}
    >
      <div className="h-1 w-full overflow-hidden rounded-full bg-raised-3">
        <div
          className={cn("h-full rounded-full", volume?.muted ? "bg-fg-muted" : "bg-fg")}
          style={{ width: `${value * 100}%` }}
        />
      </div>
      <div
        className="absolute size-3 -translate-x-1/2 rounded-full bg-fg"
        style={{ left: `${value * 100}%` }}
      />
    </div>
  );
}

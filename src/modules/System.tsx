import {
  Battery,
  BatteryCharging,
  BatteryFull,
  BatteryLow,
  BatteryMedium,
  Camera,
  Headphones,
  Mic,
  Sun,
  SunDim,
  Volume1,
  Volume2,
  VolumeX,
} from "lucide-react";
import { useRef, useState, type KeyboardEvent, type PointerEvent, type WheelEvent } from "react";
import { IconButton, icon } from "../island/ui";
import { commands } from "../lib/bridge";
import { cn, duration, names } from "../lib/format";
import { recording, useIsland, type Power, type Privacy, type Volume } from "../store/island";

export function VolumeIcon({ volume }: { volume: Volume | null }) {
  if (!volume || volume.muted || volume.level === 0) return <VolumeX {...icon} />;
  return volume.level < 0.5 ? <Volume1 {...icon} /> : <Volume2 {...icon} />;
}

export function BrightnessIcon({ level }: { level: number }) {
  return level < 0.5 ? <SunDim {...icon} /> : <Sun {...icon} />;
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

/** "Microphone · Zoom", "Camera and microphone · Teams". */
export function privacyLabel(p: Privacy) {
  const what =
    p.mic.length && p.camera.length ? "Camera and microphone" : p.camera.length ? "Camera" : "Microphone";
  const apps = [...new Set([...p.camera, ...p.mic])];
  return apps.length ? `${what} · ${names(apps)}` : what;
}

export function SystemPanel() {
  const volume = useIsland((s) => s.volume);
  const brightness = useIsland((s) => s.brightness);
  const power = useIsland((s) => s.power);
  const devices = useIsland((s) => s.devices);
  const privacy = useIsland((s) => s.privacy);
  const showDevices = useIsland((s) => s.settings.modules.devices);

  const nudgeVolume = (v: number) => {
    useIsland.getState().set({ volume: { level: v, muted: volume?.muted ?? false } });
    commands.setVolume(v);
  };
  const nudgeBrightness = (v: number) => {
    useIsland.getState().set({ brightness: v });
    commands.setBrightness(v);
  };

  return (
    <div className="flex flex-col gap-1">
      {recording(privacy) && (
        <div className="flex h-8 items-center gap-3">
          <span className="grid size-8 place-items-center text-danger">
            {privacy.camera.length ? <Camera {...icon} /> : <Mic {...icon} />}
          </span>
          <span className="min-w-0 flex-1 truncate text-13 text-fg">{privacyLabel(privacy)}</span>
          <span className="mr-3 size-1.5 rounded-full bg-danger" />
        </div>
      )}
      <div className="flex items-center gap-3">
        <IconButton label={volume?.muted ? "Unmute" : "Mute"} onClick={commands.toggleMute}>
          <VolumeIcon volume={volume} />
        </IconButton>
        <Slider
          label="Volume"
          value={volume?.level ?? 0}
          dim={volume?.muted}
          onLive={commands.setVolume}
          onNudge={nudgeVolume}
        />
        <span className="w-8 text-right font-mono text-12 text-fg-2 tabular">
          {volume ? Math.round(volume.level * 100) : "–"}
        </span>
      </div>
      {brightness !== null && (
        <div className="flex items-center gap-3">
          <span className="grid size-8 place-items-center text-fg-2">
            <BrightnessIcon level={brightness} />
          </span>
          <Slider
            label="Brightness"
            value={brightness}
            onLive={commands.setBrightness}
            onNudge={nudgeBrightness}
          />
          <span className="w-8 text-right font-mono text-12 text-fg-2 tabular">
            {Math.round(brightness * 100)}
          </span>
        </div>
      )}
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
      {showDevices &&
        devices.map((d) => (
          <div key={d.id} className="flex h-8 items-center gap-3">
            <span className="grid size-8 place-items-center text-fg-2">
              <Headphones {...icon} />
            </span>
            <span className="min-w-0 flex-1 truncate text-13 text-fg">{d.name}</span>
            {d.battery !== null && (
              <span className="mr-1 font-mono text-12 text-fg-2 tabular">{d.battery}%</span>
            )}
          </div>
        ))}
    </div>
  );
}

/** Horizontal slider: drag, click, arrow keys or the scroll wheel. `onLive`
 *  runs at most once a frame while dragging. */
function Slider({
  label,
  value: current,
  dim,
  onLive,
  onNudge,
}: {
  label: string;
  value: number;
  dim?: boolean;
  onLive: (v: number) => void;
  onNudge: (v: number) => void;
}) {
  const [drag, setDrag] = useState<number | null>(null);
  const frame = useRef(0);
  const value = drag ?? current;

  const send = (v: number) => {
    cancelAnimationFrame(frame.current);
    frame.current = requestAnimationFrame(() => onLive(v));
  };

  const at = (e: PointerEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    return Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
  };

  const nudge = (delta: number) => onNudge(Math.min(1, Math.max(0, value + delta)));

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "ArrowRight" || e.key === "ArrowUp") nudge(0.02);
    if (e.key === "ArrowLeft" || e.key === "ArrowDown") nudge(-0.02);
  };

  const onWheel = (e: WheelEvent) => nudge(e.deltaY < 0 ? 0.02 : -0.02);

  return (
    <div
      role="slider"
      aria-label={label}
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
      onPointerUp={() => {
        // Keep the dropped value until the system confirms it.
        if (drag !== null) onNudge(drag);
        setDrag(null);
      }}
      onPointerCancel={() => setDrag(null)}
      onKeyDown={onKeyDown}
      onWheel={onWheel}
    >
      <div className="h-1 w-full overflow-hidden rounded-full bg-raised-3">
        <div
          className={cn("h-full rounded-full", dim ? "bg-fg-muted" : "bg-fg")}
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

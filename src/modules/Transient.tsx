// Short-lived views: volume, charging, Caps Lock, and alerts.
import { ArrowBigUp, BatteryCharging, BatteryWarning, Battery, TimerOff } from "lucide-react";
import type { ReactNode } from "react";
import { Button, icon } from "../island/ui";
import { cn, duration } from "../lib/format";
import { useIsland } from "../store/island";
import { VolumeIcon } from "./System";

export function VolumeOsd() {
  const volume = useIsland((s) => s.volume);
  const level = volume?.muted ? 0 : (volume?.level ?? 0);
  return (
    <div className="flex h-full items-center gap-3 px-3">
      <span className="text-fg-2">
        <VolumeIcon volume={volume} />
      </span>
      <div className="h-1 flex-1 overflow-hidden rounded-full bg-raised-3">
        <div className="h-full rounded-full bg-fg" style={{ width: `${level * 100}%` }} />
      </div>
      <span className="w-6 text-right font-mono text-12 text-fg-2 tabular">
        {Math.round(level * 100)}
      </span>
    </div>
  );
}

function Ring({ value, color }: { value: number; color: string }) {
  const size = 16;
  const stroke = 2;
  const r = (size - stroke) / 2;
  const c = 2 * Math.PI * r;
  return (
    <svg width={size} height={size} className="-rotate-90" aria-hidden>
      <circle cx={8} cy={8} r={r} fill="none" stroke="var(--color-raised-3)" strokeWidth={stroke} />
      <circle
        cx={8}
        cy={8}
        r={r}
        fill="none"
        stroke={color}
        strokeWidth={stroke}
        strokeLinecap="round"
        strokeDasharray={c}
        strokeDashoffset={c * (1 - value)}
      />
    </svg>
  );
}

function PowerOsd({ charging }: { charging: boolean }) {
  const power = useIsland((s) => s.power);
  const percent = power?.percent ?? 0;
  return (
    <div className="flex h-full items-center justify-between px-3">
      <span className="flex items-center gap-2">
        {charging ? (
          <BatteryCharging {...icon} className="text-live" />
        ) : (
          <Battery {...icon} className="text-fg-2" />
        )}
        <span className="text-13 text-fg">{charging ? "Charging" : "On battery"}</span>
      </span>
      <span className="flex items-center gap-2">
        <span className="font-mono text-13 text-fg tabular">{percent}%</span>
        <Ring value={percent / 100} color={charging ? "var(--color-live)" : "var(--color-fg-2)"} />
      </span>
    </div>
  );
}

export const ChargingOsd = () => <PowerOsd charging />;
export const UnpluggedOsd = () => <PowerOsd charging={false} />;

export function CapsOsd() {
  const caps = useIsland((s) => s.caps);
  return (
    <div className="flex h-full items-center justify-between px-3">
      <span className="flex items-center gap-2">
        <ArrowBigUp {...icon} className={caps ? "text-fg" : "text-fg-muted"} />
        <span className="text-13 text-fg-2">Caps Lock</span>
      </span>
      <span className={cn("text-13", caps ? "text-fg" : "text-fg-muted")}>
        {caps ? "On" : "Off"}
      </span>
    </div>
  );
}

export function AlertView() {
  const alert = useIsland((s) => s.alert);
  const power = useIsland((s) => s.power);
  const timer = useIsland((s) => s.timer);
  const { dismissAlert, timerStart } = useIsland.getState();
  if (!alert) return null;

  let tile: ReactNode;
  let title: string;
  let detail: string;
  let action: ReactNode = null;

  if (alert.kind === "battery-low") {
    tile = <BatteryWarning {...icon} className="text-danger" />;
    title = "Battery low";
    detail = `${power?.percent ?? 0}% left`;
    if (power?.secondsLeft) detail += ` · about ${duration(power.secondsLeft)}`;
  } else {
    tile = <TimerOff {...icon} className="text-fg-2" />;
    title = "Timer done";
    detail = `${Math.round(timer.durationMs / 60_000)} min timer finished`;
    action = (
      <Button
        onClick={(e) => {
          e.stopPropagation();
          dismissAlert();
          timerStart();
        }}
      >
        Again
      </Button>
    );
  }

  return (
    <div
      className="flex h-full items-center gap-3 px-4"
      onClick={(e) => {
        e.stopPropagation();
        dismissAlert();
      }}
    >
      <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-raised">{tile}</span>
      <span className="min-w-0 flex-1">
        <span className="block truncate text-14 font-medium text-fg">{title}</span>
        <span className="block truncate text-13 text-fg-2">{detail}</span>
      </span>
      {action}
    </div>
  );
}

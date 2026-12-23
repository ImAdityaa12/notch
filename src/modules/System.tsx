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
import { GooSlider } from "../island/GooSlider";
import { IconButton, icon } from "../island/ui";
import { commands } from "../lib/bridge";
import { duration, names } from "../lib/format";
import { CleanupRow } from "./Cleanup";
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
  const showStorage = useIsland((s) => s.settings.modules.storage);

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
      <div className="flex items-start gap-3">
        <IconButton label={volume?.muted ? "Unmute" : "Mute"} onClick={commands.toggleMute}>
          <VolumeIcon volume={volume} />
        </IconButton>
        <GooSlider
          label="Volume"
          value={volume?.level ?? 0}
          dim={volume?.muted}
          level={(v) => (volume?.muted ? "Muted" : volumeLevel(v))}
          onLive={commands.setVolume}
          onCommit={nudgeVolume}
        />
        <span className="w-8 text-right font-mono text-12 leading-8 text-fg-2 tabular">
          {volume ? Math.round(volume.level * 100) : "–"}
        </span>
      </div>
      {brightness !== null && (
        <div className="flex items-start gap-3">
          <span className="grid size-8 place-items-center text-fg-2">
            <BrightnessIcon level={brightness} />
          </span>
          <GooSlider
            label="Brightness"
            value={brightness}
            level={brightnessLevel}
            onLive={commands.setBrightness}
            onCommit={nudgeBrightness}
          />
          <span className="w-8 text-right font-mono text-12 leading-8 text-fg-2 tabular">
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
      {showStorage && <CleanupRow />}
    </div>
  );
}

function volumeLevel(v: number) {
  if (v <= 0) return "Silent";
  if (v < 0.25) return "Quiet";
  if (v < 0.6) return "Medium";
  if (v < 0.9) return "Loud";
  return "Max";
}

function brightnessLevel(v: number) {
  if (v < 0.25) return "Dim";
  if (v < 0.6) return "Medium";
  if (v < 0.9) return "Bright";
  return "Max";
}

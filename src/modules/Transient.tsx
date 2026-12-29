// Short-lived views: volume, brightness, charging, Caps Lock, microphone and
// camera, and alerts.
import {
  ArrowBigUp,
  Battery,
  BatteryCharging,
  BatteryWarning,
  Bell,
  BrushCleaning,
  CalendarCheck,
  CalendarClock,
  Camera,
  CircleAlert,
  Download,
  FileText,
  HardDrive,
  Headphones,
  Mail as MailIcon,
  Mic,
  MicOff,
  TimerOff,
  X,
} from "lucide-react";
import { motion } from "motion/react";
import { useEffect, type MouseEvent, type ReactNode } from "react";
import { ring } from "../island/motion";
import { Button, IconButton, icon } from "../island/ui";
import { commands, loadAppIcons } from "../lib/bridge";
import { bytes, clock, cn, duration } from "../lib/format";
import { useFittedIcon } from "../lib/iconFit";
import { noticeApps, useIsland } from "../store/island";
import { useNow } from "../lib/hooks";
import { timerLabel } from "../lib/timerCommand";
import { AppIcon } from "./Apps";
import { startsIn } from "./day";
import { AccountDot, byAccount } from "./mail/account";
import { BrightnessIcon, privacyLabel, VolumeIcon } from "./System";

/** An app just brought up from app search, with its icon, for a moment. */
export function LaunchOsd() {
  const launch = useIsland((s) => s.launch);
  if (!launch) return null;
  return (
    <div className="flex h-full items-center gap-2.5 px-3">
      <AppIcon id={launch.id} name={launch.name} size={20} />
      <span className="min-w-0 flex-1 truncate text-13 text-fg">
        {launch.switched ? launch.name : `Opening ${launch.name}`}
      </span>
    </div>
  );
}

function LevelOsd({ glyph, level }: { glyph: ReactNode; level: number }) {
  return (
    <div className="flex h-full items-center gap-3 px-3">
      <span className="text-fg-2">{glyph}</span>
      <div className="h-1 flex-1 overflow-hidden rounded-full bg-raised-3">
        <div className="h-full rounded-full bg-fg" style={{ width: `${level * 100}%` }} />
      </div>
      <span className="w-6 text-right font-mono text-12 text-fg-2 tabular">
        {Math.round(level * 100)}
      </span>
    </div>
  );
}

export function VolumeOsd() {
  const volume = useIsland((s) => s.volume);
  const level = volume?.muted ? 0 : (volume?.level ?? 0);
  return <LevelOsd glyph={<VolumeIcon volume={volume} />} level={level} />;
}

export function BrightnessOsd() {
  const level = useIsland((s) => s.brightness) ?? 0;
  return <LevelOsd glyph={<BrightnessIcon level={level} />} level={level} />;
}

export function PrivacyOsd() {
  const privacy = useIsland((s) => s.privacy);
  return (
    <div className="flex h-full items-center gap-2 px-3">
      {privacy.camera.length ? (
        <Camera {...icon} className="shrink-0 text-danger" />
      ) : (
        <Mic {...icon} className="shrink-0 text-danger" />
      )}
      <span className="min-w-0 flex-1 truncate text-13 text-fg">{privacyLabel(privacy)}</span>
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
  const devices = useIsland((s) => s.devices);
  const accounts = useIsland((s) => s.settings.mail.accounts);
  const told = useIsland((s) => s.settings.meeting.told);
  const shelfOn = useIsland((s) => s.settings.modules.shelf);
  const now = useNow(1000, alert?.kind === "event");
  const { dismissAlert, timerStart, set } = useIsland.getState();
  if (!alert) return null;

  let tile: ReactNode;
  let title: string;
  let detail: ReactNode;
  let actions: ReactNode = null;
  let onClick: (() => void) | null = null;

  /** A button inside the alert acts, then dismisses it. */
  const act = (fn: () => void) => (e: MouseEvent) => {
    e.stopPropagation();
    dismissAlert();
    fn();
  };

  switch (alert.kind) {
    case "battery-low":
      tile = <BatteryWarning {...icon} className="text-danger" />;
      title = "Battery low";
      detail = `${power?.percent ?? 0}% left`;
      if (power?.secondsLeft) detail += ` · about ${duration(power.secondsLeft)}`;
      break;

    case "timer-done":
      tile = <TimerOff {...icon} className="text-fg-2" />;
      title = "Timer done";
      detail = `${timerLabel(timer.durationMs)} timer finished`;
      actions = <Button onClick={act(timerStart)}>Again</Button>;
      break;

    case "notification":
      tile = <AlertNoticeIcon src={alert.icon} app={alert.app} appId={alert.appId} />;
      title = alert.title || alert.app;
      detail = alert.title ? [alert.app, alert.body].filter(Boolean).join(" · ") : alert.body;
      break;

    case "mail": {
      // Plain text from strangers: rendered as text nodes only.
      const [first] = alert.mails;
      const groups = byAccount(accounts, alert.mails);
      const label = (
        <span className="inline-flex max-w-full items-center gap-1.5 align-bottom">
          {groups.map(({ account, mails }) => (
            <span key={account.email} className="inline-flex min-w-0 shrink items-center gap-1.5">
              <AccountDot color={account.color} />
              <span className="truncate">
                {account.name}
                {alert.mails.length > 1 && groups.length > 1 && ` ${mails.length}`}
              </span>
            </span>
          ))}
        </span>
      );
      tile = <MailIcon {...icon} className="text-fg-2" />;
      if (alert.mails.length === 1) {
        title = first.from;
        detail = (
          <span className="flex min-w-0 items-center gap-1.5">
            <span className="max-w-[40%] shrink-0 truncate">{label}</span>
            <span aria-hidden className="text-fg-muted">·</span>
            <span className="min-w-0 flex-1 truncate">{first.subject || "No subject"}</span>
          </span>
        );
        onClick = () => commands.desk({ at: "mail", account: first.account, thread: first.thread, subject: first.subject });
      } else {
        title = `${alert.mails.length} new mails`;
        detail = label;
        onClick = () => set({ open: true, panel: "tabs", tab: "mail", tabAsked: true });
      }
      break;
    }

    case "mail-failed":
      tile = <CircleAlert {...icon} className="text-danger" />;
      title = "Mail not sent";
      detail = [alert.to, alert.reason === "offline" ? "no connection" : alert.reason === "unsure" ? "it may have gone out" : null]
        .filter(Boolean)
        .join(" · ");
      actions = (
        <Button variant="primary" onClick={act(() => commands.desk({ at: "inbox" }))}>
          Look
        </Button>
      );
      break;

    case "day":
      tile = <CalendarCheck {...icon} className="text-fg-2" />;
      title = alert.today > 0 ? `${alert.today} to do today` : `${alert.all} to do`;
      detail = alert.today > 0 && alert.all > alert.today ? `And ${alert.all - alert.today} more, from your mails and calls` : "From your mails and calls";
      onClick = () => set({ open: true, panel: "tabs", tab: "today", tabAsked: true });
      break;

    case "event": {
      // Plain text from strangers: rendered as text nodes only.
      const e = alert.event;
      const when = startsIn(e, now);
      tile = (
        <motion.span {...ring}>
          <CalendarClock {...icon} className="text-fg" />
        </motion.span>
      );
      title = e.title;
      detail = [when === "Now" ? "Starts now" : `Starts ${when}`, e.call ?? e.place, alert.more > 0 && `and ${alert.more} more`].filter(Boolean).join(" · ");
      onClick = () => set({ open: true, panel: "tabs", tab: "today", tabAsked: true });
      actions = (
        <>
          {e.call && (
            <Button variant="primary" onClick={act(() => commands.calendarJoin(e.id))}>
              Join
            </Button>
          )}
          {/* Closed once it has begun, it is not wanted. */}
          <IconButton label="Close" onClick={act(() => alert.now && commands.calendarClose(e.id))}>
            <X {...icon} />
          </IconButton>
        </>
      );
      break;
    }

    case "call-quiet":
      tile = <MicOff {...icon} className="text-fg-2" />;
      title = "Is the call over?";
      detail = "Nobody is speaking";
      actions = (
        <>
          <Button onClick={act(commands.meetingGoOn)}>Go on</Button>
          <Button variant="primary" onClick={act(commands.meetingStop)}>
            Stop
          </Button>
        </>
      );
      break;

    case "call": {
      const meetings = { open: true, panel: "tabs", tab: "dictation", tabAsked: true, dictationView: "meetings" } as const;
      tile = <Mic {...icon} className="text-fg-2" />;
      title = `Call in ${alert.site ?? alert.name}`;
      detail = "Record and make notes";
      onClick = () => set(meetings);
      actions = (
        <>
          <Button variant="primary" onClick={act(() => (told ? commands.meetingStart(alert.pid) : set({ ...meetings, meetingAsk: true })))}>
            Record
          </Button>
          <IconButton label="Not now" onClick={act(() => commands.meetingIgnore(alert.name))}>
            <X {...icon} />
          </IconButton>
        </>
      );
      break;
    }

    case "call-begun":
      tile = <Mic {...icon} className="text-danger" />;
      title = "Recording this call";
      detail = `${alert.name} · stops when it ends`;
      actions = <Button onClick={act(commands.meetingStop)}>Stop</Button>;
      break;

    case "notes":
      tile = <FileText {...icon} className="text-fg-2" />;
      title = alert.title;
      detail = alert.yours > 0 ? `Notes are ready · ${alert.yours} for you to do` : "Notes are ready";
      onClick = () => commands.desk({ at: "meetings", id: alert.call });
      break;

    case "download-done":
      tile = <Download {...icon} className="text-fg-2" />;
      title = "Downloaded";
      detail = `${alert.name} · ${bytes(alert.bytes)}`;
      actions = (
        <>
          {shelfOn && <Button onClick={act(() => commands.shelfAdd([alert.path]))}>Keep</Button>}
          <Button variant="primary" onClick={act(() => commands.openPath(alert.path))}>
            Open
          </Button>
        </>
      );
      break;

    case "meeting": {
      const { path, end } = alert;
      const failed = end === "disk" || end === "folder";
      tile = failed || !alert.you || !alert.others ? (
        <MicOff {...icon} className={failed ? "text-danger" : "text-fg-2"} />
      ) : (
        <Mic {...icon} className="text-fg-2" />
      );
      title = end === "folder" ? "Not recorded" : end === "disk" ? "Recording stopped" : "Call saved";
      const quiet = !alert.you && !alert.others ? "either side" : !alert.you ? "you" : !alert.others ? (alert.app ?? "the others") : null;
      detail =
        end === "folder"
          ? "The file could not be made"
          : end === "disk"
            ? `Could not write more. The first ${clock(alert.lengthMs)} are kept`
            : [clock(alert.lengthMs), end === "limit" && "it ends after 4 hours", end === "quiet" && "nobody spoke any more", quiet ? `nothing heard from ${quiet}` : alert.transcript && "writing the last lines"]
                .filter(Boolean)
                .join(" · ");
      if (path) {
        actions = (
          <Button variant="primary" onClick={act(() => commands.desk({ at: "meetings", id: path.split(/[\\/]/).pop() }))}>
            Show
          </Button>
        );
      }
      break;
    }

    case "storage-low":
      tile = <HardDrive {...icon} className="text-danger" />;
      title = "Storage low";
      detail = `${Math.max(0, Math.round(alert.percent))}% free · ${bytes(alert.free)}`;
      actions = (
        <Button
          variant="primary"
          onClick={act(() => {
            set({ open: true, panel: "cleanup" });
            commands.storageRefresh(60_000);
          })}
        >
          Clean
        </Button>
      );
      break;

    case "storage-freed": {
      tile = <BrushCleaning {...icon} className="text-live" />;
      title = `Freed ${bytes(alert.freed)}`;
      const first = alert.skipped[0];
      detail = first
        ? `${first.name} waited: ${first.reason.toLowerCase()}${alert.skipped.length > 1 ? ` and ${alert.skipped.length - 1} more` : ""}`
        : "Caches cleared";
      break;
    }

    case "device": {
      const battery = devices.find((d) => d.id === alert.deviceId)?.battery ?? null;
      tile = <Headphones {...icon} className={alert.connected ? "text-fg-2" : "text-fg-muted"} />;
      title = alert.name;
      detail = alert.connected
        ? battery !== null
          ? `Connected · ${battery}%`
          : "Connected"
        : "Disconnected";
      break;
    }
  }

  return (
    <div
      className="flex h-full items-center gap-3 px-4"
      onClick={(e) => {
        e.stopPropagation();
        dismissAlert();
        onClick?.();
      }}
    >
      <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-raised">{tile}</span>
      <span className="min-w-0 flex-1">
        <span className="block truncate text-14 font-medium text-fg">{title}</span>
        <span className="block truncate text-13 text-fg-2">{detail}</span>
      </span>
      {actions && <span className="flex shrink-0 gap-2">{actions}</span>}
    </div>
  );
}

function AlertNoticeIcon({
  src,
  app,
  appId,
}: {
  src: string | null;
  app: string;
  appId?: string | null;
}) {
  const apps = useIsland((s) => s.apps);
  const matchedId = noticeApps(apps)({ app, appId })?.id;
  const cached = useIsland((s) => (matchedId ? s.appIcons[matchedId] : undefined));
  useEffect(() => {
    if (!src && matchedId) loadAppIcons([matchedId]);
  }, [src, matchedId]);
  const raw = src ?? cached;
  const fitted = useFittedIcon(raw);

  if (fitted?.tile) {
    return (
      <img
        src={fitted.url}
        alt=""
        draggable={false}
        className="size-10 rounded-xl object-cover"
      />
    );
  }
  if (raw) {
    return (
      <img
        src={fitted?.url ?? raw}
        alt=""
        draggable={false}
        className="size-6 object-contain"
      />
    );
  }
  return <Bell {...icon} className="text-fg-2" />;
}

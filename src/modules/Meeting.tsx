// Recording a call (PLAN.md section 16). The bar with the red dot, the time,
// both levels, Pause and Stop is in view from the first to the last second:
// as the pill, or on top of whatever is open. Beside a short view (volume, an
// alert) there is only room for the dot and the time.
//
// Starting, choosing what to record and the recordings on this PC are under
// "Meetings" in the Dictation tab.
import { AppWindow, FolderOpen, Mic, Pause, Play, Square, Trash } from "lucide-react";
import { useEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { Button, Chip, IconButton, icon } from "../island/ui";
import { commands, onLevels } from "../lib/bridge";
import { ago, clock, cn } from "../lib/format";
import { useNow } from "../lib/hooks";
import { useIsland, type CallApp, type Meeting, type MeetingSide, type SavedMeeting } from "../store/island";

export const MEETING_BAR = { w: 240, h: 36, r: 18 };
/** The bubble with the dot and up to "1:02:45". */
export const MEETING_BUBBLE = 84;

/** The microphone's name without the driver's. */
const short = (name: string | null) => name?.replace(/\s*\(.*\)$/, "") ?? null;

/** Red while something is recorded, grey in a pause, and how long it is. */
function DotAndTime() {
  const { phase, sinceMs, lengthMs } = useIsland((s) => s.meeting);
  const live = phase === "recording";
  const now = useNow(500, live);
  return (
    <span className="flex items-center gap-2">
      <span className={cn("size-1.5 shrink-0 rounded-full", live ? "bg-danger" : "bg-fg-muted")} />
      <span className={cn("font-mono text-12 tabular", live ? "text-fg" : "text-fg-2")}>
        {clock(live ? Math.max(0, now - sinceMs) : lengthMs)}
      </span>
    </span>
  );
}

export function MeetingBubble() {
  return <DotAndTime />;
}

/** A click here must not open the panel, or press what is under it. */
const act = (fn: () => void) => (e: MouseEvent) => {
  e.stopPropagation();
  fn();
};

export function MeetingBar() {
  const phase = useIsland((s) => s.meeting.phase);
  const live = phase === "recording";
  return (
    <div
      role="group"
      aria-label={live ? "Recording the call" : "Recording paused"}
      className="flex shrink-0 items-center gap-2.5 pr-1.5 pl-3"
      style={{ width: MEETING_BAR.w, height: MEETING_BAR.h }}
    >
      <DotAndTime />
      <span className="flex min-w-0 flex-1 flex-col gap-1">
        {live ? (
          <>
            <Level side={0} />
            <Level side={1} />
          </>
        ) : (
          <span className="text-12 text-fg-2">Paused</span>
        )}
      </span>
      <span className="flex shrink-0 items-center">
        <IconButton
          label={live ? "Pause recording" : "Resume recording"}
          className="size-7"
          onClick={act(() => commands.meetingPause(live))}
        >
          {live ? <Pause {...icon} /> : <Play {...icon} />}
        </IconButton>
        <IconButton label="Stop recording" className="size-7" onClick={act(commands.meetingStop)}>
          <Square size={14} strokeWidth={1.5} className="fill-current" />
        </IconButton>
      </span>
    </div>
  );
}

/** How loud one side is. Set directly at each reading, like the waveforms, and
 *  without a transition: that would draw frames all through the call. */
function Level({ side, className }: { side: 0 | 1; className?: string }) {
  const bar = useRef<HTMLSpanElement>(null);
  useEffect(
    () =>
      onLevels((levels) => {
        if (bar.current) bar.current.style.transform = `scaleX(${levels[side].toFixed(3)})`;
      }),
    [side],
  );
  return (
    <span className={cn("h-0.5 overflow-hidden rounded-full bg-raised-3", className)} aria-hidden>
      <span ref={bar} className="block h-full origin-left rounded-full bg-fg" style={{ transform: "scaleX(0)" }} />
    </span>
  );
}

/* ---------- The Meetings view ---------- */

export function Meetings() {
  const meeting = useIsland((s) => s.meeting);
  const told = useIsland((s) => s.settings.meeting.told);
  const [pick, setPick] = useState<number | null>(null);
  const [asking, setAsking] = useState(false);
  const apps = useCallApps();
  if (meeting.phase !== "off") return <Running meeting={meeting} apps={apps} />;
  const start = () => {
    if (!told && !asking) return setAsking(true);
    commands.meetingStart(pick, asking);
    setAsking(false);
  };
  if (asking) return <Consent onStart={start} onCancel={() => setAsking(false)} />;
  const found = apps.find((a) => a.call);
  const chosen = pick !== null && (pick === 0 || apps.some((a) => a.pid === pick)) ? pick : (found?.pid ?? 0);
  return (
    <>
      <div className="flex flex-col gap-2 rounded-xl bg-raised p-3">
        <div className="flex items-center gap-3">
          <span className="min-w-0 flex-1">
            <span className="block text-13 text-fg">Record a call</span>
            <span className="block text-12 text-fg-muted">Your microphone and the others, as two sound files</span>
          </span>
          <Button variant="primary" onClick={start}>
            Record
          </Button>
        </div>
        <Others apps={apps} chosen={chosen} onPick={setPick} />
      </div>
      <Saved />
    </>
  );
}

/** Shown before the first recording. */
const ASK = "Is it OK with everyone if I record this call to make notes? The recording stays on my PC.";

function Consent({ onStart, onCancel }: { onStart: () => void; onCancel: () => void }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="flex flex-col gap-3 rounded-xl bg-raised p-3">
      <div>
        <span className="block text-14 font-medium text-fg">Ask before you record</span>
        <span className="mt-1 block text-13 text-fg-2">
          In many places everyone in a call has to agree to being recorded. Notch does not tell them, so ask first or
          paste this in the chat:
        </span>
      </div>
      <div className="flex items-center gap-2 rounded-lg bg-raised-2 py-2 pr-2 pl-3">
        <span className="min-w-0 flex-1 text-13 text-fg">{ASK}</span>
        <Button
          onClick={() => {
            commands.meetingCopy(ASK);
            setCopied(true);
          }}
        >
          {copied ? "Copied" : "Copy"}
        </Button>
      </div>
      <span className="text-12 text-fg-muted">
        Muting yourself in the call does not mute this. Use Pause for that
      </span>
      <div className="flex justify-end gap-2">
        <Button onClick={onCancel}>Cancel</Button>
        <Button variant="primary" onClick={onStart}>
          They agreed, record
        </Button>
      </div>
    </div>
  );
}

/** The apps with sound now, looked up again while they are shown. */
function useCallApps() {
  const [apps, setApps] = useState<CallApp[]>([]);
  useEffect(() => {
    let live = true;
    const look = () =>
      void commands.meetingApps().then((found) => {
        if (live) setApps(found);
      });
    look();
    const id = setInterval(look, 2000);
    return () => {
      live = false;
      clearInterval(id);
    };
  }, []);
  return apps;
}

/** Which sound counts as the others. */
function Others({ apps, chosen, onPick }: { apps: CallApp[]; chosen: number; onPick: (pid: number) => void }) {
  return (
    <div role="group" aria-label="Whose sound to record" className="-ml-1 flex flex-wrap gap-1">
      {[...apps.slice(0, 4), { pid: 0, name: "All PC sound" }].map((a) => (
        <Chip key={a.pid} selected={a.pid === chosen} onClick={() => onPick(a.pid)} className="max-w-40 truncate">
          {a.name}
        </Chip>
      ))}
    </div>
  );
}

const TROUBLE: Record<string, string> = {
  "no-mic": "No microphone found",
  "mic-blocked": "Microphone access is off in Windows settings",
  "mic-busy": "Another app keeps the microphone to itself",
  mic: "The microphone did not start",
  sound: "Windows gives no access to the sound",
};

function Running({ meeting, apps }: { meeting: Meeting; apps: CallApp[] }) {
  const { you, others, pick, app } = meeting;
  // The app that is recorded stays in the list while it is silent.
  const listed =
    app !== null && !apps.some((a) => a.pid === app)
      ? [{ pid: app, name: others.name ?? "The call", call: true }, ...apps]
      : apps;
  return (
    <div className="flex flex-col gap-3 rounded-xl bg-raised p-3">
      <SideRow side={0} label="You" glyph={<Mic {...icon} />} about={you} name={short(you.name)} />
      <SideRow
        side={1}
        label="Others"
        glyph={<AppWindow {...icon} />}
        about={others}
        name={others.name ?? "All PC sound"}
        trouble={others.trouble === "gone" ? `${others.name ?? "The call"} has closed` : null}
      />
      <Others apps={listed} chosen={pick === 0 ? 0 : (app ?? (others.trouble === "gone" ? -1 : 0))} onPick={commands.meetingPick} />
      <span className="text-12 text-fg-muted">Muting yourself in the call does not mute this. Use Pause for that</span>
    </div>
  );
}

function SideRow({
  side,
  label,
  glyph,
  about,
  name,
  trouble,
}: {
  side: 0 | 1;
  label: string;
  glyph: ReactNode;
  about: MeetingSide;
  name: string | null;
  trouble?: string | null;
}) {
  const wrong = trouble ?? (about.trouble && (TROUBLE[about.trouble] ?? "No sound"));
  return (
    <div className="flex items-center gap-3">
      <span className="shrink-0 text-fg-2">{glyph}</span>
      <span className="min-w-0 flex-1">
        <span className="block truncate text-13 text-fg">
          {label} <span className="text-fg-muted">{name}</span>
        </span>
        <span role="status" className={cn("block truncate text-12", wrong ? "text-danger" : "text-fg-muted")}>
          {wrong || (about.heard ? "Recording" : "Nothing heard yet")}
        </span>
      </span>
      <Level side={side} className="w-28 shrink-0" />
    </div>
  );
}

/** The recordings on this PC. */
function Saved() {
  const all = useIsland((s) => s.savedMeetings);
  const now = useNow(30_000);
  /** Asked once more before this one goes. */
  const [sure, setSure] = useState<string | null>(null);
  if (all.length === 0) return null;
  return (
    <>
      <ul
        aria-label="Recorded calls"
        data-no-drag
        onMouseLeave={() => setSure(null)}
        className="-mx-1 my-0 flex max-h-[132px] list-none flex-col gap-1 overflow-y-auto px-1 py-0 [scrollbar-width:none]"
      >
        {all.map((m) => (
          <SavedRow key={m.id} meeting={m} now={now} sure={sure === m.id} setSure={setSure} />
        ))}
      </ul>
      <span className="text-12 text-fg-muted">They stay on this PC until you delete them</span>
    </>
  );
}

function SavedRow({
  meeting,
  now,
  sure,
  setSure,
}: {
  meeting: SavedMeeting;
  now: number;
  sure: boolean;
  setSure: (id: string | null) => void;
}) {
  return (
    <li className="flex h-9 shrink-0 items-center gap-2 rounded-lg bg-raised pr-1 pl-2.5">
      <span className="min-w-0 flex-1 truncate text-13 text-fg">
        {meeting.app ?? "Recording"}
        <span className="pl-2 text-12 text-fg-muted">{ago(meeting.atMs, now)}</span>
      </span>
      <span className="font-mono text-12 text-fg-2 tabular">{clock(meeting.lengthMs)}</span>
      {sure ? (
        <Chip selected onClick={() => commands.meetingDelete(meeting.id)}>
          Delete
        </Chip>
      ) : (
        <span className="flex">
          <IconButton label="Show the files" className="size-7" onClick={() => commands.openPath(meeting.path)}>
            <FolderOpen size={14} strokeWidth={1.5} />
          </IconButton>
          <IconButton label="Delete" className="size-7" onClick={() => setSure(meeting.id)}>
            <Trash size={14} strokeWidth={1.5} />
          </IconButton>
        </span>
      )}
    </li>
  );
}

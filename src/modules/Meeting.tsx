// Recording a call (PLAN.md section 16). The bar with the red dot, the time,
// both levels, Pause and Stop is in view from the first to the last second:
// as the pill, or on top of whatever is open. Beside a short view (volume, an
// alert) there is only room for the dot and the time.
//
// Starting, choosing what to record, how far the transcript is and the calls on
// this PC are under "Meetings" in the Dictation tab.
import { AppWindow, Captions, FileText, FolderOpen, Mic, Pause, Play, RotateCw, Square, Trash, X } from "lucide-react";
import { useEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { Button, Chip, IconButton, Toggle, icon } from "../island/ui";
import { commands, onLevels } from "../lib/bridge";
import { ago, clock, cn } from "../lib/format";
import { useNow } from "../lib/hooks";
import { speechReady, useIsland, type CallApp, type Meeting, type MeetingSide, type SavedMeeting, type Settings } from "../store/island";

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
  const marked = useMarked();
  return (
    <div
      role="group"
      aria-label={live ? "Recording the call" : "Recording paused"}
      className="flex shrink-0 items-center gap-2.5 pr-1.5 pl-3"
      style={{ width: MEETING_BAR.w, height: MEETING_BAR.h }}
    >
      <DotAndTime />
      <span className="flex min-w-0 flex-1 flex-col gap-1">
        {marked ? (
          <span role="status" className="text-12 text-fg">
            Marked
          </span>
        ) : live ? (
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

/** True for a moment after a mark: with the shortcut nothing else shows that
 *  it was heard. */
function useMarked() {
  const marks = useIsland((s) => s.meeting.marks);
  const before = useRef(marks);
  const [marked, setMarked] = useState(false);
  useEffect(() => {
    const more = marks > before.current;
    before.current = marks;
    if (!more) return setMarked(false);
    setMarked(true);
    const id = setTimeout(() => setMarked(false), 1500);
    return () => clearTimeout(id);
  }, [marks]);
  return marked;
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
  const { told, keepSound } = useIsland((s) => s.settings.meeting);
  const ready = useIsland(speechReady) === "ok";
  const [pick, setPick] = useState<number | null>(null);
  // The question about a call that began can lead here.
  const asked = useIsland((s) => s.meetingAsk);
  const noticed = useIsland((s) => s.noticedCall);
  const [asking, setAsking] = useState<Asking>(null);
  const apps = useCallApps();
  useEffect(() => () => useIsland.getState().set({ meetingAsk: false }), []);
  if (meeting.phase !== "off") return <Running meeting={meeting} apps={apps} />;
  const start = () => (told ? commands.meetingStart(pick) : setAsking("now"));
  if (asking || asked) {
    return (
      <Consent
        asking={asking ?? "now"}
        pick={pick}
        onDone={() => {
          setAsking(null);
          useIsland.getState().set({ meetingAsk: false });
        }}
      />
    );
  }
  const found = apps.find((a) => a.call);
  const chosen = pick !== null && (pick === 0 || apps.some((a) => a.pid === pick)) ? pick : (found?.pid ?? 0);
  return (
    <>
      <div className="flex flex-col gap-2 rounded-xl bg-raised p-3">
        <div className="flex items-center gap-3">
          <span className="min-w-0 flex-1">
            <span className="block truncate text-13 text-fg">{noticed ? `Call in ${noticed.site ?? noticed.name}` : "Record a call"}</span>
            <span className="block text-12 text-fg-muted">
              {ready ? "Written down on this PC while you talk" : "Only the sound: there is no speech engine on this PC"}
            </span>
          </span>
          <Button variant="primary" onClick={start}>
            Record
          </Button>
        </div>
        <Others apps={apps} chosen={chosen} onPick={setPick} />
        <AutoRow onAsk={() => setAsking("auto")} />
        <NeverList />
        {ready && (
          <div className="flex items-center gap-3">
            <span className="min-w-0 flex-1">
              <span className="block text-13 text-fg">Keep the sound</span>
              <span className="block text-12 text-fg-muted">
                {keepSound ? "About 230 MB for an hour" : "It is deleted as soon as it is written down"}
              </span>
            </span>
            <Toggle
              label="Keep the sound"
              checked={keepSound}
              onChange={(keepSound) => commands.setSettings({ meeting: { keepSound } })}
            />
          </div>
        )}
      </div>
      <Saved />
    </>
  );
}

/** What the person is told about: a recording now, or every call from now on. */
export type Asking = null | "now" | "auto";

const AUTO: [Settings["meeting"]["auto"], string][] = [
  ["ask", "Ask me"],
  ["on", "Record it"],
  ["off", "Do nothing"],
];

/** What Notch does by itself when a call begins. `onAsk`: the person has not
 *  read yet what to know before recording. */
export function AutoRow({ onAsk }: { onAsk: () => void }) {
  const { auto, told } = useIsland((s) => s.settings.meeting);
  const now = auto === "on" && !told ? "ask" : auto;
  return (
    <div className="flex items-center gap-3">
      <span className="min-w-0 flex-1">
        <span className="block text-13 text-fg">When a call begins</span>
        {now === "on" && <span className="block text-12 text-fg-muted">It asks first when it may not be a meeting</span>}
      </span>
      <span role="group" aria-label="When a call begins" className="flex shrink-0">
        {AUTO.map(([id, label]) => (
          <Chip
            key={id}
            selected={id === now}
            className="px-2.5"
            onClick={() => (id === "on" && !told ? onAsk() : commands.setSettings({ meeting: { auto: id } }))}
          >
            {label}
          </Chip>
        ))}
      </span>
    </div>
  );
}

/** The apps whose calls are left alone. */
export function NeverList() {
  const never = useIsland((s) => s.settings.meeting.never);
  if (never.length === 0) return null;
  return (
    <div role="group" aria-label="Never recorded by itself" className="flex flex-wrap items-center gap-1.5">
      <span className="text-12 text-fg-muted">Never in</span>
      {never.map((name) => (
        <button
          key={name}
          type="button"
          title={`Take ${name} off this list`}
          onClick={() => commands.setSettings({ meeting: { never: never.filter((n) => n !== name) } })}
          className="flex h-6 items-center gap-1 rounded-md bg-raised-3 px-2 text-12 text-fg-2 hover:text-fg"
        >
          {name}
          <X size={12} strokeWidth={1.5} />
        </button>
      ))}
    </div>
  );
}

/** Shown before the first recording. */
const ASK = "Is it OK with everyone if I record this call to make notes? The recording stays on my PC.";

export function Consent({ asking, pick = null, onDone }: { asking: "now" | "auto"; pick?: number | null; onDone: () => void }) {
  const [copied, setCopied] = useState(false);
  const [always, setAlways] = useState(false);
  const agree = () => {
    // One change, so that the two are never saved apart.
    if (asking === "auto" || always) commands.setSettings({ meeting: { told: true, auto: "on" } });
    if (asking === "now") commands.meetingStart(pick, true);
    onDone();
  };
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
        {asking === "auto"
          ? "Notch starts by itself in Zoom, Teams, Google Meet and Slack huddles, and asks about other calls. It stops when the call ends. The red dot and the time are in view all along, with Pause and Stop"
          : "Muting yourself in the call does not mute this. Use Pause for that"}
      </span>
      {asking === "now" && (
        <div className="flex items-center gap-3">
          <span className="min-w-0 flex-1 text-13 text-fg">Record every meeting by itself from now on</span>
          <Toggle label="Record every meeting by itself from now on" checked={always} onChange={setAlways} />
        </div>
      )}
      <div className="flex justify-end gap-2">
        <Button onClick={onDone}>Cancel</Button>
        <Button variant="primary" onClick={agree}>
          {asking === "auto" ? "I will ask, switch it on" : "They agreed, record"}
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

/** Why the transcript waits. The sound is kept until it goes on. */
const WAITS: Record<string, string> = {
  later: "This PC is too slow for it now. It comes after the call",
  disk: "It could not be saved. Is the disk full?",
  "no-engine": "The speech engine is gone. The sound is kept",
  "no-model": "The speech model is gone. The sound is kept",
};
const waits = (why: string) => WAITS[why] ?? "The speech engine has a problem. The sound is kept";

function Running({ meeting, apps }: { meeting: Meeting; apps: CallApp[] }) {
  const { you, others, pick, app } = meeting;
  const auto = useIsland((s) => s.settings.meeting.auto);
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
      <TranscriptRow meeting={meeting} />
      <Others apps={listed} chosen={pick === 0 ? 0 : (app ?? (others.trouble === "gone" ? -1 : 0))} onPick={commands.meetingPick} />
      <span className="text-12 text-fg-muted">
        {meeting.call ? "It stops when the call ends. " : ""}Muting yourself in the call does not mute this. Use Pause for that
      </span>
      {meeting.call && auto === "on" && (
        <Chip
          selected={false}
          className="-ml-2 self-start"
          onClick={() => {
            commands.meetingIgnore(meeting.call!, true);
            commands.meetingStop();
          }}
        >
          Stop, and never record {meeting.call}
        </Chip>
      )}
    </div>
  );
}

function TranscriptRow({ meeting: { transcript } }: { meeting: Meeting }) {
  const hotkey = useIsland((s) => s.settings.meeting.markHotkey);
  const works = useIsland((s) => s.markHotkey?.ok ?? true);
  const trouble = transcript?.trouble;
  return (
    <div className="flex items-center gap-3">
      <span className="shrink-0 text-fg-2">
        <FileText {...icon} />
      </span>
      <span className="min-w-0 flex-1">
        <span className="block text-13 text-fg">Transcript</span>
        <span
          role="status"
          className={cn("block text-12", trouble && trouble !== "later" ? "text-danger" : "text-fg-muted")}
        >
          {!transcript
            ? "No speech engine on this PC, only the sound is kept"
            : trouble
              ? waits(trouble)
              : transcript.upToMs
                ? `Written down up to ${clock(transcript.upToMs)}`
                : "The first lines come after a minute"}
        </span>
      </span>
      <span className="flex shrink-0">
        <Chip selected={false} title={hotkey && works ? `Or press ${hotkey}` : undefined} onClick={commands.meetingMark}>
          Mark
        </Chip>
        {!!transcript?.upToMs && (
          <Chip selected={false} onClick={() => commands.meetingOpen(null)}>
            Open
          </Chip>
        )}
      </span>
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

/** The calls on this PC. */
function Saved() {
  const all = useIsland((s) => s.savedMeetings);
  const now = useNow(30_000);
  const ready = useIsland(speechReady) === "ok";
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
          <SavedRow key={m.id} meeting={m} now={now} ready={ready} sure={sure === m.id} setSure={setSure} />
        ))}
      </ul>
      <span className="text-12 text-fg-muted">They stay on this PC until you delete them</span>
    </>
  );
}

function SavedRow({
  meeting,
  now,
  ready,
  sure,
  setSure,
}: {
  meeting: SavedMeeting;
  now: number;
  /** There is an engine to transcribe with. */
  ready: boolean;
  sure: boolean;
  setSure: (id: string | null) => void;
}) {
  const { transcript, leftMs } = meeting;
  const state =
    transcript === "working"
      ? "writing it down"
      : transcript === "left"
        ? `${clock(Math.max(1000, leftMs))} not written down`
        : transcript === "empty"
          ? "no words found"
          : meeting.writing
            ? "writing the notes"
            : ago(meeting.atMs, now);
  const again = transcript === "left" ? "Write down the rest" : "Write it down";
  return (
    <li className="flex h-9 shrink-0 items-center gap-2 rounded-lg bg-raised pr-1 pl-2.5">
      <span title={meeting.digest?.summary} className="min-w-0 flex-1 truncate text-13 text-fg">
        {meeting.event || meeting.digest?.title || (meeting.app ?? "Recording")}
        <span className={cn("pl-2 text-12", transcript === "left" ? "text-danger" : "text-fg-muted")}>{state}</span>
      </span>
      <span className="font-mono text-12 text-fg-2 tabular">{clock(meeting.lengthMs)}</span>
      {sure ? (
        <Chip selected onClick={() => commands.meetingDelete(meeting.id)}>
          Delete
        </Chip>
      ) : (
        <span className="flex">
          {ready && (transcript === "left" || transcript === "none") && (
            <IconButton label={again} className="size-7" onClick={() => commands.meetingTranscribe(meeting.id)}>
              {transcript === "left" ? <RotateCw size={14} strokeWidth={1.5} /> : <Captions size={14} strokeWidth={1.5} />}
            </IconButton>
          )}
          {transcript === "done" && (
            <IconButton
              label={meeting.digest ? "Open the notes" : "Open the transcript"}
              className="size-7"
              onClick={() => commands.desk({ at: "meetings", id: meeting.id })}
            >
              <FileText size={14} strokeWidth={1.5} />
            </IconButton>
          )}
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

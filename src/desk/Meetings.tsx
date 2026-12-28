// Calls: what Notch does when one begins, the recorded ones, and the notes of
// each: the summary, what there is to do, and every line that was said.
import { ArrowLeft, Copy, FileText, Flag, FolderOpen, Pause, Play, RotateCw, Square, Trash2 } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { enter, slide, stagger } from "../island/motion";
import { Struck, Tick, Unfold } from "../island/parts";
import { Button, Chip, IconButton, Toggle, icon } from "../island/ui";
import { commands, type Said } from "../lib/bridge";
import { clock, cn } from "../lib/format";
import { useNow } from "../lib/hooks";
import { AutoRow, Consent, NeverList, type Asking } from "../modules/Meeting";
import { recordingMeeting, speechReady, useIsland, type DigestItem, type SavedMeeting } from "../store/island";
import { Card, Empty, Tabs, longDate, shortDate } from "./parts";
import { go, toast } from "./store";

export function Meetings({ id }: { id: string | null }) {
  const saved = useIsland((s) => s.savedMeetings);
  const one = id === null ? undefined : saved.find((m) => m.id === id);
  return one ? <Call key={one.id} call={one} /> : <List calls={saved} />;
}

/* ---------- All of them ---------- */

function List({ calls }: { calls: SavedMeeting[] }) {
  const { told, summary } = useIsland((s) => s.settings.meeting);
  const module = useIsland((s) => s.settings.modules.dictation);
  const recording = useIsland(recordingMeeting);
  const [asking, setAsking] = useState<Asking>(null);
  const now = useNow(60_000);
  return (
    <Card>
      <header className="flex h-14 shrink-0 items-center gap-3 pr-3 pl-5">
        <h1 className="m-0 flex-1 text-16 font-medium text-fg">Calls</h1>
        {module && !recording && !asking && (
          <Button onClick={() => (told ? commands.meetingStart(null) : setAsking("now"))}>Record now</Button>
        )}
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto px-5 pb-5">
        <div className="mx-auto flex max-w-[760px] flex-col gap-4">
          {recording && <Running />}
          {!module ? (
            <div className="flex items-center gap-4 rounded-2xl bg-raised-2 p-4">
              <p className="m-0 flex-1 text-13 text-fg-2">Recording calls is part of dictation, which is off</p>
              <Button variant="primary" onClick={() => commands.setSettings({ modules: { dictation: true } })}>
                Switch on
              </Button>
            </div>
          ) : asking ? (
            <Consent asking={asking} onDone={() => setAsking(null)} />
          ) : (
            <div className="flex flex-col gap-3 rounded-2xl bg-raised-2 p-4">
              <AutoRow onAsk={() => setAsking("auto")} />
              <NeverList />
              <div className="flex items-center gap-3">
                <span className="min-w-0 flex-1">
                  <span className="block text-13 text-fg">Write notes after a call</span>
                  <span className="block text-12 text-fg-muted">A summary and what there is to do, made on this PC</span>
                </span>
                <Toggle label="Write notes after a call" checked={summary} onChange={(summary) => commands.setSettings({ meeting: { summary } })} />
              </div>
            </div>
          )}
          {calls.length === 0 ? (
            <Empty glyph={<FileText {...icon} />} title="No calls yet" detail="Recorded calls show up here with their notes. They stay on this PC until you delete them" />
          ) : (
            <ul aria-label="Recorded calls" className="-mx-2 my-0 flex list-none flex-col p-0">
              {calls.map((m, i) => (
                <motion.li key={m.id} initial={{ opacity: 0, x: -12 }} animate={{ opacity: 1, x: 0 }} transition={stagger(i)}>
                  <button
                    type="button"
                    onClick={() => go({ at: "meetings", id: m.id })}
                    className="flex min-h-14 w-full items-center gap-4 rounded-xl px-2 py-2 text-left transition-colors duration-150 ease-out hover:bg-raised-2"
                  >
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-14 text-fg">{titleOf(m)}</span>
                      <span className="block truncate text-13 text-fg-muted">{m.digest?.summary || stateOf(m) || "No notes"}</span>
                    </span>
                    <span className="shrink-0 font-mono text-12 text-fg-2 tabular">{clock(m.lengthMs)}</span>
                    <time title={longDate(m.atMs)} className="w-14 shrink-0 text-right text-12 text-fg-muted tabular">
                      {shortDate(m.atMs, now)}
                    </time>
                  </button>
                </motion.li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </Card>
  );
}

/** The calendar knows best what it was. */
const titleOf = (m: SavedMeeting) => m.event || m.digest?.title || (m.app ? `Call in ${m.app}` : "Recording");

/** What is still being done, or could not be. */
function stateOf(m: SavedMeeting) {
  if (m.transcript === "working") return "Writing down what was said";
  if (m.writing) return "Writing the notes";
  if (m.transcript === "empty") return "No words were found in it";
  if (m.transcript === "none") return "Only the sound is there";
  if (m.transcript === "left") return `${clock(Math.max(1000, m.leftMs))} of it is not written down`;
  return null;
}

function Running() {
  const { phase, sinceMs, lengthMs } = useIsland((s) => s.meeting);
  const live = phase === "recording";
  const now = useNow(500, live);
  return (
    <div role="status" className="flex items-center gap-3 rounded-2xl bg-raised-2 py-2 pr-2 pl-4">
      <span className={cn("size-1.5 rounded-full", live ? "bg-danger" : "bg-fg-muted")} />
      <span className="flex-1 text-13 text-fg">{live ? "Recording a call" : "Paused"}</span>
      <span className="font-mono text-12 text-fg tabular">{clock(live ? Math.max(0, now - sinceMs) : lengthMs)}</span>
      <IconButton label={live ? "Pause recording" : "Resume recording"} onClick={() => commands.meetingPause(live)}>
        {live ? <Pause {...icon} /> : <Play {...icon} />}
      </IconButton>
      <IconButton label="Stop recording" onClick={commands.meetingStop}>
        <Square size={14} strokeWidth={1.5} className="fill-current" />
      </IconButton>
    </div>
  );
}

/* ---------- One of them ---------- */

function Call({ call: m }: { call: SavedMeeting }) {
  const [view, setView] = useState<"notes" | "said">("notes");
  const [sure, setSure] = useState(false);
  const [at, setAt] = useState<number | null>(null);
  const ready = useIsland(speechReady) === "ok";
  const writer = useIsland((s) => s.writerInstalled);
  const said = useSaid(m);
  const state = stateOf(m);
  const show = (second: number) => {
    setAt(second);
    setView("said");
  };
  return (
    <Card>
      <header className="flex h-14 shrink-0 items-center gap-1 px-3">
        <IconButton label="All calls" onClick={() => go({ at: "meetings", id: null })}>
          <ArrowLeft {...icon} />
        </IconButton>
        <span className="flex-1" />
        {sure ? (
          <>
            <span className="pr-2 text-13 text-fg-2">Delete the call and its notes for good?</span>
            <Button onClick={() => setSure(false)}>Keep</Button>
            <Button
              variant="primary"
              className="ml-1"
              onClick={() => {
                commands.meetingDelete(m.id);
                go({ at: "meetings", id: null });
              }}
            >
              Delete
            </Button>
          </>
        ) : (
          <>
            {m.digest && (
              <IconButton
                label="Copy the notes"
                onClick={() => {
                  commands.meetingCopy(asText(m));
                  toast("Notes copied");
                }}
              >
                <Copy {...icon} />
              </IconButton>
            )}
            {writer && m.transcript === "done" && !m.writing && (
              <IconButton label={m.digest ? "Write the notes again" : "Write the notes"} onClick={() => commands.meetingNotes(m.id)}>
                <RotateCw {...icon} />
              </IconButton>
            )}
            <IconButton label="Show the files" onClick={() => commands.openPath(m.path)}>
              <FolderOpen {...icon} />
            </IconButton>
            <IconButton label="Delete" onClick={() => setSure(true)}>
              <Trash2 {...icon} />
            </IconButton>
          </>
        )}
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto px-5 pb-6">
        <div className="mx-auto flex max-w-[760px] flex-col gap-4">
          <div className="flex items-end justify-between gap-4">
            <div className="min-w-0">
              <h1 className="m-0 text-16 font-medium text-balance text-fg select-text">{titleOf(m)}</h1>
              <p className="m-0 mt-0.5 text-12 text-fg-muted">{[longDate(m.atMs), clock(m.lengthMs), (m.event || m.digest?.title) && m.app].filter(Boolean).join(" · ")}</p>
            </div>
            <Tabs
              label="What to show"
              value={view}
              onChange={setView}
              tabs={[
                { id: "notes", label: "Notes" },
                { id: "said", label: "Transcript" },
              ]}
            />
          </div>
          <Unfold show={!!state}>
            <div role="status" className="flex items-center gap-3 rounded-xl bg-raised-2 px-4 py-2.5 text-13 text-fg-2">
              <span className="flex-1">{state}</span>
              {ready && (m.transcript === "left" || m.transcript === "none") && (
                <Button onClick={() => commands.meetingTranscribe(m.id)}>{m.transcript === "left" ? "Write down the rest" : "Write it down"}</Button>
              )}
            </div>
          </Unfold>
          <AnimatePresence mode="wait" initial={false} custom={view === "said" ? 1 : -1}>
            <motion.div key={view} custom={view === "said" ? 1 : -1} variants={slide} initial="enter" animate="center" exit="exit">
              {view === "said" ? <Transcript said={said} at={at} /> : <Notes call={m} onShow={show} />}
            </motion.div>
          </AnimatePresence>
        </div>
      </div>
    </Card>
  );
}

function Notes({ call: m, onShow }: { call: SavedMeeting; onShow: (second: number) => void }) {
  const writer = useIsland((s) => s.writerInstalled);
  if (!m.digest) {
    if (m.writing || m.transcript !== "done") return null;
    return (
      <Empty glyph={<FileText {...icon} />} title="No notes yet" detail={writer ? undefined : "The text model that writes them is not on this PC. The transcript is there"}>
        {writer && (
          <Button variant="primary" onClick={() => commands.meetingNotes(m.id)}>
            Write the notes
          </Button>
        )}
      </Empty>
    );
  }
  const parts = partsOf(m.digest.items);
  return (
    <div className="flex flex-col gap-5 select-text">
      {m.digest.summary && (
        <motion.p {...enter(0, { y: 8 })} className="m-0 text-14 leading-[22px] text-pretty text-fg">
          {m.digest.summary}
        </motion.p>
      )}
      {parts.length === 0 && <p className="m-0 text-13 text-fg-muted">Nobody took anything on in this call</p>}
      {parts.map((p, i) => (
        <motion.div key={p.title} {...enter(i + 1, { y: 12 })}>
          <Points call={m.id} {...p} onShow={onShow} />
        </motion.div>
      ))}
      <p className="m-0 text-12 text-fg-muted">Written by a model on this PC, which can get things wrong. Press a time to check it against what was said</p>
    </div>
  );
}

/** What the person has to do comes first. */
function partsOf(items: DigestItem[]) {
  const yours = (i: DigestItem) => i.kind === "task" && i.who === "You";
  return [
    { title: "Your tasks", items: items.filter(yours) },
    { title: "Others do", items: items.filter((i) => i.kind === "task" && !yours(i)) },
    { title: "Agreed", items: items.filter((i) => i.kind === "decision") },
    { title: "Still open", items: items.filter((i) => i.kind === "question") },
  ].filter((p) => p.items.length > 0);
}

function Points({ call, title, items, onShow }: { call: string; title: string; items: DigestItem[]; onShow: (second: number) => void }) {
  const day = useIsland((s) => s.day.items);
  return (
    <section aria-label={title}>
      <h2 className="m-0 mb-1.5 text-13 font-medium text-fg-2">
        {title}
        <span className="pl-2 font-normal text-fg-muted tabular">{items.length}</span>
      </h2>
      <ul className="m-0 flex list-none flex-col gap-1 p-0">
        {items.map((i, n) => {
          // The person's own ones are in the plan too, and can be ticked here.
          const task = i.who === "You" ? day.find((d) => d.source === "call" && d.call === call && d.title === i.text) : undefined;
          return (
            <li key={n} className={cn("flex items-center gap-2 rounded-xl bg-raised-2 py-1.5 pr-2.5", task ? "pl-1.5" : "pl-3.5")}>
              {task && <Tick done={task.done} label={`Done: ${i.text}`} onChange={() => commands.dayMark(task.id, task.done ? "open" : "done")} />}
              <span className="min-w-0 flex-1 py-0.5 text-14 text-fg">
                <Struck done={!!task?.done}>{i.text}</Struck>
                {((i.who && i.who !== "You") || i.due) && (
                  <span className="block text-12 text-fg-muted">{[i.who !== "You" && i.who, i.due].filter(Boolean).join(" · ")}</span>
                )}
              </span>
              <Chip selected={false} title="Show this in the transcript" className="h-6 shrink-0 px-2 font-mono text-12 tabular" onClick={() => onShow(i.at)}>
                {clock(i.at * 1000)}
              </Chip>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

function useSaid(m: SavedMeeting) {
  const [said, setSaid] = useState<Said[] | null>(null);
  useEffect(() => {
    let live = true;
    void commands.meetingRead(m.id).then((lines) => live && setSaid(lines));
    return () => {
      live = false;
    };
  }, [m.id, m.transcript, m.leftMs]);
  return said;
}

function Transcript({ said, at }: { said: Said[] | null; at: number | null }) {
  const found = useRef<HTMLLIElement>(null);
  // The line that holds this second.
  const near = at === null || !said ? -1 : said.reduce((best, l, i) => (l.at <= at ? i : best), 0);
  // Braces: it gives back a promise, which React would call as a cleanup.
  useEffect(() => {
    found.current?.scrollIntoView({ block: "center" });
  }, [near]);
  if (!said) return null;
  if (said.length === 0) return <Empty glyph={<FileText {...icon} />} title="Nothing written down" />;
  return (
    <ol className="-mx-2 my-0 flex list-none flex-col p-0 select-text">
      {said.map((l, i) => {
        const who: ReactNode = l.who === "mark" ? null : i > 0 && said[i - 1].who === l.who ? null : l.who === "you" ? "You" : "Others";
        return (
          <li key={i} ref={i === near ? found : undefined} className={cn("flex items-baseline gap-3 rounded-lg px-2 py-1", i === near && "bg-raised-2")}>
            <span className="w-12 shrink-0 text-right font-mono text-12 text-fg-muted tabular">{clock(l.at * 1000)}</span>
            <span className="w-14 shrink-0 text-12 text-fg-2">{who}</span>
            {l.who === "mark" ? (
              <span className="flex items-center gap-1.5 text-13 text-fg">
                <Flag size={12} strokeWidth={1.5} />
                Marked
              </span>
            ) : (
              <span className={cn("min-w-0 flex-1 text-14", l.text ? "text-fg" : "text-fg-muted")}>{l.text || "This part could not be written down"}</span>
            )}
          </li>
        );
      })}
    </ol>
  );
}

/** The notes as plain text, to paste somewhere. */
function asText(m: SavedMeeting) {
  const d = m.digest;
  if (!d) return "";
  const parts = partsOf(d.items).map(({ title, items }) => {
    const lines = items.map((i) => {
      const more = [i.who !== "You" && i.who, i.due].filter(Boolean).join(", ");
      return `- ${i.text}${more && ` (${more})`}`;
    });
    return `${title}\n${lines.join("\n")}`;
  });
  return [`${titleOf(m)}\n${longDate(m.atMs)}`, d.summary, ...parts].filter(Boolean).join("\n\n");
}

// The Today tab: the plan of the day (Plan.tsx) inside the island.
import { CalendarCheck, Maximize2, Settings2 } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { enter, sheet } from "../island/motion";
import { DayRing, Roll, Surface } from "../island/parts";
import { Button, IconButton, icon } from "../island/ui";
import { commands } from "../lib/bridge";
import { useIsland, type DayItem } from "../store/island";
import { dayText } from "./day";
import { Plan, useDayItems } from "./Plan";

const HEIGHT = 324;
const UNDO_MS = 6000;

/** "2 meetings · 4 to do". */
export function useDaySummary() {
  const items = useDayItems();
  const events = useIsland((s) => s.calendar.events);
  const day = useIsland((s) => s.day);
  const plan = useIsland((s) => s.settings.mail.plan);
  const known = useIsland((s) => Object.values(s.calendar.status).includes("ok"));
  const today = dayText(new Date());
  const meetings = events.filter((e) => dayText(new Date(e.startMs)) <= today).length;
  const done = items.filter((i) => i.done).length;
  const open = items.length - done;
  const reading = plan && day.left > 0;
  const text = [
    known && (meetings === 0 ? "No meetings left" : meetings === 1 ? "1 meeting" : `${meetings} meetings`),
    reading ? `reading ${day.left} ${day.left === 1 ? "mail" : "mails"}` : open > 0 && `${open} to do`,
  ]
    .filter(Boolean)
    .join(" · ");
  return { text, done, all: items.length, empty: items.length === 0 && events.length === 0 && !reading };
}

export function TodayPanel() {
  const accounts = useIsland((s) => s.settings.mail.accounts);
  const plan = useIsland((s) => s.settings.mail.plan);
  const { text, done, all, empty } = useDaySummary();
  const [gone, setGone] = useState<{ id: number; said: string; undo: () => void } | null>(null);
  const seq = useRef(0);
  useEffect(() => commands.calendarCheck(), []);
  useEffect(() => {
    if (!gone) return;
    const id = setTimeout(() => setGone(null), UNDO_MS);
    return () => clearTimeout(id);
  }, [gone]);

  const open = (i: DayItem, reply = false) =>
    commands.desk(i.source === "call" ? { at: "meetings", id: i.call } : { at: "mail", account: i.account, thread: i.thread, subject: i.subject, reply });

  return (
    <div className="relative flex flex-col gap-2">
      <div className="flex h-8 items-center gap-2.5 pl-2">
        {all > 0 && <DayRing done={done} all={all} />}
        <span className="min-w-0 flex-1 truncate text-13 font-medium text-fg">
          {new Date().toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" })}
        </span>
        <Roll className="text-12 text-fg-muted tabular">{text}</Roll>
        <span className="flex">
          <IconButton label="Calendar and mail settings" className="size-7" onClick={() => useIsland.getState().set({ panel: "mail" })}>
            <Settings2 {...icon} />
          </IconButton>
          <IconButton label="Open in a large window" className="size-7" onClick={() => commands.desk({ at: "today" })}>
            <Maximize2 size={14} strokeWidth={1.5} />
          </IconButton>
        </span>
      </div>
      <div data-no-drag style={{ maxHeight: HEIGHT }} className="-mx-1 overflow-y-auto px-1 pb-0.5">
        <Plan onOpen={(i) => open(i)} onReply={(i) => open(i, true)} onGone={(said, undo) => setGone({ id: ++seq.current, said, undo })} />
        {accounts.length === 0 ? (
          <Nothing title="Connect Gmail first" detail="Then your meetings and what your mails ask of you show up here">
            <Button variant="primary" onClick={() => useIsland.getState().set({ tab: "mail" })}>
              Connect Gmail
            </Button>
          </Nothing>
        ) : (
          empty && plan && <Nothing title="Nothing left today" detail="Meetings, and what your mails and calls ask for, show up here" />
        )}
      </div>
      <AnimatePresence>
        {gone && (
          <motion.div
            key={gone.id}
            role="status"
            variants={sheet}
            initial="hidden"
            animate="shown"
            exit="hidden"
            className="absolute inset-x-0 bottom-0 h-10 rounded-[14px] shadow-[0_8px_24px_rgb(0_0_0/0.45)]"
          >
            <Surface lift="bg-raised-2" />
            <span className="relative flex h-full items-center gap-3 pr-1.5 pl-3.5">
              <span className="min-w-0 flex-1 truncate text-13 text-fg">{gone.said}</span>
              <Button
                className="h-7 px-3"
                onClick={() => {
                  gone.undo();
                  setGone(null);
                }}
              >
                Undo
              </Button>
            </span>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

export function Nothing({ title, detail, children }: { title: string; detail: string; children?: ReactNode }) {
  return (
    <motion.div {...enter(0, { y: 8 })} className="flex flex-col items-center gap-2 px-6 py-10 text-center">
      <span className="grid size-10 place-items-center rounded-xl bg-raised text-fg-muted">
        <CalendarCheck {...icon} />
      </span>
      <p className="m-0 text-13 font-medium text-fg">{title}</p>
      <p className="m-0 max-w-[280px] text-12 text-pretty text-fg-muted">{detail}</p>
      {children && <div className="mt-2">{children}</div>}
    </motion.div>
  );
}

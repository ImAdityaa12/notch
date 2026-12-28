// The plan of the day (PLAN.md sections 18 and 19): the meetings in the
// calendar, then what mails and calls ask for. The Today tab in the island and
// the page in the large window are both this list.
//
// The meeting card is after Event Card by aadixc0de
// (https://21st.dev/@aadixc0de/components/event-card), the box to tick after
// Task Checkbox by arihantcodes
// (https://21st.dev/@arihantcodes_1f7b8c4d/components/task-checkbox).
//
// Titles come from mails and invitations, so from strangers: text nodes only.
import { CalendarClock, CalendarDays, CornerUpLeft, FileText, Mail as MailIcon, Star, Video, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useMemo, useState, type ReactNode } from "react";
import { HOLD_MS, stagger } from "../island/motion";
import { Fold, Roll, Struck, Tick, Unfold } from "../island/parts";
import { Button, Chip, IconButton, icon } from "../island/ui";
import { commands } from "../lib/bridge";
import { cn, duration, timeOfDay } from "../lib/format";
import { useNow } from "../lib/hooks";
import { useIsland, type CalendarEvent, type DayItem } from "../store/island";
import { KIND, dayText, dayTrouble, dueText, groupDay, hours, morning, notInCalendar, startsIn, untilMonday, whereAndWho } from "./day";
import { AccountDot, SignInButton } from "./mail/account";
import { signInError } from "./mail/text";

/** What there is to do, without what the calendar says already. */
export function useDayItems() {
  const items = useIsland((s) => s.day.items);
  const events = useIsland((s) => s.calendar.events);
  return useMemo(() => notInCalendar(items, events), [items, events]);
}

type Gone = (said: string, undo: () => void) => void;

export function Plan({
  large = false,
  onOpen,
  onReply,
  onGone,
}: {
  large?: boolean;
  onOpen: (item: DayItem) => void;
  onReply: (item: DayItem) => void;
  /** It left the list; `undo` puts it back. */
  onGone: Gone;
}) {
  const day = useIsland((s) => s.day);
  const plan = useIsland((s) => s.settings.mail.plan);
  const accounts = useIsland((s) => s.settings.mail.accounts);
  const events = useIsland((s) => s.calendar.events);
  const items = useDayItems();
  const at = useNow(events.length ? 1_000 : 30_000);
  const now = new Date(at);
  const [held, setHeld] = useState<ReadonlySet<string>>(new Set());
  const groups = groupDay(items, now, held);
  const trouble = plan ? dayTrouble(day.trouble) : null;

  const today = events.filter((e) => dayText(new Date(e.startMs)) <= dayText(now));
  const [next, ...later] = today;
  const tomorrow = events.slice(today.length);

  const tick = (i: DayItem) => {
    commands.dayMark(i.id, i.done ? "open" : "done");
    const hold = (on: boolean) =>
      setHeld((before) => {
        const after = new Set(before);
        if (on) after.add(i.id);
        else after.delete(i.id);
        return after;
      });
    hold(true);
    setTimeout(() => hold(false), HOLD_MS);
  };

  let row = 0;
  return (
    <div className={cn("flex flex-col", large ? "gap-5" : "gap-3")}>
      <Notices />
      {next && (
        <Section label="Meetings" large={large} hidden>
          <Fold key={next.id} className="shrink-0">
            <NextMeeting event={next} now={at} large={large} />
          </Fold>
          {later.map((e) => (
            <Fold key={e.id} className="shrink-0">
              <Meeting event={e} now={at} large={large} />
            </Fold>
          ))}
        </Section>
      )}
      <Unfold show={!plan && accounts.length > 0}>
        <SwitchOn large={large} />
      </Unfold>
      <Unfold show={!!trouble}>
        <p role="status" className={cn("m-0 text-12 text-fg-muted", !large && "px-2")}>
          {trouble}
        </p>
      </Unfold>
      <AnimatePresence initial={false}>
        {groups.map((g) => (
          <Section key={g.id} label={g.label} count={large ? g.items.length : undefined} large={large}>
            {g.items.map((i) => (
              <Task key={i.id} item={i} now={now} large={large} place={row++} onTick={() => tick(i)} onOpen={() => onOpen(i)} onReply={() => onReply(i)} onGone={onGone} />
            ))}
          </Section>
        ))}
      </AnimatePresence>
      {tomorrow.length > 0 && (
        <Section label="Tomorrow" large={large}>
          {tomorrow.map((e) => (
            <Fold key={e.id} className="shrink-0">
              <Meeting event={e} now={at} large={large} />
            </Fold>
          ))}
        </Section>
      )}
    </div>
  );
}

function Section({ label, count, large, hidden, children }: { label: string; count?: number; large: boolean; hidden?: boolean; children: ReactNode }) {
  return (
    <motion.section aria-label={label} exit={{ height: 0, opacity: 0 }} className="shrink-0 overflow-hidden">
      {!hidden && (
        <h2 className={cn("m-0", large ? "pb-1.5 text-13 font-medium text-fg-2" : "px-2 pb-0.5 text-12 font-normal text-fg-muted")}>
          {label}
          {count !== undefined && <span className="pl-2 font-normal text-fg-muted tabular">{count}</span>}
        </h2>
      )}
      <ul className="m-0 flex list-none flex-col p-0">
        <AnimatePresence initial={false}>{children}</AnimatePresence>
      </ul>
    </motion.section>
  );
}

/* ---------- Meetings ---------- */

/** The next one, or the one that is on. */
function NextMeeting({ event: e, now, large }: { event: CalendarEvent; now: number; large: boolean }) {
  const on = now >= e.startMs;
  const near = e.startMs - now < 15 * 60_000;
  const where = whereAndWho(e);
  return (
    <div className={cn("relative flex items-center gap-3 overflow-hidden rounded-[14px]", large ? "bg-raised-2 p-4" : "bg-raised p-3")}>
      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-1.5 text-12 text-fg-2 tabular">
          <Dot event={e} />
          {hours(e)}
        </span>
        <span className="block truncate text-14 font-medium text-fg">{e.title}</span>
        {where && <span className="block truncate text-12 text-fg-muted">{where}</span>}
      </span>
      <span className="flex shrink-0 flex-col items-end gap-1.5">
        <Roll className={cn("text-12 tabular", near ? "text-fg" : "text-fg-2")}>{startsIn(e, now)}</Roll>
        {e.call && (
          <Button variant={near ? "primary" : "secondary"} className="h-7 px-3" onClick={() => commands.calendarJoin(e.id)}>
            <span className="inline-flex items-center gap-1.5">
              <Video size={14} strokeWidth={1.5} />
              Join
            </span>
          </Button>
        )}
      </span>
      {/* How far it is. */}
      {on && (
        <motion.span
          aria-hidden
          initial={false}
          animate={{ scaleX: Math.min(1, (now - e.startMs) / (e.endMs - e.startMs)) }}
          transition={{ duration: 1, ease: "linear" }}
          className="absolute inset-x-0 bottom-0 h-0.5 origin-left bg-fg"
        />
      )}
    </div>
  );
}

function Meeting({ event: e, now, large }: { event: CalendarEvent; now: number; large: boolean }) {
  const where = whereAndWho(e);
  return (
    <div className={cn("group/row flex items-center gap-3 rounded-[14px] px-2 transition-colors duration-150 ease-out hover:bg-raised-2", large ? "min-h-12" : "min-h-11")}>
      <span className="w-16 shrink-0 text-13 whitespace-nowrap text-fg-2 tabular">{timeOfDay(new Date(e.startMs))}</span>
      <span className="min-w-0 flex-1 py-1">
        <span className={cn("block truncate text-fg", large ? "text-14" : "text-13")}>{e.title}</span>
        <span className="flex min-w-0 items-center gap-1.5 text-12 text-fg-muted">
          <Dot event={e} />
          <span className="truncate">{where || duration((e.endMs - e.startMs) / 1000)}</span>
        </span>
      </span>
      {e.call && (
        <Button className="hidden h-7 shrink-0 px-3 group-focus-within/row:block group-hover/row:block" onClick={() => commands.calendarJoin(e.id)}>
          Join
        </Button>
      )}
      <span className={cn("shrink-0 text-12 text-fg-muted tabular", e.call && "group-focus-within/row:hidden group-hover/row:hidden")}>{startsIn(e, now)}</span>
    </div>
  );
}

/** Whose calendar it is in, with several. */
function Dot({ event }: { event: CalendarEvent }) {
  const accounts = useIsland((s) => s.settings.mail.accounts);
  const account = accounts.length > 1 ? accounts.find((a) => a.email === event.account) : undefined;
  return account ? <AccountDot color={account.color} className="size-1.5" /> : null;
}

/** What is still needed before meetings can be listed. */
function Notices() {
  const on = useIsland((s) => s.settings.calendar.on);
  const status = useIsland((s) => s.calendar.status);
  const mail = useIsland((s) => s.mail);
  const accounts = useIsland((s) => s.settings.mail.accounts);
  // A sign-in that ended is said with the mail.
  const missing = accounts.filter((a) => status[a.email] === "signin" && mail?.status[a.email] !== "signin");
  const off = accounts.some((a) => status[a.email] === "api");
  const signIn = mail?.signIn;
  const detail = (email: string) =>
    signIn?.email !== email || !(signIn.waiting || signIn.error)
      ? "Tick the box for the calendar on Google's page. Notch only reads it"
      : signIn.error
        ? signInError(signIn.error)
        : "Finish on Google's page in your browser, and tick the box for the calendar";
  return (
    <>
      <Unfold show={on && off}>
        <Notice title="Turn on the Google Calendar API" detail="Once, in your Google project. Meetings show up here a minute later">
          <Button variant="primary" className="shrink-0 px-3" onClick={() => commands.mailHelp("calendar-api")}>
            Open page
          </Button>
        </Notice>
      </Unfold>
      <Unfold show={on && missing.length > 0}>
        <div className="flex flex-col gap-2">
          {missing.map((a) => (
            <Notice
              key={a.email}
              title={accounts.length > 1 ? `Show meetings from ${a.name}` : "Show my meetings here"}
              detail={detail(a.email)}
            >
              <SignInButton email={a.email} label="Connect" variant="primary" />
            </Notice>
          ))}
        </div>
      </Unfold>
    </>
  );
}

function Notice({ title, detail, children }: { title: string; detail: string; children: ReactNode }) {
  return (
    <div className="flex items-center gap-3 rounded-[14px] bg-raised p-3">
      <CalendarDays {...icon} className="shrink-0 text-fg-2" />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-13 text-fg">{title}</span>
        <span className="block text-12 text-pretty text-fg-muted">{detail}</span>
      </span>
      {children}
    </div>
  );
}

/* ---------- Things to do ---------- */

function SwitchOn({ large }: { large: boolean }) {
  const ready = useIsland((s) => s.writerInstalled);
  return (
    <div className={cn("flex items-center gap-3 rounded-[14px]", large ? "bg-raised-2 p-4" : "bg-raised p-3")}>
      <span className="min-w-0 flex-1">
        <span className="block text-13 text-fg">Make a plan from my mails</span>
        <span className="block text-12 text-pretty text-fg-muted">
          {ready
            ? "A model on this PC reads new mails and lists what they ask of you. No mail leaves it. It can miss things"
            : "The text model is not on this PC yet. The README says how to add it"}
        </span>
      </span>
      <Button variant="primary" onClick={() => commands.setSettings({ mail: { plan: true } })}>
        Switch on
      </Button>
    </div>
  );
}

const SOURCE = { mail: MailIcon, star: Star, call: FileText };
const FROM = { mail: "From a mail", star: "Starred mail", call: "From a call" };

function Task({
  item: i,
  now,
  large,
  place,
  onTick,
  onOpen,
  onReply,
  onGone,
}: {
  item: DayItem;
  now: Date;
  large: boolean;
  /** How far down it is, for coming in one after another. */
  place: number;
  onTick: () => void;
  onOpen: () => void;
  onReply: () => void;
  onGone: Gone;
}) {
  const accounts = useIsland((s) => s.settings.mail.accounts);
  const account = accounts.length > 1 ? accounts.find((a) => a.email === i.account) : undefined;
  const [later, setLater] = useState(false);
  const due = dueText(i, now);
  const Source = SOURCE[i.source];
  const back = () => commands.dayMark(i.id, "open");
  const putOff = (days: number, said: string) => {
    commands.dayMark(i.id, "later", morning(days, now));
    onGone(`Back on the list ${said}`, back);
  };
  return (
    <Fold className="shrink-0" onPointerLeave={() => setLater(false)}>
      <motion.div
        initial={{ opacity: 0, x: -10 }}
        animate={{ opacity: 1, x: 0 }}
        transition={stagger(place)}
        className={cn("group/row flex items-center rounded-[14px] pr-2 transition-colors duration-150 ease-out hover:bg-raised-2", large ? "min-h-14 gap-2 pl-1" : "min-h-11 gap-0.5")}
      >
        <Tick done={i.done} label={`Done: ${i.title}`} size={large ? 18 : 16} onChange={onTick} />
        <button type="button" onClick={onOpen} className={cn("min-w-0 flex-1 rounded-lg py-1 text-left", large ? "text-14" : "text-13")}>
          <span className={large ? "block" : "block truncate"} title={large ? undefined : i.title}>
            <Struck done={i.done}>{i.title}</Struck>
          </span>
          <span className="flex min-w-0 items-center gap-1.5 text-12 text-fg-muted">
            <Source size={12} strokeWidth={1.5} role="img" aria-label={FROM[i.source]} className="shrink-0" />
            {account && <AccountDot color={account.color} className="size-1.5" />}
            <span className="truncate">{[i.from, large && i.subject !== i.title && i.subject].filter(Boolean).join(" · ")}</span>
          </span>
        </button>
        {!i.done && later ? (
          <motion.span initial={{ opacity: 0, x: 8 }} animate={{ opacity: 1, x: 0 }} transition={{ duration: 0.16 }} className="flex shrink-0">
            <Chip selected={false} className="px-2.5" onClick={() => putOff(1, "tomorrow")}>
              Tomorrow
            </Chip>
            <Chip selected={false} className="px-2.5" onClick={() => putOff(untilMonday(now), "on Monday")}>
              Next week
            </Chip>
          </motion.span>
        ) : (
          !i.done && (
            <>
              <span className="hidden shrink-0 items-center group-focus-within/row:flex group-hover/row:flex">
                {i.source !== "call" && i.kind === "reply" && (
                  <IconButton label="Reply" onClick={onReply}>
                    <CornerUpLeft {...icon} />
                  </IconButton>
                )}
                <IconButton label="Put off" onClick={() => setLater(true)}>
                  <CalendarClock {...icon} />
                </IconButton>
                <IconButton
                  label="Take off the list"
                  onClick={() => {
                    commands.dayMark(i.id, "dropped");
                    onGone("Taken off the list", back);
                  }}
                >
                  <X {...icon} />
                </IconButton>
              </span>
              <span className={cn("shrink-0 pl-2 text-12 tabular", !large && "group-focus-within/row:hidden group-hover/row:hidden", due.late ? "text-danger" : "text-fg-2")}>
                {due.text || KIND[i.kind]}
              </span>
            </>
          )
        )}
      </motion.div>
    </Fold>
  );
}

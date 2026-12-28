// The large window (PLAN.md section 17c): the plan of the day, mail, and notes
// of calls.
//
// Its layout is after Cloaked's inbox
// (https://21st.dev/ref/live-screen-cloaked/45560f97f4759e73): the navigation
// with round icon chips in a card on the left, search above, one large card
// with tabs and actions for the ticked rows, the reply at the end of the
// conversation, and a new mail in a panel at the bottom right. Drawn with
// Notch's own tokens.
import { CalendarCheck, FileText, Inbox, PenLine, Search, Send, Star, Trash2, X } from "lucide-react";
import { AnimatePresence, MotionConfig, motion } from "motion/react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { enter, glide, page, type Way } from "../island/motion";
import { Roll } from "../island/parts";
import { Button, icon } from "../island/ui";
import { commands, connect, inApp } from "../lib/bridge";
import { cn } from "../lib/format";
import { MailAccounts } from "../modules/mail/Accounts";
import { useDayItems } from "../modules/Plan";
import { AccountDot } from "../modules/mail/account";
import { problem } from "../modules/mail/text";
import { useIsland } from "../store/island";
import { Compose } from "./Compose";
import { seedDesk } from "./demo";
import { Frame, WindowButtons } from "./Frame";
import { MailList } from "./MailList";
import { Meetings } from "./Meetings";
import { Card } from "./parts";
import { closeThread, go, pickAccount, reply, search, startDesk, useDesk, write, change, type Folder } from "./store";
import { Thread } from "./Thread";
import { Toasts } from "./Toasts";
import { Today } from "./Today";

export function Desk() {
  useEffect(() => {
    document.documentElement.classList.add("desk");
    if (inApp) void connect().then(startDesk);
    else seedDesk();
    // Text can be copied here, so only the browser's own menu goes.
    const block = (e: Event) => {
      if (!(e.target as Element).closest("input, textarea")) e.preventDefault();
    };
    document.addEventListener("contextmenu", block);
    return () => document.removeEventListener("contextmenu", block);
  }, []);
  useShortcuts();
  return (
    <MotionConfig reducedMotion="user">
      <Frame>
        <div data-tauri-drag-region className="relative grid h-full grid-cols-[220px_minmax(0,1fr)] gap-3 p-3">
          <Navigation />
          <main data-tauri-drag-region className="flex min-h-0 min-w-0 flex-col gap-3">
            <motion.div {...enter(1, { y: -12 })} data-tauri-drag-region className="flex h-10 shrink-0 items-center gap-3">
              <span data-tauri-drag-region className="h-full min-w-0 flex-1" />
              <SearchBox />
              <span data-tauri-drag-region className="flex h-full min-w-0 flex-1 items-center justify-end">
                <WindowButtons />
              </span>
            </motion.div>
            <motion.div {...enter(2, { y: 20 })} className="relative min-h-0 flex-1">
              <Pages />
            </motion.div>
          </main>
        </div>
        <Compose />
        <Toasts />
      </Frame>
    </MotionConfig>
  );
}

/** The pages from the top of the navigation down: which way one moves goes by
 *  this order. */
const ORDER = ["today", "inbox", "starred", "sent", "trash", "meetings", "all"];

function Pages() {
  const place = useDesk((s) => s.place);
  const open = useDesk((s) => s.open);
  const account = useDesk((s) => s.account);
  const searching = useDesk((s) => !!s.search.trim());
  const connected = useIsland((s) => s.settings.mail.accounts.length > 0);
  const call = useIsland((s) => place.at === "meetings" && s.savedMeetings.some((m) => m.id === place.id));

  const row = ORDER.indexOf(searching ? "all" : place.at === "folder" ? place.folder : place.at);
  const inside = open ? `${open.account}/${open.thread}` : place.at === "meetings" && call ? place.id : null;
  const key = inside ?? `${row}/${place.at === "folder" ? account : ""}/${connected}`;
  const at = { key, row, deep: !!inside };
  const before = useRef(at);
  const way = useRef<Way>({ x: 0, y: 0 });
  if (before.current.key !== key) {
    const was = before.current;
    way.current = was.deep !== at.deep ? { x: at.deep ? 1 : -1, y: 0 } : { x: 0, y: Math.sign(row - was.row) };
    before.current = at;
  }

  return (
    <AnimatePresence custom={way.current} initial={false}>
      <motion.div key={key} custom={way.current} variants={page} initial="enter" animate="center" exit="exit" className="absolute inset-0 flex">
        {open ? (
          <Thread open={open} />
        ) : place.at === "today" ? (
          <Today />
        ) : place.at === "meetings" ? (
          <Meetings id={place.id} />
        ) : connected ? (
          <MailList />
        ) : (
          <Card className="items-center overflow-y-auto p-6">
            <div className="w-full max-w-[460px]">
              <h1 className="m-0 mb-3 text-16 font-medium text-fg">Connect Gmail</h1>
              <MailAccounts />
            </div>
          </Card>
        )}
      </motion.div>
    </AnimatePresence>
  );
}

function Navigation() {
  const place = useDesk((s) => s.place);
  const account = useDesk((s) => s.account);
  const searching = useDesk((s) => !!s.search.trim());
  const accounts = useIsland((s) => s.settings.mail.accounts);
  const mail = useIsland((s) => s.mail);
  const unread = mail?.mails.filter((m) => m.unread && (!account || m.account === account)).length ?? 0;
  const todo = useDayItems().filter((i) => !i.done).length;
  const at = (folder: Folder) => place.at === "folder" && place.folder === folder && !searching;
  const to = (folder: Folder) => () => go({ at: "folder", folder });
  return (
    <motion.nav {...enter(0, { x: -16 })} aria-label="Pages" className="flex min-h-0 flex-col gap-1 overflow-y-auto rounded-[20px] bg-raised p-2">
      <Button
        variant="primary"
        disabled={accounts.length === 0}
        title="New mail (C)"
        className="mb-2 h-9 shrink-0"
        onClick={() => write()}
      >
        <span className="inline-flex items-center gap-2">
          <PenLine {...icon} />
          Write
        </span>
      </Button>
      <Item glyph={<CalendarCheck {...icon} />} label="Today" count={todo} on={place.at === "today"} onClick={() => go({ at: "today" })} />
      <Item glyph={<Inbox {...icon} />} label="Inbox" count={unread} on={at("inbox")} onClick={to("inbox")} />
      <Item glyph={<Star {...icon} />} label="Starred" on={at("starred")} onClick={to("starred")} />
      <Item glyph={<Send {...icon} />} label="Sent" on={at("sent")} onClick={to("sent")} />
      <Item glyph={<Trash2 {...icon} />} label="Trash" on={at("trash")} onClick={to("trash")} />
      <Item glyph={<FileText {...icon} />} label="Calls" on={place.at === "meetings"} onClick={() => go({ at: "meetings", id: null })} />

      {accounts.length > 1 && (
        <div role="group" aria-label="Account" className="mt-3 flex flex-col gap-0.5">
          <span className="px-2 pb-1 text-12 text-fg-muted">Accounts</span>
          <Account name="Every account" on={!account} onClick={() => pickAccount(null)} />
          {accounts.map((a) => {
            const trouble = problem(mail?.status[a.email] ?? "loading");
            return (
              <Account
                key={a.email}
                name={a.name}
                title={trouble ? `${a.email}\n${trouble.text}` : a.email}
                trouble={!!trouble}
                dot={<AccountDot color={a.color} />}
                on={account === a.email}
                onClick={() => pickAccount(account === a.email ? null : a.email)}
              />
            );
          })}
        </div>
      )}
      <p className="m-0 mt-auto px-2 pt-4 pb-1 text-12 text-fg-muted">AI reads on this PC only</p>
    </motion.nav>
  );
}

/** The light behind the row that is on. It glides to the next one. */
const Light = ({ id, className }: { id: string; className: string }) => (
  <motion.span layoutId={id} aria-hidden transition={glide} className={cn("absolute inset-0 bg-raised-2", className)} />
);

function Item({ glyph, label, count, on, onClick }: { glyph: ReactNode; label: string; count?: number; on: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      aria-current={on ? "page" : undefined}
      onClick={onClick}
      className={cn(
        "group/nav relative flex h-10 shrink-0 items-center gap-2.5 rounded-xl px-1.5 text-left text-14 transition-[color,scale] duration-150 ease-out active:scale-[0.98]",
        on ? "text-fg" : "text-fg-2 hover:text-fg",
      )}
    >
      {on && <Light id="page" className="rounded-xl" />}
      <span
        className={cn(
          "relative grid size-7 shrink-0 place-items-center rounded-full transition-[background-color,color] duration-200 ease-out",
          on ? "bg-fg text-island" : "bg-raised-2 group-hover/nav:bg-raised-3",
        )}
      >
        {glyph}
      </span>
      <span className="relative min-w-0 flex-1 truncate">{label}</span>
      {!!count && <Roll className="mr-1.5 text-12 text-fg-muted tabular">{String(count)}</Roll>}
    </button>
  );
}

function Account({
  name,
  title,
  dot,
  trouble,
  on,
  onClick,
}: {
  name: string;
  title?: string;
  dot?: ReactNode;
  trouble?: boolean;
  on: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      aria-pressed={on}
      title={title}
      onClick={onClick}
      className={cn(
        "relative flex h-8 items-center gap-2.5 rounded-[10px] px-2.5 text-left text-13 transition-colors duration-150 ease-out",
        on ? "text-fg" : "text-fg-2 hover:text-fg",
      )}
    >
      {on && <Light id="account" className="rounded-[10px]" />}
      {dot ?? <span aria-hidden className="relative size-2 shrink-0 rounded-full shadow-[inset_0_0_0_1px_var(--color-fg-muted)]" />}
      <span className="relative min-w-0 flex-1 truncate">{name}</span>
      {trouble && <span className="relative text-12 text-danger">Check</span>}
    </button>
  );
}

const SEARCH = "desk-search";

function SearchBox() {
  const words = useDesk((s) => s.search);
  const [typed, setTyped] = useState(words);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  // Cleared by going somewhere else.
  useEffect(() => setTyped(words), [words]);
  const type = (next: string) => {
    setTyped(next);
    clearTimeout(timer.current);
    timer.current = setTimeout(() => search(next), next.trim() ? 400 : 0);
  };
  return (
      <label className="flex h-9 w-[46%] max-w-[520px] items-center gap-2.5 rounded-full bg-raised px-3.5 text-fg-muted transition-[background-color,width] duration-250 ease-out focus-within:w-[52%] focus-within:bg-raised-2">
        <Search {...icon} className="shrink-0" />
        <input
          id={SEARCH}
          value={typed}
          onChange={(e) => type(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              type("");
              e.currentTarget.blur();
            }
          }}
          placeholder="Search all mail"
          title="Search (/)"
          spellCheck={false}
          className="min-w-0 flex-1 bg-transparent text-14 text-fg outline-none placeholder:text-fg-muted"
        />
        {typed && (
          <button type="button" aria-label="Clear search" onClick={() => type("")} className="grid size-6 place-items-center rounded-full hover:bg-raised-3 hover:text-fg">
            <X size={14} strokeWidth={1.5} />
          </button>
        )}
      </label>
  );
}

/** Keys for the most common things, while nothing is being typed. */
function useShortcuts() {
  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      if ((e.target as Element).closest("input, textarea, select") || e.ctrlKey || e.altKey || e.metaKey) return;
      const { open } = useDesk.getState();
      const target = open?.mails?.length ? [{ account: open.account, thread: open.thread, id: open.mails[open.mails.length - 1].id }] : null;
      const keys: Record<string, (() => void) | false | null> = {
        "/": () => document.getElementById(SEARCH)?.focus(),
        c: () => write(),
        Escape: open && closeThread,
        r: open && (() => reply(open, false)),
        a: open && (() => reply(open, true)),
        e: target && (() => void change("archive", target)),
        Delete: target && (() => void change("trash", target)),
      };
      const run = keys[e.key];
      if (!run) return;
      e.preventDefault();
      run();
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, []);
  // New mail is looked for whenever the window comes to the front.
  useEffect(() => {
    const look = () => commands.mailCheck();
    look();
    window.addEventListener("focus", look);
    return () => window.removeEventListener("focus", look);
  }, []);
}

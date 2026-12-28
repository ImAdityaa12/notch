// A folder, or what a search found: one row for each conversation.
//
// Senders, subjects and the first words come from strangers: text nodes only.
import { Archive, ArchiveRestore, CircleAlert, Inbox, Mail as MailIcon, MailOpen, Paperclip, Search, Star, Trash2, Undo2, WifiOff, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { mailRow, pop } from "../island/motion";
import { Button, IconButton, icon } from "../island/ui";
import { commands } from "../lib/bridge";
import { cn } from "../lib/format";
import { useNow } from "../lib/hooks";
import { AccountDot, SignInButton } from "../modules/mail/account";
import { problem } from "../modules/mail/text";
import { useIsland, type MailAccount } from "../store/island";
import { Avatar, Card, Empty, Tabs, longDate, shortDate } from "./parts";
import { change, isLive, load, loadOlder, openThread, rowsOf, targetOf, useDesk, type Folder, type Row, type What } from "./store";

const TITLES: Record<Folder, string> = { inbox: "Inbox", starred: "Starred", sent: "Sent", trash: "Trash", all: "Search" };
const NOTHING: Record<Folder, [string, string]> = {
  inbox: ["The inbox is empty", "New mail shows up here by itself"],
  starred: ["Nothing starred", "Star a mail to find it here, and in the plan of the day"],
  sent: ["Nothing sent yet", "Mail you send shows up here"],
  trash: ["The trash is empty", "Gmail deletes what is here after 30 days"],
  all: ["Nothing found", "Gmail's own search words work too, like from:priya or has:attachment"],
};
type Tab = "all" | "unread" | "files";

/** How far each list was scrolled, for coming back from a mail. */
const scrolled = new Map<string, number>();

export function MailList() {
  const place = useDesk((s) => s.place);
  const words = useDesk((s) => s.search.trim());
  const account = useDesk((s) => s.account);
  const live = useDesk(isLive);
  const list = useDesk((s) => s.list);
  const changed = useDesk((s) => s.changed);
  const picked = useDesk((s) => s.picked);
  const mail = useIsland((s) => s.mail);
  const accounts = useIsland((s) => s.settings.mail.accounts);
  const [tab, setTab] = useState<Tab>("all");
  const now = useNow(60_000);

  const folder: Folder = words ? "all" : place.at === "folder" ? place.folder : "inbox";
  const inTrash = place.at === "folder" && place.folder === "trash";
  const inbox = live ? (mail?.mails ?? []).filter((m) => !account || m.account === account) : [];
  const rows = useMemo(() => rowsOf([...inbox, ...list.mails], changed), [mail, list.mails, changed, live, account]);
  const shown = rows.filter((r) => (tab === "unread" ? r.unread : tab === "files" ? r.mail.files : true));
  const byEmail = useMemo(() => new Map(accounts.map((a) => [a.email, a])), [accounts]);
  const loading = live ? accounts.some((a) => (mail?.status[a.email] ?? "loading") === "loading") && rows.length === 0 : list.loading && rows.length === 0;
  const older = live && !list.paged ? inbox.length >= 20 : list.more.length > 0;
  const ticked = shown.filter((r) => picked.has(r.key));

  const which = `${folder}|${account ?? ""}|${words}`;
  const box = useRef<HTMLDivElement>(null);
  const [back] = useState(() => scrolled.get(which));
  useLayoutEffect(() => {
    if (back) box.current?.scrollTo(0, back);
  }, [back]);
  // Coming back to a list, it is simply there.
  const first = useRef(back === undefined);
  useEffect(() => {
    if (shown.length) first.current = false;
  });

  return (
    <Card>
      <header className="flex h-14 shrink-0 items-center gap-3 pr-3 pl-5">
        {ticked.length > 0 ? (
          <Actions rows={ticked} inTrash={inTrash} inInbox={folder === "inbox"} />
        ) : (
          <>
            <h1 className="m-0 min-w-0 flex-1 truncate text-16 font-medium text-fg">{words ? `Results for "${words}"` : TITLES[folder]}</h1>
            <Tabs
              label="Which mails"
              value={tab}
              onChange={setTab}
              tabs={[
                { id: "all", label: "All" },
                { id: "unread", label: "Unread", count: rows.filter((r) => r.unread).length },
                { id: "files", label: "With files" },
              ]}
            />
          </>
        )}
      </header>
      <div ref={box} onScroll={(e) => scrolled.set(which, e.currentTarget.scrollTop)} className="flex min-h-0 flex-1 flex-col overflow-x-hidden overflow-y-auto px-2 pb-2">
        <Troubles accounts={accounts.filter((a) => !account || a.email === account)} failed={live ? {} : list.failed} />
        {rows.length > 0 && (
          <ul className="m-0 flex list-none flex-col p-0">
            <AnimatePresence initial={back === undefined}>
              {shown.map((r, i) => (
                <motion.li key={r.key} custom={first.current ? i : 0} variants={mailRow} initial={first.current ? "first" : "closed"} animate="open" exit="gone" className="shrink-0 overflow-hidden rounded-xl">
                  <Item row={r} account={accounts.length > 1 ? byEmail.get(r.mail.account) : undefined} now={now} sent={folder === "sent"} inTrash={inTrash} picked={picked.has(r.key)} />
                </motion.li>
              ))}
            </AnimatePresence>
          </ul>
        )}
        {shown.length === 0 &&
          (loading ? (
            <Waiting />
          ) : (
            <Empty
              glyph={words ? <Search {...icon} /> : <Inbox {...icon} />}
              title={rows.length && tab === "unread" ? "Nothing unread" : rows.length ? "None with files" : NOTHING[folder][0]}
              detail={rows.length ? undefined : NOTHING[folder][1]}
            />
          ))}
        {older && rows.length > 0 && (
          <Button className="mx-auto mt-3 mb-1 shrink-0" disabled={list.loading} onClick={() => void loadOlder()}>
            {list.loading ? "Loading" : "Show older"}
          </Button>
        )}
      </div>
    </Card>
  );
}

/** The accounts that cannot be read now. The others carry on. */
function Troubles({ accounts, failed }: { accounts: MailAccount[]; failed: Record<string, string> }) {
  const mail = useIsland((s) => s.mail);
  const all = accounts.flatMap((a) => {
    const p = problem((failed[a.email] as never) ?? mail?.status[a.email] ?? "loading");
    return p ? [{ a, p, offline: mail?.status[a.email] === "offline" }] : [];
  });
  return (
    <>
      {all.map(({ a, p, offline }) => (
        <div key={a.email} role="status" className="mb-1 flex shrink-0 items-center gap-3 rounded-xl bg-raised-2 px-3 py-2">
          {offline ? <WifiOff {...icon} className="text-fg-muted" /> : <CircleAlert {...icon} className={p.action ? "text-danger" : "text-fg-muted"} />}
          <span className="flex min-w-0 flex-1 items-center gap-2 text-13">
            <AccountDot color={a.color} />
            <span className="shrink-0 text-fg">{a.name}</span>
            <span className="truncate text-fg-muted">{p.text}</span>
          </span>
          {p.action === "signin" ? (
            <SignInButton email={a.email} label="Sign in again" />
          ) : (
            !p.action && <Button onClick={() => (commands.mailCheck(), void load())}>Try now</Button>
          )}
        </div>
      ))}
      {"" in failed && (
        <div role="status" className="mb-1 flex shrink-0 items-center gap-3 rounded-xl bg-raised-2 px-3 py-2 text-13 text-fg-2">
          <span className="flex-1">Gmail did not answer</span>
          <Button onClick={() => void load()}>Try again</Button>
        </div>
      )}
    </>
  );
}

/** What can be done with the ticked ones. */
function Actions({ rows, inTrash, inInbox }: { rows: Row[]; inTrash: boolean; inInbox: boolean }) {
  const act = (what: What) => () => void change(what, rows.map(targetOf));
  const unread = rows.some((r) => r.unread);
  return (
    <>
      <span className="flex-1 text-14 text-fg tabular">{rows.length === 1 ? "1 ticked" : `${rows.length} ticked`}</span>
      {inTrash ? (
        <IconButton label="Take out of the trash" onClick={act("restore-inbox")}>
          <Undo2 {...icon} />
        </IconButton>
      ) : (
        <>
          <IconButton label={unread ? "Mark as read" : "Mark as unread"} onClick={act(unread ? "read" : "unread")}>
            {unread ? <MailOpen {...icon} /> : <MailIcon {...icon} />}
          </IconButton>
          <IconButton label={inInbox ? "Archive" : "Move to the inbox"} onClick={act(inInbox ? "archive" : "inbox")}>
            {inInbox ? <Archive {...icon} /> : <ArchiveRestore {...icon} />}
          </IconButton>
          <IconButton label="Move to trash" onClick={act("trash")}>
            <Trash2 {...icon} />
          </IconButton>
        </>
      )}
      <IconButton label="Untick all" onClick={() => useDesk.setState({ picked: new Set() })}>
        <X {...icon} />
      </IconButton>
    </>
  );
}

function tick(key: string) {
  const picked = new Set(useDesk.getState().picked);
  if (!picked.delete(key)) picked.add(key);
  useDesk.setState({ picked });
}

function Item({
  row,
  account,
  now,
  sent,
  inTrash,
  picked,
}: {
  row: Row;
  account?: MailAccount;
  now: number;
  sent: boolean;
  inTrash: boolean;
  picked: boolean;
}) {
  const { mail: m, unread, starred, count } = row;
  const who = sent ? (m.to ? `To ${m.to}` : "To nobody") : m.from || "Unknown sender";
  const act = (what: What) => () => void change(what, [targetOf(row)]);
  return (
    <div className={cn("group/row relative flex h-12 shrink-0 items-center gap-3 rounded-xl pr-3 pl-2 transition-colors duration-150 ease-out hover:bg-raised-2", picked && "bg-raised-2")}>
      {/* The avatar is the box to tick. */}
      <label className="relative z-10 grid size-8 shrink-0 place-items-center rounded-full has-focus-visible:outline-2 has-focus-visible:outline-fg/50">
        <input type="checkbox" checked={picked} onChange={() => tick(row.key)} aria-label={`Tick ${who}`} className="peer sr-only" />
        <Avatar name={sent ? m.to || "?" : m.from} className="peer-checked:hidden group-hover/row:hidden peer-focus-visible:hidden" />
        <span
          aria-hidden
          className={cn(
            "hidden size-4 place-items-center rounded-[5px] group-hover/row:grid peer-focus-visible:grid peer-checked:grid",
            picked ? "bg-fg text-island" : "shadow-[inset_0_0_0_1.5px_var(--color-fg-muted)]",
          )}
        >
          {picked && (
            <motion.svg {...pop} viewBox="0 0 12 12" className="size-3" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round">
              <path d="M2.5 6.5 5 9l4.5-6" />
            </motion.svg>
          )}
        </span>
      </label>
      <button
        type="button"
        onClick={() => void openThread(m.account, m.thread, m.subject)}
        title={sent ? undefined : m.address}
        className="flex min-w-0 flex-1 items-center gap-3 text-left outline-none before:absolute before:inset-0 before:rounded-xl focus-visible:before:ring-2 focus-visible:before:ring-fg/40"
      >
        <span className={cn("w-[180px] shrink-0 truncate text-14", unread ? "font-medium text-fg" : "text-fg-2")}>
          {who}
          {count > 1 && <span className="pl-1.5 text-12 font-normal text-fg-muted tabular">{count}</span>}
        </span>
        <span className="min-w-0 flex-1 truncate text-14 text-fg-muted">
          <span className={unread ? "font-medium text-fg" : "text-fg-2"}>{m.subject || "No subject"}</span>
          {m.snippet && <span className="pl-2 text-13">{m.snippet}</span>}
        </span>
      </button>
      <span className="flex shrink-0 items-center gap-2.5 group-focus-within/row:hidden group-hover/row:hidden">
        <AnimatePresence initial={false}>
          {starred && (
            <motion.span key="star" {...pop}>
              <Star size={14} strokeWidth={1.5} role="img" aria-label="Starred" className="fill-current text-fg-2" />
            </motion.span>
          )}
        </AnimatePresence>
        {m.files && <Paperclip size={14} strokeWidth={1.5} role="img" aria-label="With files" className="text-fg-muted" />}
        {account && <AccountDot color={account.color} />}
        <time title={longDate(m.atMs)} className="w-14 text-right text-12 text-fg-muted tabular">
          {shortDate(m.atMs, now)}
        </time>
        <span className="size-[7px]">
          <AnimatePresence initial={false}>{unread && <motion.span key="dot" {...pop} role="img" aria-label="Unread" className="block size-full rounded-full bg-unread" />}</AnimatePresence>
        </span>
      </span>
      <span className="relative z-10 hidden shrink-0 items-center group-focus-within/row:flex group-hover/row:flex">
        {inTrash ? (
          <IconButton label="Take out of the trash" onClick={act("restore-inbox")}>
            <Undo2 {...icon} />
          </IconButton>
        ) : (
          <>
            <IconButton label={starred ? "Remove the star" : "Star"} onClick={act(starred ? "unstar" : "star")}>
              <Star {...icon} className={starred ? "fill-current" : undefined} />
            </IconButton>
            <IconButton label={unread ? "Mark as read" : "Mark as unread"} onClick={act(unread ? "read" : "unread")}>
              {unread ? <MailOpen {...icon} /> : <MailIcon {...icon} />}
            </IconButton>
            <IconButton label="Archive" onClick={act("archive")}>
              <Archive {...icon} />
            </IconButton>
            <IconButton label="Move to trash" onClick={act("trash")}>
              <Trash2 {...icon} />
            </IconButton>
          </>
        )}
      </span>
    </div>
  );
}

/** Rows without words, while Gmail is asked. */
export function Waiting({ rows = 8 }: { rows?: number }) {
  return (
    <div role="status" aria-label="Loading" className="flex flex-col motion-safe:animate-pulse">
      {Array.from({ length: rows }, (_, i) => (
        <span key={i} className="flex h-12 items-center gap-3 px-2">
          <span className="size-8 rounded-full bg-raised-2" />
          <span className="h-3 w-36 rounded-full bg-raised-2" />
          <span className="h-3 flex-1 rounded-full bg-raised-2" style={{ maxWidth: `${72 - ((i * 17) % 38)}%` }} />
        </span>
      ))}
    </div>
  );
}

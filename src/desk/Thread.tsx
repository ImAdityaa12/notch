// A conversation: each mail a card, the last one open.
//
// A mail with a look of its own is shown in a sealed frame (MailFrame.tsx). One
// without is text that was made plain in Rust, written as text nodes.
import { Archive, ArrowLeft, CornerUpLeft, CornerUpRight, Download, ExternalLink, Image as ImageIcon, ImageOff, Mail as MailIcon, ReplyAll, Star, Trash2, Undo2 } from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { enter, pop } from "../island/motion";
import { Unfold } from "../island/parts";
import { Button, IconButton, icon } from "../island/ui";
import { commands } from "../lib/bridge";
import { bytes, cn } from "../lib/format";
import { AccountDot } from "../modules/mail/account";
import { useIsland } from "../store/island";
import { MailFrame } from "./MailFrame";
import { Pictures, isPicture } from "./Pictures";
import { Avatar, Card, Empty, longDate, shortDate } from "./parts";
import { change, closeThread, forward, openLink, openThread, reply, saveFile, useDesk, type Message, type Person, type Run, type What } from "./store";

type Open = NonNullable<ReturnType<typeof useDesk.getState>["open"]>;

const WRONG: Record<string, string> = {
  offline: "There is no connection. Try again when you are online",
  signin: "This account is signed out. Sign in to it again",
  refused: "It is not in Gmail any more",
};

export function Thread({ open }: { open: Open }) {
  const { account, thread, mails, error } = open;
  const about = useIsland((s) => s.settings.mail.accounts.find((a) => a.email === account));
  const several = useIsland((s) => s.settings.mail.accounts.length > 1);
  const pictures = useIsland((s) => s.settings.mail.pictures);
  const changed = useDesk((s) => s.changed.get(`${account}/${thread}`));
  const last = mails?.[mails.length - 1];
  const starred = changed?.starred ?? mails?.some((m) => m.starred) ?? false;
  const trashed = !!mails?.length && mails.every((m) => m.trashed);
  const act = (what: What) => () => last && void change(what, [{ account, thread, id: last.id }]);
  const end = useRef<HTMLDivElement>(null);
  // Begin at the newest one.
  useEffect(() => {
    if (mails && mails.length > 1) end.current?.scrollIntoView({ block: "start" });
  }, [mails]);
  const many = last ? new Set([...last.to, ...last.cc].map((p) => p.address.toLowerCase())).size > 1 : false;

  return (
    <Card>
      <header className="flex h-14 shrink-0 items-center gap-1 px-3">
        <IconButton label="Back (Esc)" onClick={closeThread}>
          <ArrowLeft {...icon} />
        </IconButton>
        <span className="flex-1" />
        {last && (
          <>
            <IconButton label={starred ? "Remove the star" : "Star"} onClick={act(starred ? "unstar" : "star")}>
              <motion.span key={String(starred)} {...pop} initial={{ scale: 0.6 }}>
                <Star {...icon} className={starred ? "fill-current" : undefined} />
              </motion.span>
            </IconButton>
            {trashed ? (
              <IconButton label="Take out of the trash" onClick={act("restore-inbox")}>
                <Undo2 {...icon} />
              </IconButton>
            ) : (
              <>
                <IconButton label="Mark as unread" onClick={act("unread")}>
                  <MailIcon {...icon} />
                </IconButton>
                <IconButton label="Archive (E)" onClick={act("archive")}>
                  <Archive {...icon} />
                </IconButton>
                <IconButton label="Move to trash (Delete)" onClick={act("trash")}>
                  <Trash2 {...icon} />
                </IconButton>
              </>
            )}
            {last && mails?.some((m) => m.html) && (
              <IconButton
                label={pictures ? "Do not load pictures from the internet" : "Load pictures from the internet"}
                onClick={() => commands.setSettings({ mail: { pictures: !pictures } })}
              >
                {pictures ? <ImageIcon {...icon} /> : <ImageOff {...icon} />}
              </IconButton>
            )}
            <IconButton label="Open in Gmail" onClick={() => commands.mailOpen({ account, id: last.id })}>
              <ExternalLink {...icon} />
            </IconButton>
          </>
        )}
      </header>
      {error ? (
        <Empty glyph={<MailIcon {...icon} />} title="This mail could not be loaded" detail={WRONG[error] ?? "Gmail did not answer"}>
          <Button onClick={() => void openThread(account, thread, open.subject)}>Try again</Button>
        </Empty>
      ) : (
        <>
          <div className="min-h-0 flex-1 overflow-y-auto px-5 pb-4">
            <div className="mx-auto flex max-w-[760px] flex-col gap-3">
              <h1 className="m-0 mb-1 text-16 font-medium text-balance text-fg select-text">{open.subject || "No subject"}</h1>
              {several && about && (
                <span className="-mt-2 mb-1 flex items-center gap-2 text-12 text-fg-muted">
                  <AccountDot color={about.color} />
                  {about.name}
                </span>
              )}
              {mails ? (
                mails.map((m, i) => (
                  <motion.div key={m.id} {...enter(Math.max(0, i - mails.length + 4), { y: 16 })} ref={i === mails.length - 1 ? end : undefined} className="scroll-mt-2">
                    <MessageCard mail={m} account={account} open={i === mails.length - 1 || m.unread} />
                  </motion.div>
                ))
              ) : (
                <div role="status" aria-label="Loading" className="flex flex-col gap-3 rounded-2xl p-4 motion-safe:animate-pulse shadow-[inset_0_0_0_1px_var(--color-hairline)]">
                  {[40, 90, 80, 55].map((w) => (
                    <span key={w} className="h-3 rounded-full bg-raised-2" style={{ width: `${w}%` }} />
                  ))}
                </div>
              )}
            </div>
          </div>
          {last && !trashed && (
            <motion.footer {...enter(2, { y: 16 })} className="shrink-0 px-5 pb-4">
              <div className="mx-auto flex max-w-[760px] items-center gap-2 rounded-2xl bg-raised-2 p-2">
                <button
                  type="button"
                  title="Reply (R)"
                  onClick={() => reply(open, false)}
                  className="flex h-8 min-w-0 flex-1 items-center gap-2 rounded-[10px] px-2.5 text-left text-14 text-fg-muted hover:text-fg"
                >
                  <CornerUpLeft {...icon} className="shrink-0" />
                  <span className="truncate">Write a reply to {last.sent ? (last.to[0]?.name ?? "them") : last.from.name}</span>
                </button>
                {many && (
                  <Button title="Reply all (A)" onClick={() => reply(open, true)}>
                    <Label glyph={<ReplyAll {...icon} />}>Reply all</Label>
                  </Button>
                )}
                <Button onClick={() => forward(open)}>
                  <Label glyph={<CornerUpRight {...icon} />}>Forward</Label>
                </Button>
              </div>
            </motion.footer>
          )}
        </>
      )}
    </Card>
  );
}

const Label = ({ glyph, children }: { glyph: ReactNode; children: ReactNode }) => (
  <span className="inline-flex items-center gap-1.5">
    {glyph}
    {children}
  </span>
);

const names = (list: Person[]) => list.map((p) => p.name || p.address).join(", ");

function MessageCard({ mail: m, account, open: first }: { mail: Message; account: string; open: boolean }) {
  const [open, setOpen] = useState(first);
  const [details, setDetails] = useState(false);
  const [earlier, setEarlier] = useState(false);
  const words = m.body.map((r) => r.text).join("");
  const plain = (
    <>
      {words.trim() ? <Text runs={m.body} /> : <p className="m-0 text-13 text-fg-muted">There is no text in this mail</p>}
      {m.cut && <p className="m-0 mt-3 text-13 text-fg-muted">This mail is very long. Open it in Gmail to read the rest</p>}
      {m.quoted.length > 0 && (
        <div className="mt-3">
          <button type="button" aria-expanded={earlier} onClick={() => setEarlier(!earlier)} className="rounded-lg bg-raised-2 px-2.5 py-1 text-12 text-fg-2 hover:bg-raised-3 hover:text-fg">
            {earlier ? "Hide the earlier mail" : "Show the earlier mail"}
          </button>
          <Unfold show={earlier}>
            <div className="mt-3 border-l border-hairline pl-3 opacity-80">
              <Text runs={m.quoted} />
            </div>
          </Unfold>
        </div>
      )}
    </>
  );
  return (
    <article className="rounded-2xl shadow-[inset_0_0_0_1px_var(--color-hairline)]">
      <div className="flex items-center gap-3 py-3 pr-4 pl-3">
        <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex min-w-0 flex-1 items-center gap-3 rounded-xl text-left">
          <Avatar name={m.from.name || m.from.address} />
          <span className="min-w-0 flex-1">
            <span className="flex items-baseline gap-2">
              <span className="truncate text-14 font-medium text-fg">{m.sent ? "You" : m.from.name || m.from.address}</span>
              {/* A name can say anything. The address is what counts. */}
              {open && <span className="truncate text-12 text-fg-muted">{m.from.address}</span>}
            </span>
            <span className="block truncate text-12 text-fg-muted">{open ? `To ${names(m.to) || "nobody"}` : words.replace(/\s+/g, " ").trim()}</span>
          </span>
        </button>
        <button type="button" aria-expanded={details} title={longDate(m.atMs)} onClick={() => setDetails(!details)} className="shrink-0 rounded-md text-12 text-fg-muted tabular hover:text-fg">
          {shortDate(m.atMs)}
        </button>
      </div>
      <Unfold show={details}>
        <dl className="m-0 mx-4 mb-3 grid grid-cols-[56px_minmax(0,1fr)] gap-x-3 gap-y-1 rounded-xl bg-raised-2 p-3 text-12 select-text">
          <Detail name="From" people={[m.from]} />
          <Detail name="To" people={m.to} />
          <Detail name="Cc" people={m.cc} />
          {m.replyTo.some((p) => p.address !== m.from.address) && <Detail name="Reply to" people={m.replyTo} />}
          <dt className="text-fg-muted">Date</dt>
          <dd className="m-0 text-fg-2">{longDate(m.atMs)}</dd>
        </dl>
      </Unfold>
      <Unfold show={open}>
        <div className="px-4 pb-4">
          <MailFrame mail={m} account={account} otherwise={plain} />
          {m.files.some(isPicture) && <Pictures account={account} id={m.id} files={m.files.filter(isPicture)} />}
          {m.files.length > 0 && (
            <ul aria-label="Files" className="m-0 mt-4 flex list-none flex-wrap gap-2 p-0">
              {m.files.map((f) => (
                <li key={f.part}>
                  <button
                    type="button"
                    title={`Save ${f.name} to Downloads`}
                    onClick={() => void saveFile(account, m.id, f)}
                    className="flex h-9 max-w-[260px] items-center gap-2 rounded-[10px] bg-raised-2 px-3 text-13 text-fg hover:bg-raised-3"
                  >
                    <Download size={14} strokeWidth={1.5} className="shrink-0 text-fg-muted" />
                    <span className="truncate">{f.name}</span>
                    <span className="shrink-0 text-12 text-fg-muted tabular">{bytes(f.size)}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      </Unfold>
    </article>
  );
}

function Detail({ name, people }: { name: string; people: Person[] }) {
  if (people.length === 0) return null;
  return (
    <>
      <dt className="text-fg-muted">{name}</dt>
      <dd className="m-0 break-words text-fg-2">{people.map((p) => (p.name && p.name !== p.address ? `${p.name} <${p.address}>` : p.address)).join(", ")}</dd>
    </>
  );
}

function hostOf(url: string) {
  try {
    return new URL(url).host.replace(/^www\./, "");
  } catch {
    return url;
  }
}

function Text({ runs }: { runs: Run[] }) {
  return (
    <div className={cn("text-14 leading-[22px] break-words whitespace-pre-wrap text-fg select-text")}>
      {runs.map((r, i) =>
        r.url ? (
          <span key={i}>
            <button type="button" title={r.url} onClick={() => openLink(r.url!)} className="inline rounded-sm text-left break-words text-fg underline decoration-fg-muted underline-offset-2 select-text hover:decoration-fg">
              {r.text}
            </button>
            {/* "bank.com" can lead anywhere: say where, unless it says so. */}
            {!r.text.includes(hostOf(r.url)) && <span className="text-12 text-fg-muted"> ({hostOf(r.url)})</span>}
          </span>
        ) : (
          <span key={i}>{r.text}</span>
        ),
      )}
    </div>
  );
}

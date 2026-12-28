// Writing a mail, in a panel at the bottom right. Only the Send button and
// Ctrl+Enter send, and then it can still be taken back (Toasts.tsx).
import { ChevronDown, ChevronUp, Paperclip, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { useAlign } from "../island/Glass";
import { enter, morph, sheet } from "../island/motion";
import { Surface } from "../island/parts";
import { Button, IconButton, icon } from "../island/ui";
import { bytes, cn } from "../lib/format";
import { AccountDot } from "../modules/mail/account";
import { useIsland } from "../store/island";
import { dropDraft, editDraft, pickFiles, send, useDesk, type Draft } from "./store";

const LARGEST = 25 * 1024 * 1024;

export function Compose() {
  const draft = useDesk((s) => s.drafts[s.drafts.length - 1]);
  const more = useDesk((s) => s.drafts.length - 1);
  const minimized = useDesk((s) => s.minimized);
  const align = useAlign();
  return (
    <AnimatePresence>
      {draft && (
        <motion.section
          key="compose"
          aria-label={draft.answers ? "Reply" : "New mail"}
          variants={sheet}
          initial="hidden"
          animate="shown"
          exit="hidden"
          onUpdate={align}
          className="fixed right-6 bottom-6 z-20 max-h-[calc(100%-48px)] max-w-[calc(100%-48px)] rounded-[20px] shadow-[0_24px_64px_rgb(0_0_0/0.6)]"
        >
          <Surface lift="bg-raised-2" />
          {/* It folds up into its title, and out of it again. */}
          <motion.div
            initial={false}
            animate={minimized ? { width: 320, height: 48 } : { width: 560, height: 560 }}
            transition={morph}
            onUpdate={align}
            className="relative flex max-h-[calc(100vh-48px)] max-w-full flex-col overflow-hidden rounded-[inherit]"
          >
            <header className="flex h-12 shrink-0 items-center gap-1 pr-2 pl-4">
              <button type="button" onClick={() => useDesk.setState({ minimized: !minimized })} className="min-w-0 flex-1 truncate rounded-md text-left text-14 font-medium text-fg">
                {draft.subject.trim() || (draft.answers ? "Reply" : "New mail")}
                {more > 0 && <span className="pl-2 text-12 font-normal text-fg-muted">{more === 1 ? "1 more draft" : `${more} more drafts`}</span>}
              </button>
              <IconButton label={minimized ? "Go on writing" : "Minimize"} onClick={() => useDesk.setState({ minimized: !minimized })}>
                {minimized ? <ChevronUp {...icon} /> : <ChevronDown {...icon} />}
              </IconButton>
              <IconButton label="Throw away" onClick={() => dropDraft()}>
                <X {...icon} />
              </IconButton>
            </header>
            {/* Another draft starts afresh, with its own cursor. */}
            <AnimatePresence initial={false}>
              {!minimized && (
                <motion.div key={`${more}/${draft.answers}`} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0, transition: { duration: 0.1 } }} className="flex min-h-0 flex-1 flex-col">
                  <Fields draft={draft} />
                </motion.div>
              )}
            </AnimatePresence>
          </motion.div>
        </motion.section>
      )}
    </AnimatePresence>
  );
}

function Fields({ draft }: { draft: Draft }) {
  const accounts = useIsland((s) => s.settings.mail.accounts);
  const [copies, setCopies] = useState(draft.cc.length + draft.bcc.length > 0);
  const [wrong, setWrong] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const text = useRef<HTMLTextAreaElement>(null);
  const size = draft.files.reduce((n, f) => n + f.size, 0);
  const color = accounts.find((a) => a.email === draft.account)?.color;

  useEffect(() => {
    // An answer has its people already.
    if (!draft.to.length) return;
    text.current?.focus();
    text.current?.setSelectionRange(0, 0);
  }, []);

  const go = async () => {
    if (busy) return;
    setBusy(true);
    // An address that is still being typed counts too: leaving its field
    // adds it.
    (document.activeElement as HTMLElement | null)?.blur();
    await new Promise((r) => setTimeout(r));
    setWrong(await send());
    setBusy(false);
  };
  const keys = (e: KeyboardEvent) => {
    if (e.key === "Enter" && e.ctrlKey) {
      e.preventDefault();
      void go();
    } else if (e.key === "Escape") useDesk.setState({ minimized: true });
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col" onKeyDown={keys}>
      <div className="flex shrink-0 flex-col px-4">
        <Line label="From">
          {color && <AccountDot color={color} />}
          {accounts.length > 1 && !draft.answers ? (
            <select
              aria-label="From"
              value={draft.account}
              onChange={(e) => editDraft({ account: e.target.value })}
              className="-ml-1 min-w-0 flex-1 rounded-md bg-transparent text-13 text-fg outline-none scheme-dark"
            >
              {accounts.map((a) => (
                <option key={a.email}>{a.email}</option>
              ))}
            </select>
          ) : (
            <span className="truncate text-13 text-fg">{draft.account}</span>
          )}
        </Line>
        <Line label="To">
          <People label="To" list={draft.to} onChange={(to) => editDraft({ to })} first={!draft.to.length} />
          {!copies && (
            <button type="button" onClick={() => setCopies(true)} className="shrink-0 self-start rounded-md pt-0.5 text-12 text-fg-muted hover:text-fg">
              Cc and Bcc
            </button>
          )}
        </Line>
        {copies && (
          <>
            <Line label="Cc">
              <People label="Cc" list={draft.cc} onChange={(cc) => editDraft({ cc })} />
            </Line>
            <Line label="Bcc">
              <People label="Bcc" list={draft.bcc} onChange={(bcc) => editDraft({ bcc })} />
            </Line>
          </>
        )}
        <Line label="Subject">
          <input
            aria-label="Subject"
            value={draft.subject}
            onChange={(e) => editDraft({ subject: e.target.value })}
            className="min-w-0 flex-1 bg-transparent text-13 text-fg outline-none"
          />
        </Line>
      </div>
      <textarea
        ref={text}
        aria-label="Text"
        value={draft.text}
        onChange={(e) => editDraft({ text: e.target.value })}
        placeholder="Write something"
        className="min-h-0 flex-1 resize-none bg-transparent px-4 py-3 text-14 leading-[22px] text-fg outline-none placeholder:text-fg-muted"
      />
      {draft.quote && <p className="m-0 shrink-0 truncate px-4 pb-2 text-12 text-fg-muted">The earlier mail is added below</p>}
      {draft.files.length > 0 && (
        <ul aria-label="Files" className="m-0 flex max-h-[84px] shrink-0 list-none flex-wrap gap-1.5 overflow-y-auto px-4 pb-2">
          {draft.files.map((f) => (
            <li key={f.path} className="flex h-7 max-w-[240px] items-center gap-1.5 rounded-lg bg-raised-3 pr-1 pl-2.5 text-12 text-fg">
              <span className="truncate">{f.name}</span>
              <span className="shrink-0 text-fg-muted tabular">{bytes(f.size)}</span>
              <Remove label={`Remove ${f.name}`} onClick={() => editDraft({ files: draft.files.filter((x) => x.path !== f.path) })} />
            </li>
          ))}
        </ul>
      )}
      <footer className="flex shrink-0 items-center gap-2 px-3 pb-3">
        <Button variant="primary" className="h-9 px-5" title="Send (Ctrl+Enter)" disabled={busy || size > LARGEST} onClick={() => void go()}>
          Send
        </Button>
        <IconButton label="Attach files" onClick={() => void pickFiles()}>
          <Paperclip {...icon} />
        </IconButton>
        <span role="alert" className="min-w-0 flex-1 truncate text-12 text-danger">
          {size > LARGEST ? "The files are larger than 25 MB together" : wrong}
        </span>
      </footer>
    </div>
  );
}

const Line = ({ label, children }: { label: string; children: ReactNode }) => (
  <div className="flex min-h-9 items-center gap-2 border-b border-hairline py-1.5">
    <span className="w-14 shrink-0 self-start pt-0.5 text-12 text-fg-muted">{label}</span>
    {children}
  </div>
);

const Remove = ({ label, onClick }: { label: string; onClick: () => void }) => (
  <button type="button" aria-label={label} onClick={onClick} className="grid size-5 shrink-0 place-items-center rounded-md text-fg-muted hover:bg-raised-2 hover:text-fg">
    <X size={12} strokeWidth={1.5} />
  </button>
);

/** As strict as Rust, which has the last word. */
const isAddress = (a: string) => /^[^\s@<>"(),:;[\]\\]+@[a-z0-9-]+(\.[a-z0-9-]+)+$/i.test(a);

function People({ label, list, onChange, first }: { label: string; list: string[]; onChange: (list: string[]) => void; first?: boolean }) {
  const [typed, setTyped] = useState("");
  const [at, setAt] = useState(0);
  const known = useKnown();
  const words = typed.trim().toLowerCase();
  const found = words ? known.filter((p) => !list.includes(p.address) && (p.address.includes(words) || p.name.toLowerCase().includes(words))).slice(0, 5) : [];
  const add = (text: string) => {
    const all = text.split(/[\s,;]+/).map((a) => a.replace(/^<|>$/g, "")).filter((a) => a.includes("@"));
    setTyped("");
    setAt(0);
    if (all.length) onChange([...new Set([...list, ...all])]);
  };
  const keys = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "ArrowDown" && found.length) setAt((at + 1) % found.length);
    else if (e.key === "ArrowUp" && found.length) setAt((at + found.length - 1) % found.length);
    else if (e.key === "Backspace" && !typed) return onChange(list.slice(0, -1));
    else if ((e.key === "Enter" && !e.ctrlKey) || (e.key === "Tab" && typed) || e.key === "," || e.key === ";") {
      // A whole address is taken as it is; a part of one means the person found.
      if (words) add(isAddress(words) ? typed : (found[at]?.address ?? typed));
    } else if (e.key === "Escape" && typed) {
      e.stopPropagation();
      return setTyped("");
    } else return;
    e.preventDefault();
  };
  return (
    <div className="relative flex min-w-0 flex-1 flex-wrap items-center gap-1">
      {list.map((a) => (
        <span
          key={a}
          title={isAddress(a) ? undefined : "This is not an address"}
          className={cn("flex h-6 max-w-full items-center gap-1 rounded-md bg-raised-3 pr-0.5 pl-2 text-12", isAddress(a) ? "text-fg" : "text-danger")}
        >
          <span className="truncate">{a}</span>
          <Remove label={`Remove ${a}`} onClick={() => onChange(list.filter((x) => x !== a))} />
        </span>
      ))}
      <input
        aria-label={label}
        role="combobox"
        aria-expanded={found.length > 0}
        aria-controls={`${label}-found`}
        aria-activedescendant={found.length ? `${label}-${at}` : undefined}
        autoFocus={first}
        value={typed}
        spellCheck={false}
        onChange={(e) => {
          // Several pasted at once.
          if (/[,;\n]/.test(e.target.value)) return add(e.target.value);
          setTyped(e.target.value);
          setAt(0);
        }}
        onKeyDown={keys}
        onBlur={() => add(typed)}
        className="h-6 min-w-24 flex-1 bg-transparent text-13 text-fg outline-none"
      />
      {found.length > 0 && (
        <motion.div {...enter(0, { y: -6 })} className="absolute top-full left-0 z-10 mt-1.5 w-[320px] rounded-xl shadow-[0_12px_32px_rgb(0_0_0/0.5)]">
          <Surface lift="bg-raised-3" />
          <ul id={`${label}-found`} role="listbox" className="relative m-0 list-none p-1">
            {found.map((p, i) => (
              <li
                key={p.address}
                id={`${label}-${i}`}
                role="option"
                aria-selected={i === at}
                onPointerEnter={() => setAt(i)}
                // Before the field loses focus and takes what was typed.
                onPointerDown={(e) => {
                  e.preventDefault();
                  add(p.address);
                }}
                className={cn("flex flex-col rounded-lg px-2.5 py-1.5", i === at && "bg-raised-2")}
              >
                <span className="truncate text-13 text-fg">{p.name || p.address}</span>
                <span className="truncate text-12 text-fg-muted">{p.address}</span>
              </li>
            ))}
          </ul>
        </motion.div>
      )}
    </div>
  );
}

/** The people in the mails that are loaded, to complete an address. */
function useKnown() {
  const inbox = useIsland((s) => s.mail?.mails);
  const list = useDesk((s) => s.list.mails);
  const open = useDesk((s) => s.open?.mails);
  return useMemo(() => {
    const all = new Map<string, { name: string; address: string }>();
    const put = (name: string, address: string) => {
      const key = address.toLowerCase();
      // Nobody reads what is sent there.
      if (isAddress(key) && !/no-?reply|do-?not-?reply|notifications?@|mailer/.test(key) && !all.has(key)) all.set(key, { name, address: key });
    };
    for (const m of open ?? []) [m.from, ...m.to, ...m.cc].forEach((p) => put(p.name, p.address));
    for (const m of [...(inbox ?? []), ...list]) put(m.from, m.address);
    return [...all.values()];
  }, [inbox, list, open]);
}

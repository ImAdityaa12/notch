// The Mail tab: the latest inbox mails of every account, newest first.
//
// After the middle column of Email Application by ShadcnStudio
// (https://21st.dev/@clevision/components/shadcn-studio-email-application-01):
// "All" and "Unread" above the list, and a row with the sender's initials,
// sender and time on one line, the subject under it, both stronger while
// unread, and a colored dot. Changed for the island: Notch's own
// tokens and controls, the dot stands for the account and carries its name,
// a second row filters by account, and there is no folder list or preview: a
// mail opens in the large window (src/desk).
//
// Senders and subjects come from strangers: rendered as text nodes only.
import { CircleAlert, Inbox, Mail as MailIcon, Maximize2, PenLine, Settings2, WifiOff } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Button, Chip, IconButton, icon } from "../../island/ui";
import { commands } from "../../lib/bridge";
import { ago, cn } from "../../lib/format";
import { useNow } from "../../lib/hooks";
import { useIsland, type Mail, type MailAccount } from "../../store/island";
import { AccountDot, SignInButton } from "./account";
import { MailAccounts, Steps, type Step } from "./Accounts";
import { problem, signInError } from "./text";

/** Height of the scrolling list; the account filter takes its row from it. */
const LIST_HEIGHT = 292;
const FILTER_ROW = 36;

const openAccounts = () => useIsland.getState().set({ panel: "mail" });

export function InboxPanel() {
  const mail = useIsland((s) => s.mail);
  const { accounts, clientId } = useIsland((s) => s.settings.mail);
  const now = useNow(30_000);
  const view = useIsland((s) => s.mailView);
  const setView = (mailView: typeof view) => useIsland.getState().set({ mailView });
  const unreadOnly = view === "unread";
  const [picked, setPicked] = useState<string | null>(null);

  // Opening the tab looks for new mail at once.
  useEffect(() => commands.mailCheck(), []);

  // The picked account may have been removed.
  const only = accounts.some((a) => a.email === picked) ? picked : null;
  const byEmail = useMemo(() => new Map(accounts.map((a) => [a.email, a])), [accounts]);
  const mails = mail?.mails ?? [];
  const inAccount = only ? mails.filter((m) => m.account === only) : mails;
  const unread = inAccount.filter((m) => m.unread).length;
  const shown = unreadOnly ? inAccount.filter((m) => m.unread) : inAccount;

  // Without a Google client this is the setup, one step at a time.
  if (accounts.length === 0) return clientId || mail?.builtIn ? <NoAccounts /> : <MailAccounts />;

  const statusOf = (a: MailAccount) => mail?.status[a.email] ?? "loading";
  const visible = accounts.filter((a) => !only || a.email === only);
  const loading = shown.length === 0 && visible.some((a) => statusOf(a) === "loading");
  const troubled = visible.filter((a) => problem(statusOf(a)));

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-1">
          <Chip selected={view === "all"} onClick={() => setView("all")}>
            All
          </Chip>
          <Chip selected={unreadOnly} onClick={() => setView("unread")}>
            <span className="inline-flex items-center gap-1.5">
              Unread
              {unread > 0 && (
                <span className="rounded-full bg-unread px-1.5 text-12 leading-4 font-medium text-white tabular">
                  {unread}
                </span>
              )}
            </span>
          </Chip>
        </div>
        <span className="flex">
          <IconButton label="Write a mail" className="size-7" onClick={() => commands.desk({ at: "write" })}>
            <PenLine {...icon} />
          </IconButton>
          <IconButton label="Mail accounts" className="size-7" onClick={openAccounts}>
            <Settings2 {...icon} />
          </IconButton>
          <IconButton
            label="Open in a large window"
            className="size-7"
            onClick={() => commands.desk({ at: "inbox" })}
          >
            <Maximize2 size={14} strokeWidth={1.5} />
          </IconButton>
        </span>
      </div>

      {accounts.length > 1 && (
        <div role="group" aria-label="Account" className="-mx-1 flex shrink-0 gap-1 overflow-x-auto px-1">
          <Chip selected={!only} className="shrink-0" onClick={() => setPicked(null)}>
            Every account
          </Chip>
          {accounts.map((a) => (
            <Chip
              key={a.email}
              title={a.email}
              selected={only === a.email}
              className="shrink-0"
              onClick={() => setPicked(only === a.email ? null : a.email)}
            >
              <span className="inline-flex items-center gap-1.5">
                <AccountDot color={a.color} />
                {a.name}
              </span>
            </Chip>
          ))}
        </div>
      )}

      <div
        data-no-drag
        style={{ height: LIST_HEIGHT - (accounts.length > 1 ? FILTER_ROW : 0) }}
        className="-mx-1 flex flex-col gap-0.5 overflow-y-auto px-1"
      >
        {troubled.map((a) => (
          <Trouble key={a.email} account={a} />
        ))}
        {shown.map((m) => (
          <Row key={`${m.account}/${m.id}`} mail={m} account={byEmail.get(m.account)} now={now} />
        ))}
        {shown.length === 0 && (loading || troubled.length === 0) && (
          <Empty
            icon={<Inbox className="size-[18px]" strokeWidth={1.5} />}
            title={loading ? "Loading mail" : unreadOnly ? "Nothing unread" : "The inbox is empty"}
            detail={loading ? "The latest mails of each account show up here" : "New mail shows up here"}
          />
        )}
      </div>
    </div>
  );
}

function Row({ mail: m, account, now }: { mail: Mail; account?: MailAccount; now: number }) {
  return (
    <button
      type="button"
      title={m.address}
      onClick={() => commands.desk({ at: "mail", account: m.account, thread: m.thread, subject: m.subject })}
      className="group/row flex w-full shrink-0 items-center gap-3 rounded-[14px] px-2 py-2 text-left transition-colors duration-150 ease-out hover:bg-raised-2 focus-visible:ring-2 focus-visible:ring-fg/25 focus-visible:outline-none"
    >
      <span
        aria-hidden
        className="grid size-8 shrink-0 place-items-center rounded-[9px] bg-raised-2 text-12 font-medium text-fg-2 group-hover/row:bg-raised-3"
      >
        {initials(m.from)}
      </span>
      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-2">
          <span className={cn("min-w-0 flex-1 truncate text-13", m.unread ? "font-medium text-fg" : "text-fg-2")}>
            {m.from || "Unknown sender"}
          </span>
          <span className="shrink-0 text-12 text-fg-muted tabular">{ago(m.atMs, now)}</span>
          <span
            role={m.unread ? "img" : undefined}
            aria-label={m.unread ? "Unread" : undefined}
            className={cn("size-[7px] shrink-0 rounded-full", m.unread && "bg-unread")}
          />
        </span>
        <span className="flex items-center gap-3 text-12">
          <span className={cn("min-w-0 flex-1 truncate", m.unread ? "text-fg" : "text-fg-muted")}>
            {m.subject || "No subject"}
          </span>
          {account && (
            <span className="flex max-w-[112px] shrink-0 items-center gap-1.5 text-fg-muted">
              <AccountDot color={account.color} className="size-1.5" />
              <span className="truncate">{account.name}</span>
            </span>
          )}
        </span>
      </span>
    </button>
  );
}

/** One account's problem, above the mail. The others carry on below it. */
function Trouble({ account }: { account: MailAccount }) {
  const mail = useIsland((s) => s.mail);
  const status = mail?.status[account.email] ?? "loading";
  const p = problem(status);
  if (!p) return null;
  return (
    <div className="mb-1 flex shrink-0 items-center gap-3 rounded-[14px] bg-raised px-3 py-2">
      {status === "offline" ? (
        <WifiOff {...icon} className="shrink-0 text-fg-muted" />
      ) : (
        <CircleAlert {...icon} className={cn("shrink-0", p.action ? "text-danger" : "text-fg-muted")} />
      )}
      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-1.5 text-13 text-fg">
          <AccountDot color={account.color} />
          <span className="truncate">{account.name}</span>
        </span>
        <span className="block text-12 text-fg-muted">{p.text}</span>
      </span>
      {p.action === "signin" && (
        <SignInButton email={account.email} label="Sign in again" />
      )}
      {p.action === "setup" && (
        <Button className="shrink-0 px-3" onClick={openAccounts}>
          Check setup
        </Button>
      )}
    </div>
  );
}

const CONNECT: Step[] = [
  ["publish", "Allow your address", "Under Test users, unless you published the app"],
  [null, "Press Add account", "Sign in on the page that opens in your browser"],
  [null, "Continue past Google's warning", "It has not verified the app, because it is your own"],
  [null, "Allow Gmail and the calendar", "Tick both boxes. Notch only reads the calendar"],
];

/** The Google client is there, but no account yet. */
function NoAccounts() {
  const signIn = useIsland((s) => s.mail?.signIn);
  if (signIn?.waiting) {
    return (
      <Empty
        icon={<MailIcon className="size-[18px]" strokeWidth={1.5} />}
        title="Finish signing in in your browser"
        detail="Notch connects as soon as Google sends you back"
      >
        <span className="flex gap-2">
          <Button onClick={() => commands.mailSignInCancel()}>Cancel</Button>
          <Button onClick={() => commands.mailSignIn(signIn.email ?? undefined)}>Open again</Button>
        </span>
      </Empty>
    );
  }
  return (
    <div className="flex flex-col gap-2">
      <p className="m-0 text-12 text-fg-muted">
        Connect each Gmail account once. After that it works with every browser closed
      </p>
      <Steps steps={CONNECT} />
      <div className="flex items-center gap-3">
        <p className="m-0 min-w-0 flex-1 text-12 text-fg-muted">{signIn?.error && signInError(signIn.error)}</p>
        <Button onClick={openAccounts}>Setup</Button>
        <Button variant="primary" onClick={() => commands.mailSignIn()}>
          Add account
        </Button>
      </div>
    </div>
  );
}

function Empty({
  icon,
  title,
  detail,
  children,
}: {
  icon: ReactNode;
  title: string;
  detail: string;
  children?: ReactNode;
}) {
  return (
    <div className="flex flex-col items-center gap-2 px-6 py-10 text-center">
      <span className="grid size-10 place-items-center rounded-xl bg-raised text-fg-muted">{icon}</span>
      <p className="m-0 text-13 font-medium text-fg">{title}</p>
      <p className="m-0 max-w-[280px] text-12 text-fg-muted">{detail}</p>
      {children && <div className="mt-2">{children}</div>}
    </div>
  );
}

/** "Priya Shah" is PS, "priya@example.com" is P. */
function initials(name: string) {
  const words: string[] = name.split("@")[0].match(/[\p{L}\p{N}]+/gu) ?? [];
  const pick = words.length > 1 ? [words[0], words[words.length - 1]] : words;
  return pick.map((w) => Array.from(w)[0].toUpperCase()).join("") || "?";
}

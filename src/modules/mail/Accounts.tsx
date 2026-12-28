// Mail accounts, opened from the Mail tab and from settings: the Google
// setup, each account's name, color and alerts, and quiet hours.
import { ChevronDown, ExternalLink } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { Unfold } from "../../island/parts";
import { Button, Chip, Toggle, icon } from "../../island/ui";
import { commands } from "../../lib/bridge";
import { cn } from "../../lib/format";
import { useKeyboardField } from "../../lib/hooks";
import { MAIL_COLORS, useIsland, type MailAccount, type MailAnnounce } from "../../store/island";
import { AccountDot, SignInButton } from "./account";
import { problem, signInError } from "./text";

const ANNOUNCE: [MailAnnounce, string][] = [
  ["all", "Everything"],
  ["primary", "Primary"],
  ["important", "Important"],
  ["none", "None"],
];
/** It is always said when a meeting begins too. */
const REMIND: [number, string][] = [
  [0, "Off"],
  [5, "5 min"],
  [10, "10 min"],
  [15, "15 min"],
  [30, "30 min"],
];
/** Matches NAME_MAX in Rust. */
const NAME_MAX = 20;

const field =
  "h-7 rounded-lg bg-raised-2 px-2.5 text-13 text-fg outline-none placeholder:text-fg-muted focus:bg-raised-3";

export function MailAccounts() {
  const { accounts, clientId, quiet, plan, pictures } = useIsland((s) => s.settings.mail);
  const calendar = useIsland((s) => s.settings.calendar);
  const signIn = useIsland((s) => s.mail?.signIn);
  const builtIn = useIsland((s) => !!s.mail?.builtIn);
  const ready = !!clientId || builtIn;
  const [editing, setEditing] = useState(false);
  const [open, setOpen] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const waiting = !!signIn?.waiting;

  return (
    <div className="-mx-1 flex max-h-[372px] flex-col gap-2 overflow-y-auto px-1 pb-0.5">
      {!ready || editing ? (
        <Setup first={!ready} onDone={() => setEditing(false)} />
      ) : (
        <>
          {accounts.map((a) => (
            <Account
              key={a.email}
              account={a}
              open={open === a.email}
              onToggle={() => setOpen(open === a.email ? null : a.email)}
              onRemoved={(how) =>
                setNote(
                  how === "ok"
                    ? null
                    : how === "revoke"
                      ? "Removed here, but Google could not be told. End its access on Google's page too"
                      : "Windows could not delete the sign-in. Try again",
                )
              }
            />
          ))}
          {note && (
            <p className="m-0 flex shrink-0 items-center gap-2 text-12 text-fg-muted">
              <span className="flex-1">{note}</span>
              {note.startsWith("Removed") && (
                <Chip selected={false} onClick={() => commands.mailHelp("permissions")}>
                  Open page
                </Chip>
              )}
            </p>
          )}

          <div className="flex shrink-0 items-center gap-3">
            {waiting ? (
              <>
                <p className="m-0 min-w-0 flex-1 text-12 text-fg-muted">
                  Finish in your browser. If Google says it has not verified the app, choose Advanced, then the link
                  to continue: the app is your own
                </p>
                <Button onClick={() => commands.mailSignInCancel()}>Cancel</Button>
              <Button onClick={() => commands.mailSignIn(signIn?.email ?? undefined)}>Open again</Button>
              </>
            ) : (
              <>
                <p className="m-0 min-w-0 flex-1 text-12 text-fg-muted">
                  {signIn?.error ? signInError(signIn.error) : accounts.length ? "" : "No account yet"}
                </p>
                <Button
                  variant={accounts.length ? "secondary" : "primary"}
                  onClick={() => {
                    setNote(null);
                    commands.mailSignIn();
                  }}
                >
                  Add account
                </Button>
              </>
            )}
          </div>

          <div className="h-px shrink-0 bg-hairline" />
          <Row label="Quiet hours">
            {quiet.on && (
              <span className="flex items-center gap-1.5 text-12 text-fg-muted">
                <TimeField label="Quiet from" value={quiet.from} onSave={(from) => commands.mailQuiet({ from })} />
                to
                <TimeField label="Quiet until" value={quiet.to} onSave={(to) => commands.mailQuiet({ to })} />
              </span>
            )}
            <Toggle label="Quiet hours" checked={quiet.on} onChange={(on) => commands.mailQuiet({ on })} />
          </Row>
          {accounts.length > 0 && (
            <Row label="Read mails for the plan of the day">
              <Toggle
                label="Read mails for the plan of the day, on this PC"
                checked={plan}
                onChange={(plan) => commands.setSettings({ mail: { plan } })}
              />
            </Row>
          )}
          {accounts.length > 0 && (
            <>
              <Row label="Meetings from my calendar">
                <Toggle label="Meetings from my calendar" checked={calendar.on} onChange={(on) => commands.setSettings({ calendar: { on } })} />
              </Row>
              <Unfold show={calendar.on}>
                <Row label="Remind me before one">
                  <div className="flex">
                    {REMIND.map(([minutes, label]) => (
                      <Chip key={minutes} className="px-2" selected={calendar.remind === minutes} onClick={() => commands.setSettings({ calendar: { remind: minutes } })}>
                        {label}
                      </Chip>
                    ))}
                  </div>
                </Row>
                <Row label="Sound with a reminder">
                  <Toggle label="Sound with a reminder" checked={calendar.sound} onChange={(sound) => commands.setSettings({ calendar: { sound } })} />
                </Row>
              </Unfold>
            </>
          )}
          <Row label="Load pictures in mails">
            <Toggle
              label="Load pictures in mails. Their sender can see that"
              checked={pictures}
              onChange={(pictures) => commands.setSettings({ mail: { pictures } })}
            />
          </Row>
          <Row label="Google client ID">
            {!clientId && <span className="text-12 text-fg-muted">Built in</span>}
            <Chip selected={false} onClick={() => setEditing(true)}>
              Change
            </Chip>
          </Row>
        </>
      )}
    </div>
  );
}

/* ---------- One account ---------- */

function Account({
  account: a,
  open,
  onToggle,
  onRemoved,
}: {
  account: MailAccount;
  open: boolean;
  onToggle: () => void;
  onRemoved: (how: "ok" | "revoke" | "failed") => void;
}) {
  const status = useIsland((s) => s.mail?.status[a.email] ?? "loading");
  const [confirm, setConfirm] = useState(false);
  const [removing, setRemoving] = useState(false);
  const p = problem(status);
  useEffect(() => setConfirm(false), [open]);

  return (
    <div className="shrink-0 rounded-[14px] bg-raised">
      <div className="flex items-center gap-2 pr-2">
        <button
          type="button"
          aria-expanded={open}
          onClick={onToggle}
          className="flex min-w-0 flex-1 items-center gap-3 rounded-[14px] py-2 pl-3 text-left"
        >
          <AccountDot color={a.color} />
          <span className="min-w-0 flex-1">
            <span className="block truncate text-13 text-fg">{a.name}</span>
            <span className="block truncate text-12 text-fg-muted">{p ? p.text : a.email}</span>
          </span>
          <ChevronDown {...icon} className={cn("shrink-0 text-fg-muted transition-[rotate]", open && "rotate-180")} />
        </button>
        {p?.action === "signin" && (
          <SignInButton email={a.email} label="Sign in again" />
        )}
      </div>

      {open && (
        <div className="flex flex-col gap-1 px-3 pb-2">
          {p && <p className="m-0 truncate text-12 text-fg-muted">{a.email}</p>}
          <Row label="Name">
            <TextField
              label="Account name"
              value={a.name}
              maxLength={NAME_MAX}
              className="w-40"
              onSave={(name) => commands.mailAccountSet(a.email, { name })}
            />
          </Row>
          <Row label="Color">
            <div role="radiogroup" aria-label="Color" className="flex gap-1">
              {MAIL_COLORS.map((c) => (
                <button
                  key={c}
                  type="button"
                  role="radio"
                  aria-checked={a.color === c}
                  aria-label={c}
                  onClick={() => commands.mailAccountSet(a.email, { color: c })}
                  className={cn(
                    "grid size-7 place-items-center rounded-lg",
                    a.color === c
                      ? "bg-raised-2 shadow-[inset_0_0_0_1px_var(--color-hairline)]"
                      : "hover:bg-raised-2",
                  )}
                >
                  <AccountDot color={c} className="size-3" />
                </button>
              ))}
            </div>
          </Row>
          <Row label="Alerts">
            <div className="flex">
              {ANNOUNCE.map(([id, label]) => (
                <Chip
                  key={id}
                  className="px-2.5"
                  selected={a.announce === id}
                  onClick={() => commands.mailAccountSet(a.email, { announce: id })}
                >
                  {label}
                </Chip>
              ))}
            </div>
          </Row>
          <Row label={confirm ? "Remove it and end its access?" : "Remove"}>
            {confirm ? (
              <div className="flex gap-1">
                <Chip selected={false} onClick={() => setConfirm(false)}>
                  Keep
                </Chip>
                <Chip
                  selected
                  className="!text-danger"
                  disabled={removing}
                  onClick={() => {
                    setRemoving(true);
                    void commands.mailRemove(a.email).then((how) => {
                      setRemoving(false);
                      onRemoved(how);
                    });
                  }}
                >
                  Remove
                </Chip>
              </div>
            ) : (
              <Chip selected={false} onClick={() => setConfirm(true)}>
                Remove account
              </Chip>
            )}
          </Row>
        </div>
      )}
    </div>
  );
}

/* ---------- The user's own Google client ---------- */

type HelpPage = Parameters<typeof commands.mailHelp>[0];

/** A page at Google to open (or null), what to do, and how. */
export type Step = [HelpPage | null, string, string];

const STEPS: Step[] = [
  ["project", "Create a project", "Any name, such as Notch"],
  ["api", "Turn on the Gmail API", "Press Enable"],
  ["calendar-api", "Turn on the Google Calendar API", "For your meetings. Press Enable"],
  ["consent", "Set up the sign-in page", "Get started, then choose External"],
  ["publish", "Allow your Gmail addresses", "Under Test users, press Add users"],
  ["client", "Create a client", "Type: Desktop app. Copy the ID and the secret"],
];

/** The client ID being entered. Kept while the island closes, since people
 *  go back to the browser to copy the secret. */
let draftId: string | null = null;

function Setup({ first, onDone }: { first: boolean; onDone: () => void }) {
  const saved = useIsland((s) => s.settings.mail.clientId);
  const hasSecret = useIsland((s) => !!s.mail?.hasSecret);
  const builtIn = useIsland((s) => !!s.mail?.builtIn);
  const [id, setId] = useState(draftId ?? saved);
  const [secret, setSecret] = useState("");
  const [error, setError] = useState<string | null>(null);
  const idKeyboard = useKeyboardField<HTMLInputElement>();
  const secretKeyboard = useKeyboardField<HTMLInputElement>();
  const done = () => {
    draftId = null;
    onDone();
  };

  const save = async () => {
    const wrong = await commands.mailSetClient(id, secret);
    setSecret("");
    if (!wrong) return done();
    setError(
      wrong === "id" ? "A client ID ends in .apps.googleusercontent.com" : "Windows could not save the secret",
    );
  };

  return (
    <form
      className="flex shrink-0 flex-col gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      {first && (
        <>
          <p className="m-0 text-12 text-fg-muted">
            Gmail asks for a Google client of your own. It is free, takes about ten minutes, and one is enough for all
            your accounts
          </p>
          <Steps steps={STEPS} />
        </>
      )}
      <Row label="Client ID">
        <input
          aria-label="Client ID"
          value={id}
          spellCheck={false}
          autoComplete="off"
          placeholder="…apps.googleusercontent.com"
          onChange={(e) => {
            setId((draftId = e.target.value));
            setError(null);
          }}
          {...idKeyboard}
          className={cn(field, "w-64")}
        />
      </Row>
      <Row label="Client secret">
        <input
          aria-label="Client secret"
          type="password"
          value={secret}
          autoComplete="off"
          placeholder={hasSecret && saved && id === saved ? "Saved" : "GOCSPX-…"}
          onChange={(e) => setSecret(e.target.value)}
          {...secretKeyboard}
          className={cn(field, "w-64")}
        />
      </Row>
      <div className="flex items-center gap-2">
        <p className="m-0 min-w-0 flex-1 text-12 text-fg-muted">
          {error ??
            (accountsNote(saved, id, builtIn) || "The secret is kept in Windows Credential Manager")}
        </p>
        {!first && <Button onClick={done}>Cancel</Button>}
        <Button type="submit" variant="primary" disabled={!id.trim() && !builtIn}>
          Save
        </Button>
      </div>
    </form>
  );
}

/** Numbered steps, each with a button for its page at Google. */
export function Steps({ steps }: { steps: Step[] }) {
  return (
    <ol className="m-0 flex list-none flex-col p-0">
      {steps.map(([page, title, detail], i) => (
        <li key={title} className="flex h-10 items-center gap-3">
          <span className="grid size-6 shrink-0 place-items-center rounded-lg bg-raised text-12 text-fg-2 tabular">
            {i + 1}
          </span>
          <span className="min-w-0 flex-1">
            <span className="block truncate text-13 text-fg">{title}</span>
            <span className="block truncate text-12 text-fg-muted">{detail}</span>
          </span>
          {page && (
            <Chip selected={false} aria-label={`Open the page: ${title}`} onClick={() => commands.mailHelp(page)}>
              <span className="inline-flex items-center gap-1.5">
                Open <ExternalLink size={12} strokeWidth={1.75} />
              </span>
            </Chip>
          )}
        </li>
      ))}
    </ol>
  );
}

function accountsNote(saved: string, id: string, builtIn: boolean) {
  if (builtIn && !id.trim()) return "Leave both empty to use the client built into Notch";
  return (saved || builtIn) && id.trim() !== saved ? "With another client, each account has to sign in again" : "";
}

/* ---------- Fields ---------- */

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex h-9 shrink-0 items-center justify-between gap-3">
      <span className="text-13 text-fg">{label}</span>
      <div className="flex items-center gap-3">{children}</div>
    </div>
  );
}

/** Saved on Enter and on leaving the field. */
function TextField({
  label,
  value,
  onSave,
  className,
  maxLength,
  type = "text",
}: {
  label: string;
  value: string;
  onSave: (value: string) => void;
  className?: string;
  maxLength?: number;
  type?: "text" | "time";
}) {
  const [draft, setDraft] = useState(value);
  const keyboard = useKeyboardField<HTMLInputElement>();
  useEffect(() => setDraft(value), [value]);
  return (
    <input
      aria-label={label}
      type={type}
      value={draft}
      maxLength={maxLength}
      spellCheck={false}
      onChange={(e) => setDraft(e.target.value)}
      onPointerDown={keyboard.onPointerDown}
      onFocus={keyboard.onFocus}
      onBlur={(e) => {
        const next = draft.trim();
        if (next && next !== value) onSave(next);
        else setDraft(value);
        keyboard.onBlur(e);
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter") e.currentTarget.blur();
      }}
      className={cn(field, className)}
    />
  );
}

function TimeField(props: { label: string; value: string; onSave: (value: string) => void }) {
  return (
    <TextField
      {...props}
      type="time"
      className="w-[92px] tabular [color-scheme:dark] [&::-webkit-calendar-picker-indicator]:hidden"
    />
  );
}

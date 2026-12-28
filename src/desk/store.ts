// What the large window shows, and what the person does in it. Mail comes from
// Gmail through Rust when it is asked for; only the inbox is kept up to date by
// itself (store/island.ts).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";
import { inApp, type DeskPlace } from "../lib/bridge";
import { useIsland, type Mail } from "../store/island";
import { demoList, demoPictures, demoSend, demoThread } from "./demo";

export type Folder = "inbox" | "starred" | "sent" | "trash" | "all";
export type Place = { at: "today" } | { at: "folder"; folder: Folder } | { at: "meetings"; id: string | null };

export type Person = { name: string; address: string };
/** A piece of the text, or a link with the address it really leads to. */
export type Run = { text: string; url?: string };
export type MailFile = { part: string; name: string; size: number };
export type Message = {
  id: string;
  from: Person;
  to: Person[];
  cc: Person[];
  replyTo: Person[];
  subject: string;
  atMs: number;
  unread: boolean;
  starred: boolean;
  /** The person sent it. */
  sent: boolean;
  trashed: boolean;
  body: Run[];
  /** The earlier mails it repeats below. */
  quoted: Run[];
  /** As its sender made it. It goes into the sealed frame (MailFrame.tsx) and
   *  nowhere else. */
  html: string | null;
  /** The pictures in it that came with the mail. */
  pictures: { part: string; cid: string }[];
  files: MailFile[];
  /** Only the first part of a very long one. */
  cut: boolean;
};

export type Picked = { path: string; name: string; size: number };
/** A mail being written. Matches `Draft` in Rust. */
export type Draft = {
  account: string;
  to: string[];
  cc: string[];
  bcc: string[];
  subject: string;
  text: string;
  files: Picked[];
  /** The mail it answers. */
  answers: string | null;
  /** The line above the answered mail, which Rust repeats below. */
  quote: string | null;
};

export type Page = { mails: Mail[]; more: string[]; failed: Record<string, string> };

/** A conversation in the list: its newest mail, and how many are listed. */
export type Row = { key: string; mail: Mail; count: number; unread: boolean; starred: boolean };

export type What = "read" | "unread" | "star" | "unstar" | "archive" | "inbox" | "trash" | "restore" | "restore-inbox";

type Open = { account: string; thread: string; subject: string; mails: Message[] | null; error: string | null };
type Listing = Page & {
  /** Which list this is; an answer for another one comes too late. */
  key: string;
  loading: boolean;
  /** Older ones were asked for, so `more` is known. */
  paged: boolean;
};
type Toast = { id: number; text: string; undo?: () => void; label: string };

type State = {
  place: Place;
  /** Only this account, or all of them. */
  account: string | null;
  search: string;
  list: Listing;
  /** Conversations ticked in the list. */
  picked: Set<string>;
  /** What was just changed, until Gmail and the list agree. */
  changed: Map<string, { gone?: boolean; unread?: boolean; starred?: boolean }>;
  open: Open | null;
  /** The mails being written. The last one is in view. */
  drafts: Draft[];
  minimized: boolean;
  toast: Toast | null;
};

const empty: Listing = { key: "", mails: [], more: [], failed: {}, loading: false, paged: false };

export const useDesk = create<State>()(() => ({
  place: { at: "folder", folder: "inbox" },
  account: null,
  search: "",
  list: empty,
  picked: new Set(),
  changed: new Map(),
  open: null,
  drafts: [],
  minimized: false,
  toast: null,
}));

const { getState: get, setState: set } = useDesk;

export const threadKey = (account: string, thread: string) => `${account}/${thread}`;
const keyOf = (m: Mail) => threadKey(m.account, m.thread);

/* ---------- Going places ---------- */

export function go(place: Place) {
  set({ place, open: null, search: "", picked: new Set() });
  void load();
}

export function pickAccount(account: string | null) {
  set({ account, open: null, picked: new Set() });
  void load();
}

export function search(words: string) {
  set({ search: words, open: null, picked: new Set() });
  // Searching looks everywhere, whichever page was open.
  if (words.trim() && get().place.at !== "folder") set({ place: { at: "folder", folder: "inbox" } });
  void load();
}

/** The folder to ask for. A search in the inbox looks in every folder. */
function asked() {
  const { place, account, search } = get();
  if (place.at !== "folder") return null;
  const words = search.trim();
  const folder: Folder = words && place.folder === "inbox" ? "all" : place.folder;
  return { folder, email: account, search: words, key: `${folder}|${account ?? ""}|${words}` };
}

/** The inbox itself comes from the live state and needs no asking. */
export const isLive = (s: Pick<State, "place" | "search">) =>
  s.place.at === "folder" && s.place.folder === "inbox" && !s.search.trim();

async function page(a: NonNullable<ReturnType<typeof asked>>, older: Record<string, number> | null): Promise<Page> {
  const { folder, email, search } = a;
  if (!inApp) return demoList(folder, email, search, older);
  return invoke<Page>("mail_list", { folder, email, search, older });
}

export async function load() {
  const a = asked();
  if (!a) return;
  if (isLive(get())) {
    set({ list: { ...empty, key: a.key } });
    return;
  }
  const before = get().list;
  set({ list: { ...(before.key === a.key ? before : empty), key: a.key, loading: true } });
  const found = await page(a, null).catch(() => ({ mails: [], more: [], failed: { "": "busy" } }));
  if (get().list.key === a.key) set({ list: { ...found, key: a.key, loading: false, paged: true } });
}

/** Mails from before the oldest one listed, for each account. */
export async function loadOlder() {
  const a = asked();
  const { list } = get();
  if (!a || list.loading) return;
  const shown = [...(isLive(get()) ? liveInbox() : []), ...list.mails];
  const older: Record<string, number> = {};
  for (const m of shown) {
    if (list.paged && !list.more.includes(m.account)) continue;
    older[m.account] = Math.min(older[m.account] ?? Infinity, m.atMs);
  }
  if (Object.keys(older).length === 0) return;
  set({ list: { ...list, loading: true } });
  const found = await page(a, older).catch(() => null);
  const now = get().list;
  if (now.key !== a.key) return;
  if (!found) {
    set({ list: { ...now, loading: false } });
    return toast("Gmail did not answer. Try again");
  }
  const have = new Set(now.mails.map((m) => m.account + m.id));
  const mails = [...now.mails, ...found.mails.filter((m) => !have.has(m.account + m.id))];
  set({ list: { ...found, mails, key: a.key, loading: false, paged: true } });
}

export function liveInbox() {
  const { account } = get();
  const all = useIsland.getState().mail?.mails ?? [];
  return account ? all.filter((m) => m.account === account) : all;
}

/** The conversations to list, newest first. */
export function rowsOf(mails: Mail[], changed: State["changed"]): Row[] {
  const rows = new Map<string, Row>();
  const seen = new Set<string>();
  for (const m of [...mails].sort((a, b) => b.atMs - a.atMs)) {
    const id = m.account + m.id;
    if (seen.has(id)) continue;
    seen.add(id);
    const key = keyOf(m);
    const row = rows.get(key);
    if (row) {
      row.count++;
      row.unread ||= m.unread;
      row.starred ||= m.starred;
    } else rows.set(key, { key, mail: m, count: 1, unread: m.unread, starred: m.starred });
  }
  return [...rows.values()].flatMap((r) => {
    const c = changed.get(r.key);
    if (c?.gone) return [];
    return [{ ...r, unread: c?.unread ?? r.unread, starred: c?.starred ?? r.starred }];
  });
}

/* ---------- Reading ---------- */

export async function openThread(account: string, thread: string, subject: string) {
  set({ open: { account, thread, subject, mails: null, error: null } });
  const isThis = () => {
    const o = get().open;
    return o?.account === account && o.thread === thread ? o : null;
  };
  try {
    const mails = inApp ? await invoke<Message[]>("mail_thread", { email: account, thread }) : demoThread(account, thread);
    const o = isThis();
    if (!o) return;
    set({ open: { ...o, mails, subject: mails[0]?.subject || subject } });
    const last = mails[mails.length - 1];
    if (last && mails.some((m) => m.unread)) void change("read", [{ account, thread, id: last.id }], true);
  } catch (e) {
    const o = isThis();
    if (o) set({ open: { ...o, error: String(e) } });
  }
}

export const closeThread = () => set({ open: null });

export async function saveFile(account: string, id: string, file: MailFile) {
  if (!inApp) return toast(`Saved ${file.name} to Downloads`);
  try {
    const path = await invoke<string>("mail_save", { email: account, id, part: file.part });
    toast(`Saved ${file.name} to Downloads`, () => void invoke("reveal_path", { path }).catch(() => {}), "Show");
  } catch (e) {
    toast(e === "disk" ? "The file could not be saved" : `${file.name} could not be loaded. Try again`);
  }
}

/** Pictures that came with a mail, by their part, as data addresses. The last
 *  ones are kept, so that going back to a mail does not load them again. */
export async function loadPictures(account: string, id: string, parts: string[]): Promise<Record<string, string>> {
  const key = [account, id, ...parts].join("/");
  let found = pictures.get(key);
  if (!found) {
    found = inApp ? invoke<Record<string, string>>("mail_pictures", { email: account, id, parts }) : demoPictures(parts);
    pictures.set(key, found);
    found.catch(() => pictures.delete(key));
    if (pictures.size > 12) pictures.delete(pictures.keys().next().value!);
  }
  return found.catch(() => ({}));
}
const pictures = new Map<string, Promise<Record<string, string>>>();

/** Open a link from a mail in the browser. Rust checks the address again. */
export const openLink = (url: string) => {
  if (inApp) void invoke("mail_link", { url }).catch(() => {});
};

/* ---------- Changing ---------- */

export type Target = { account: string; thread: string; id: string };
export const targetOf = (r: Row): Target => ({ account: r.mail.account, thread: r.mail.thread, id: r.mail.id });

const BACK: Partial<Record<What, What>> = { archive: "inbox", inbox: "archive", restore: "trash" };
const SAID: Partial<Record<What, [one: string, many: string]>> = {
  archive: ["Archived", "archived"],
  trash: ["Moved to trash", "moved to trash"],
  inbox: ["Moved to the inbox", "moved to the inbox"],
  restore: ["Taken out of the trash", "taken out of the trash"],
  "restore-inbox": ["Moved to the inbox", "moved to the inbox"],
};

/** Change these conversations. The list shows it at once; if Gmail does not
 *  take it, it goes back. */
export async function change(what: What, targets: Target[], quiet = false) {
  if (targets.length === 0) return;
  const { place, search, open } = get();
  const folder = place.at === "folder" && !search.trim() ? place.folder : "all";
  // Whether they leave the list that is shown.
  const gone =
    what === "trash" ? folder !== "trash" : what === "archive" ? folder === "inbox" : what.startsWith("restore") ? folder === "trash" : false;
  const patch =
    what === "read" || what === "unread"
      ? { unread: what === "unread" }
      : what === "star" || what === "unstar"
        ? { starred: what === "star" }
        : { gone };
  const keys = targets.map((t) => threadKey(t.account, t.thread));
  mark(keys, patch);
  set({ picked: new Set() });
  const leaves = open && keys.includes(threadKey(open.account, open.thread)) && (gone || what === "archive" || what === "trash");
  if (leaves || what === "unread") set({ open: null });

  const groups = new Map<string, Target[]>();
  for (const t of targets) groups.set(t.account, [...(groups.get(t.account) ?? []), t]);
  const results = await Promise.all(
    [...groups].map(([email, rows]) =>
      inApp
        ? invoke("mail_change", { email, what, rows: rows.map(({ thread, id }) => ({ thread, id })) }).then(
            () => null,
            (e) => String(e),
          )
        : null,
    ),
  );
  if (results.some(Boolean)) {
    unmark(keys);
    return toast(results.includes("offline") ? "No connection, so nothing was changed" : "Gmail did not take the change. Try again");
  }
  settle(keys, patch, gone);
  const said = SAID[what];
  if (quiet || !said) return;
  // Trashed from the inbox, it goes back there and not only out of the trash.
  const back = what === "trash" ? (folder === "inbox" ? "restore-inbox" : "restore") : BACK[what];
  toast(
    targets.length === 1 ? said[0] : `${targets.length} ${said[1]}`,
    back && (() => {
      unmark(keys);
      void change(back, targets, true).then(() => load());
    }),
  );
}

function mark(keys: string[], patch: object) {
  const changed = new Map(get().changed);
  for (const k of keys) changed.set(k, { ...changed.get(k), ...patch });
  set({ changed });
}

function unmark(keys: string[]) {
  const changed = new Map(get().changed);
  keys.forEach((k) => changed.delete(k));
  set({ changed });
}

/** Gmail has it. A list that was asked for is put right here; the inbox puts
 *  itself right in a moment. */
function settle(keys: string[], patch: { unread?: boolean; starred?: boolean }, gone: boolean) {
  const { list } = get();
  const has = new Set(keys);
  const mails = list.mails.flatMap((m) => {
    if (!has.has(keyOf(m))) return [m];
    return gone ? [] : [{ ...m, unread: patch.unread ?? m.unread, starred: patch.starred ?? m.starred }];
  });
  set({ list: { ...list, mails } });
  if (inApp) setTimeout(() => unmark(keys), 2500);
}

/* ---------- Writing ---------- */

export const blank = (account: string): Draft => ({
  account,
  to: [],
  cc: [],
  bcc: [],
  subject: "",
  text: "",
  files: [],
  answers: null,
  quote: null,
});

/** The account to write from: the one looked at, or the first one. */
const ownAccount = () => get().open?.account ?? get().account ?? useIsland.getState().settings.mail.accounts[0]?.email ?? "";

export const isEmpty = (d: Draft) =>
  !d.text.trim() && d.files.length === 0 && (d.answers !== null || (!d.subject.trim() && d.to.length + d.cc.length + d.bcc.length === 0));

export function write(draft: Draft = blank(ownAccount())) {
  keep([...get().drafts.filter((d) => !isEmpty(d)), draft]);
  set({ minimized: false });
}

export function editDraft(patch: Partial<Draft>) {
  const { drafts } = get();
  const last = drafts[drafts.length - 1];
  if (last) keep([...drafts.slice(0, -1), { ...last, ...patch }]);
}

/** Close the draft in view. One with something in it can be had back. */
export function dropDraft(offer = true) {
  const { drafts } = get();
  const last = drafts[drafts.length - 1];
  keep(drafts.slice(0, -1));
  if (offer && last && !isEmpty(last)) toast("Draft thrown away", () => write(last));
}

let keeping: ReturnType<typeof setTimeout> | undefined;

/** Rust remembers the drafts while Notch runs, so that closing the window does
 *  not lose them. */
function keep(drafts: Draft[]) {
  set({ drafts });
  clearTimeout(keeping);
  const save = () => {
    if (inApp) void invoke("mail_draft_keep", { draft: drafts.length ? drafts : null }).catch(() => {});
  };
  if (drafts.length === 0) save();
  else keeping = setTimeout(save, 300);
}

export async function pickFiles() {
  const found = inApp ? await invoke<Picked[]>("mail_pick").catch(() => []) : [{ path: "C:\\demo.pdf", name: "Rider 2027.pdf", size: 418_000 }];
  const { drafts } = get();
  const last = drafts[drafts.length - 1];
  if (last) editDraft({ files: [...last.files, ...found.filter((f) => !last.files.some((x) => x.path === f.path))] });
}

const re = (subject: string, mark: "Re" | "Fwd") =>
  new RegExp(`^${mark}:`, "i").test(subject.trim()) ? subject.trim() : `${mark}: ${subject.trim()}`;

export function reply(open: Open, all: boolean) {
  const mails = open.mails ?? [];
  const last = mails[mails.length - 1];
  if (!last) return;
  const mine = new Set(useIsland.getState().settings.mail.accounts.map((a) => a.email.toLowerCase()));
  const others = (list: Person[]) => [...new Set(list.map((p) => p.address))].filter((a) => a && !mine.has(a.toLowerCase()));
  // After one's own mail, the next one goes to the same people.
  const to = others(last.sent ? last.to : last.replyTo);
  const cc = all ? others([...(last.sent ? [] : last.to), ...last.cc]).filter((a) => !to.includes(a)) : [];
  const when = new Date(last.atMs).toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
  write({
    ...blank(open.account),
    to: to.length ? to : [last.from.address],
    cc,
    subject: re(last.subject || open.subject, "Re"),
    answers: last.id,
    quote: `On ${when}, ${last.from.name || last.from.address} wrote:`,
  });
}

export function forward(open: Open) {
  const mails = open.mails ?? [];
  const last = mails[mails.length - 1];
  if (!last) return;
  const text = last.body.map((r) => (r.url && r.url !== r.text ? `${r.text} (${r.url})` : r.text)).join("");
  const head = [`From: ${last.from.name} <${last.from.address}>`, `Date: ${new Date(last.atMs).toLocaleString()}`, `Subject: ${last.subject}`];
  write({
    ...blank(open.account),
    subject: re(last.subject || open.subject, "Fwd"),
    text: `\n\n---------- Forwarded mail ----------\n${head.join("\n")}\n\n${text.trim()}`,
  });
  if (last.files.length) toast("Its files are not in the new mail. Attach them if they are needed");
}

const WRONG: Record<string, string> = {
  nobody: "Add someone to send it to",
  address: "One of the addresses is not right",
  size: "The files are larger than 25 MB together",
  file: "One of the files cannot be read any more",
  signin: "This account is signed out. Sign in to it again",
};

/** Send the draft in view. It can be taken back for five seconds. Gives back
 *  what is wrong with it, or null. */
export async function send(): Promise<string | null> {
  const { drafts } = get();
  const last = drafts[drafts.length - 1];
  if (!last) return null;
  if (last.to.length + last.cc.length + last.bcc.length === 0) return WRONG.nobody;
  try {
    if (inApp) await invoke<number>("mail_send", { draft: last });
    else demoSend(last);
  } catch (e) {
    return WRONG[String(e)] ?? "It could not be sent. Try again";
  }
  dropDraft(false);
  return null;
}

/** Take back a mail that has not gone out, and go on writing. */
export async function unsend(id: number) {
  if (!inApp) return useIsland.setState({ outgoing: [] });
  const draft = await invoke<Draft | null>("mail_unsend", { id }).catch(() => null);
  if (draft) write(draft);
  else toast("Too late, it is on its way");
}

export const sendAgain = (id: number) => {
  if (inApp) void invoke("mail_send_again", { id }).catch(() => {});
};

/* ---------- A word at the bottom ---------- */

let toasts = 0;

export function toast(text: string, undo?: () => void, label = "Undo") {
  const id = ++toasts;
  set({ toast: { id, text, undo, label } });
  setTimeout(() => {
    if (get().toast?.id === id) set({ toast: null });
  }, undo ? 8000 : 5000);
}

/* ---------- Opened from the island ---------- */

function visit(p: DeskPlace) {
  switch (p.at) {
    case "today":
      return go({ at: "today" });
    case "inbox":
      return go({ at: "folder", folder: "inbox" });
    case "write":
      return write();
    case "meetings":
      return go({ at: "meetings", id: p.id ?? null });
    case "mail":
      if (get().place.at !== "folder") go({ at: "folder", folder: "inbox" });
      void openThread(p.account, p.thread, p.subject).then(() => {
        const { open } = get();
        if (p.reply && open?.thread === p.thread) reply(open, false);
      });
  }
}

export async function startDesk() {
  if (!inApp) return;
  await listen<DeskPlace>("desk://go", (e) => visit(e.payload));
  const kept = await invoke<Draft[] | null>("mail_draft_kept").catch(() => null);
  if (kept?.length) set({ drafts: kept, minimized: true });
  const place = await invoke<DeskPlace | null>("desk_place").catch(() => null);
  if (place) visit(place);
}

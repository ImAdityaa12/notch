// Made-up mail for the large window in a browser: `pnpm dev`, then
// `?desk&view=...` with one of the views in `seedDesk`.
import { demoData } from "../lib/demo";
import { PICTURES, evil, letter, newsletter } from "./demoMail";
import { useIsland, type Mail } from "../store/island";
import { blank, go, openThread, reply, search, useDesk, write, type Draft, type Folder, type Message, type Page } from "./store";

export function seedDesk() {
  const view = new URLSearchParams(location.search).get("view") ?? "inbox";
  demoData();
  const { settings, mail } = useIsland.getState();
  const first = mail!.mails[2];
  switch (view) {
    case "today":
      return go({ at: "today" });
    case "today-off":
      useIsland.setState({ settings: { ...settings, mail: { ...settings.mail, plan: false } }, day: { on: false, left: 0, trouble: null, items: [] } });
      return go({ at: "today" });
    case "today-empty":
      useIsland.setState({ day: { on: true, left: 0, trouble: null, items: [] } });
      return go({ at: "today" });
    case "thread":
    case "plain":
    case "newsletter":
    case "evil":
      return void openThread(first.account, first.thread, first.subject);
    case "reply":
      return void openThread(first.account, first.thread, first.subject).then(() => reply(useDesk.getState().open!, false));
    case "write":
      return write({ ...blank(settings.mail.accounts[1].email), to: ["priya.shah@example.com"], subject: "Van for the spring tour", files: [{ path: "a", name: "Quote.pdf", size: 212_000 }] });
    case "sending":
      return useIsland.setState({
        outgoing: [{ id: 1, account: settings.mail.accounts[1].email, to: ["priya.shah@example.com"], subject: "Van", state: "waiting", endsMs: Date.now() + 1e6, reason: null }],
      });
    case "failed":
      return useIsland.setState({
        outgoing: [{ id: 1, account: settings.mail.accounts[1].email, to: ["priya.shah@example.com"], subject: "Van", state: "failed", endsMs: 0, reason: "unsure" }],
      });
    case "trouble":
      return useIsland.setState({ mail: { ...mail!, status: { ...mail!.status, [settings.mail.accounts[1].email]: "signin" } } });
    case "connect":
      return useIsland.setState({ mail: { ...mail!, mails: [], status: {} }, settings: { ...settings, mail: { ...settings.mail, accounts: [] } } });
    case "ticked":
      return useDesk.setState({ picked: new Set(mail!.mails.slice(0, 2).map((m) => `${m.account}/${m.thread}`)) });
    case "search":
      return search("tour");
    case "calls":
      return go({ at: "meetings", id: null });
    case "call":
      return go({ at: "meetings", id: useIsland.getState().savedMeetings[0].id });
  }
}

export async function demoList(folder: Folder, email: string | null, words: string, older: Record<string, number> | null): Promise<Page> {
  await new Promise((r) => setTimeout(r, 250));
  const all = useIsland.getState().mail?.mails ?? [];
  const has = (m: Mail) => `${m.from} ${m.subject} ${m.snippet}`.toLowerCase().includes(words.toLowerCase());
  const mails = all.filter((m) => (!email || m.account === email) && has(m) && (folder !== "starred" || m.starred) && folder !== "trash");
  const shown = folder === "sent" ? mails.slice(0, 4).map((m) => ({ ...m, to: m.from, unread: false })) : mails;
  return { mails: older ? [] : shown, more: [], failed: {} };
}

export async function demoPictures(parts: string[]): Promise<Record<string, string>> {
  return Object.fromEntries(parts.map((p) => [p, p === "h" ? PICTURES.logo : PICTURES.photo]));
}

const HOUR = 3_600_000;

export function demoThread(account: string, thread: string): Message[] {
  const m = useIsland.getState().mail?.mails.find((x) => x.account === account && x.thread === thread);
  if (!m) return [];
  const them = { name: m.from, address: m.address };
  const me = { name: "Sam Reyes", address: account };
  const base = { cc: [], subject: m.subject, starred: false, trashed: false, quoted: [], files: [], html: null, pictures: [], cut: false };
  const view = new URLSearchParams(location.search).get("view");
  return [
    {
      ...base,
      id: `${m.id}a`,
      from: me,
      to: [them],
      replyTo: [me],
      atMs: m.atMs - 26 * HOUR,
      unread: false,
      sent: true,
      body: [{ text: "Hi,\n\nWe are looking for a room for about 300 people in the middle of March. Do you have anything free?\n\nSam" }],
    },
    {
      ...base,
      id: m.id,
      from: them,
      to: [me],
      cc: [{ name: "Priya Shah", address: "priya.shah@example.com" }],
      replyTo: [them],
      atMs: m.atMs,
      unread: m.unread,
      sent: false,
      body: [
        { text: `Hi Sam,\n\n${m.snippet || m.subject}\n\nThe plan of the stage is ` },
        { text: "on our site", url: "https://harbourhall.example/stage-plan.pdf" },
        { text: ", and the contract is attached. Please send it back signed by Thursday, and pay the deposit of 400 euros by the end of the month.\n\nKind regards,\nInge" },
      ],
      html: view === "newsletter" ? newsletter() : view === "evil" ? evil : view === "plain" ? null : letter,
      pictures: [{ part: "h", cid: "head@demo" }],
      quoted: [{ text: "On Sunday, Sam Reyes wrote:\nHi,\n\nWe are looking for a room for about 300 people in the middle of March." }],
      files: [
        { part: "2", name: "Contract 14 March.pdf", size: 418_000 },
        { part: "3", name: "Stage.png", size: 1_240_000 },
      ],
    },
  ];
}

export function demoSend(d: Draft) {
  const id = Date.now();
  const at = (state: "waiting" | "sending" | "sent") => () =>
    useIsland.setState((s) => ({ outgoing: state === "waiting" || s.outgoing.length ? [{ id, account: d.account, to: d.to, subject: d.subject, state, endsMs: id + 5000, reason: null }] : [] }));
  at("waiting")();
  setTimeout(at("sending"), 5000);
  setTimeout(at("sent"), 6000);
  setTimeout(() => useIsland.setState({ outgoing: [] }), 9000);
}

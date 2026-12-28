// A mail as its sender made it, in a sealed frame.
//
// `sandbox` without "allow-scripts": nothing in a mail can run, whatever got
// through mailHtml.ts, so it cannot reach Notch's commands. It has no forms, no
// new windows and cannot lead this page elsewhere either. "allow-same-origin"
// lets this page look into the frame, for its height and for clicks on links;
// without scripts the mail gains nothing from it.
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Surface } from "../island/parts";
import { Button } from "../island/ui";
import { cn } from "../lib/format";
import { useIsland } from "../store/island";
import { ready } from "./mailHtml";
import { blank, loadPictures, openLink, write, type Message } from "./store";

/** Longer mails scroll inside. */
const TALLEST = 40_000;

/** `otherwise`: for a mail that has nothing to show as HTML. */
export function MailFrame({ mail: m, account, otherwise }: { mail: Message; account: string; otherwise: React.ReactNode }) {
  const always = useIsland((s) => s.settings.mail.pictures);
  const [once, setOnce] = useState(false);
  const remoteOn = always || once;
  const page = useMemo(() => ready(m, remoteOn), [m, remoteOn]);
  const frame = useRef<HTMLIFrameElement>(null);
  const [height, setHeight] = useState(60);
  const [earlier, setEarlier] = useState(false);
  /** Where the link under the pointer leads. */
  const [link, setLink] = useState<string | null>(null);
  const undo = useRef<(() => void) | undefined>(undefined);
  useEffect(() => () => undo.current?.(), []);

  const show = (on: boolean) => {
    setEarlier(on);
    frame.current?.contentDocument?.documentElement.classList.toggle("earlier", on);
  };

  const loaded = () => {
    undo.current?.();
    const doc = frame.current?.contentDocument;
    if (!doc?.body) return;
    const root = doc.documentElement;
    root.classList.toggle("earlier", earlier);

    const measure = () => setHeight(Math.min(TALLEST, Math.ceil(root.getBoundingClientRect().height) + (root.scrollWidth > root.clientWidth ? 8 : 0)));
    const watch = new ResizeObserver(measure);
    watch.observe(root);
    measure();

    const under = (e: Event) => (e.target as Element | null)?.closest?.("a[href],area[href]")?.getAttribute("href")?.trim() ?? null;
    const click = (e: Event) => {
      const href = under(e);
      if (!href) return;
      e.preventDefault();
      if (/^mailto:/i.test(href)) write({ ...blank(account), ...mailto(href) });
      else openLink(href);
    };
    const over = (e: Event) => setLink(under(e));
    const out = () => setLink(null);
    const never = (e: Event) => e.preventDefault();
    // The window's own keys go on working after a click in the mail.
    const key = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.altKey || e.metaKey || (e.key === "Enter" && under(e))) return;
      document.body.dispatchEvent(new KeyboardEvent("keydown", { key: e.key, bubbles: true }));
    };
    doc.addEventListener("click", click);
    doc.addEventListener("auxclick", never);
    doc.addEventListener("contextmenu", never);
    doc.addEventListener("dragstart", never);
    doc.addEventListener("mouseover", over);
    doc.addEventListener("mouseleave", out);
    root.addEventListener("mouseleave", out);
    doc.addEventListener("keydown", key);
    undo.current = () => {
      watch.disconnect();
      setLink(null);
    };

    // The pictures that came with the mail.
    const waiting = [...doc.querySelectorAll<HTMLImageElement>("img[data-part]")];
    if (waiting.length) {
      const parts = [...new Set(waiting.map((img) => img.dataset.part!))];
      void loadPictures(account, m.id, parts).then((found) => {
        for (const img of waiting) if (found[img.dataset.part!]) img.src = found[img.dataset.part!];
      });
    }
  };

  if (!page) return otherwise;
  return (
    <>
      {page.remote && !remoteOn && (
        <div className="mb-3 flex items-center gap-3 rounded-xl bg-raised-2 py-1.5 pr-1.5 pl-3 text-12 text-fg-2">
          <span className="flex-1">Pictures from the internet are not loaded</span>
          <Button className="h-7 px-3" onClick={() => setOnce(true)}>
            Show pictures
          </Button>
        </div>
      )}
      <div className={cn(page.paper && "overflow-hidden rounded-xl bg-white", page.paper && !page.full && "p-4")}>
        <iframe
          ref={frame}
          title={`Mail from ${m.from.name || m.from.address}`}
          sandbox="allow-same-origin"
          referrerPolicy="no-referrer"
          srcDoc={page.html}
          onLoad={loaded}
          style={{ height, colorScheme: page.paper ? "light" : "dark" }}
          className="block w-full border-0"
        />
      </div>
      {page.earlier && (
        <button type="button" aria-expanded={earlier} onClick={() => show(!earlier)} className="mt-3 rounded-lg bg-raised-2 px-2.5 py-1 text-12 text-fg-2 hover:bg-raised-3 hover:text-fg">
          {earlier ? "Hide the earlier mail" : "Show the earlier mail"}
        </button>
      )}
      {/* As in a browser: "bank.com" can lead anywhere. */}
      {link &&
        createPortal(
          <span className="pointer-events-none fixed bottom-2 left-2 z-40 max-w-[70%] rounded-lg text-12 text-fg">
            <Surface lift="bg-raised-3" />
            <span className="relative block truncate px-2.5 py-1">{link}</span>
          </span>,
          document.body,
        )}
    </>
  );
}

/** "mailto:a@b.c?subject=Hi". Only who and what about: a mail may not put
 *  words, copies or files into another one. */
function mailto(href: string) {
  try {
    const url = new URL(href);
    const to = decodeURIComponent(url.pathname).split(",").map((a) => a.trim()).filter(Boolean);
    return { to, subject: (url.searchParams.get("subject") ?? "").slice(0, 300) };
  } catch {
    return {};
  }
}

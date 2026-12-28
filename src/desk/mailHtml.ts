// Makes a mail's HTML ready for its sealed frame (MailFrame.tsx). Nothing here
// runs or loads: DOMParser makes a document that is only a tree.
import type { Message } from "./store";

/** What is of no use in a letter, or could lead the frame elsewhere. The frame
 *  runs no scripts anyway: this is the second lock. */
const GONE = "script,noscript,iframe,frame,frameset,object,embed,applet,base,meta,link,template,svg,math,audio,video,input,textarea,select,dialog,portal";

/** Where the earlier mails begin, as mail programs mark them (body.rs has the
 *  same list). With `REST`, everything after it belongs to them too. */
const QUOTE = ".gmail_quote,.gmail_quote_container,.yahoo_quoted,.moz-cite-prefix,.protonmail_quote,#appendonsend,#divRplyFwdMsg,blockquote[type=cite]";
const REST = "#appendonsend,#divRplyFwdMsg";

export type Ready = {
  html: string;
  /** It has colors or a layout of its own, made for white paper. */
  paper: boolean;
  /** Its color goes to the edge. */
  full: boolean;
  /** Pictures that are on the internet. */
  remote: boolean;
  earlier: boolean;
};

const isRemote = (url: string) => /^\s*(https?:)?\/\//i.test(url);

/** Smaller than anyone can see: it is only there to tell that the mail was
 *  opened. */
function isTracker(img: Element) {
  const style = (img.getAttribute("style") ?? "").toLowerCase().replace(/\s+/g, "");
  const size = (name: "width" | "height") => {
    const own = style.match(new RegExp(`(?:^|;)${name}:([\\d.]+)(px)?(?:;|!|$)`))?.[1] ?? img.getAttribute(name);
    // "100%" and "auto" are sizes too.
    return own && /^\s*[\d.]+(px)?\s*$/i.test(own) ? parseFloat(own) : Infinity;
  };
  return size("width") <= 2 && size("height") <= 2 || /display:none|visibility:hidden/.test(style);
}

const saysSomething = (el: Element) => !!el.textContent?.trim() || !!el.querySelector("img");

/** Null when there is nothing to show in it. */
export function ready(mail: Pick<Message, "html" | "pictures">, remoteOn: boolean): Ready | null {
  if (!mail.html) return null;
  const doc = new DOMParser().parseFromString(mail.html, "text/html");
  const { body } = doc;
  doc.querySelectorAll(GONE).forEach((el) => el.remove());

  const cids = new Map(mail.pictures.map((p) => [p.cid.toLowerCase(), p.part]));
  let remote = false;
  for (const img of doc.querySelectorAll("img")) {
    if (isTracker(img)) {
      img.remove();
      continue;
    }
    const src = img.getAttribute("src") ?? "";
    if (/^cid:/i.test(src)) {
      let cid = src.slice(4);
      try {
        cid = decodeURIComponent(cid);
      } catch {
        // Then it is meant as it stands.
      }
      const part = cids.get(cid.toLowerCase());
      img.removeAttribute("src");
      if (part) img.setAttribute("data-part", part);
    } else if (isRemote(src)) {
      remote = true;
      // Not asked for at all, instead of asked for and then stopped.
      if (!remoteOn) img.removeAttribute("src");
      // An address without its beginning means nothing in a mail.
    } else if (!/^data:/i.test(src)) img.removeAttribute("src");
    // Made smaller to fit, a large one keeps its shape.
    if (parseFloat(img.getAttribute("width") ?? "") > 300) img.style.height = "auto";
    // Other sizes of the same picture. One is enough.
    img.removeAttribute("srcset");
    if (!img.hasAttribute("src") && !img.hasAttribute("data-part") && !img.getAttribute("alt")?.trim()) img.remove();
  }

  for (const el of doc.querySelectorAll("*")) {
    for (const { name } of [...el.attributes]) {
      if (/^on|^(srcdoc|autofocus|ping|formaction|action|contenteditable|tabindex|accesskey)$/i.test(name)) el.removeAttribute(name);
    }
    if (isRemote(el.getAttribute("background") ?? "") || /url\(\s*["']?\s*(https?:)?\/\//i.test(el.getAttribute("style") ?? "")) remote = true;
  }
  for (const a of doc.querySelectorAll("a[href],area[href]")) {
    const href = a.getAttribute("href")!.trim();
    a.removeAttribute("target");
    if (/^(https?|mailto):/i.test(href)) a.setAttribute("title", href.replace(/^mailto:/i, ""));
    else a.removeAttribute("href");
  }

  const styles = [...doc.querySelectorAll("style")].map((el) => {
    const css = (el.textContent ?? "").replace(/@import[^;]*;?/gi, "");
    if (/url\(\s*["']?\s*(https?:)?\/\//i.test(css)) remote = true;
    el.remove();
    return css;
  });

  const earlier = markEarlier(body);
  if (!saysSomething(body)) return null;

  // A letter without colors looks like the rest of the window.
  const own = [body, ...body.querySelectorAll("*")].filter((el) => !el.closest("[data-earlier]"));
  const paper =
    styles.some((css) => css.trim()) ||
    own.some((el) => el.matches("table,img,[bgcolor],[background],[color]") || /(^|[;\s])(color|background)/i.test(el.getAttribute("style") ?? ""));

  // Its own body's look, on an element inside of ours.
  const box = doc.createElement("div");
  for (const name of ["style", "class", "id", "dir", "lang", "bgcolor", "align"]) {
    const value = body.getAttribute(name);
    if (value === null) continue;
    if (name === "bgcolor") box.style.backgroundColor = value;
    else box.setAttribute(name, value);
  }
  box.append(...body.childNodes);

  // The word that would end the style element early.
  const css = styles.join("\n").replace(/<\/?style/gi, "");
  const from = `data: ${remoteOn ? "https: http:" : ""}`;
  const policy = `default-src 'none'; img-src ${from}; style-src 'unsafe-inline'; font-src 'self'`;
  const html = `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${policy}"><meta name="referrer" content="no-referrer"><style>${paper ? "" : fonts()}${BASE}${paper ? PAPER : PLAIN}</style><style>${css}</style><style>${LAST}</style></head><body>${box.outerHTML}</body></html>`;
  const full = body.hasAttribute("bgcolor") || /background/i.test(body.getAttribute("style") ?? "");
  return { html, paper, full, remote, earlier };
}

function markEarlier(body: HTMLElement) {
  const first = body.querySelector(QUOTE);
  if (!first) return false;
  const all = first.matches(REST) ? [first, ...after(first)] : [...body.querySelectorAll(QUOTE)].filter((el) => !el.parentElement?.closest(QUOTE));
  all.forEach((el) => el.setAttribute("data-earlier", ""));
  const rest = body.cloneNode(true) as HTMLElement;
  rest.querySelectorAll("[data-earlier]").forEach((el) => el.remove());
  if (saysSomething(rest)) return true;
  // Only passed on: then that is the mail.
  all.forEach((el) => el.removeAttribute("data-earlier"));
  return false;
}

function after(el: Element) {
  const all: Element[] = [];
  for (let next = el.nextElementSibling; next; next = next.nextElementSibling) all.push(next);
  return all;
}

const BASE = `
html{margin:0;overflow-x:auto;overflow-y:hidden}
body{margin:0;overflow-wrap:break-word;-webkit-font-smoothing:antialiased}
img{max-width:100%}
img[data-part]:not([src]){display:none}
a[href]{cursor:pointer}
::-webkit-scrollbar{height:6px}
::-webkit-scrollbar-thumb{background:rgb(128 128 128 / .4);border-radius:3px}
`;
const PAPER = `
:root{color-scheme:light;background:#fff}
body{font:14px/1.5 system-ui,sans-serif;color:#1a1a1a}
`;
const PLAIN = `
:root{color-scheme:dark;background:transparent}
body{font:14px/22px "Geist Variable",system-ui,sans-serif;color:#eef0f5}
a[href]{color:inherit;text-decoration-color:#7a8296;text-underline-offset:2px}
blockquote{margin:8px 0;padding-left:12px;border-left:1px solid rgb(238 240 245 / .16)}
[data-earlier]{color:#a3a9b8}
[data-earlier] *{color:inherit!important;background:transparent!important}
`;
/** After the mail's own: heights of the window would make the frame grow
 *  without end. */
const LAST = `
html,body{height:auto!important;min-height:0!important;max-height:none!important}
body{display:flow-root!important}
html:not(.earlier) [data-earlier]{display:none!important}
`;

let faces: string | undefined;

/** The window's own font, for letters without a look of their own. */
function fonts() {
  faces ??= [...document.styleSheets]
    .flatMap((sheet) => {
      const rules = [...sheet.cssRules].filter((r) => r instanceof CSSFontFaceRule && r.cssText.includes("Geist Variable"));
      return rules.map((r) => r.cssText.replace(/url\("?([^")]+)"?\)/g, (_, url) => `url("${new URL(url, sheet.href ?? location.href)}")`));
    })
    .join("\n");
  return faces;
}

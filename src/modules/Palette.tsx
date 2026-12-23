// App search: Ctrl+K (or the shortcut chosen in settings) turns the island
// into a search box over every app in the Start menu. Enter brings the app
// up the way the dock does: its window when one is open, else it starts.
// Ctrl+Enter starts a new copy. Typing "timer 25" starts the timer
// (lib/timerCommand.ts).
//
// Structure and keyboard after aloksivastava1025's Pixel Perfect Command
// Palette (https://21st.dev/@aloksivastava1025/components/pixel-perfect-command-palette):
// grouped rows, wrapping arrow keys, Esc clears then closes, keycaps that
// press in when used. Motion after emiralbayrak038's Command Palette
// (https://21st.dev/@emiralbayrak038/components/command-palette): fuzzy
// match with the matched letters picked out, a highlight that slides
// between rows, the empty state rising in. The preview pane on the right
// after vovalopuh13's Command Palette
// (https://21st.dev/@vovalopuh13/components/command-palette), which tilts
// toward the cursor.
import { ArrowDown, ArrowUp, CornerDownLeft, Pause, Play, Search, SearchX, Square, Timer as TimerIcon, X } from "lucide-react";
import {
  AnimatePresence,
  motion,
  useMotionValue,
  useReducedMotion,
  useSpring,
  useTransform,
} from "motion/react";
import {
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import { hop, preview, rise, stagger } from "../island/motion";
import { Keycap, Shortcut, icon } from "../island/ui";
import { commands, loadAppIcons, watchRunning } from "../lib/bridge";
import { cn } from "../lib/format";
import { useFittedIcon } from "../lib/iconFit";
import { match } from "../lib/match";
import { timerRows, type TimerCommand } from "../lib/timerCommand";
import { useIsland, type AppEntry } from "../store/island";
import { AppIcon } from "./Apps";

/** Rows drawn at first; more are added as the list scrolls. */
const PAGE = 50;
/** The list's height range; the island grows and shrinks between them. */
const LIST_MIN = 212;
const LIST_MAX = 288;
const RECENT_MAX = 4;
const RECENT_KEY = "notch.palette.recent";

/* ---------- Recent apps (this PC only) ---------- */

function readRecent(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(RECENT_KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x) => typeof x === "string") : [];
  } catch {
    return [];
  }
}

function remember(id: string) {
  const next = [id, ...readRecent().filter((x) => x !== id)].slice(0, 8);
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(next));
  } catch {
    // Storage full or off: recents are a nicety.
  }
}

/* ---------- Rows and groups ---------- */

/** An app, or a timer command dressed as one. */
type Row = { app: AppEntry; hits: number[]; timer?: TimerCommand };
type Group = { name: string; rows: Row[] };

/** The apps with the timer commands for what was typed, if any. */
function useRows(apps: AppEntry[], query: string, running: Set<string>, recent: string[]): Group[] {
  const groups = useGroups(apps, query, running, recent);
  const on = useIsland((s) => s.settings.modules.timer);
  const timer = useIsland((s) => s.timer);
  return useMemo(() => {
    const { rows, first } = on ? timerRows(query, timer) : { rows: [], first: false };
    if (!rows.length) return groups;
    const group = { name: "Timer", rows: rows.map((r) => ({ app: { id: r.id, name: r.name }, hits: [], timer: r.command })) };
    return first ? [group, ...groups] : [...groups, group];
  }, [groups, on, timer, query]);
}

function runTimer(c: TimerCommand) {
  const s = useIsland.getState();
  commands.paletteTimer(() => {
    if (c.kind === "start") s.timerRun(c.ms);
    else if (c.kind === "pause") s.timerPause();
    else if (c.kind === "resume") s.timerStart();
    else s.timerReset();
  });
}

const TIMER_ICON = { start: TimerIcon, pause: Pause, resume: Play, stop: Square };

function useGroups(apps: AppEntry[], query: string, running: Set<string>, recent: string[]): Group[] {
  return useMemo(() => {
    const q = query.trim();
    if (!q) {
      const byId = new Map(apps.map((a) => [a.id, a]));
      const recentApps = recent
        .map((id) => byId.get(id))
        .filter((a): a is AppEntry => !!a)
        .slice(0, RECENT_MAX);
      const taken = new Set(recentApps.map((a) => a.id));
      const open = apps.filter((a) => running.has(a.id) && !taken.has(a.id));
      open.forEach((a) => taken.add(a.id));
      const rest = apps.filter((a) => !taken.has(a.id));
      const rows = (list: AppEntry[]) => list.map((app) => ({ app, hits: [] }));
      return [
        { name: "Recent", rows: rows(recentApps) },
        { name: "Open now", rows: rows(open) },
        { name: "All apps", rows: rows(rest) },
      ].filter((g) => g.rows.length);
    }
    const recentRank = new Map(recent.map((id, i) => [id, i]));
    const scored = apps
      .map((app) => {
        const m = match(app.name, q);
        if (!m) return null;
        // Small nudges, so apps in use win near ties but never beat a
        // clearly better match.
        const bonus = (running.has(app.id) ? 12 : 0) + (recentRank.has(app.id) ? 20 - recentRank.get(app.id)! : 0);
        return { app, hits: m.hits, score: m.score + bonus };
      })
      .filter((r): r is Row & { score: number } => !!r)
      .sort((a, b) => b.score - a.score || a.app.name.localeCompare(b.app.name));
    if (!scored.length) return [];
    const [best, ...rest] = scored;
    return [
      { name: "Best match", rows: [best] },
      { name: "Apps", rows: rest },
    ].filter((g) => g.rows.length);
  }, [apps, query, running, recent]);
}

/** The matched letters in full text color, the rest quieter. */
function Highlight({ text, hits, on }: { text: string; hits: number[]; on: boolean }) {
  if (!hits.length) return <>{text}</>;
  const set = new Set(hits);
  return (
    <>
      {Array.from(text).map((ch, i) =>
        set.has(i) ? (
          <span key={i} className="font-medium text-fg">
            {ch}
          </span>
        ) : (
          <span key={i} className={on ? undefined : "text-fg-muted"}>
            {ch}
          </span>
        ),
      )}
    </>
  );
}

/* ---------- The palette ---------- */

type Key = "up" | "down" | "enter" | "esc";

export function Palette({ onHeight }: { onHeight: (h: number) => void }) {
  const uid = useId().replace(/:/g, "");
  const reduced = useReducedMotion() ?? false;
  const apps = useIsland((s) => s.apps);
  const hotkey = useIsland((s) => s.settings.paletteHotkey);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const [limit, setLimit] = useState(PAGE);
  const [pressed, setPressed] = useState<Key | null>(null);
  const [running, setRunning] = useState<Set<string>>(() => new Set(useIsland.getState().running));
  const [recent] = useState(readRecent);
  const ref = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  // Rows step in only on the first paint, not on every keystroke.
  const firstPaint = useRef(true);
  useEffect(() => {
    const id = setTimeout(() => (firstPaint.current = false), 500);
    return () => clearTimeout(id);
  }, []);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    onHeight(el.offsetHeight);
    const ro = new ResizeObserver(() => onHeight(el.offsetHeight));
    ro.observe(el);
    return () => ro.disconnect();
  }, [onHeight]);

  // Take the keyboard, and put the caret in the field once the window is
  // in front. Leaving (a click into another app) closes the search.
  useEffect(() => {
    input.current?.focus();
    void commands.islandKeyboard(true).then(() => input.current?.focus());
    let timer = 0;
    const onBlur = () => {
      clearTimeout(timer);
      // Taking focus can blur the page for a moment.
      timer = window.setTimeout(() => {
        if (!document.hasFocus()) commands.paletteClose(false, true);
      }, 60);
    };
    window.addEventListener("blur", onBlur);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("blur", onBlur);
    };
  }, []);

  // Which apps have a window open, checked while the search is up.
  const ids = useMemo(() => apps.map((a) => a.id), [apps]);
  useEffect(() => watchRunning(ids, (r) => setRunning(new Set(r))), [ids]);

  const groups = useRows(apps, query, running, recent);
  const flat = useMemo(() => groups.flatMap((g) => g.rows), [groups]);
  const act = Math.min(active, Math.max(0, flat.length - 1));
  const cur = flat[act];

  useEffect(() => {
    setActive(0);
    setLimit(PAGE);
    list.current?.scrollTo({ top: 0 });
  }, [query]);

  // Icons for the rows on screen, in one request.
  const shownIds = flat.slice(0, limit).filter((r) => !r.timer).map((r) => r.app.id).join("|");
  useEffect(() => {
    if (shownIds) loadAppIcons(shownIds.split("|"));
  }, [shownIds]);

  useEffect(() => {
    if (act >= limit - 4) setLimit((l) => l + PAGE);
    document.getElementById(`${uid}-o${act}`)?.scrollIntoView({ block: "nearest" });
  }, [act, limit, uid]);

  const flash = (k: Key) => {
    setPressed(k);
    window.setTimeout(() => setPressed((p) => (p === k ? null : p)), 140);
  };

  const run = (row: Row | undefined, fresh: boolean) => {
    if (!row) return;
    if (row.timer) return runTimer(row.timer);
    remember(row.app.id);
    commands.paletteRun(row.app, fresh, running.has(row.app.id));
  };

  const move = (delta: number) => {
    const n = flat.length;
    if (!n) return;
    setActive((act + delta + n) % n);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    switch (e.key) {
      case "ArrowDown":
        e.preventDefault();
        move(1);
        flash("down");
        break;
      case "ArrowUp":
        e.preventDefault();
        move(-1);
        flash("up");
        break;
      case "PageDown":
        e.preventDefault();
        setActive(Math.min(flat.length - 1, act + 6));
        break;
      case "PageUp":
        e.preventDefault();
        setActive(Math.max(0, act - 6));
        break;
      case "Enter":
        e.preventDefault();
        flash("enter");
        run(cur, e.ctrlKey);
        break;
      case "Escape":
        e.preventDefault();
        flash("esc");
        if (query) setQuery("");
        else commands.paletteClose(true);
        break;
      case "Tab":
        e.preventDefault();
        break;
    }
  };

  let n = -1;
  const loading = apps.length === 0;

  return (
    <motion.div
      ref={ref}
      data-no-drag
      className="flex flex-col"
      variants={rise}
      initial={reduced ? false : "hidden"}
      animate="shown"
    >
      <div className="flex h-12 items-center gap-2.5 px-4">
        <Search {...icon} className="shrink-0 text-fg-2" />
        <input
          ref={input}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={onKeyDown}
          placeholder="Search apps"
          autoComplete="off"
          spellCheck={false}
          role="combobox"
          aria-expanded
          aria-controls={`${uid}-list`}
          aria-autocomplete="list"
          aria-activedescendant={cur ? `${uid}-o${act}` : undefined}
          aria-label="Search apps"
          className="h-full min-w-0 flex-1 bg-transparent text-14 text-fg outline-none placeholder:text-fg-muted"
        />
        {query ? (
          <button
            type="button"
            aria-label="Clear search"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => setQuery("")}
            className="grid size-5 place-items-center rounded-full bg-raised-2 text-fg-2 transition-[background-color,scale] duration-150 ease-out hover:bg-raised-3 hover:text-fg active:scale-[0.94]"
          >
            <X size={12} strokeWidth={2} />
          </button>
        ) : (
          hotkey && <Shortcut combo={hotkey} />
        )}
      </div>
      <div className="h-px bg-hairline" />

      <div className="flex">
        <motion.div
          ref={list}
          id={`${uid}-list`}
          role="listbox"
          aria-label="Apps"
          layoutScroll
          onMouseDown={(e) => e.preventDefault()}
          onScroll={(e) => {
            const el = e.currentTarget;
            if (el.scrollTop + el.clientHeight > el.scrollHeight - 160 && limit < flat.length) {
              setLimit((l) => l + PAGE);
            }
          }}
          className="relative min-w-0 flex-1 overflow-y-auto p-1.5"
          style={{ minHeight: flat.length ? LIST_MIN : undefined, maxHeight: LIST_MAX }}
        >
          {loading ? (
            <p className="grid h-40 place-items-center text-13 text-fg-muted">Reading the Start menu</p>
          ) : flat.length === 0 ? (
            <motion.div
              initial={reduced ? false : { opacity: 0, y: 4 }}
              animate={{ opacity: 1, y: 0 }}
              className="flex flex-col items-center px-6 py-8 text-center"
            >
              <span className="grid size-10 place-items-center rounded-[12px] bg-raised-2 text-fg-muted">
                <SearchX {...icon} />
              </span>
              <p className="mt-3 max-w-full truncate text-13 text-fg">No apps match “{query.trim()}”</p>
              <p className="mt-1 text-12 text-fg-muted">Try fewer letters, or the first letter of each word</p>
            </motion.div>
          ) : (
            groups.map((g) => {
              const left = limit - (n + 1);
              if (left <= 0) return null;
              return (
                <div key={g.name} role="group" aria-label={g.name} className="pb-1">
                  <p className="px-2.5 pt-1.5 pb-1 text-12 text-fg-muted">{g.name}</p>
                  {g.rows.slice(0, left).map((r) => {
                    const i = ++n;
                    const on = i === act;
                    const open = running.has(r.app.id);
                    return (
                      <motion.div
                        key={r.app.id}
                        id={`${uid}-o${i}`}
                        role="option"
                        aria-selected={on}
                        aria-label={open ? `${r.app.name}, open` : r.app.name}
                        onPointerMove={() => i !== act && setActive(i)}
                        onClick={(e) => run(r, e.ctrlKey)}
                        initial={firstPaint.current && !reduced ? { opacity: 0, x: -10 } : false}
                        animate={{ opacity: 1, x: 0 }}
                        transition={stagger(i)}
                        className={cn(
                          "relative flex h-9 items-center gap-2.5 rounded-[10px] px-2.5 text-13",
                          on ? "text-fg" : "text-fg-2",
                        )}
                      >
                        {on && (
                          <motion.span
                            layoutId={`${uid}-active`}
                            transition={hop}
                            className="absolute inset-0 rounded-[10px] bg-raised-2 shadow-[inset_0_0_0_1px_var(--color-hairline)]"
                          />
                        )}
                        <span className="relative">
                          {r.timer ? (
                            <TimerGlyph command={r.timer} />
                          ) : (
                            <AppIcon id={r.app.id} name={r.app.name} size={20} />
                          )}
                        </span>
                        <span className="relative min-w-0 flex-1 truncate">
                          <Highlight text={r.app.name} hits={r.hits} on={on} />
                        </span>
                        {open && (
                          <span
                            aria-hidden
                            title="Open"
                            className="relative size-1.5 shrink-0 rounded-full bg-fg-2"
                          />
                        )}
                      </motion.div>
                    );
                  })}
                </div>
              );
            })
          )}
        </motion.div>
        {cur && <Preview app={cur.app} timer={cur.timer} running={running.has(cur.app.id)} reduced={reduced} />}
      </div>

      <div className="flex h-9 items-center justify-between border-t border-hairline px-4 text-12 text-fg-muted">
        <span className="tabular" aria-live="polite">
          {loading ? "" : query.trim() ? count(flat.length, "result") : count(flat.length, "app")}
        </span>
        <span className="flex items-center gap-3">
          <span className="flex items-center gap-1">
            <Keycap down={pressed === "up"}>
              <ArrowUp size={12} strokeWidth={1.75} />
            </Keycap>
            <Keycap down={pressed === "down"}>
              <ArrowDown size={12} strokeWidth={1.75} />
            </Keycap>
            <span className="ml-0.5">move</span>
          </span>
          <span className="flex items-center gap-1">
            <Keycap down={pressed === "enter"}>
              <CornerDownLeft size={12} strokeWidth={1.75} />
            </Keycap>
            <span className="ml-0.5">open</span>
          </span>
          <span className="flex items-center gap-1">
            <Keycap down={pressed === "esc"}>esc</Keycap>
            <span className="ml-0.5">{query ? "clear" : "close"}</span>
          </span>
        </span>
      </div>
    </motion.div>
  );
}

function count(n: number, word: string) {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}

/* ---------- Preview ---------- */

const TILT = { stiffness: 140, damping: 16 };

/** A timer command's icon, in the room an app icon takes. */
function TimerGlyph({ command, large = false }: { command: TimerCommand; large?: boolean }) {
  const Glyph = TIMER_ICON[command.kind];
  return (
    <span className={cn("grid place-items-center text-fg-2", large ? "size-11" : "size-5")}>
      <Glyph size={large ? 32 : 16} strokeWidth={large ? 1.25 : 1.5} />
    </span>
  );
}

/** The chosen app, large, with what Enter will do. The tile leans toward
 *  the cursor while it is over the pane. */
function Preview({
  app,
  timer,
  running,
  reduced,
}: {
  app: AppEntry;
  timer?: TimerCommand;
  running: boolean;
  reduced: boolean;
}) {
  const tx = useMotionValue(0.5);
  const ty = useMotionValue(0.5);
  const rotateX = useSpring(useTransform(ty, [0, 1], [7, -7]), TILT);
  const rotateY = useSpring(useTransform(tx, [0, 1], [-9, 9]), TILT);
  // Packaged apps have ids like Microsoft.WindowsCalculator_8wekyb3d8bbwe!App.
  const kind = app.id.includes("!") ? "Store app" : "Desktop app";

  return (
    <div
      className="relative w-[164px] shrink-0 border-l border-hairline p-3"
      style={{ perspective: 600 }}
      onPointerMove={(e) => {
        const b = e.currentTarget.getBoundingClientRect();
        tx.set((e.clientX - b.left) / b.width);
        ty.set((e.clientY - b.top) / b.height);
      }}
      onPointerLeave={() => {
        tx.set(0.5);
        ty.set(0.5);
      }}
    >
      <AnimatePresence mode="wait" initial={false}>
        <motion.div
          key={app.id}
          variants={preview}
          initial={reduced ? false : "enter"}
          animate="center"
          exit="exit"
        >
          <motion.div
            style={reduced ? undefined : { rotateX, rotateY, transformStyle: "preserve-3d" }}
            className="grid h-[92px] place-items-center rounded-[14px] bg-raised shadow-[inset_0_0_0_1px_var(--color-hairline),inset_0_1px_0_rgb(255_255_255/0.06)]"
          >
            <span style={reduced ? undefined : { transform: "translateZ(24px)" }}>
              {timer ? <TimerGlyph command={timer} large /> : <BigIcon id={app.id} name={app.name} />}
            </span>
          </motion.div>
          <p className="mt-3 line-clamp-2 text-14 text-fg">{app.name}</p>
          <p className="mt-0.5 flex items-center gap-1.5 text-12 text-fg-muted">
            {running && <span aria-hidden className="size-1.5 rounded-full bg-fg-2" />}
            {timer ? "Counts down in the island" : `${running ? "Open" : "Not open"} · ${kind}`}
          </p>
          <div className="mt-3 flex flex-col gap-1.5 text-12 text-fg-2">
            <span className="flex items-center gap-1.5">
              <Keycap>
                <CornerDownLeft size={12} strokeWidth={1.75} />
              </Keycap>
              {timer ? { start: "Start", pause: "Pause", resume: "Resume", stop: "Stop" }[timer.kind] : running ? "Switch to it" : "Open"}
            </span>
            {running && (
              <span className="flex items-center gap-1.5">
                <Keycap>Ctrl</Keycap>
                <Keycap>
                  <CornerDownLeft size={12} strokeWidth={1.75} />
                </Keycap>
                New window
              </span>
            )}
          </div>
        </motion.div>
      </AnimatePresence>
    </div>
  );
}

/** The app's icon at preview size, trimmed of its empty margin. Full tiles
 *  (Slack) keep their own shape. */
function BigIcon({ id, name }: { id: string; name: string }) {
  const src = useIsland((s) => s.appIcons[id]);
  const fitted = useFittedIcon(src);
  if (!fitted) return <AppIcon id={id} name={name} size={44} src={src} />;
  return (
    <img
      src={fitted.url}
      alt=""
      draggable={false}
      className={cn("object-contain", fitted.tile ? "size-12 rounded-[12px]" : "size-11")}
    />
  );
}

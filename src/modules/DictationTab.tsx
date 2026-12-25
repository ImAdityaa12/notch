// The Dictation tab (PLAN.md section 14e): the last things said, to copy again,
// put right or remove, the words dictation knows, and recorded calls.
import { AudioLines, BookOpen, Check, PenLine, Plus, Trash } from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useLayoutEffect, useRef, useState, type FormEvent } from "react";
import { glide } from "../island/motion";
import { Button, Chip, IconButton, icon } from "../island/ui";
import { commands } from "../lib/bridge";
import { ago, cn } from "../lib/format";
import { useKeyboardField, useNow } from "../lib/hooks";
import { recordingMeeting, useIsland, type DictationView, type Recent, type Remembered } from "../store/island";
import { Meetings } from "./Meeting";

/** Match LONGEST in recent.rs and LONGEST_WORD in dictionary.rs. */
const TEXT_MAX = 10_000;
const WORD_MAX = 60;

const VIEWS: [DictationView, string][] = [
  ["recent", "Recent"],
  ["words", "Words"],
  ["meetings", "Meetings"],
];

const field =
  "rounded-lg bg-raised-2 px-2.5 text-13 text-fg outline-none placeholder:text-fg-muted focus:bg-raised-3";
const list = "-mx-1 flex max-h-[204px] flex-col overflow-y-auto px-1 [scrollbar-width:none]";

export function DictationTab() {
  const view = useIsland((s) => s.dictationView);
  // While a call is recorded, that is what the tab is opened for.
  const recording = useIsland(recordingMeeting);
  useEffect(() => {
    if (recording) useIsland.getState().set({ dictationView: "meetings" });
  }, [recording]);
  const recent = useIsland((s) => s.recent);
  /** The word being changed, "" for a new one. */
  const [word, setWord] = useState<string | null>(null);
  return (
    <div className="flex flex-col gap-2">
      <div className="flex h-8 items-center justify-between">
        <div role="group" aria-label="What to show" className="flex gap-1">
          {VIEWS.map(([id, label]) => (
            <Chip key={id} selected={view === id} onClick={() => useIsland.getState().set({ dictationView: id })}>
              {label}
            </Chip>
          ))}
        </div>
        {view === "recent" && recent.length > 0 && <Button onClick={commands.recentClear}>Clear</Button>}
        {view === "words" && word !== "" && (
          <Button onClick={() => setWord("")} className="inline-flex items-center gap-1.5">
            <Plus size={14} strokeWidth={1.5} /> Add
          </Button>
        )}
      </div>
      {view === "recent" && <RecentList all={recent} />}
      {view === "words" && <Words editing={word} setEditing={setWord} />}
      {view === "meetings" && <Meetings />}
    </div>
  );
}

function Empty({ glyph: Glyph, title, children }: { glyph: typeof BookOpen; title: string; children: string }) {
  return (
    <div className="flex h-24 flex-col items-center justify-center gap-1 rounded-xl bg-raised shadow-[inset_0_0_0_1px_var(--color-hairline)]">
      <Glyph {...icon} className="text-fg-2" />
      <span className="text-13 text-fg">{title}</span>
      <span className="text-12 text-fg-muted">{children}</span>
    </div>
  );
}

/** Brings a form that opened in a list into view. Only the list scrolls:
 *  scrollIntoView would also move the island's clipped content. */
function useInView() {
  const form = useRef<HTMLFormElement>(null);
  useLayoutEffect(() => {
    const el = form.current;
    const box = el?.closest("[data-no-drag]");
    if (!el || !box) return;
    const [f, b] = [el.getBoundingClientRect(), box.getBoundingClientRect()];
    if (f.bottom > b.bottom) box.scrollTop += f.bottom - b.bottom;
    if (f.top < b.top) box.scrollTop += f.top - b.top;
  }, []);
  return form;
}

/* ---------- Recent dictations ---------- */

function RecentList({ all }: { all: Recent[] }) {
  const hotkey = useIsland((s) => s.settings.dictation.hotkey);
  const [hovered, setHovered] = useState<number | null>(null);
  const [copied, setCopied] = useState<number | null>(null);
  const [editing, setEditing] = useState<number | null>(null);
  const now = useNow(30_000);

  useEffect(() => {
    if (copied === null) return;
    const id = setTimeout(() => setCopied(null), 1200);
    return () => clearTimeout(id);
  }, [copied]);

  if (all.length === 0) {
    return (
      <Empty glyph={AudioLines} title="Nothing dictated yet">
        {hotkey ? `Hold ${hotkey} in any app and talk` : "Pick a shortcut in settings first"}
      </Empty>
    );
  }
  return (
    <>
      <div className={list} data-no-drag onMouseLeave={() => setHovered(null)}>
        {all.map((entry) =>
          entry.id === editing ? (
            <RecentForm key={entry.id} entry={entry} onDone={() => setEditing(null)} />
          ) : (
            <RecentRow
              key={entry.id}
              entry={entry}
              now={now}
              hovered={hovered === entry.id}
              copied={copied === entry.id}
              onHover={() => setHovered(entry.id)}
              onCopy={() => {
                commands.recentCopy(entry.id);
                setCopied(entry.id);
              }}
              onEdit={() => setEditing(entry.id)}
            />
          ),
        )}
      </div>
      <span className="text-12 text-fg-muted">Click one to copy it. Notch forgets them when it closes</span>
    </>
  );
}

function RecentRow({
  entry,
  now,
  hovered,
  copied,
  onHover,
  onCopy,
  onEdit,
}: {
  entry: Recent;
  now: number;
  hovered: boolean;
  copied: boolean;
  onHover: () => void;
  onCopy: () => void;
  onEdit: () => void;
}) {
  return (
    <div
      className="relative flex min-h-10 shrink-0 items-center gap-2 rounded-[10px] pr-1.5"
      onMouseEnter={onHover}
      onFocus={onHover}
    >
      {hovered && (
        <motion.span
          layoutId="recent-hover"
          transition={glide}
          className="absolute inset-0 rounded-[10px] bg-raised"
        />
      )}
      <button
        type="button"
        onClick={onCopy}
        className="relative min-w-0 flex-1 rounded-[10px] py-2 pl-2 text-left text-13 text-fg"
      >
        <span className="line-clamp-2 break-words">{entry.text}</span>
      </button>
      <span className="relative flex w-16 shrink-0 items-center justify-end">
        {copied ? (
          <span role="status" className="flex items-center gap-1 text-12 text-fg">
            <Check size={14} strokeWidth={1.5} />
            Copied
          </span>
        ) : hovered ? (
          <>
            <IconButton label="Edit" className="size-7" onClick={onEdit}>
              <PenLine size={14} strokeWidth={1.5} />
            </IconButton>
            <IconButton label="Remove" className="size-7" onClick={() => commands.recentDelete(entry.id)}>
              <Trash size={14} strokeWidth={1.5} />
            </IconButton>
          </>
        ) : (
          <span className="font-mono text-12 text-fg-muted tabular">{ago(entry.atMs, now)}</span>
        )}
      </span>
    </div>
  );
}

/** Correcting a word here can bring the question whether to remember it. */
function RecentForm({ entry, onDone }: { entry: Recent; onDone: () => void }) {
  const [text, setText] = useState(entry.text);
  const form = useInView();
  const box = useRef<HTMLTextAreaElement>(null);
  const keyboard = useKeyboardField<HTMLTextAreaElement>(undefined, box);
  useEffect(() => box.current?.setSelectionRange(entry.text.length, entry.text.length), []);
  const save = () => {
    if (!text.trim()) return;
    if (text.trim() !== entry.text) commands.recentEdit(entry.id, text);
    onDone();
  };
  return (
    <form
      ref={form}
      className="flex shrink-0 flex-col gap-2 rounded-xl bg-raised p-2"
      onSubmit={(e) => {
        e.preventDefault();
        save();
      }}
    >
      <textarea
        ref={box}
        aria-label="Edit the dictation"
        value={text}
        maxLength={TEXT_MAX}
        rows={3}
        spellCheck={false}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") onDone();
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            save();
          }
        }}
        {...keyboard}
        className={cn(field, "max-h-28 min-h-[72px] resize-none py-1.5")}
      />
      <div className="flex items-center gap-1">
        <span className="min-w-0 flex-1 truncate pl-1 text-12 text-fg-muted">Notch can remember words you correct</span>
        <Chip selected={false} onClick={onDone}>
          Cancel
        </Chip>
        <Button type="submit" variant="primary" disabled={!text.trim()}>
          Save
        </Button>
      </div>
    </form>
  );
}

/* ---------- Words ---------- */

const WRONG: Record<string, string> = {
  empty: "Write the word first",
  long: "That is too long",
  sound: "Use one to three plain words for each",
  silent: "Say what Notch writes instead",
  taken: "Another word has this already",
  many: "There is no room for more words",
};

/** What dictation remembers, whether it was learned or added here. */
function Words({ editing, setEditing }: { editing: string | null; setEditing: (word: string | null) => void }) {
  const words = useIsland((s) => s.remembered);
  if (words.length === 0 && editing === null) {
    return (
      <Empty glyph={BookOpen} title="No words yet">
        Add names and terms that come out wrong
      </Empty>
    );
  }
  return (
    <ul aria-label="Remembered words" data-no-drag className={cn(list, "my-0 list-none gap-1 py-0")}>
      {editing === "" && (
        <li>
          <WordForm onDone={() => setEditing(null)} />
        </li>
      )}
      {words.map((w) => (
        <li key={w.word}>
          {editing === w.word ? (
            <WordForm entry={w} onDone={() => setEditing(null)} />
          ) : (
            <button
              type="button"
              aria-label={`Change ${w.word}`}
              onClick={() => setEditing(w.word)}
              className="flex h-9 w-full items-center gap-2 rounded-lg bg-raised px-2.5 text-left transition-colors duration-150 ease-out hover:bg-raised-2"
            >
              <span className="max-w-[45%] shrink-0 truncate text-13 text-fg">{w.word}</span>
              <span className="min-w-0 flex-1 truncate text-12 text-fg-muted">for {w.soundsLike.join(", ")}</span>
            </button>
          )}
        </li>
      ))}
    </ul>
  );
}

function WordForm({ entry, onDone }: { entry?: Remembered; onDone: () => void }) {
  const [word, setWord] = useState(entry?.word ?? "");
  const [sounds, setSounds] = useState(entry?.soundsLike.join(", ") ?? "");
  const [wrong, setWrong] = useState<string | null>(null);
  const form = useInView();
  const first = useRef<HTMLInputElement>(null);
  const wordKeyboard = useKeyboardField<HTMLInputElement>(undefined, first);
  const soundsKeyboard = useKeyboardField<HTMLInputElement>();
  const save = async (e: FormEvent) => {
    e.preventDefault();
    const why = await commands.wordSave(entry?.word ?? null, word, sounds.split(","));
    if (why) setWrong(why);
    else onDone();
  };
  return (
    <form ref={form} className="flex flex-col gap-2 rounded-xl bg-raised p-2" onSubmit={(e) => void save(e)}>
      <input
        ref={first}
        aria-label="The word, as it should be written"
        placeholder="The word, as it should be written"
        value={word}
        maxLength={WORD_MAX}
        spellCheck={false}
        autoComplete="off"
        onChange={(e) => {
          setWord(e.target.value);
          setWrong(null);
        }}
        {...wordKeyboard}
        className={cn(field, "h-8")}
      />
      <input
        aria-label="What Notch writes instead, with commas between"
        placeholder="What Notch writes instead, like clothe, clod"
        value={sounds}
        maxLength={400}
        spellCheck={false}
        autoComplete="off"
        onChange={(e) => {
          setSounds(e.target.value);
          setWrong(null);
        }}
        {...soundsKeyboard}
        className={cn(field, "h-8")}
      />
      <div className="flex items-center gap-1">
        <span role="status" className="min-w-0 flex-1 truncate pl-1 text-12 text-fg-muted">
          {wrong ? (WRONG[wrong] ?? "It could not be saved") : "Only capitals wrong? Leave the second empty"}
        </span>
        {entry && (
          <Chip
            selected={false}
            onClick={() => {
              commands.dictationForget(entry.word);
              onDone();
            }}
          >
            Forget
          </Chip>
        )}
        <Chip selected={false} onClick={onDone}>
          Cancel
        </Chip>
        <Button type="submit" variant="primary" disabled={!word.trim()}>
          Save
        </Button>
      </div>
    </form>
  );
}

// Dictation in the island (PLAN.md section 14e): listening with a live
// waveform, working, done, and the card that stays when the text could not be
// pasted, the speech could not be read, or a changed text waits to be used.
import { AudioLines, BookPlus, Check, CircleAlert, ClipboardX, MicOff, PenLine, X } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, type MouseEvent, type ReactNode, type RefObject } from "react";
import { Button, IconButton, icon } from "../island/ui";
import { commands, onVoice } from "../lib/bridge";
import { clock, cn } from "../lib/format";
import { useNow } from "../lib/hooks";
import { useIsland, type Dictation, type WordOffer } from "../store/island";

type Size = { w: number; h: number; r: number };

/** The pill fits what it says. Kept, edited and failed are cards, sized apart. */
export function dictationSize({ phase, request }: Pick<Dictation, "phase" | "request">): Size {
  const w = phase === "done" ? 124 : phase === "working" && !request ? 144 : phase === "working" || phase === "silent" ? 300 : 240;
  return { w, h: 36, r: 18 };
}

export function DictationPill() {
  const { phase, reason, device, edit, request } = useIsland((s) => s.dictation);
  // "Microphone Array (Realtek(R) Audio)": the driver's name says little.
  const mic = device?.replace(/\s*\(.*\)$/, "");
  switch (phase) {
    case "working":
      // What was understood, so a misheard request is seen early.
      return request ? (
        <Line glyph={<PenLine {...icon} className="text-fg-2" />}>{request}</Line>
      ) : (
        <Line glyph={<AudioLines {...icon} className="text-fg-2" />}>Transcribing</Line>
      );
    case "done":
      return (
        <Line glyph={<Check {...icon} className="text-fg" />}>
          {reason === "learned" ? "Remembered" : reason === "replaced" ? "Replaced" : "Pasted"}
        </Line>
      );
    case "silent":
      return (
        <Line glyph={<MicOff {...icon} className="text-fg-2" />}>
          {reason === "no-words" ? "No words heard" : mic ? `No sound from ${mic}` : "No sound"}
        </Line>
      );
    default:
      return <Listening live={phase === "listening"} edit={edit} />;
  }
}

function Line({ glyph, children }: { glyph: ReactNode; children: ReactNode }) {
  return (
    <div role="status" className="flex h-full items-center gap-2 px-3">
      <span className="shrink-0">{glyph}</span>
      <span className="min-w-0 flex-1 truncate text-13 text-fg">{children}</span>
    </div>
  );
}

const BARS = 38;
/** Bars at rest: a dotted line. */
const REST = 0.125;

/** The dot turns red, and the time runs, once sound is really arriving. A pen
 *  says that the words change the selected text. */
function Listening({ live, edit }: { live: boolean; edit: boolean }) {
  const now = useNow(250, live);
  const since = useRef<number | null>(null);
  if (live) since.current ??= Date.now();
  return (
    <div
      role="status"
      aria-label={live ? (edit ? "Listening for what to change" : "Listening") : "Starting the microphone"}
      className="flex h-full items-center gap-2.5 px-3"
    >
      <span className={cn("size-1.5 shrink-0 rounded-full", live ? "bg-danger" : "bg-fg-muted")} />
      {edit && <PenLine size={14} strokeWidth={1.5} className="shrink-0 text-fg-2" aria-hidden />}
      <Voice />
      <span className="w-7 text-right font-mono text-12 text-fg-2 tabular">
        {clock(since.current ? Math.max(0, now - since.current) : 0)}
      </span>
    </div>
  );
}

/** The last two seconds of the microphone's level, newest on the right. Set
 *  directly on each reading, like the music waveform (see NowPlaying). */
function Voice() {
  const bars = useRef<(HTMLSpanElement | null)[]>([]);
  useEffect(() => {
    const levels: number[] = Array(BARS).fill(REST);
    return onVoice((level) => {
      // Speech sits around 0.02 to 0.2; a square root spreads that out.
      levels.push(Math.max(REST, Math.min(1, Math.sqrt(level) * 2.2)));
      levels.shift();
      bars.current.forEach((el, i) => {
        if (el) el.style.transform = `scaleY(${levels[i].toFixed(3)})`;
      });
    });
  }, []);
  return (
    <span className="flex h-4 min-w-0 flex-1 items-center justify-between" aria-hidden>
      {Array.from({ length: BARS }, (_, i) => (
        <span
          key={i}
          ref={(el) => {
            bars.current[i] = el;
          }}
          className="h-4 w-0.5 rounded-full bg-fg"
          style={{ transform: `scaleY(${REST})` }}
        />
      ))}
    </span>
  );
}

/** Why, in plain words. */
const REASONS: Record<string, string> = {
  moved: "Another window is in front now",
  admin: "This app runs as administrator, so Notch cannot type in it",
  keys: "A key was still held down",
  clipboard: "The clipboard was busy",
  terminal: "Text in a terminal cannot be changed",
  nothing: "Select some text first, then say what to change",
  changed: "The text is not selected any more",
  long: "That is too much text. Select about a page",
  same: "The model changed nothing",
  "no-writer": "The text model is not on this PC",
  writer: "The text model gave no answer",
  "no-engine": "The speech engine is not on this PC",
  "no-model": "No speech model is picked. Pick one in settings",
  engine: "The speech engine stopped",
  slow: "It took too long",
  refused: "The speech engine gave no answer",
  "no-mic": "No microphone found",
  "mic-blocked": "Microphone access is off in Windows settings",
  "mic-busy": "Another app keeps the microphone to itself",
  mic: "The microphone did not start",
};

function useHeight(ref: RefObject<HTMLDivElement | null>, onHeight: (h: number) => void) {
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    onHeight(el.offsetHeight);
    const ro = new ResizeObserver(() => onHeight(el.offsetHeight));
    ro.observe(el);
    return () => ro.disconnect();
  }, [ref, onHeight]);
}

/** A click on a card must not open the panel behind it. */
const act = (fn: () => void) => (e: MouseEvent) => {
  e.stopPropagation();
  fn();
};

/** "Remember this word?", after the person corrected one. */
export function WordCard({ onHeight }: { onHeight: (h: number) => void }) {
  const offer = useIsland((s) => s.wordOffer);
  const ref = useRef<HTMLDivElement>(null);
  // Kept while the card leaves.
  const last = useRef<WordOffer | null>(offer);
  if (offer) last.current = offer;
  const shown = last.current;
  useHeight(ref, onHeight);
  if (!shown) return null;
  return (
    <div ref={ref} role="alert" className="flex items-center gap-3 p-4" onClick={(e) => e.stopPropagation()}>
      <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-raised">
        <BookPlus {...icon} className="text-fg-2" />
      </span>
      <span className="min-w-0 flex-1">
        <span className="block text-14 font-medium break-words text-fg">Remember “{shown.word}”?</span>
        <span className="block text-13 break-words text-fg-2">
          {shown.common
            ? `“${shown.heard}” is a normal word too. It will always become “${shown.word}”`
            : `Instead of “${shown.heard}”`}
        </span>
      </span>
      <span className="flex shrink-0 items-center gap-1">
        <Button variant="primary" onClick={act(() => commands.dictationRemember(shown, true))}>
          Remember
        </Button>
        <IconButton label="No, and do not ask again" onClick={act(() => commands.dictationRemember(shown, false))}>
          <X {...icon} />
        </IconButton>
      </span>
    </div>
  );
}

/** Kept: the words, with Copy. Edited: the changed text, with Replace. Failed:
 *  the reason, with Retry when the recording is still there. */
export function DictationCard({ onHeight }: { onHeight: (h: number) => void }) {
  const { phase, text, edit, request, reason, retry } = useIsland((s) => s.dictation);
  const ref = useRef<HTMLDivElement>(null);
  // Kept while the card leaves: by then the text is gone from the store.
  const last = useRef({ phase: "failed", text: "", title: "", reason: "", same: false, retry: false });
  if (phase === "kept" || phase === "edited" || phase === "failed") {
    last.current = {
      phase,
      text: text ?? "",
      title: phase === "kept" ? "Not pasted" : phase === "edited" ? (request ?? "") : edit ? "Nothing changed" : "Dictation failed",
      reason: REASONS[reason ?? ""] ?? (phase === "edited" ? "Nothing is replaced yet" : ""),
      same: reason === "same",
      retry,
    };
  }
  const shown = last.current;
  useHeight(ref, onHeight);

  return (
    <div ref={ref} role="alert" className="flex flex-col gap-3 p-4" onClick={(e) => e.stopPropagation()}>
      <div className="flex items-center gap-3">
        <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-raised">
          {shown.phase === "kept" ? (
            <ClipboardX {...icon} className="text-fg-2" />
          ) : shown.phase === "edited" ? (
            <PenLine {...icon} className="text-fg-2" />
          ) : (
            <CircleAlert {...icon} className="text-danger" />
          )}
        </span>
        <span className="min-w-0 flex-1">
          <span title={shown.title} className="line-clamp-2 text-14 font-medium break-words text-fg">
            {shown.title}
          </span>
          <span className="block text-13 text-fg-2">{shown.reason}</span>
        </span>
        <span className="flex shrink-0 items-center gap-1">
          {shown.phase === "kept" && (
            <Button variant="primary" onClick={act(commands.dictationCopy)}>
              Copy
            </Button>
          )}
          {shown.retry && (
            <Button variant="primary" onClick={act(commands.dictationRetry)}>
              Retry
            </Button>
          )}
          <IconButton label="Dismiss" onClick={act(commands.dictationDismiss)}>
            <X {...icon} />
          </IconButton>
        </span>
      </div>
      {shown.phase !== "failed" && (
        <p
          data-no-drag
          className={cn(
            "m-0 overflow-y-auto rounded-xl bg-raised px-3 py-2 text-13 break-words whitespace-pre-wrap text-fg",
            shown.phase === "edited" ? "max-h-[232px]" : "max-h-[84px]",
          )}
        >
          {shown.text}
        </p>
      )}
      {shown.phase === "edited" && (
        <div className="flex justify-end gap-2">
          <Button onClick={act(commands.dictationCopy)}>Copy</Button>
          {!shown.same && (
            <Button variant="primary" onClick={act(commands.dictationReplace)}>
              Replace
            </Button>
          )}
        </div>
      )}
    </div>
  );
}

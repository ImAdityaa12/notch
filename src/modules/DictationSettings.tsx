// How dictation listens and what it does with your words, opened from
// settings: the microphone and speech model, the cleanup, the shortcut for
// edits, how texts sound in each app, snippets, learning words, and the shortcut
// that marks a moment in a call.
import { Check, ChevronDown, Plus } from "lucide-react";
import { useEffect, useState } from "react";
import { Button, Chip, Toggle } from "../island/ui";
import { commands } from "../lib/bridge";
import { cn } from "../lib/format";
import { useKeyboardField } from "../lib/hooks";
import { useIsland, type AppProgram, type Microphone, type Snippet, type ToneName } from "../store/island";
import { HotkeyField, Row, Taken } from "./Settings";

/** Match LONGEST_NAME and LONGEST_TEXT in snippets.rs. */
const NAME_MAX = 60;
const TEXT_MAX = 10_000;

const field =
  "rounded-lg bg-raised-2 px-2.5 text-13 text-fg outline-none placeholder:text-fg-muted focus:bg-raised-3";
const note = "m-0 -mt-1 mb-1 shrink-0 text-12 text-fg-muted";

export function DictationPanel() {
  const { cleanup, learn, editHotkey, snippets } = useIsland((s) => s.settings.dictation);
  const status = useIsland((s) => s.editHotkey);
  const markHotkey = useIsland((s) => s.settings.meeting.markHotkey);
  const writer = useIsland((s) => s.writerInstalled);
  const words = useIsland((s) => s.remembered.length);
  // The files may have been put there since Notch started.
  useEffect(() => commands.dictationCheck(), []);

  return (
    <div className="-mx-1 flex max-h-[372px] flex-col gap-1 overflow-y-auto px-1 pb-0.5">
      <MicrophoneRow />
      <SpeechRows />

      <Row label="Clean up what I say">
        <Toggle
          label="Clean up what I say"
          checked={cleanup}
          onChange={(cleanup) => commands.setSettings({ dictation: { cleanup } })}
        />
      </Row>
      <p className={note}>
        {writer
          ? "Takes out “um”, and turns “at 4, no wait, 5” into “at 5”"
          : "Takes out “um” and repeated words. For corrections, tones and edits, add the text model: the steps are in Notch's README"}
      </p>

      {writer && (
        <>
          <Row label="Hold to edit">
            <HotkeyField
              name="edit"
              title="Hold to edit shortcut"
              value={editHotkey}
              onSave={(editHotkey) => commands.setSettings({ dictation: { editHotkey } })}
            />
          </Row>
          <Taken value={editHotkey} status={status} />
          <p className={note}>
            Select text, hold the shortcut and say what to change, like “make this shorter”. You see the result before
            it replaces anything
          </p>
          <Tones />
        </>
      )}

      <Row label="Snippets">
        <Toggle
          label="Snippets"
          checked={snippets}
          onChange={(snippets) => commands.setSettings({ dictation: { snippets } })}
        />
      </Row>
      {snippets && <Snippets />}

      <Row label="Learn from corrections">
        <Toggle
          label="Learn from corrections"
          checked={learn}
          onChange={(learn) => commands.setSettings({ dictation: { learn } })}
        />
      </Row>
      <p className={note}>
        Correct a word after dictating, and Notch offers to remember it. For 90 seconds it reads the text box you
        dictated into, never a password. Nothing leaves this PC
      </p>
      <Row label="Mark a moment in a call">
        <HotkeyField
          name="mark"
          title="Mark a moment shortcut"
          value={markHotkey}
          onSave={(markHotkey) => commands.setSettings({ meeting: { markHotkey } })}
        />
      </Row>
      <p className={note}>Works only while a call is recorded, and puts a mark in its transcript</p>
      <Row label="Remembered words">
        <Chip
          selected={false}
          onClick={() => useIsland.getState().set({ panel: "tabs", tab: "dictation", dictationView: "words" })}
        >
          {words ? `Show ${words}` : "Add"}
        </Chip>
      </Row>
    </div>
  );
}

/* ---------- Microphone and speech model ---------- */

type Option = { id: string; name: string };

/** One of a few, with names too long for chips: the row shows the picked one
 *  and opens to all of them. */
function Pick({
  label,
  shown,
  value,
  options,
  onPick,
  onOpen,
}: {
  label: string;
  shown: string;
  value: string;
  options: Option[];
  onPick: (id: string) => void;
  onOpen: () => void;
}) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Row label={label}>
        <Chip
          selected={open}
          aria-pressed={undefined}
          aria-expanded={open}
          title={shown}
          onClick={() => {
            if (!open) onOpen();
            setOpen(!open);
          }}
        >
          <span className="flex items-center gap-1.5">
            <span className="max-w-[240px] truncate">{shown}</span>
            <ChevronDown
              size={14}
              strokeWidth={1.5}
              className={cn("shrink-0 transition-[rotate] duration-150 ease-out", open && "rotate-180")}
            />
          </span>
        </Chip>
      </Row>
      {open && (
        <div role="group" aria-label={label} className="mb-1 flex shrink-0 flex-col gap-1">
          {options.map(({ id, name }) => (
            <button
              key={id}
              type="button"
              aria-pressed={id === value}
              title={name}
              onClick={() => {
                onPick(id);
                setOpen(false);
              }}
              className="flex h-9 items-center gap-2 rounded-lg bg-raised px-2.5 text-left transition-colors duration-150 ease-out hover:bg-raised-2"
            >
              <span className="min-w-0 flex-1 truncate text-13 text-fg">{name}</span>
              {id === value && <Check size={14} strokeWidth={1.5} className="shrink-0 text-fg-2" />}
            </button>
          ))}
        </div>
      )}
    </>
  );
}

function MicrophoneRow() {
  const picked = useIsland((s) => s.settings.dictation.microphone);
  /** Null until Windows has answered. */
  const [all, setAll] = useState<Microphone[] | null>(null);
  const look = () => void commands.microphones().then(setAll);
  useEffect(look, []);
  const name = all?.find((m) => m.id === picked)?.name;
  const gone = !!picked && !!all && !name;
  return (
    <>
      <Pick
        label="Microphone"
        shown={picked ? (name ?? (gone ? "Not connected" : "…")) : "Windows default"}
        value={picked ?? ""}
        options={[{ id: "", name: "Windows default" }, ...(all ?? [])]}
        onPick={(id) => commands.setSettings({ dictation: { microphone: id || null } })}
        onOpen={look}
      />
      {gone && <p className={note}>The one you picked is not connected. Until it is, the Windows default is used</p>}
    </>
  );
}

const LANGUAGES: [string, string][] = [
  ["en", "English"],
  ["hi", "Hindi"],
  ["auto", "Detect"],
];

/** "ggml-large-v3-turbo-q5_0.bin" is "Whisper large-v3-turbo". */
function modelName(file: string) {
  if (/hindi2hinglish.*swift/i.test(file)) return "English and Hinglish, small";
  if (/hindi2hinglish/i.test(file)) return "English and Hinglish";
  return `Whisper ${file.replace(/^ggml-/i, "").replace(/\.bin$/i, "").replace(/-q\d\w*$/i, "")}`;
}

/** Files that would have the same name show their file names. */
function modelOptions(files: string[]): Option[] {
  const names = files.map(modelName);
  return files.map((id, i) => ({ id, name: names.filter((n) => n === names[i]).length > 1 ? id : names[i] }));
}

/** The speech model, and its language where there is a choice: the Hinglish
 *  and the English-only ones know theirs (`language` in local.rs). */
function SpeechRows() {
  const speech = useIsland((s) => s.speech);
  const model = useIsland((s) => s.settings.dictation.model);
  const language = useIsland((s) => s.settings.dictation.language);
  if (!speech) return null;
  if (speech.models.length === 0) {
    return (
      <>
        <Row label="Speech model">
          <span className="text-12 text-fg-muted">None on this PC</span>
        </Row>
        <p className={note}>The steps to add one are in Notch's README</p>
      </>
    );
  }
  const options = modelOptions(speech.models);
  const picked = options.find((o) => o.id.toLowerCase() === model.toLowerCase());
  return (
    <>
      <Pick
        label="Speech model"
        shown={picked?.name ?? "Pick one"}
        value={picked?.id ?? ""}
        options={options}
        onPick={(model) => commands.setSettings({ dictation: { model } })}
        onOpen={commands.dictationCheck}
      />
      {picked && !/hindi2hinglish|\.en/i.test(picked.id) && (
        <>
          <Row label="Language">
            <div role="group" aria-label="Language" className="flex gap-1">
              {LANGUAGES.map(([id, label]) => (
                <Chip
                  key={id}
                  selected={language === id}
                  onClick={() => commands.setSettings({ dictation: { language: id } })}
                >
                  {label}
                </Chip>
              ))}
            </div>
          </Row>
          {language !== "en" && (
            <p className={note}>This model writes Hindi in Devanagari. The Hinglish models use Latin letters</p>
          )}
        </>
      )}
    </>
  );
}

/* ---------- Tone per app ---------- */

const TONES: [ToneName, string][] = [
  ["casual", "Casual"],
  ["neutral", "Neutral"],
  ["formal", "Formal"],
];

/** The apps with a tone, and the open ones to pick from. */
function Tones() {
  const tones = useIsland((s) => s.settings.dictation.tones);
  const [open, setOpen] = useState<AppProgram[] | null>(null);
  const saved = Object.entries(tones)
    .filter(([, t]) => t.tone !== "neutral")
    .map(([exe, t]) => ({ exe, name: t.name || exe }));
  // One set back to neutral stays in the list while it is open.
  const more = (open ?? []).filter((a) => !saved.some((s) => s.exe === a.exe));

  return (
    <>
      <Row label="Tone in each app">
        <Chip selected={!!open} onClick={() => (open ? setOpen(null) : void commands.dictationApps().then(setOpen))}>
          {open ? "Done" : "Pick apps"}
        </Chip>
      </Row>
      <p className={note}>English only. Hinglish stays the way you said it</p>
      {(saved.length > 0 || open) && (
        <ul aria-label="Tone in each app" className="m-0 mb-1 flex shrink-0 list-none flex-col gap-1 p-0">
          {[...saved, ...more].map(({ exe, name }) => {
            const tone = tones[exe]?.tone ?? "neutral";
            return (
              <li key={exe} className="flex h-9 items-center gap-2 rounded-lg bg-raised pr-1 pl-2.5">
                <span title={exe} className="min-w-0 flex-1 truncate text-13 text-fg">
                  {name}
                </span>
                <span role="group" aria-label={`Tone in ${name}`} className="flex shrink-0">
                  {TONES.map(([id, label]) => (
                    <Chip
                      key={id}
                      className="px-2.5"
                      selected={tone === id}
                      onClick={() => commands.setSettings({ dictation: { tones: { [exe]: { name, tone: id } } } })}
                    >
                      {label}
                    </Chip>
                  ))}
                </span>
              </li>
            );
          })}
          {open && saved.length + more.length === 0 && (
            <li className="text-12 text-fg-muted">Open the app first, then pick it here</li>
          )}
        </ul>
      )}
    </>
  );
}

/* ---------- Snippets ---------- */

const WRONG: Record<string, string> = {
  empty: "Give it a name and a text",
  long: "That is too long",
  taken: "Another snippet has this name",
  many: "There is no room for more snippets",
};

function Snippets() {
  const all = useIsland((s) => s.snippets);
  /** The name of the one being changed, "" for a new one. */
  const [editing, setEditing] = useState<string | null>(null);
  return (
    <>
      <p className={note}>Say only the name, and the text is pasted exactly as you wrote it</p>
      <ul aria-label="Snippets" className="m-0 mb-1 flex shrink-0 list-none flex-col gap-1 p-0">
        {all.map((s) =>
          editing === s.name ? (
            <li key={s.name}>
              <SnippetForm snippet={s} onDone={() => setEditing(null)} />
            </li>
          ) : (
            <li key={s.name}>
              <button
                type="button"
                aria-label={`Change ${s.name}`}
                onClick={() => setEditing(s.name)}
                className="flex h-9 w-full items-center gap-2 rounded-lg bg-raised px-2.5 text-left transition-colors duration-150 ease-out hover:bg-raised-2"
              >
                <span className="max-w-[45%] shrink-0 truncate text-13 text-fg">{s.name}</span>
                <span className="min-w-0 flex-1 truncate text-12 text-fg-muted">{s.text}</span>
              </button>
            </li>
          ),
        )}
        <li>
          {editing === "" ? (
            <SnippetForm onDone={() => setEditing(null)} />
          ) : (
            <Chip selected={false} className="px-2.5" onClick={() => setEditing("")}>
              <span className="inline-flex items-center gap-1.5">
                <Plus size={14} strokeWidth={1.5} /> Add a snippet
              </span>
            </Chip>
          )}
        </li>
      </ul>
    </>
  );
}

function SnippetForm({ snippet, onDone }: { snippet?: Snippet; onDone: () => void }) {
  const [name, setName] = useState(snippet?.name ?? "");
  const [text, setText] = useState(snippet?.text ?? "");
  const [wrong, setWrong] = useState<string | null>(null);
  const nameKeyboard = useKeyboardField<HTMLInputElement>();
  const textKeyboard = useKeyboardField<HTMLTextAreaElement>();
  const save = async () => {
    const why = await commands.snippetSave(snippet?.name ?? null, name, text);
    if (why) setWrong(why);
    else onDone();
  };
  return (
    <form
      className="flex flex-col gap-2 rounded-lg bg-raised p-2"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <input
        aria-label="What you say"
        placeholder="What you say, like my address"
        value={name}
        maxLength={NAME_MAX}
        spellCheck={false}
        autoComplete="off"
        onChange={(e) => {
          setName(e.target.value);
          setWrong(null);
        }}
        {...nameKeyboard}
        className={cn(field, "h-8")}
      />
      <textarea
        aria-label="What is pasted"
        placeholder="What is pasted"
        value={text}
        maxLength={TEXT_MAX}
        rows={3}
        spellCheck={false}
        onChange={(e) => {
          setText(e.target.value);
          setWrong(null);
        }}
        {...textKeyboard}
        className={cn(field, "max-h-32 min-h-[72px] resize-none py-1.5")}
      />
      <div className="flex items-center gap-1">
        <span role="status" className="min-w-0 flex-1 truncate pl-1 text-12 text-fg-muted">
          {wrong && (WRONG[wrong] ?? "It could not be saved")}
        </span>
        {snippet && (
          <Chip
            selected={false}
            onClick={() => {
              commands.snippetDelete(snippet.name);
              onDone();
            }}
          >
            Delete
          </Chip>
        )}
        <Chip selected={false} onClick={onDone}>
          Cancel
        </Chip>
        <Button type="submit" variant="primary" disabled={!name.trim() || !text.trim()}>
          Save
        </Button>
      </div>
    </form>
  );
}

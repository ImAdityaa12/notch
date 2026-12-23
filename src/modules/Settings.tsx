// Settings, inside the open island. Saved by Rust as JSON in the app's
// config folder; "Start with Windows" is the current user's Run key.
import { useEffect, useState, type KeyboardEvent, type ReactNode } from "react";
import { X } from "lucide-react";
import { Chip, IconButton, Shortcut, Toggle, icon } from "../island/ui";
import { commands } from "../lib/bridge";
import { cn } from "../lib/format";
import { useKeyboardField } from "../lib/hooks";
import { pickIdleMedia, setIdleMedia, useIdleMedia } from "../lib/idleMedia";
import { THEMES, useIsland, type HotkeyName, type IdleText, type Modules } from "../store/island";

const IDLE_TEXT: [IdleText, string][] = [
  ["time", "Time"],
  ["text", "Your text"],
  ["none", "Nothing"],
];
/** Room in the idle pill for about this many characters. */
const IDLE_CUSTOM_MAX = 22;

const MODULES: [keyof Modules, string][] = [
  ["media", "Now playing"],
  ["timer", "Timer"],
  ["shelf", "Shelf"],
  ["clipboard", "Clipboard"],
  ["downloads", "Downloads"],
  ["notifications", "Notifications"],
  ["devices", "Devices"],
  ["privacy", "Mic and camera"],
  ["storage", "Storage"],
  ["mail", "Mail"],
];

export function SettingsPanel() {
  const settings = useIsland((s) => s.settings);
  const access = useIsland((s) => s.notificationAccess);
  const hotkey = useIsland((s) => s.hotkey);
  const { modules } = settings;

  return (
    <div className="-mx-1 flex max-h-[372px] flex-col gap-1 overflow-y-auto px-1 pb-0.5">
      <Row label="Open the island">
        <div className="flex gap-1">
          <Chip
            selected={settings.openOn === "hover"}
            onClick={() => commands.setSettings({ openOn: "hover" })}
          >
            On hover
          </Chip>
          <Chip
            selected={settings.openOn === "click"}
            onClick={() => commands.setSettings({ openOn: "click" })}
          >
            On click
          </Chip>
        </div>
      </Row>
      <Row label="Position">
        {settings.position ? (
          <Chip selected={false} onClick={() => commands.setSettings({ position: null })}>
            Move to top center
          </Chip>
        ) : (
          <span className="text-12 text-fg-muted">Drag the island to move it</span>
        )}
      </Row>
      <Row label="Theme">
        <div className="flex gap-1">
          {THEMES.map((t) => (
            <Chip
              key={t.id}
              selected={settings.theme === t.id}
              onClick={() => commands.setSettings({ theme: t.id })}
            >
              {t.label}
            </Chip>
          ))}
        </div>
      </Row>
      <Row label="Idle animation">
        <Toggle
          label="Idle animation"
          checked={settings.idleAnimation}
          onChange={(v) => commands.setSettings({ idleAnimation: v })}
        />
      </Row>
      <Row label="Idle GIF">
        <IdleGifPicker />
      </Row>
      <Row label="Idle text">
        <div className="flex gap-1">
          {IDLE_TEXT.map(([id, label]) => (
            <Chip
              key={id}
              selected={settings.idleText === id}
              onClick={() => commands.setSettings({ idleText: id })}
            >
              {label}
            </Chip>
          ))}
        </div>
      </Row>
      {settings.idleText === "text" && (
        <Row label="Your text">
          <IdleTextInput value={settings.idleCustom} />
        </Row>
      )}
      <Row label="Search apps">
        <HotkeyField
          name="palette"
          title="Search shortcut"
          value={settings.paletteHotkey}
          onSave={(paletteHotkey) => commands.setSettings({ paletteHotkey })}
        />
      </Row>
      <Taken value={settings.paletteHotkey} status={hotkey} />
      <DictationRows />
      {modules.storage && (
        <Row label="Clean caches weekly">
          <Toggle
            label="Clean caches weekly"
            checked={settings.cleanup.weekly}
            onChange={(v) => commands.setCleanupWeekly(v)}
          />
        </Row>
      )}
      {modules.mail && (
        <Row label="Mail accounts">
          <Chip selected={false} onClick={() => useIsland.getState().set({ panel: "mail" })}>
            {settings.mail.accounts.length ? `${settings.mail.accounts.length} connected` : "Set up"}
          </Chip>
        </Row>
      )}
      <Row label="Start with Windows">
        <Toggle
          label="Start with Windows"
          checked={settings.autostart}
          onChange={(v) => commands.setSettings({ autostart: v })}
        />
      </Row>

      <div className="mt-2 mb-1 shrink-0 text-12 text-fg-muted">Show</div>
      <div className="flex shrink-0 flex-wrap gap-1">
        {MODULES.map(([key, label]) => (
          <Chip
            key={key}
            selected={modules[key]}
            onClick={() => commands.setSettings({ modules: { [key]: !modules[key] } })}
          >
            {label}
          </Chip>
        ))}
      </div>
      {modules.notifications && access && access !== "allowed" && (
        <p className="mt-2 shrink-0 text-12 text-fg-muted">
          {access === "denied"
            ? "Notification access is off in Windows privacy settings"
            : "Notifications need the packaged (MSIX) build of Notch"}
        </p>
      )}
    </div>
  );
}

/** Choose a GIF (or other picture) for the idle pill, kept on this PC only. */
function IdleGifPicker() {
  const media = useIdleMedia();
  return (
    <div className="flex gap-1">
      <Chip selected={false} onClick={pickIdleMedia}>
        {media ? "Change" : "Choose"}
      </Chip>
      {media && (
        <Chip selected={false} onClick={() => void setIdleMedia(null)}>
          Remove
        </Chip>
      )}
    </div>
  );
}

/** The idle pill's own words. Saved when typing pauses, on Enter and on
 *  leaving the field, not on every key. */
function IdleTextInput({ value }: { value: string }) {
  const [draft, setDraft] = useState(value);
  const keyboard = useKeyboardField<HTMLInputElement>();
  useEffect(() => setDraft(value), [value]);
  useEffect(() => {
    if (draft === value) return;
    const id = setTimeout(() => commands.setSettings({ idleCustom: draft }), 500);
    return () => clearTimeout(id);
  }, [draft, value]);
  const save = () => {
    if (draft !== value) commands.setSettings({ idleCustom: draft });
  };
  return (
    <input
      value={draft}
      maxLength={IDLE_CUSTOM_MAX}
      placeholder="Hello, Miles"
      spellCheck={false}
      onChange={(e) => setDraft(e.target.value)}
      onPointerDown={keyboard.onPointerDown}
      onFocus={keyboard.onFocus}
      onBlur={(e) => {
        save();
        keyboard.onBlur(e);
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter") (e.target as HTMLInputElement).blur();
      }}
      className="h-7 w-44 rounded-lg bg-raised-2 px-2.5 text-13 text-fg outline-none placeholder:text-fg-muted focus:bg-raised-3"
    />
  );
}

/** Hold to talk: on or off, and its shortcut. */
function DictationRows() {
  const on = useIsland((s) => s.settings.modules.dictation);
  const value = useIsland((s) => s.settings.dictation.hotkey);
  const status = useIsland((s) => s.dictationHotkey);
  const installed = useIsland((s) => s.dictationInstalled);
  const learn = useIsland((s) => s.settings.dictation.learn);
  return (
    <>
      <Row label="Dictation">
        <Toggle
          label="Dictation"
          checked={on}
          onChange={(dictation) => commands.setSettings({ modules: { dictation } })}
        />
      </Row>
      {on && (
        <>
          <p className="-mt-1 mb-1 shrink-0 text-12 text-fg-muted">
            {installed
              ? "Hold the shortcut in any app, talk, then let go. Your speech stays on this PC"
              : "The speech engine is not on this PC, so dictation cannot run yet"}
          </p>
          <Row label="Hold to talk">
            <HotkeyField
              name="dictation"
              title="Hold to talk shortcut"
              value={value}
              onSave={(hotkey) => commands.setSettings({ dictation: { hotkey } })}
            />
          </Row>
          <Taken value={value} status={status} />
          <Row label="Learn from corrections">
            <Toggle
              label="Learn from corrections"
              checked={learn}
              onChange={(learn) => commands.setSettings({ dictation: { learn } })}
            />
          </Row>
          <p className="-mt-1 mb-1 shrink-0 text-12 text-fg-muted">
            Correct a word after dictating, and Notch offers to remember it. For 90 seconds it reads the text box you
            dictated into, never a password. Nothing leaves this PC
          </p>
          <RememberedWords />
        </>
      )}
    </>
  );
}

/** What dictation remembers, to look at and take back. */
function RememberedWords() {
  const words = useIsland((s) => s.remembered);
  if (words.length === 0) return null;
  return (
    <ul aria-label="Remembered words" className="mb-1 flex max-h-40 shrink-0 flex-col gap-1 overflow-y-auto">
      {words.map(({ word, soundsLike }) => (
        <li key={word} className="flex items-center gap-2 rounded-lg bg-raised py-0.5 pr-0.5 pl-2.5">
          <span className="min-w-0 truncate text-13 text-fg">{word}</span>
          <span className="min-w-0 flex-1 truncate text-12 text-fg-muted">for {soundsLike.join(", ")}</span>
          <IconButton label={`Forget ${word}`} className="size-7" onClick={() => commands.dictationForget(word)}>
            <X {...icon} size={14} />
          </IconButton>
        </li>
      ))}
    </ul>
  );
}

/** Says so when Windows did not give Notch a shortcut. */
function Taken({ value, status }: { value: string; status: { key: string; ok: boolean } | null }) {
  if (!value || !status || status.ok || status.key !== value) return null;
  return (
    <p className="-mt-1 mb-1 shrink-0 text-right text-12 text-fg-muted">{value} is already in use. Pick another</p>
  );
}

const DEFAULT_HOTKEY: Record<HotkeyName, string> = { palette: "Ctrl+K", dictation: "Ctrl+Shift+Space" };

/** A key's name from KeyboardEvent.code, as Rust reads it back. Null for
 *  modifiers and keys a shortcut cannot use. */
function keyName(code: string): string | null {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit\d$/.test(code)) return code.slice(5);
  if (/^F([1-9]|1\d|2[0-4])$/.test(code)) return code;
  const named: Record<string, string> = {
    Space: "Space",
    Backquote: "`",
    Minus: "-",
    Equal: "=",
    BracketLeft: "[",
    BracketRight: "]",
    Backslash: "\\",
    Semicolon: ";",
    Quote: "'",
    Comma: ",",
    Period: ".",
    Slash: "/",
    Enter: "Enter",
    Insert: "Insert",
    Home: "Home",
    End: "End",
    PageUp: "PageUp",
    PageDown: "PageDown",
    ArrowUp: "Up",
    ArrowDown: "Down",
    ArrowLeft: "Left",
    ArrowRight: "Right",
  };
  return named[code] ?? null;
}

const heldKeys = (e: KeyboardEvent) =>
  [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Win"].filter((m): m is string => !!m);
const MODIFIERS = new Set(["Control", "Alt", "AltGraph", "Shift", "Meta"]);

/** Click, then press the new shortcut. It shows the keys as they go down, and
 *  says what is missing when they are let go too early. Esc keeps the old one, Backspace
 *  turns it off. A letter alone is refused: it would take that key from
 *  every app. */
function HotkeyField({
  name: slot,
  title,
  value,
  onSave,
}: {
  name: HotkeyName;
  title: string;
  value: string;
  onSave: (combo: string) => void;
}) {
  const recording = useIsland((s) => s.recordingHotkey === slot);
  const [hint, setHint] = useState<string | null>(null);
  const [held, setHeld] = useState<string[]>([]);
  const stop = () => {
    // Going from one field to the other, that one may be recording by now.
    if (useIsland.getState().recordingHotkey === slot) commands.recordHotkey(null);
    setHint(null);
    setHeld([]);
  };
  const keyboard = useKeyboardField<HTMLButtonElement>(stop);
  useEffect(() => stop, []);
  const save = (combo: string) => {
    onSave(combo);
    stop();
  };
  return (
    <div className="flex items-center gap-1">
      <button
        type="button"
        aria-label={recording ? "Press the new shortcut" : `${title}: ${value || "off"}. Click to change`}
        onPointerDown={keyboard.onPointerDown}
        onFocus={keyboard.onFocus}
        onBlur={keyboard.onBlur}
        onClick={() => {
          commands.recordHotkey(slot);
          setHint(null);
          setHeld([]);
        }}
        onKeyDown={(e) => {
          if (!recording) return;
          e.preventDefault();
          if (e.key === "Escape") return stop();
          if (e.key === "Backspace" || e.key === "Delete") return save("");
          const mods = heldKeys(e);
          if (MODIFIERS.has(e.key)) {
            setHint(null);
            return setHeld(mods);
          }
          const name = keyName(e.code);
          if (!name) return setHint("That key does not work, try another");
          // Function keys may stand alone.
          if (!mods.length && !/^F\d+$/.test(name)) return setHint("Add Ctrl, Alt or Shift");
          save([...mods, name].join("+"));
        }}
        onKeyUp={(e) => {
          if (!recording || !MODIFIERS.has(e.key)) return;
          e.preventDefault();
          // Hold to talk can be Ctrl+Win and the like. Without Win, as in
          // Ctrl+Shift, it would be the start of too many other shortcuts.
          if (slot === "dictation" && held.length > 1 && held.includes("Win")) return save(held.join("+"));
          const mods = heldKeys(e);
          setHeld(mods);
          if (!mods.length && held.length) setHint("Also press a letter, Space or F key");
        }}
        className={cn(
          "flex h-7 items-center rounded-lg px-1.5 text-13 text-fg-2 transition-[background-color,scale] duration-150 ease-out active:scale-[0.97]",
          recording ? "bg-raised-2 shadow-[inset_0_0_0_1px_var(--color-hairline)]" : "hover:bg-raised",
        )}
      >
        {recording ? (
          <span className="px-1.5 text-fg">{hint ?? (held.length ? `${held.join(" + ")} + …` : "Press keys")}</span>
        ) : value ? (
          <Shortcut combo={value} />
        ) : (
          <span className="px-1.5">Off</span>
        )}
      </button>
      {!recording && value !== DEFAULT_HOTKEY[slot] && (
        <Chip selected={false} onClick={() => save(DEFAULT_HOTKEY[slot])}>
          Reset
        </Chip>
      )}
      {!recording && slot === "palette" && value === DEFAULT_HOTKEY[slot] && (
        <Chip selected={false} onClick={() => save("")}>
          Turn off
        </Chip>
      )}
    </div>
  );
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex h-9 shrink-0 items-center justify-between">
      <span className="text-13 text-fg">{label}</span>
      {children}
    </div>
  );
}

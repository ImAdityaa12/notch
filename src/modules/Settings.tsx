// Settings, inside the open island. Saved by Rust as JSON in the app's
// config folder; "Start with Windows" is the current user's Run key.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Chip, Toggle } from "../island/ui";
import { commands } from "../lib/bridge";
import { setIdleMedia, useIdleMedia } from "../lib/idleMedia";
import { THEMES, useIsland, type IdleText, type Modules } from "../store/island";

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
];

export function SettingsPanel() {
  const settings = useIsland((s) => s.settings);
  const access = useIsland((s) => s.notificationAccess);
  const { modules } = settings;

  return (
    <div className="flex flex-col gap-1">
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
      <Row label="Start with Windows">
        <Toggle
          label="Start with Windows"
          checked={settings.autostart}
          onChange={(v) => commands.setSettings({ autostart: v })}
        />
      </Row>

      <div className="mt-2 mb-1 text-12 text-fg-muted">Show</div>
      <div className="flex flex-wrap gap-1">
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
        <p className="mt-2 text-12 text-fg-muted">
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
  const input = useRef<HTMLInputElement>(null);
  return (
    <div className="flex gap-1">
      <input
        ref={input}
        type="file"
        accept="image/gif,image/webp,image/png,image/apng,image/jpeg"
        className="hidden"
        onChange={(e) => {
          const file = e.target.files?.[0];
          if (file) void setIdleMedia(file);
          e.target.value = "";
        }}
      />
      <Chip selected={false} onClick={() => input.current?.click()}>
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
      onBlur={save}
      onKeyDown={(e) => {
        if (e.key === "Enter") (e.target as HTMLInputElement).blur();
      }}
      className="h-7 w-44 rounded-lg bg-raised-2 px-2.5 text-13 text-fg outline-none placeholder:text-fg-muted focus:bg-raised-3"
    />
  );
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex h-9 items-center justify-between">
      <span className="text-13 text-fg">{label}</span>
      {children}
    </div>
  );
}

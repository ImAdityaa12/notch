// Clipboard history: the last 20 text and image items. Click one to copy it
// again. The hover surface slides between rows (PLAN.md section 6b).
import { Check, Clipboard as ClipboardIcon, Image as ImageIcon, Trash, Type } from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useState } from "react";
import { Button, IconButton, icon } from "../island/ui";
import { glide } from "../island/motion";
import { commands } from "../lib/bridge";
import { ago } from "../lib/format";
import { useNow } from "../lib/hooks";
import { useIsland, type Clip } from "../store/island";

export function ClipboardPanel() {
  const clips = useIsland((s) => s.clips);
  const [hovered, setHovered] = useState<number | null>(null);
  const [copied, setCopied] = useState<number | null>(null);
  const now = useNow(30_000);

  useEffect(() => {
    if (copied === null) return;
    const id = setTimeout(() => setCopied(null), 1200);
    return () => clearTimeout(id);
  }, [copied]);

  if (clips.length === 0) {
    return (
      <div className="flex h-24 flex-col items-center justify-center gap-1 rounded-xl bg-raised shadow-[inset_0_0_0_1px_var(--color-hairline)]">
        <ClipboardIcon {...icon} className="text-fg-2" />
        <span className="text-13 text-fg">Nothing copied yet</span>
        <span className="text-12 text-fg-muted">Text and images you copy show here</span>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-2">
      <div
        className="-mx-1 flex max-h-[164px] flex-col overflow-y-auto px-1 [scrollbar-width:none]"
        data-no-drag
        onMouseLeave={() => setHovered(null)}
      >
        {clips.map((clip) => (
          <Row
            key={clip.id}
            clip={clip}
            now={now}
            hovered={hovered === clip.id}
            copied={copied === clip.id}
            onHover={() => setHovered(clip.id)}
            onCopy={() => {
              commands.clipCopy(clip.id);
              setCopied(clip.id);
            }}
          />
        ))}
      </div>
      <div className="flex items-center justify-between">
        <span className="text-12 text-fg-muted">Click an item to copy it again</span>
        <Button onClick={commands.clipClear}>Clear</Button>
      </div>
    </div>
  );
}

function Row({
  clip,
  now,
  hovered,
  copied,
  onHover,
  onCopy,
}: {
  clip: Clip;
  now: number;
  hovered: boolean;
  copied: boolean;
  onHover: () => void;
  onCopy: () => void;
}) {
  const label =
    clip.kind === "image"
      ? `Image · ${clip.width} × ${clip.height}`
      : (clip.text ?? "").replace(/\s+/g, " ").trim();

  return (
    <div
      role="button"
      tabIndex={0}
      className="relative flex h-10 shrink-0 items-center gap-3 rounded-[10px] px-2"
      onMouseEnter={onHover}
      onFocus={onHover}
      onClick={onCopy}
      onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && onCopy()}
    >
      {hovered && (
        <motion.span
          layoutId="clip-hover"
          transition={glide}
          className="absolute inset-0 rounded-[10px] bg-raised"
        />
      )}
      <span className="relative grid size-7 shrink-0 place-items-center overflow-hidden rounded-lg bg-raised-2 text-fg-2">
        {clip.kind === "image" && clip.thumb ? (
          <img src={clip.thumb} alt="" draggable={false} className="size-full object-cover" />
        ) : clip.kind === "image" ? (
          <ImageIcon size={14} strokeWidth={1.5} />
        ) : (
          <Type size={14} strokeWidth={1.5} />
        )}
      </span>
      <span className="relative min-w-0 flex-1 truncate text-13 text-fg">{label}</span>
      <span className="relative flex w-16 shrink-0 items-center justify-end">
        {copied ? (
          <span className="flex items-center gap-1 text-12 text-fg">
            <Check size={14} strokeWidth={1.5} />
            Copied
          </span>
        ) : hovered ? (
          <IconButton
            label="Remove"
            className="size-7"
            onClick={(e) => {
              e.stopPropagation();
              commands.clipRemove(clip.id);
            }}
          >
            <Trash size={14} strokeWidth={1.5} />
          </IconButton>
        ) : (
          <span className="font-mono text-12 text-fg-muted tabular">{ago(clip.atMs, now)}</span>
        )}
      </span>
    </div>
  );
}

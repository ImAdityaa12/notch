// The file shelf: drop files on the island to keep them, drag them out into
// any app, click one to open it.
import {
  File,
  FileArchive,
  FileCode,
  FileImage,
  FileMusic,
  FilePlay,
  FileText,
  Folder,
  Inbox,
  X,
} from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useRef, type PointerEvent } from "react";
import { Button, icon } from "../island/ui";
import { ease } from "../island/motion";
import { commands } from "../lib/bridge";
import { bytes, cn } from "../lib/format";
import { useIsland, type ShelfItem } from "../store/island";
import { DownloadList } from "./Downloads";

const KINDS: [RegExp, typeof File][] = [
  [/^(png|jpe?g|gif|webp|bmp|svg|heic|avif|ico|tiff?)$/, FileImage],
  [/^(mp4|mkv|mov|avi|webm|wmv|m4v)$/, FilePlay],
  [/^(mp3|wav|flac|m4a|aac|ogg|opus|wma)$/, FileMusic],
  [/^(zip|rar|7z|tar|gz|bz2|xz|iso)$/, FileArchive],
  [/^(js|ts|tsx|jsx|rs|py|go|java|c|cpp|h|cs|json|html|css|sh|ps1|toml|ya?ml)$/, FileCode],
  [/^(txt|md|pdf|docx?|rtf|odt|xlsx?|csv|pptx?)$/, FileText],
];

export function FileIcon({ item, size = 16 }: { item: Pick<ShelfItem, "dir" | "ext">; size?: number }) {
  const Icon = item.dir ? Folder : (KINDS.find(([re]) => re.test(item.ext))?.[1] ?? File);
  return <Icon size={size} strokeWidth={1.5} />;
}

export function ShelfPanel() {
  const items = useIsland((s) => s.shelf);
  const dragOver = useIsland((s) => s.dragOver);
  const downloads = useIsland((s) => s.downloads);
  const showDownloads = useIsland((s) => s.settings.modules.downloads) && downloads.length > 0;

  return (
    <div className="flex flex-col gap-3">
      {showDownloads && <DownloadList />}
      {items.length === 0 ? (
        <Empty active={dragOver} />
      ) : (
        <div className="relative">
          <div
            className="-mx-1 flex gap-1 overflow-x-auto px-1 pb-1 [scrollbar-width:none]"
            data-no-drag
            onWheel={(e) => (e.currentTarget.scrollLeft += e.deltaY)}
          >
            {items.map((item) => (
              <Tile key={item.path} item={item} />
            ))}
          </div>
          <AnimatePresence>
            {dragOver && (
              <motion.div
                className="absolute inset-0 grid place-items-center rounded-xl bg-raised-2/95 text-13 text-fg shadow-[inset_0_0_0_1px_var(--color-hairline)]"
                initial={{ opacity: 0 }}
                animate={{ opacity: 1, transition: { duration: 0.14, ease } }}
                exit={{ opacity: 0, transition: { duration: 0.12, ease } }}
              >
                Release to keep
              </motion.div>
            )}
          </AnimatePresence>
        </div>
      )}
      {items.length > 0 && (
        <div className="flex items-center justify-between">
          <span className="text-12 text-fg-muted">
            {items.length === 1 ? "1 file" : `${items.length} files`} · drag out to use
          </span>
          <Button onClick={commands.shelfClear}>Clear</Button>
        </div>
      )}
    </div>
  );
}

function Empty({ active }: { active: boolean }) {
  return (
    <div
      className={cn(
        "flex h-24 flex-col items-center justify-center gap-1 rounded-xl shadow-[inset_0_0_0_1px_var(--color-hairline)] transition-colors duration-150 ease-out",
        active ? "bg-raised-2" : "bg-raised",
      )}
    >
      <Inbox {...icon} className={active ? "text-fg" : "text-fg-2"} />
      <span className="text-13 text-fg">{active ? "Release to keep" : "Drop files here"}</span>
      <span className="text-12 text-fg-muted">They stay until you remove them</span>
    </div>
  );
}

/** Press and move to drag the file out; press and release to open it. */
function Tile({ item }: { item: ShelfItem }) {
  const start = useRef<{ x: number; y: number } | null>(null);

  const onPointerDown = (e: PointerEvent) => {
    if (e.button !== 0) return;
    start.current = { x: e.clientX, y: e.clientY };
  };
  const onPointerMove = (e: PointerEvent) => {
    const s = start.current;
    if (!s || Math.hypot(e.clientX - s.x, e.clientY - s.y) < 4) return;
    start.current = null;
    commands.shelfDrag([item.path]);
  };
  const onPointerUp = () => {
    if (start.current) commands.openPath(item.path);
    start.current = null;
  };

  return (
    <div
      className="group relative flex w-[76px] shrink-0 flex-col items-center gap-1 rounded-xl p-2 transition-colors duration-150 ease-out hover:bg-raised"
      title={`${item.name}${item.dir ? "" : ` · ${bytes(item.size)}`}`}
      role="button"
      tabIndex={0}
      aria-label={`Open ${item.name}`}
      onKeyDown={(e) => e.key === "Enter" && commands.openPath(item.path)}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerLeave={() => (start.current = null)}
    >
      <span className="grid size-10 place-items-center rounded-[10px] bg-raised-2 text-fg-2 shadow-[inset_0_0_0_1px_var(--color-hairline)]">
        <FileIcon item={item} size={18} />
      </span>
      <span className="w-full truncate text-center text-12 text-fg-2">{item.name}</span>
      <button
        type="button"
        aria-label={`Remove ${item.name}`}
        title="Remove"
        className="absolute top-1 right-1 grid size-5 place-items-center rounded-full bg-raised-3 text-fg-2 opacity-0 transition-[opacity,color] duration-150 ease-out group-hover:opacity-100 hover:text-fg focus-visible:opacity-100"
        onPointerDown={(e) => e.stopPropagation()}
        onPointerUp={(e) => e.stopPropagation()}
        onClick={() => commands.shelfRemove(item.path)}
      >
        <X size={12} strokeWidth={1.5} />
      </button>
    </div>
  );
}

// Downloads in progress. Browsers do not say how large a file will be, so
// these show bytes received and speed rather than a percentage.
import { ArrowDown } from "lucide-react";
import { icon } from "../island/ui";
import { bytes } from "../lib/format";
import { useIsland } from "../store/island";

export function DownloadCompact() {
  const downloads = useIsland((s) => s.downloads);
  const total = downloads.reduce((n, d) => n + d.bytes, 0);
  return (
    <div className="flex h-full items-center justify-between px-3">
      <span className="flex items-center gap-2">
        <ArrowDown {...icon} className="text-fg-2" />
        {downloads.length > 1 && (
          <span className="font-mono text-12 text-fg-muted tabular">{downloads.length}</span>
        )}
      </span>
      <span className="font-mono text-13 text-fg tabular">{bytes(total)}</span>
    </div>
  );
}

export function DownloadBubble() {
  return <ArrowDown size={14} strokeWidth={1.5} className="text-fg-2" />;
}

export function DownloadList() {
  const downloads = useIsland((s) => s.downloads);
  return (
    <div className="flex flex-col gap-1">
      {downloads.map((d) => (
        <div key={d.id} className="flex h-8 items-center gap-3 rounded-[10px] bg-raised px-3">
          <ArrowDown size={14} strokeWidth={1.5} className="shrink-0 text-fg-2" />
          <span className="min-w-0 flex-1 truncate text-13 text-fg">{d.name}</span>
          <span className="shrink-0 font-mono text-12 text-fg-muted tabular">
            {bytes(d.bytes)}
            {d.speed > 0 && ` · ${bytes(d.speed)}/s`}
          </span>
        </div>
      ))}
    </div>
  );
}

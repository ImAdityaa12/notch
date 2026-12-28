// A meeting that begins soon (PLAN.md section 19), as a pill and as the small
// bubble beside another one. The list it is in opens on hover.
import { CalendarClock } from "lucide-react";
import { Roll } from "../island/parts";
import { icon } from "../island/ui";
import { useNow } from "../lib/hooks";
import { soonEvent, useIsland } from "../store/island";
import { startsIn } from "./day";

export function EventCompact() {
  const event = useIsland(soonEvent);
  const now = useNow(1000);
  if (!event) return null;
  return (
    <div className="flex h-full items-center gap-2.5 px-3">
      <CalendarClock {...icon} className="shrink-0 text-fg-2" />
      <span className="min-w-0 flex-1 truncate text-13 text-fg">{event.title}</span>
      <Roll className="text-13 text-fg-2 tabular">{startsIn(event, now)}</Roll>
    </div>
  );
}

/** Only the minutes that are left. */
export function EventBubble() {
  const event = useIsland(soonEvent);
  const now = useNow(1000);
  if (!event) return null;
  const left = Math.ceil((event.startMs - now) / 60_000);
  if (left <= 0) return <CalendarClock {...icon} className="text-fg" />;
  return (
    <span title={`${event.title}, ${startsIn(event, now)}`}>
      <Roll className="text-13 font-medium text-fg tabular">{String(left)}</Roll>
    </span>
  );
}

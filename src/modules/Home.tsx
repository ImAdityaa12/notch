// The panel the island opens on: the player, then quick apps.
import { useState } from "react";
import { useIsland } from "../store/island";
import { AppPicker, QuickApps } from "./Apps";
import { MediaCard } from "./NowPlaying";

export function HomePanel() {
  const mediaOn = useIsland((s) => s.settings.modules.media);
  const [editing, setEditing] = useState(false);
  if (editing) return <AppPicker onDone={() => setEditing(false)} />;
  return (
    <div className="flex flex-col gap-3">
      {mediaOn && <MediaCard />}
      <QuickApps onEdit={() => setEditing(true)} />
    </div>
  );
}

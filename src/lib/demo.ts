// Browser-only preview data, so the design can be checked without the app.
// Open http://localhost:1420/?view=media (or idle, expanded, timer, split,
// volume, charging, caps, alert, system).
import { useIsland, type Media } from "../store/island";

const media: Media = {
  hasSession: true,
  app: "Spotify",
  title: "Harbor Lights",
  artist: "Low Tide Collective",
  album: "Night Ferry",
  playing: true,
  positionMs: 84_000,
  durationMs: 214_000,
  updatedAtMs: Date.now(),
  art: artwork(),
  canPrev: true,
  canNext: true,
  canSeek: true,
};

export function seedDemo() {
  const view = new URLSearchParams(location.search).get("view") ?? "idle";
  const s = useIsland.getState();
  // Stand-in for a desktop wallpaper behind the transparent window.
  document.body.style.background = "linear-gradient(160deg, #5b6b7d, #2c3440)";
  s.set({
    media: view === "idle" ? null : media,
    power: { hasBattery: true, percent: 64, charging: view === "charging", secondsLeft: 11_520, saver: false },
    volume: { level: 0.62, muted: false },
    caps: true,
  });
  if (view === "media") return;
  if (view === "expanded") s.set({ open: true, tab: "media" });
  // Opening while music plays jumps to Now playing, so pause it here.
  if (view === "system") s.set({ open: true, tab: "system", media: { ...media, playing: false } });
  if (view === "timer-panel") {
    s.set({ open: true, tab: "timer", media: { ...media, playing: false } });
    s.timerStart();
  }
  if (view === "timer") {
    s.set({ media: { ...media, playing: false } });
    s.timerStart();
  }
  if (view === "split") s.timerStart();
  if (view === "volume") s.flash("volume", 1e9);
  if (view === "charging") s.flash("charging", 1e9);
  if (view === "caps") s.flash("caps", 1e9);
  if (view === "alert") s.raise("battery-low", 1e9);
}

/** A soft two-tone square standing in for album art. */
function artwork() {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#1f4f63"/><stop offset="1" stop-color="#0c2230"/></linearGradient></defs><rect width="96" height="96" fill="url(#g)"/><circle cx="66" cy="34" r="12" fill="#e9b872"/><rect y="62" width="96" height="34" fill="#0a1a24"/></svg>`;
  return `data:image/svg+xml;base64,${btoa(svg)}`;
}

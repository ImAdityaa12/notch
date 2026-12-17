// Browser-only preview data, so the design can be checked without the app.
// Open http://localhost:1420/?view=media. The views are listed in VIEWS.
import { useIsland, type Clip, type Media, type ShelfItem } from "../store/island";

export const VIEWS = [
  "idle",
  "idle-recording",
  "media",
  "expanded",
  "palette",
  "launch",
  "home-empty",
  "notifications",
  "stats",
  "system",
  "timer-panel",
  "timer",
  "split",
  "shelf",
  "shelf-empty",
  "clipboard",
  "settings",
  "download",
  "volume",
  "brightness",
  "charging",
  "caps",
  "privacy",
  "alert",
  "notification",
  "download-done",
  "device",
] as const;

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

const shelf: ShelfItem[] = [
  { path: "C:\\Users\\me\\Desktop\\Quarterly review.pdf", name: "Quarterly review.pdf", dir: false, size: 2_412_000, ext: "pdf" },
  { path: "C:\\Users\\me\\Pictures\\harbor.jpg", name: "harbor.jpg", dir: false, size: 3_820_000, ext: "jpg" },
  { path: "C:\\Users\\me\\Downloads\\assets.zip", name: "assets.zip", dir: false, size: 48_300_000, ext: "zip" },
  { path: "C:\\Users\\me\\Projects\\notch", name: "notch", dir: true, size: 0, ext: "" },
  { path: "C:\\Users\\me\\Music\\demo take 3.wav", name: "demo take 3.wav", dir: false, size: 21_000_000, ext: "wav" },
];

const now = Date.now();
const clips: Clip[] = [
  { id: 5, kind: "text", text: "https://github.com/heydamir/unslop", thumb: null, width: 0, height: 0, atMs: now - 20_000 },
  { id: 4, kind: "image", text: null, thumb: artwork(), width: 1920, height: 1080, atMs: now - 4 * 60_000 },
  { id: 3, kind: "text", text: "Meet at the ferry terminal at 7:40, gate B", thumb: null, width: 0, height: 0, atMs: now - 18 * 60_000 },
  { id: 2, kind: "text", text: "pnpm app:build", thumb: null, width: 0, height: 0, atMs: now - 2 * 3600_000 },
  { id: 1, kind: "text", text: "Low Tide Collective — Night Ferry", thumb: null, width: 0, height: 0, atMs: now - 26 * 3600_000 },
];

export function seedDemo() {
  const view = new URLSearchParams(location.search).get("view") ?? "idle";
  const s = useIsland.getState();
  // Stand-in for a desktop wallpaper behind the transparent window.
  document.body.style.background = "linear-gradient(160deg, #5b6b7d, #2c3440)";
  const paused = { ...media, playing: false };
  s.set({
    media: view === "idle" || view === "idle-recording" ? null : media,
    power: { hasBattery: true, percent: 64, charging: view === "charging", secondsLeft: 11_520, saver: false },
    volume: { level: 0.62, muted: false },
    brightness: 0.48,
    caps: true,
    shelf: view === "shelf-empty" ? [] : shelf,
    clips,
    devices: [{ id: "bt1", name: "Pixel Buds Pro", battery: 80 }],
    notificationAccess: "allowed",
    apps: [
      { id: "chrome", name: "Google Chrome" },
      { id: "spotify", name: "Spotify" },
      { id: "explorer", name: "File Explorer" },
      { id: "code", name: "Visual Studio Code" },
      { id: "slack", name: "Slack" },
      { id: "terminal", name: "Terminal" },
      { id: "settings", name: "Settings" },
      { id: "calc", name: "Calculator" },
    ],
    running: ["chrome", "code", "explorer"],
    notifications: [
      { id: 3, app: "Slack", title: "Mira Okafor", body: "Pushed the new build, can you check the tray menu?", atMs: now - 60_000, icon: null },
      { id: 2, app: "Google Chrome", title: "Calendar", body: "Design review in 15 minutes", atMs: now - 14 * 60_000, icon: null },
      { id: 1, app: "Settings", title: "Updates are ready", body: "Restart to finish installing.", atMs: now - 3 * 3600_000, icon: null },
    ],
  });

  switch (view) {
    case "idle-recording":
      s.set({ privacy: { mic: ["Zoom"], camera: [] } });
      break;
    case "expanded":
      s.set({ open: true, tab: "home" });
      break;
    case "palette":
      s.set({ palette: true });
      break;
    case "launch":
      s.set({ launch: { id: "spotify", name: "Spotify", switched: false } });
      s.flash("launch", 1e9);
      break;
    case "home-empty":
      s.set({ open: true, tab: "home", media: null });
      break;
    case "stats":
      s.set({
        open: true,
        tab: "stats",
        media: paused,
        stats: {
          cpu: 24, cpuMhz: 3826, cpuTemp: 64, cores: 12,
          ramUsed: 14.2 * 1024 ** 3, ramTotal: 15.2 * 1024 ** 3,
          gpus: [
            { name: "RTX 3050 Laptop GPU", usage: 9, temp: 46, memUsed: 1.1 * 1024 ** 3, memTotal: 3.9 * 1024 ** 3 },
            { name: "Radeon 660M", usage: 18, temp: 51, memUsed: 0.45 * 1024 ** 3, memTotal: 0.47 * 1024 ** 3 },
          ],
          diskActive: 5, disks: [{ name: "C:", used: 403 * 1024 ** 3, total: 476 * 1024 ** 3 }],
          netDown: 107_000, netUp: 4_000,
          top: [
            { name: "Google Chrome", path: null, count: 18, cpu: 5, ram: 1.04 * 1024 ** 3, gpu: 6.7 },
            { name: "Microsoft Edge WebView2", path: null, count: 27, cpu: 2.5, ram: 220 * 1024 ** 2, gpu: 9.1 },
            { name: "Desktop Window Manager", path: null, count: 1, cpu: 1.6, ram: 59 * 1024 ** 2, gpu: 7.9 },
            { name: "Memory Compression", path: null, count: 1, cpu: 1.6, ram: 423 * 1024 ** 2, gpu: 0 },
            { name: "Cursor", path: null, count: 16, cpu: 0.4, ram: 1.01 * 1024 ** 3, gpu: 0 },
          ],
        },
      });
      break;
    case "notifications":
      s.set({ open: true, tab: "notifications", media: paused });
      break;
    case "system":
      s.set({ open: true, tab: "system", media: paused, privacy: { mic: ["Zoom"], camera: ["Zoom"] } });
      break;
    case "timer-panel":
      s.set({ open: true, tab: "timer", media: paused });
      s.timerStart();
      break;
    case "timer":
      s.set({ media: paused });
      s.timerStart();
      break;
    case "split":
      s.timerStart();
      break;
    case "shelf":
    case "shelf-empty":
      s.set({
        open: true,
        tab: "shelf",
        media: paused,
        downloads: [{ id: "d1", name: "night-ferry-stems.zip", bytes: 184_500_000, speed: 6_200_000 }],
      });
      break;
    case "clipboard":
      s.set({ open: true, tab: "clipboard", media: paused });
      break;
    case "settings":
      s.set({ open: true, panel: "settings", media: paused });
      break;
    case "download":
      s.set({
        media: paused,
        downloads: [{ id: "d1", name: "night-ferry-stems.zip", bytes: 184_500_000, speed: 6_200_000 }],
      });
      break;
    case "volume":
    case "brightness":
    case "charging":
    case "caps":
      s.flash(view, 1e9);
      break;
    case "privacy":
      s.set({ privacy: { mic: ["Zoom"], camera: [] } });
      s.flash("privacy", 1e9);
      break;
    case "alert":
      s.raise({ kind: "battery-low" }, 1e9);
      break;
    case "notification":
      s.raise({ kind: "notification", app: "Slack", title: "Mira Okafor", body: "Pushed the new build, can you check the tray menu?", icon: null }, 1e9);
      break;
    case "download-done":
      s.raise({ kind: "download-done", name: "night-ferry-stems.zip", path: "C:\\Users\\me\\Downloads\\night-ferry-stems.zip", bytes: 412_000_000 }, 1e9);
      break;
    case "device":
      s.raise({ kind: "device", deviceId: "bt1", name: "Pixel Buds Pro", connected: true }, 1e9);
      break;
  }
}

/** A soft two-tone square standing in for album art. */
function artwork() {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#1f4f63"/><stop offset="1" stop-color="#0c2230"/></linearGradient></defs><rect width="96" height="96" fill="url(#g)"/><circle cx="66" cy="34" r="12" fill="#e9b872"/><rect y="62" width="96" height="34" fill="#0a1a24"/></svg>`;
  return `data:image/svg+xml;base64,${btoa(svg)}`;
}

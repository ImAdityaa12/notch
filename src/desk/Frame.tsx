// The large window's own frame: the same glass as the island (or the same
// black), with its own buttons in place of Windows' title bar.
import { getCurrentWindow, currentMonitor } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";
import { useEffect, type ReactNode } from "react";
import { create } from "zustand";
import { GlassFill, useGlass } from "../island/Glass";
import { icon } from "../island/ui";
import { inApp } from "../lib/bridge";
import { cn } from "../lib/format";
import { useIsland } from "../store/island";

/** `children` come from outside, so that moving the window, which moves the
 *  glass, draws only what is made of glass again. */
export function Frame({ children }: { children: ReactNode }) {
  const glass = useIsland((s) => s.settings.theme === "glass");
  const { ctx, align, Provider } = useGlass(glass);
  const large = useDeskWindow((s) => s.large);
  useWindowPlace(align);
  // On the page itself: pictures and tips are drawn outside of this frame.
  useEffect(() => {
    document.documentElement.classList.toggle("glass", glass);
  }, [glass]);
  return (
    <Provider value={ctx}>
      <div className={cn("relative h-full overflow-hidden bg-island", !large && "rounded-lg")}>
        <div aria-hidden className="absolute inset-0 rounded-[inherit]">
          <GlassFill on={glass} />
          {/* More text than in the island, so a little darker behind it. */}
          {glass && <span className="absolute inset-0 rounded-[inherit] bg-island/40" />}
        </div>
        {children}
      </div>
    </Provider>
  );
}

const useDeskWindow = create<{ large: boolean }>()(() => ({ large: false }));

/** Where the window is on its monitor, for the glass. */
function useWindowPlace(align: () => void) {
  useEffect(() => {
    if (!inApp) {
      window.addEventListener("resize", align);
      return () => window.removeEventListener("resize", align);
    }
    const win = getCurrentWindow();
    let live = true;
    let asked = false;
    const look = () => {
      if (asked) return;
      asked = true;
      requestAnimationFrame(async () => {
        asked = false;
        const [at, monitor, large] = await Promise.all([win.innerPosition(), currentMonitor(), win.isMaximized()]).catch(() => []);
        if (!live || !at || !monitor) return;
        const s = monitor.scaleFactor;
        useDeskWindow.setState({ large: !!large });
        useIsland.setState({
          screenFrame: { x: (at.x - monitor.position.x) / s, y: (at.y - monitor.position.y) / s, w: monitor.size.width / s, h: monitor.size.height / s },
        });
        align();
      });
    };
    look();
    const off = Promise.all([win.onMoved(look), win.onResized(look), win.onScaleChanged(look)]);
    return () => {
      live = false;
      void off.then((all) => all.forEach((f) => f()));
    };
  }, [align]);
}

/** Minimize, maximize and close. */
export function WindowButtons() {
  const large = useDeskWindow((s) => s.large);
  const act = (what: "minimize" | "toggleMaximize" | "close") => () => {
    if (inApp) void getCurrentWindow()[what]().catch(() => {});
  };
  const look = "grid size-8 place-items-center rounded-full text-fg-2 transition-[background-color,color,scale] duration-150 ease-out hover:bg-raised-2 hover:text-fg active:scale-[0.94]";
  return (
    <div className="flex shrink-0 gap-0.5">
      <button type="button" aria-label="Minimize the window" title="Minimize" onClick={act("minimize")} className={look}>
        <Minus {...icon} />
      </button>
      <button type="button" aria-label={large ? "Restore the window" : "Maximize the window"} title={large ? "Restore" : "Maximize"} onClick={act("toggleMaximize")} className={look}>
        {large ? <Copy size={13} strokeWidth={1.5} className="-scale-x-100" /> : <Square size={13} strokeWidth={1.5} />}
      </button>
      <button type="button" aria-label="Close the window" title="Close" onClick={act("close")} className={cn(look, "hover:bg-danger hover:text-white")}>
        <X {...icon} />
      </button>
    </div>
  );
}

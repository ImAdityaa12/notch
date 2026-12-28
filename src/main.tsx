import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import "./styles/tokens.css";

import { StrictMode, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { Island } from "./island/Island";
import { Desk } from "./desk/Desk";
import { connect, inApp, isDesk } from "./lib/bridge";
import { seedDemo } from "./lib/demo";
import { useTimerEngine } from "./modules/Timer";
import { useIsland } from "./store/island";

// Dev builds expose the store for inspection from DevTools.
if (import.meta.env.DEV) Object.assign(window, { island: useIsland });

function App() {
  useTimerEngine();
  useEffect(() => {
    if (inApp) connect();
    else seedDemo();
    const block = (e: Event) => e.preventDefault();
    document.addEventListener("contextmenu", block);
    return () => document.removeEventListener("contextmenu", block);
  }, []);
  return <Island />;
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {isDesk ? <Desk /> : <App />}
  </StrictMode>,
);

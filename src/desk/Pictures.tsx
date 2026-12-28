// The photos that came with a mail, as small previews. A click shows one large;
// saving is in the list of files below.
import { X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { enter, morph } from "../island/motion";
import { Button, IconButton, icon } from "../island/ui";
import { loadPictures, saveFile, type MailFile } from "./store";

const LARGEST = 10 * 1024 * 1024;

export const isPicture = (f: MailFile) => /\.(png|jpe?g|gif|webp|bmp|avif)$/i.test(f.name) && f.size <= LARGEST;

export function Pictures({ account, id, files }: { account: string; id: string; files: MailFile[] }) {
  const [found, setFound] = useState<Record<string, string>>({});
  const [large, setLarge] = useState<MailFile | null>(null);
  const parts = files.map((f) => f.part).join(" ");
  useEffect(() => {
    let live = true;
    void loadPictures(account, id, parts.split(" ")).then((all) => live && setFound(all));
    return () => {
      live = false;
    };
  }, [account, id, parts]);
  const shown = files.filter((f) => found[f.part]);
  if (shown.length === 0) return null;
  return (
    <>
      <ul aria-label="Pictures" className="m-0 mt-4 flex list-none flex-wrap gap-2 p-0">
        {shown.map((f, i) => (
          <motion.li key={f.part} {...enter(i, { y: 8 })}>
            <button type="button" title={f.name} onClick={() => setLarge(f)} className="block overflow-hidden rounded-xl bg-raised-2 transition-opacity duration-150 ease-out hover:opacity-85">
              <img src={found[f.part]} alt={f.name} draggable={false} className="block h-32 max-w-[260px] min-w-20 object-cover" />
            </button>
          </motion.li>
        ))}
      </ul>
      {createPortal(
        <AnimatePresence>{large && <Large key="large" src={found[large.part]} file={large} onSave={() => void saveFile(account, id, large)} onClose={() => setLarge(null)} />}</AnimatePresence>,
        document.body,
      )}
    </>
  );
}

function Large({ src, file, onSave, onClose }: { src: string; file: MailFile; onSave: () => void; onClose: () => void }) {
  useEffect(() => {
    // Before the window's own Escape, which would leave the mail.
    const press = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      onClose();
    };
    window.addEventListener("keydown", press, true);
    return () => window.removeEventListener("keydown", press, true);
  }, [onClose]);
  return (
    <motion.div
      role="dialog"
      aria-modal
      aria-label={file.name}
      onClick={onClose}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0, transition: { duration: 0.14 } }}
      transition={{ duration: 0.18 }}
      className="fixed inset-0 z-50 flex flex-col rounded-lg bg-island/90 p-4"
    >
      <div className="flex h-10 shrink-0 items-center gap-2" onClick={(e) => e.stopPropagation()}>
        <span className="min-w-0 flex-1 truncate text-14 text-fg">{file.name}</span>
        <Button onClick={onSave}>Save</Button>
        <IconButton label="Close (Esc)" autoFocus onClick={onClose}>
          <X {...icon} />
        </IconButton>
      </div>
      <div className="grid min-h-0 flex-1 place-items-center">
        <motion.img
          src={src}
          alt={file.name}
          draggable={false}
          initial={{ scale: 0.9 }}
          animate={{ scale: 1 }}
          exit={{ scale: 0.95 }}
          transition={morph}
          className="max-h-full max-w-full rounded-xl object-contain"
          onClick={(e) => e.stopPropagation()}
        />
      </div>
    </motion.div>
  );
}

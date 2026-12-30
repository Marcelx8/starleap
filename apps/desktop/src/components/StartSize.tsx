import { useState } from "react";
import { ChevronRight } from "lucide-react";
import type { Start } from "../api";
import { biggest, partName, size } from "../start";

/** What this conversation began with, by part. Folded until someone asks. */
export function StartSize({ start, onChoose }: { start: Pick<Start, "tokens" | "parts">; onChoose: () => void }) {
  const [open, setOpen] = useState(false);
  const { shown, others, tokens } = biggest(start.parts);
  return (
    <div className="mt-2">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex items-center gap-1 -ml-1 text-[12.5px] hover:underline">
        <ChevronRight className={`size-3.5 text-muted transition-transform ${open ? "rotate-90" : ""}`} />
        Started at {size(start.tokens)}
      </button>
      {open && (
        <div className="mt-1 pl-[18px] text-[12.5px]">
          <ul className="space-y-0.5">
            {shown.map((p) => (
              <li key={p.kind + (p.name ?? "")} className="flex gap-2">
                <span className="truncate flex-1">{partName(p)}</span>
                <span className="text-muted tabular-nums">{size(p.tokens)}</span>
              </li>
            ))}
            {others > 0 && (
              <li className="flex gap-2 text-muted">
                <span className="flex-1">{others} smaller ones</span>
                <span className="tabular-nums">{size(tokens)}</span>
              </li>
            )}
          </ul>
          <p className="text-muted mt-1.5">Every step sends this again, mostly from the cache. The parts are Claude Code's own estimate.</p>
          <button type="button" className="mt-1 text-accent hover:underline" onClick={onChoose}>
            Choose what new chats load
          </button>
        </div>
      )}
    </div>
  );
}

import { useState } from "react";
import { useApp } from "../state";
import type { Make } from "./makes";
import { startMake } from "./start";
import { MakeRow } from "./Shelf";
import { useComfy } from "./comfy";

/** What an empty chat offers to make. It starts right here. */
export function MakeHere({ taskId }: { taskId: string }) {
  const comfy = useComfy();
  const local = useApp((s) => s.tasks[taskId]?.agent === "local");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const make = async (m: Make) => {
    setBusy(m.id);
    setError(null);
    try {
      await startMake(m, taskId);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };
  return (
    <>
      <MakeRow busy={busy} comfy={comfy} local={local} onMake={(m) => void make(m)} />
      {error && <p className="text-err-ink text-[13px] mt-3">{error}</p>}
    </>
  );
}

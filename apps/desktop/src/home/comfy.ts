import { useEffect, useState } from "react";
import { api } from "../api";
import { useApp } from "../state";

/** Whether ComfyUI has a place on this computer. Asked once the screen stands. */
export function useComfy(): boolean | null {
  const folder = useApp((s) => s.settings?.comfyFolder);
  const [on, setOn] = useState<boolean | null>(folder ? true : null);
  useEffect(() => {
    if (folder) return setOn(true);
    let gone = false;
    void api.comfyStatus().then((i) => !gone && setOn(i.running || !!i.home), () => !gone && setOn(false));
    return () => void (gone = true);
  }, [folder]);
  return on;
}

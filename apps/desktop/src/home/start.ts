// Starting something new from the home screen or an empty chat.
import { api, type Task } from "../api";
import { addToBox, putInBox } from "../box";
import { getDraft } from "../drafts";
import { homeOf } from "../methods";
import { getState, openBuild, selectTask } from "../state";
import { changeAt, isStarter, isUsed, type Make } from "./makes";

const BASE = "agentrs.things";
/** The folder new things go in, when it isn't Documents. */
export const thingsBase = () => localStorage.getItem(BASE);
export const setThingsBase = (dir: string | null) => (dir ? localStorage.setItem(BASE, dir) : localStorage.removeItem(BASE));

/** Sessions run inside WSL can't be put in a Windows folder: those go where you last worked. */
function lastWsl(): string | null {
  const st = getState();
  const t = Object.values(st.tasks)
    .filter((t) => !t.archived && t.role !== "main" && t.backend.kind === "wsl")
    .sort((a, b) => b.updatedAt - a.updatedAt)[0];
  return t ? homeOf(t, st.runs) : null;
}

/** A session in the folder for this sort of thing. One you never used is used again, so they don't pile up. */
async function sessionFor(m: Make): Promise<Task | null> {
  const { settings, tasks } = getState();
  if (!settings) return null;
  const backend = settings.defaultBackend;
  const cwd = backend.kind === "wsl" ? lastWsl() : await api.thingsFolder(thingsBase(), m.folder);
  if (!cwd) return null;
  const agent = settings.localOnly ? "local" : "claude";
  const free = Object.values(tasks).find((t) => {
    const typed = getDraft(t.id).trim();
    return !t.archived && !isUsed(t) && t.role !== "main" && t.mode === "chat" && t.agent === agent && t.cwd === cwd && (!typed || isStarter(typed));
  });
  return (
    free ??
    api.createTask({
      name: "",
      cwd,
      agent,
      mode: "chat",
      backend,
      model: settings.agents[agent]?.defaultModel ?? null,
      level: settings.defaultLevel,
    })
  );
}

/** Once the message box stands: the keyboard in it, on the part of the sentence to change. */
function pickOut(text: string, [from, to]: [number, number]) {
  setTimeout(() => {
    const box = document.querySelector<HTMLTextAreaElement>("textarea[data-message-box]");
    const at = box ? box.value.lastIndexOf(text) : -1;
    if (!box || at < 0) return;
    box.focus();
    box.setSelectionRange(at + from, at + to);
  }, 60);
}

/**
 * Starts it, in this session or in one of its own. Gives false when there was
 * no folder to put it in, so the New session window is the place to go.
 */
export async function startMake(m: Make, here: string | null): Promise<boolean> {
  const s = m.start;
  if (s.do === "folder") return false;
  if (s.do === "recipe") {
    const [{ newFlow, pickPicture }, { RECIPES }] = await Promise.all([import("../comfy/make"), import("../comfy/recipes")]);
    // Asked for first: closing that window leaves no empty session behind.
    const picture = RECIPES.find((r) => r.id === s.id)?.picture ? await pickPicture() : undefined;
    if (picture === null) return true;
    const id = here ?? (await sessionFor(m))?.id;
    if (!id) return false;
    if (!here) await selectTask(id);
    await newFlow(id, s.id, picture ? { picture } : undefined);
    return true;
  }
  const id = here ?? (await sessionFor(m))?.id;
  if (!id) return false;
  if (!here) await selectTask(id);
  if (s.do === "build") openBuild({ taskId: id, pick: s.pick });
  else {
    const typed = getDraft(id).trim();
    if (typed && !isStarter(typed)) addToBox(id, s.text);
    else putInBox(id, s.text);
    pickOut(s.text, changeAt(m)!);
  }
  return true;
}

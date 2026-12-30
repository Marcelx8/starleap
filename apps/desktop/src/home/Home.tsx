// The first screen. It has no modes and asks nothing: what you did before comes
// first when there is any, and what you can make is always on it.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { ArrowUp, CornerDownLeft, FolderOpen } from "lucide-react";
import { AGENTS, api, type Creation, type Task } from "../api";
import { AGENT_INFO, statusLine } from "../agents";
import { AgentMark } from "../components/AgentMark";
import { Still } from "../components/studio/FileItem";
import { Button, Lamp } from "../components/ui";
import { ago, folderName, shortPath } from "../format";
import { homeOf } from "../methods";
import { APP } from "../name";
import { getState, openFile, requestSignIn, selectTask, useApp, useNow } from "../state";
import { BUSY, sessionLine } from "../status";
import { scVar } from "../session";
import { carryOn, madeLast, plainName, type Make } from "./makes";
import { useComfy } from "./comfy";
import { setThingsBase, startMake, thingsBase } from "./start";
import { Shelf } from "./Shelf";

interface Props {
  onNew: () => void;
  onAgents: () => void;
  onError: (e: string) => void;
}

export function Home({ onNew, onAgents, onError }: Props) {
  const tasks = useApp((s) => s.tasks);
  const live = useApp((s) => s.live);
  const [last] = useState(() => localStorage.getItem("agentrs.selected"));
  const before = useMemo(() => carryOn(Object.values(tasks), live, last), [tasks, live, last]);
  const [busy, setBusy] = useState<string | null>(null);
  const comfy = useComfy();
  const local = useApp((s) => !!s.settings?.localOnly);
  const back = before.length > 0;

  const make = useCallback(
    async (m: Make) => {
      setBusy(m.id);
      try {
        if (!(await startMake(m, null))) onNew();
      } catch (e) {
        onError(String(e));
      } finally {
        setBusy(null);
      }
    },
    [onNew, onError],
  );
  return (
    <main className="@container/home flex-1 min-w-0 overflow-y-auto" data-home={back ? "back" : "new"}>
      <div className={`mx-auto max-w-[1080px] px-7 pb-8 ${back ? "pt-7" : "pt-9"}`}>
        {back && (
          <>
            <h1 className="text-[22px] font-semibold tracking-tight mb-3">Carry on</h1>
            <CarryOn sessions={before} />
            <LastMade />
          </>
        )}
        {back ? (
          <h2 className="text-[18px] font-semibold tracking-tight mb-3">Make something new</h2>
        ) : (
          <>
            <h1 className="text-[28px] font-semibold tracking-tight leading-tight">What do you want to make?</h1>
            <p className="text-muted mt-1.5 mb-5 max-w-[62ch]">
              Pick one and say what it should be. You see it here while it's made, and change it by asking.
            </p>
          </>
        )}
        <AgentTrouble onAgents={onAgents} />
        <Shelf low={back} comfy={comfy} local={local} busy={busy} onMake={make} onError={(e) => onError(String(e))} />
        <Place onError={onError} />
        <Say onError={onError} />
        {!back && <Agents onAgents={onAgents} />}
      </div>
    </main>
  );
}

// ---- Carry on ----

const nameOf = (t: Task) => (t.role === "main" ? "Main session" : t.name);
const plainWords = (t: Task) => (t.lastResult ?? "").replace(/<\/?[a-z][\w-]*[^>]*>/gi, " ").replace(/[*_`#>|]+/g, " ").replace(/\s+/g, " ").trim();

function CarryOn({ sessions }: { sessions: Task[] }) {
  const [first, ...rest] = sessions;
  return (
    <div className="grid gap-2.5 @min-[700px]/home:grid-cols-[1.55fr_1fr] mb-7">
      <Lead t={first} />
      {rest.length > 0 && (
        <div className="grid gap-2.5 auto-rows-fr">
          {rest.map((t) => (
            <Lesser key={t.id} t={t} />
          ))}
        </div>
      )}
    </div>
  );
}

function useLine(t: Task) {
  const l = useApp((s) => s.live[t.id]);
  const state = l?.state ?? "idle";
  const now = useNow(BUSY.includes(state));
  const line = BUSY.includes(state) || state === "error" || l?.authError ? sessionLine(t, l, now) : `Last here ${ago(t.updatedAt)}`;
  return { state, line, tone: state === "waiting" ? "text-wait-ink" : state === "error" ? "text-err-ink" : "text-muted" };
}

function Lead({ t }: { t: Task }) {
  const { state, line, tone } = useLine(t);
  const runs = useApp((s) => s.runs);
  const said = plainWords(t);
  const box = useRef<HTMLButtonElement>(null);
  // Enter is all it takes to be back at work.
  useEffect(() => {
    if (!document.activeElement || document.activeElement === document.body) box.current?.focus({ preventScroll: true });
  }, []);
  return (
    <button
      ref={box}
      type="button"
      data-carry={t.id}
      onClick={() => void selectTask(t.id)}
      style={scVar(t)}
      className="bubble rounded-xl px-5 py-4 text-left flex flex-col transition-colors hover:!border-[var(--sc)] focus-visible:outline-offset-0"
    >
      <span className="flex items-center gap-2.5 w-full">
        <span className="relative shrink-0">
          <AgentMark agent={t.agent} size={26} />
          <span className="absolute -right-1 -bottom-1 rounded-full ring-2 ring-panel leading-none">
            <Lamp state={state} />
          </span>
        </span>
        <span className="text-[17px] font-semibold tracking-tight truncate flex-1">{nameOf(t)}</span>
        <span className="flex items-center gap-1.5 text-[13px] font-medium text-accent-ink shrink-0">
          Open
          <CornerDownLeft className="size-3.5" aria-hidden />
        </span>
      </span>
      {said && <span className="line-clamp-3 mt-2.5 max-w-[70ch] leading-relaxed">{said}</span>}
      <span className={`mt-auto pt-2.5 text-[12.5px] ${tone}`}>
        {t.role === "main" ? line : `${line}, in ${folderName(homeOf(t, runs))}`}
      </span>
    </button>
  );
}

function Lesser({ t }: { t: Task }) {
  const { state, line, tone } = useLine(t);
  return (
    <button
      type="button"
      data-carry={t.id}
      onClick={() => void selectTask(t.id)}
      style={scVar(t)}
      className="rounded-xl border border-line bg-panel px-4 py-3 text-left min-w-0 flex items-start gap-2.5 transition-colors hover:border-[var(--sc)]"
    >
      <span className="relative shrink-0 mt-0.5">
        <AgentMark agent={t.agent} size={22} />
        <span className="absolute -right-1 -bottom-1 rounded-full ring-2 ring-panel leading-none">
          <Lamp state={state} />
        </span>
      </span>
      <span className="min-w-0 flex-1">
        <span className="block font-medium truncate">{nameOf(t)}</span>
        <span className="block text-[12.5px] text-muted truncate">{plainWords(t) || shortPath(t.cwd)}</span>
        <span className={`block text-[12px] truncate ${tone}`}>{line}</span>
      </span>
    </button>
  );
}

/** The newest things sessions made, as they look. Read after the screen stands, so it never holds it up. */
function LastMade() {
  const [files, setFiles] = useState<Creation[]>([]);
  useEffect(() => {
    let gone = false;
    const look = async () => {
      const { tasks } = getState();
      const open = Object.values(tasks).filter((t) => !t.archived);
      // The main session's list has every session's files in it.
      const main = open.find((t) => t.role === "main");
      const ask = main ? [main] : open.sort((a, b) => b.updatedAt - a.updatedAt).slice(0, 4);
      const [base, ...lists] = await Promise.all([thingsBase() ?? api.thingsHome().catch(() => ""), ...ask.map((t) => api.studioList(t.id).catch(() => []))]);
      if (!gone) setFiles(madeLast(lists.flat(), tasks, base));
    };
    const wait = setTimeout(() => void look().catch(() => {}), 150);
    return () => {
      gone = true;
      clearTimeout(wait);
    };
  }, []);
  if (!files.length) return null;
  return (
    <section aria-label="Made last" className="mb-7 -mt-2">
      <ul className="grid grid-cols-3 @min-[560px]/home:grid-cols-6 gap-2">
        {files.map((c) => (
          <li key={`${c.taskId}\n${c.path}`} className="min-w-0">
            <button
              type="button"
              title={c.path}
              onClick={() => {
                void selectTask(c.taskId!);
                openFile({ taskId: c.taskId!, path: c.path, name: c.name }, { taskId: c.taskId! });
              }}
              className="group block w-full text-left"
            >
              <Still c={c} cover={c.kind !== "beat"} className="w-full aspect-[4/3] rounded-lg transition-colors group-hover:border-accent" />
              <span className="block mt-1 text-[12px] text-muted truncate group-hover:text-text">{plainName(c.name)}</span>
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

// ---- Under the shelf ----

/** Where new things go, and another place for them. */
function Place({ onError }: { onError: (e: string) => void }) {
  const wsl = useApp((s) => s.settings?.defaultBackend.kind === "wsl");
  const [dir, setDir] = useState(thingsBase);
  const [home, setHome] = useState("");
  useEffect(() => void api.thingsHome().then(setHome, () => {}), []);
  if (wsl || !(dir ?? home)) return <div className="h-6" />;
  const pick = async () => {
    try {
      const at = await open({ directory: true, multiple: false, defaultPath: dir ?? undefined, title: "Where new things go" });
      if (typeof at !== "string") return;
      setThingsBase(at);
      setDir(at);
    } catch (e) {
      onError(String(e));
    }
  };
  return (
    <p className="flex items-center gap-1.5 text-[12.5px] text-muted mt-2.5 mb-6 px-1 min-w-0">
      <FolderOpen className="size-3.5 shrink-0" aria-hidden />
      <span className="truncate" title={dir ?? home}>
        New things are kept in {shortPath(dir ?? home)}
      </span>
      <button type="button" onClick={() => void pick()} className="shrink-0 underline decoration-line underline-offset-3 hover:text-text">
        Change
      </button>
      {dir && dir !== home && (
        <button type="button" onClick={() => (setThingsBase(null), setDir(null))} className="shrink-0 underline decoration-line underline-offset-3 hover:text-text">
          Use Documents
        </button>
      )}
    </p>
  );
}

/** For anything that isn't on the shelf: plain words to the main session. */
function Say({ onError }: { onError: (e: string) => void }) {
  const [text, setText] = useState(() => sessionStorage.getItem("agentrs.home.say") ?? "");
  const [sending, setSending] = useState(false);
  const write = (t: string) => {
    setText(t);
    sessionStorage.setItem("agentrs.home.say", t);
  };
  const send = async () => {
    const words = text.trim();
    if (!words || sending) return;
    setSending(true);
    try {
      const { id } = await api.openMainSession();
      await api.send(id, words);
      sessionStorage.removeItem("agentrs.home.say");
      await selectTask(id);
    } catch (e) {
      onError(String(e));
      setSending(false);
    }
  };
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        void send();
      }}
    >
      <label htmlFor="home-say" className="block font-medium mb-1.5">
        Something else?
      </label>
      <div className="flex items-end gap-2 rounded-xl border border-line bg-panel pl-3.5 pr-2 py-2 focus-within:border-accent">
        <textarea
          id="home-say"
          rows={1}
          value={text}
          onChange={(e) => write(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
            e.preventDefault();
            void send();
          }}
          placeholder="Say it in your own words. The main session works out where to start."
          className="flex-1 min-w-0 resize-none bg-transparent py-1 !outline-none placeholder:text-muted [field-sizing:content] max-h-40"
        />
        <Button type="submit" tone="primary" small disabled={!text.trim() || sending}>
          <ArrowUp />
          {sending ? "Sending" : "Send"}
        </Button>
      </div>
    </form>
  );
}

/** One line, only when the agent new things start with can't. */
function AgentTrouble({ onAgents }: { onAgents: () => void }) {
  const agent = useApp((s) => (s.settings?.localOnly ? "local" : "claude"));
  const st = useApp((s) => s.agents[agent]);
  if (!st || st.state === "signed_in" || st.state === "unknown") return null;
  const missing = st.state === "missing";
  return (
    <p className="flex items-center gap-3 rounded-lg border border-wait/50 bg-wait-wash px-3.5 py-2 mb-3 text-[13px]">
      <span className="flex-1">
        {agent === "local"
          ? "Your local model isn't running, so nothing can be made yet."
          : missing
            ? `${AGENT_INFO[agent].label} isn't installed yet. ${APP} does its work through it.`
            : `Sign in to ${AGENT_INFO[agent].label} first. ${APP} does its work through it.`}
      </span>
      <Button small onClick={() => (agent !== "local" && !missing ? requestSignIn(agent) : onAgents())}>
        {agent === "local" ? "Open Agents" : missing ? "How to install it" : "Sign in"}
      </Button>
    </p>
  );
}

function Agents({ onAgents }: { onAgents: () => void }) {
  const statuses = useApp((s) => s.agents);
  const checking = useApp((s) => s.checkingAgents);
  return (
    <button type="button" onClick={onAgents} aria-label="Agents and sign-in" className="mt-6 flex flex-wrap items-center gap-x-5 gap-y-2 text-[12.5px] text-muted hover:text-text">
      {AGENTS.map((a) => (
        <span key={a} className="flex items-center gap-1.5">
          <AgentMark agent={a} size={18} off={statuses[a]?.state !== "signed_in"} />
          {AGENT_INFO[a].label}: {statusLine(statuses[a], checking).replace(/^./, (c) => c.toLowerCase())}
        </span>
      ))}
    </button>
  );
}

import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ArrowDown, ArrowUp, ChevronDown, Monitor, Square, WifiOff } from "lucide-react";
import { APP } from "../name";
import mark from "../mark.webp";
import { paletteOf } from "../themes";
import { AskSheet } from "./AskSheet";
import { Connect } from "./Connect";
import { codeIn, joined, link, NoLink, pause, sending, stillSending, type Line, type Link, type Lost, type News, type Sent, type Session } from "./link";
import { Said } from "./parts";

const KEY = "phone.key";
const LOOK = "phone.look";
const read = (k: string) => {
  try {
    return localStorage.getItem(k) ?? "";
  } catch {
    return "";
  }
};
const keep = (k: string, v: string) => {
  try {
    if (v) localStorage.setItem(k, v);
    else localStorage.removeItem(k);
  } catch {
    // A private window: it works until it's closed.
  }
};

/** Wear the app's own theme. Known from last time before any news comes. */
function useLook(news: News | null) {
  const look = news ? `${news.app.theme}/${news.app.palette}` : read(LOOK) || "system/";
  useLayoutEffect(() => {
    if (news) keep(LOOK, look);
    const [theme, palette] = look.split("/");
    const light = matchMedia("(prefers-color-scheme: light)");
    const wear = () => {
      const root = document.documentElement;
      root.dataset.theme = theme === "light" || theme === "dark" ? theme : light.matches ? "light" : "dark";
      root.dataset.palette = paletteOf(palette).value;
      const bar = getComputedStyle(root).getPropertyValue("--c-panel").trim();
      document.querySelector('meta[name="theme-color"]')?.setAttribute("content", bar);
    };
    wear();
    light.addEventListener("change", wear);
    return () => light.removeEventListener("change", wear);
  }, [look, news]);
}

export function Phone() {
  const [key, setKey] = useState(() => read(KEY));
  const [was, setWas] = useState(false);
  const [news, setNews] = useState<News | null>(null);
  useLook(news);

  const connected = (k: string) => {
    keep(KEY, k);
    setKey(k);
    setWas(false);
  };
  const dropped = useCallback(() => {
    keep(KEY, "");
    setKey("");
    setNews(null);
    setWas(true);
  }, []);

  // A phone that's connected already and scans a new code gets the new key.
  if (!key || codeIn(location.hash)) return <Connect onKey={connected} was={was} />;
  return <Chat token={key} news={news} setNews={setNews} onDropped={dropped} />;
}

/** Ask for news, and ask again as soon as some came. */
function useNews(api: Link, setNews: (f: (old: News | null) => News) => void, onDropped: () => void) {
  const [lost, setLost] = useState<Lost | null>(null);
  const again = useRef(() => {});
  useEffect(() => {
    let over = false;
    let stop = new AbortController();
    let timer = 0;
    let wake = () => {};
    let [v, l] = [0, 0];
    const run = async () => {
      let tries = 0;
      while (!over) {
        stop = new AbortController();
        // A phone that slept can hold a dead connection for minutes.
        timer = window.setTimeout(() => stop.abort(), 40_000);
        try {
          const n = await api.now(v, l, stop.signal);
          if (over) return;
          [v, l] = [n.v, n.l];
          tries = 0;
          setLost(null);
          setNews((old) => joined(old, n));
        } catch (e) {
          if (over) return;
          if (e instanceof NoLink) {
            if (e.why === "stranger") return onDropped();
            tries += 1;
            if (tries > 1) setLost(e.why);
            await new Promise<void>((r) => {
              wake = r;
              window.setTimeout(r, pause(tries));
            });
          }
        } finally {
          clearTimeout(timer);
        }
      }
    };
    again.current = () => {
      v = 0;
      stop.abort();
      wake();
    };
    const seen = () => document.visibilityState === "visible" && again.current();
    document.addEventListener("visibilitychange", seen);
    window.addEventListener("online", again.current);
    run();
    return () => {
      over = true;
      stop.abort();
      wake();
      document.removeEventListener("visibilitychange", seen);
      window.removeEventListener("online", again.current);
    };
  }, [api, setNews, onDropped]);
  return { lost, again };
}

function Chat({ token, news, setNews, onDropped }: { token: string; news: News | null; setNews: React.Dispatch<React.SetStateAction<News | null>>; onDropped: () => void }) {
  const api = useMemo(() => link(token), [token]);
  const put = useCallback((f: (old: News | null) => News) => setNews(f), [setNews]);
  const { lost, again } = useNews(api, put, onDropped);
  const [sent, setSent] = useState<Sent[]>([]);
  const log = news?.log ?? NONE;
  useEffect(() => setSent((s) => stillSending(s, log)), [log]);

  const send = async (text: string, id: string = crypto.randomUUID()) => {
    setSent((s) => sending(s, log, id, text));
    try {
      await api.send(id, text);
      // It's in the conversation by now, even one too long to count in.
      setTimeout(() => setSent((s) => s.filter((x) => x.id !== id)), 4000);
    } catch (e) {
      if (e instanceof NoLink && e.why === "stranger") return onDropped();
      const failed = e instanceof NoLink ? "It didn't reach the computer." : (e as Error).message;
      setSent((s) => s.map((x) => (x.id === id ? { ...x, failed } : x)));
    }
  };

  // Follow the end of the conversation, unless the user scrolled up to read.
  const end = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const [follow, setFollow] = useState(true);
  const toEnd = (smooth = true) => {
    setFollow(true);
    list.current?.scrollTo({ top: list.current.scrollHeight, behavior: smooth ? "smooth" : "auto" });
  };
  // What you just sent is always in view, also with a card waiting under it.
  useLayoutEffect(() => {
    if (sent.length) toEnd(false);
  }, [sent.length]);
  const asks = news?.asks ?? [];
  useLayoutEffect(() => {
    if (follow && !asks.length) list.current?.scrollTo({ top: list.current.scrollHeight });
  }, [news, sent, follow, asks.length]);
  // An ask comes into view from its top, so it's read before it's answered.
  const first = asks[0] && `${asks[0].task} ${asks[0].request}`;
  const top = useRef<HTMLDivElement>(null);
  const toAsk = () => top.current?.scrollIntoView({ behavior: "smooth", block: "start" });
  useEffect(() => {
    if (first && follow) toAsk();
  }, [first]);

  const main = news?.main;
  // The step that waits is on its card. "Running" it here too wouldn't be true.
  const last = log[log.length - 1];
  const shown = last?.k === "did" && last.n === 1 && asks.some((a) => a.task === main?.id) ? log.slice(0, -1) : log;
  const busy = main?.state === "running" || main?.state === "waiting" || main?.state === "starting";
  return (
    <div className="h-full flex flex-col">
      <Top news={news} lost={lost} api={api} />
      <div
        ref={list}
        className="flex-1 overflow-y-auto overscroll-contain"
        onScroll={(e) => {
          const l = e.currentTarget;
          setFollow(l.scrollHeight - l.scrollTop - l.clientHeight < 90);
        }}
      >
        <div className="px-4 py-5 space-y-4 max-w-2xl mx-auto">
          {!news && !lost && <p className="text-muted text-center py-16">Reaching {APP}</p>}
          {news && !main && <p className="text-muted text-center py-16">Open the main session on the computer once, then you can talk to it here.</p>}
          {main && !sent.length && !log.some((l) => l.k === "you" || l.k === "it") && (
            <p className="text-muted text-center py-16">Say what you want done. {APP} works on your computer, and what needs your yes shows up here.</p>
          )}
          {shown.map((l, i) => (
            <Row key={`${l.ts}-${i}`} line={l} />
          ))}
          {news?.writing && <Bubble text={news.writing} />}
          {sent.map((s) => (
            <div key={s.id} className="flex flex-col items-end gap-1.5">
              <Mine text={s.text} dim={!s.failed} />
              {s.failed && (
                <p className="text-[13.5px] text-err-ink text-right">
                  {s.failed}{" "}
                  <button type="button" className="underline p-1" onClick={() => send(s.text, s.id)}>
                    Send again
                  </button>
                  <button type="button" className="underline p-1" onClick={() => setSent((x) => x.filter((y) => y.id !== s.id))}>
                    Remove
                  </button>
                </p>
              )}
            </div>
          ))}
          {main?.error && <p className="rounded-xl bg-err-wash text-err-ink px-3.5 py-2.5 break-words">{main.error}</p>}
          <div ref={top} className="space-y-4 scroll-mt-3 empty:hidden">
            {asks.map((c) => (
              <AskSheet key={`${c.task} ${c.request}`} card={c} link={api} mainId={main?.id} onDone={() => again.current()} />
            ))}
          </div>
          {!!news?.here.length && (
            <div className="flex gap-2.5 rounded-xl border border-line px-3.5 py-3 text-muted">
              <Monitor className="size-[18px] shrink-0 mt-0.5" />
              <p>Waits for you on the computer: {news.here.join(", ")}</p>
            </div>
          )}
          <div ref={end} />
        </div>
      </div>
      <div className="relative">
        {!follow && (
          <button
            type="button"
            onClick={asks.length ? toAsk : () => toEnd()}
            className={`absolute -top-14 left-1/2 -translate-x-1/2 inline-flex items-center gap-2 h-10 rounded-full border px-4 text-[14px] font-medium shadow-lg whitespace-nowrap ${
              asks.length ? "bg-wait border-wait text-[#1a1f2b]" : "bg-raised border-line"
            }`}
          >
            <ArrowDown className="size-4" />
            {asks.length ? `${asks.length} ${asks.length === 1 ? "waits" : "wait"} for your yes` : "Newest"}
          </button>
        )}
        <Write
          ready={!!main && !lost}
          busy={busy}
          strict={news?.strict}
          onSend={(t) => void send(t)}
          onStop={() => api.stop().catch(() => {})}
        />
      </div>
    </div>
  );
}

const NONE: Line[] = [];

function Top({ news, lost, api }: { news: News | null; lost: Lost | null; api: Link }) {
  const [open, setOpen] = useState(false);
  const main = news?.main;
  const others = news?.others ?? [];
  const waits = others.filter((o) => o.state === "waiting").length;
  const busy = others.filter((o) => o.state === "running" || o.state === "starting").length;
  return (
    <header className="safe-top bg-panel border-b border-line">
      <div className="flex items-center gap-3 px-4 h-15">
        <img src={mark} alt="" className="size-8 rounded-lg shrink-0" />
        <div className="min-w-0 flex-1">
          <p className="font-semibold leading-tight">{APP}</p>
          <p className="flex items-center gap-2 text-[13.5px] text-muted leading-snug" aria-live="polite">
            <span className="lamp" data-state={lost ? "idle" : main?.state} />
            <span className="truncate">{lost ? "Not connected" : main === null ? "Main session isn't open" : stateWords(main)}</span>
          </p>
        </div>
        {others.length > 0 && (
          <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="inline-flex items-center gap-1.5 h-10 rounded-full border border-line bg-raised pl-3.5 pr-2.5 text-[14px]">
            {waits > 0 && <span className="lamp" data-state="waiting" />}
            {waits ? `${waits} waiting` : busy ? `${busy} working` : `${others.length} ${others.length === 1 ? "session" : "sessions"}`}
            <ChevronDown className={`size-4 text-muted transition-transform ${open ? "rotate-180" : ""}`} />
          </button>
        )}
      </div>
      {open && others.length > 0 && (
        <ul className="border-t border-line max-h-[45dvh] overflow-y-auto divide-y divide-line">
          {others.map((o) => (
            <li key={o.id} className="flex items-center gap-3 px-4 py-2.5">
              <span className="lamp" data-state={o.state} />
              <span className="min-w-0 flex-1">
                <span className="block truncate">{o.name}</span>
                <span className="block truncate text-[13.5px] text-muted">{o.error ?? stateWords(o)}</span>
              </span>
              {o.state === "running" && (
                <button type="button" onClick={() => api.stop(o.id).catch(() => {})} className="h-10 rounded-lg border border-line px-3 text-[14px]">
                  Stop
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
      {lost && (
        <p role="status" className="flex gap-2.5 border-t border-line px-4 py-3 text-[14.5px]">
          <WifiOff className="size-[18px] shrink-0 mt-0.5 text-muted" />
          {lost === "away"
            ? `Can't reach ${APP}. The computer may be asleep, ${APP} may be closed there, or Tailscale is off on this phone. Trying again.`
            : lost === "login"
              ? `Tailscale on this phone is signed in as someone else, so ${APP} keeps it out.`
              : `The computer is there, but ${APP} isn't open or its phone page is off. Trying again.`}
        </p>
      )}
    </header>
  );
}

function stateWords(s: Session | undefined): string {
  if (!s) return "Connecting";
  if (s.state === "waiting") return "Waits for your yes";
  if (s.state === "starting") return "Starting";
  if (s.state === "running") return s.activity || "Working";
  if (s.state === "error") return "Stopped with a problem";
  return "Ready";
}

const Row = memo(function Row({ line: l }: { line: Line }) {
  switch (l.k) {
    case "you":
      return (
        <div className="flex justify-end">
          <Mine text={l.text || (l.images ? (l.images === 1 ? "A picture" : `${l.images} pictures`) : "")} />
        </div>
      );
    case "it":
      return <Bubble text={l.text} />;
    case "did":
      return (
        <p className="text-[13.5px] text-muted px-1 truncate">
          {l.text}
          {l.n > 1 && ` and ${l.n - 1} more ${l.n === 2 ? "step" : "steps"}`}
        </p>
      );
    case "update":
      return (
        <div className="rounded-xl border border-line px-3.5 py-2.5">
          <p className="text-[13.5px] font-medium">{l.name}</p>
          <p className="text-[14px] text-muted break-words line-clamp-4">{l.text}</p>
        </div>
      );
    case "note":
      return <p className="text-[13.5px] text-muted text-center px-4 break-words">{l.text}</p>;
  }
});

function Mine({ text, dim }: { text: string; dim?: boolean }) {
  return (
    <div
      className={`max-w-[85%] min-w-0 rounded-2xl rounded-br-md bg-raised border border-line px-4 py-2.5 whitespace-pre-wrap break-words transition-opacity ${dim ? "opacity-60" : ""}`}
    >
      {text}
    </div>
  );
}

const Bubble = memo(function Bubble({ text }: { text: string }) {
  return (
    <div className="bubble rounded-2xl rounded-tl-md px-4 py-2.5 [--sc:var(--c-accent)]">
      <Said text={text} />
    </div>
  );
});

function Write({ ready, busy, strict, onSend, onStop }: { ready: boolean; busy: boolean; strict?: boolean; onSend: (text: string) => void; onStop: () => void }) {
  const [text, setText] = useState("");
  const area = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    const a = area.current;
    if (!a) return;
    a.style.height = "auto";
    a.style.height = `${Math.min(a.scrollHeight, 160)}px`;
  }, [text]);
  const go = () => {
    if (!text.trim() || !ready) return;
    onSend(text.trim());
    setText("");
  };
  return (
    <form
      className="safe-bottom bg-panel border-t border-line px-3 pt-2.5"
      onSubmit={(e) => {
        e.preventDefault();
        go();
      }}
    >
      <div className="flex items-end gap-2 max-w-2xl mx-auto">
        <textarea
          ref={area}
          rows={1}
          aria-label={`Message ${APP}`}
          placeholder={`Message ${APP}`}
          maxLength={8000}
          value={text}
          onChange={(e) => setText(e.target.value)}
          className="flex-1 min-h-12 rounded-3xl border border-line bg-base px-4 py-[11px] leading-6 resize-none outline-none placeholder:text-muted focus:border-accent"
        />
        {busy && !text.trim() ? (
          <button type="button" aria-label="Stop" onClick={onStop} className="grid place-items-center size-12 shrink-0 rounded-full border border-line bg-raised active:opacity-70">
            <Square className="size-4 fill-current" />
          </button>
        ) : (
          <button type="submit" aria-label="Send" disabled={!text.trim() || !ready} className="grid place-items-center size-12 shrink-0 rounded-full bg-accent text-base disabled:opacity-40 active:opacity-70">
            <ArrowUp className="size-5" />
          </button>
        )}
      </div>
      {strict !== undefined && (
        <p className="text-[12.5px] text-muted text-center mt-2">
          {strict ? "Every change asks you first" : "Clicks and typing stay on the computer"}
        </p>
      )}
    </form>
  );
}

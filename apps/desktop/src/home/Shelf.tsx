// "What do you want to make?": one shelf with a real example of each kind of
// thing standing on it, and under each the ways to start one.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Pause, Play } from "lucide-react";
import type { Beat } from "../beat/beat";
import type { Player } from "../beat/player";
import figures from "./figures.webp";
import { barOf, GROUPS, needs, SAMPLE_ROWS, type Group, type Make } from "./makes";

/** What kind of shelf: tall when it's the whole screen, low when something else comes first. */
interface Props {
  low: boolean;
  /** ComfyUI has a place on this computer. Null while that isn't known. */
  comfy: boolean | null;
  /** New things go to the model on this computer, which can't make files. */
  local: boolean;
  busy: string | null;
  onMake: (m: Make) => void;
  onError: (e: unknown) => void;
}

const DRAWN: Record<Group["id"], () => ReactNode> = { sound: () => null, "3d": Figures, pictures: Painting, pages: Page, code: Diff };

export function Shelf({ low, comfy, local, busy, onMake, onError }: Props) {
  return (
    <div className="shelf" data-low={low || undefined}>
      {GROUPS.map((g) => {
        const Drawn = DRAWN[g.id];
        return (
          <section key={g.id} aria-labelledby={`shelf-${g.id}`} data-shelf={g.id}>
            <div className="shelf-top">
              {g.id === "sound" ? (
                <Beatbox onError={onError} />
              ) : (
                <button type="button" tabIndex={-1} aria-hidden disabled={!!busy} onClick={() => !needs(g.makes[0], { comfy, local })?.stop && onMake(g.makes[0])} className="shelf-thing">
                  <Drawn />
                </button>
              )}
            </div>
            <div className="shelf-say">
              <h3 id={`shelf-${g.id}`} className="text-[15px] font-semibold tracking-tight">{g.name}</h3>
              <p className="text-[12.5px] leading-snug text-muted mt-0.5 mb-2.5">{g.line}</p>
              <ul className="space-y-1">
                {g.makes.map((m) => {
                  const need = needs(m, { comfy, local });
                  return (
                    <li key={m.id}>
                      <button
                        type="button"
                        data-make={m.id}
                        disabled={!!busy || need?.stop}
                        title={m.hint}
                        onClick={() => onMake(m)}
                        className="w-full min-h-8 flex flex-wrap items-center gap-x-2 rounded-md border border-line bg-base px-2.5 py-1 text-left text-[13px] leading-tight transition-colors hover:border-accent hover:text-accent-ink disabled:opacity-50"
                      >
                        <span className="flex-1 whitespace-nowrap">{m.label}</span>
                        {need && <span className="text-[11px] text-muted whitespace-nowrap">{need.note}</span>}
                      </button>
                    </li>
                  );
                })}
              </ul>
            </div>
          </section>
        );
      })}
    </div>
  );
}

const HUES = ["--v7", "--v1", "--v4", "--v2", "--v5", "--v3"];

/** The sample beat, bar by bar. Play makes the real sound, through the same player as the beat maker. */
function Beatbox({ onError }: { onError: (e: unknown) => void }) {
  const [on, setOn] = useState(false);
  const [at, setAt] = useState<{ bar: number; step: number } | null>(null);
  const player = useRef<Player | null>(null);
  const beat = useRef<Beat | null>(null);
  const gone = useRef(false);
  useEffect(() => {
    gone.current = false;
    return () => {
      gone.current = true;
      player.current?.close();
      player.current = null;
    };
  }, []);
  useEffect(() => {
    if (!on) return setAt(null);
    let frame = requestAnimationFrame(function look() {
      const w = player.current?.now();
      if (w) {
        const step = Math.floor(w.step);
        setAt((was) => (was && was.step === step % 16 && was.bar === step >> 4 ? was : { bar: step >> 4, step: step % 16 }));
      }
      frame = requestAnimationFrame(look);
    });
    return () => cancelAnimationFrame(frame);
  }, [on]);

  const toggle = async () => {
    if (on) return player.current?.stop();
    setOn(true);
    try {
      if (!player.current) {
        const [{ Player }, { readBeat }, night] = await Promise.all([import("../beat/player"), import("../beat/beat"), import("../../scripts/samples/night-drive.beat.json?raw")]);
        if (gone.current) return;
        beat.current = readBeat(night.default).beat;
        const p = (player.current = new Player());
        p.onstop = () => setOn(false);
        p.onerror = (e) => (setOn(false), onError(e));
        p.set(beat.current!, []);
      }
      await player.current.play({ part: "chorus" });
    } catch (e) {
      setOn(false);
      onError(e);
    }
  };
  const lines = at && beat.current?.parts.find((p) => p.name === "chorus")?.lines;
  const rows = SAMPLE_ROWS.map(([name, first]) => (lines ? barOf(lines, name, at!.bar) : first));
  return (
    <button type="button" onClick={() => void toggle()} aria-label={on ? "Stop the sample beat" : "Play the sample beat"} aria-pressed={on} className="shelf-thing beatbox">
      <svg viewBox="0 0 162 62" preserveAspectRatio="none" aria-hidden>
        {[0, 1, 2, 3].map((q) => (
          <rect key={q} x={q * 40 + 1} width={39} y={0} height={62} fill="var(--c-raised)" opacity={q % 2 ? 0 : 0.8} />
        ))}
        {at && <rect x={at.step * 10 + 1} width={10} y={0} height={62} fill="var(--c-accent)" opacity={0.22} />}
        {rows.map((row, r) =>
          [...row].map((c, i) => {
            if (c !== "x") return c === "." ? <rect key={`${r}-${i}`} x={i * 10 + 5} y={r * 10 + 5} width={2} height={2} fill="var(--c-line)" /> : null;
            let long = 1;
            while (row[i + long] === "-") long++;
            const lit = at && at.step >= i && at.step < i + long;
            return <rect key={`${r}-${i}`} x={i * 10 + 2} y={r * 10 + 2} width={long * 10 - 2} height={8} rx={1.5} fill={lit ? "var(--c-text)" : `var(${HUES[r]})`} />;
          }),
        )}
      </svg>
      <span className="beatbox-foot">
        <span className="grid place-items-center size-6 rounded-full bg-accent text-base [&_svg]:size-3 [&_svg]:fill-current">{on ? <Pause /> : <Play className="translate-x-px" />}</span>
        <span className="truncate">{on ? "Playing" : "Hear one"}</span>
      </span>
    </button>
  );
}

function Figures() {
  return <img src={figures} alt="" draggable={false} className="h-full w-auto max-w-full object-contain object-bottom" />;
}

function Painting() {
  return (
    <span className="painting">
      <svg viewBox="0 0 120 92" preserveAspectRatio="xMidYMid slice" aria-hidden>
        <rect width="120" height="92" fill="color-mix(in srgb, var(--v4) 38%, #fbe3c4)" />
        <rect width="120" height="34" fill="color-mix(in srgb, var(--v8) 46%, #f7c9a6)" />
        <path d="M0 22c18-7 30 4 52 0s40-8 68-1v16H0z" fill="color-mix(in srgb, var(--v2) 45%, #f9d3a6)" />
        <circle cx="79" cy="40" r="13" fill="#fff3d6" />
        <path d="M0 58 17 40l11 9 17-24 20 27 11-9 20 17 24-13v45H0z" fill="color-mix(in srgb, var(--v7) 62%, #4b3d6e)" />
        <path d="M45 25 37 36l5 2 4-3 4 5 4-3z" fill="#fff3d6" opacity=".85" />
        <path d="M0 66c20-9 36-6 56 1s42 5 64-5v30H0z" fill="color-mix(in srgb, var(--v3) 58%, #123c46)" />
        <path d="M0 78c26-6 40 3 66 2s36-7 54-5v17H0z" fill="color-mix(in srgb, var(--v3) 38%, #0c2730)" />
        <path d="m18 78 5-16 5 16zM27 81l4-12 4 12zM98 77l5-18 5 18zM90 79l4-12 4 12z" fill="#0a2029" />
        <path d="M70 53h18M74 57h11M77 61h6" stroke="#fff3d6" strokeWidth="1.4" strokeLinecap="round" opacity=".6" />
      </svg>
    </span>
  );
}

function Page() {
  return (
    <span className="mini-page">
      <span className="flex gap-1 px-2 py-1.5 border-b border-line bg-raised">
        {[0, 1, 2].map((i) => (
          <i key={i} className="size-1.5 rounded-full bg-muted/50" />
        ))}
      </span>
      <span className="block flex-1 px-2.5 pt-2.5 text-left">
        <b className="block font-semibold text-[13px] leading-[1.1] tracking-tight">Slow mornings, good coffee</b>
        <i className="block h-1 w-4/5 rounded bg-line mt-2" />
        <i className="block h-1 w-3/5 rounded bg-line mt-1" />
        <span className="flex gap-1.5 mt-2.5">
          <i className="h-3.5 w-10 rounded-sm bg-accent" />
          <i className="h-3.5 w-8 rounded-sm border border-line" />
        </span>
        <span className="grid grid-cols-3 gap-1.5 mt-3">
          {["--v2", "--v4", "--v3"].map((v) => (
            <i key={v} className="h-9 rounded-sm" style={{ background: `color-mix(in srgb, var(${v}) 55%, var(--c-panel))` }} />
          ))}
        </span>
      </span>
    </span>
  );
}

const DIFF: [string, string][] = [
  ["", "function total(cart) {"],
  ["del", "  return cart.sum;"],
  ["add", "  const s = cart.sum;"],
  ["add", "  return s > 50"],
  ["add", "    ? s : s + 4;"],
  ["", "}"],
];
function Diff() {
  return (
    <span className="mini-diff">
      {DIFF.map(([k, t], i) => (
        <span key={i} className={`flex whitespace-pre ${k ? `diff-${k}` : ""}`}>
          <i className={`w-4 text-center not-italic ${k === "add" ? "text-run" : k === "del" ? "text-err-ink" : "text-muted"}`}>{k === "add" ? "+" : k === "del" ? "-" : " "}</i>
          {t}
        </span>
      ))}
    </span>
  );
}

/** The same offers in an empty chat: words only, and they start here. */
export function MakeRow({ busy, onMake, comfy, local }: Pick<Props, "busy" | "onMake" | "comfy" | "local">) {
  return (
    <div className="mt-6 w-full max-w-[640px]">
      <p className="text-[13px] font-medium mb-2.5">What do you want to make here?</p>
      <div className="flex flex-wrap justify-center gap-1.5">
        {GROUPS.flatMap((g) => g.makes)
          .filter((m) => m.start.do !== "folder" && !needs(m, { comfy, local })?.stop)
          .map((m) => (
            <button
              key={m.id}
              type="button"
              data-make={m.id}
              disabled={!!busy}
              title={m.hint}
              onClick={() => onMake(m)}
              className="h-8 inline-flex items-center gap-1.5 rounded-md border border-line bg-panel px-2.5 text-[13px] transition-colors hover:border-accent hover:text-accent-ink disabled:opacity-50"
            >
              {m.label}
              {needs(m, { comfy, local }) && <span className="text-[11px] text-muted">needs ComfyUI</span>}
            </button>
          ))}
      </div>
    </div>
  );
}

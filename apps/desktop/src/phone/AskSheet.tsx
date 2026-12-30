import { useEffect, useRef, useState } from "react";
import { Check, Monitor, X } from "lucide-react";
import { RISK_LABEL } from "../format";
import { NoLink, type Card, type Link, type Part } from "./link";
import { Big, box, Said } from "./parts";

/** One thing that waits for a yes. Everything it would do is above the
 *  buttons, in full: nothing scrolls inside it and nothing is cut short. */
export function AskSheet({ card, link, mainId, onDone }: { card: Card; link: Link; mainId?: string; onDone: () => void }) {
  const [step, setStep] = useState<"ask" | "sure" | "no">("ask");
  const [why, setWhy] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // What a tap opened may be below the edge of the screen.
  const foot = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (step !== "ask") foot.current?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }, [step]);

  const answer = async (yes: boolean) => {
    setBusy(true);
    setError(null);
    try {
      await link.answer(card, yes, step === "sure", why);
      onDone();
    } catch (e) {
      setError(e instanceof NoLink ? "Couldn't reach the computer. Try again." : (e as Error).message);
      setBusy(false);
    }
  };

  const reaches = card.risk === "external" || card.risk === "irreversible";
  return (
    <section aria-label={card.title} className="rounded-2xl border border-wait/60 bg-wait-wash p-4">
      <header>
        <p className="text-[13.5px] text-muted truncate">{card.task === mainId ? "Main session" : card.session}</p>
        <h2 className="text-[17px] font-semibold leading-snug">{card.title}</h2>
        <p className={`text-[13.5px] ${reaches ? "text-err-ink" : "text-muted"}`}>{RISK_LABEL[card.risk]}</p>
      </header>
      <div className="mt-3 space-y-3">
        {card.parts.map((p, i) => (
          <Shown key={i} part={p} />
        ))}
        <p className="text-[13.5px] text-muted break-all">In {card.folder}</p>
      </div>
      {card.here && (
        <p className="mt-3 flex gap-2.5 rounded-xl bg-base/70 px-3 py-2.5">
          <Monitor className="size-[18px] shrink-0 mt-0.5 text-muted" />
          <span>{card.here} It waits for you on the computer, or you can say no here.</span>
        </p>
      )}
      <div ref={foot} className="arms mt-4 scroll-mb-4">
        {step === "no" ? (
          <div className="space-y-2.5">
            <textarea
              className={`${box} py-2.5 resize-none`}
              rows={2}
              maxLength={1000}
              placeholder="Say why, or what to do instead (optional)"
              value={why}
              onChange={(e) => setWhy(e.target.value)}
            />
            <div className="grid grid-cols-2 gap-2.5">
              <Big disabled={busy} onClick={() => setStep("ask")}>
                Back
              </Big>
              <Big tone="danger" disabled={busy} onClick={() => answer(false)}>
                Say no
              </Big>
            </div>
          </div>
        ) : step === "sure" ? (
          <div className="space-y-2.5">
            <p className="font-medium text-err-ink">This can't be undone. Allow it anyway?</p>
            <div className="grid grid-cols-2 gap-2.5">
              <Big disabled={busy} onClick={() => setStep("ask")}>
                Back
              </Big>
              <Big tone="wait" disabled={busy} onClick={() => answer(true)}>
                Allow anyway
              </Big>
            </div>
          </div>
        ) : (
          <div className={`grid gap-2.5 ${card.here ? "" : "grid-cols-2"}`}>
            <Big tone="danger" disabled={busy} onClick={() => setStep("no")}>
              <X />
              Deny
            </Big>
            {!card.here && (
              <Big tone="wait" disabled={busy} onClick={() => (card.sure ? setStep("sure") : answer(true))}>
                <Check />
                Allow
              </Big>
            )}
          </div>
        )}
        {error && (
          <p role="alert" className="text-err-ink mt-2.5">
            {error}
          </p>
        )}
      </div>
    </section>
  );
}

function Shown({ part }: { part: Part }) {
  const label = part.label && <p className="text-[13.5px] text-muted mb-1">{part.label}</p>;
  if (part.kind === "say") {
    return (
      <div>
        {label}
        <Said text={part.text} />
      </div>
    );
  }
  const look = {
    text: "",
    code: "font-mono text-[13.5px] rounded-xl bg-base/80 border border-line px-3 py-2.5",
    old: "font-mono text-[13.5px] rounded-xl bg-err-wash border border-line px-3 py-2.5",
    new: "font-mono text-[13.5px] rounded-xl bg-[color-mix(in_srgb,var(--c-run)_12%,transparent)] border border-line px-3 py-2.5",
  }[part.kind];
  return (
    <div>
      {label}
      <pre className={`whitespace-pre-wrap [overflow-wrap:anywhere] ${part.kind === "text" ? "font-sans" : ""} ${look}`}>{part.text}</pre>
    </div>
  );
}

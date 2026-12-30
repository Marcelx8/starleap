import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink, Smartphone } from "lucide-react";
import { api, on, type PhoneCode, type PhoneStatus } from "../api";
import { ago } from "../format";
import { APP } from "../name";
import { Button, Group, Lamp, Row, Toggle } from "./ui";

/** Settings, Phone: the switch, how it's going, and the phones that may in. */
export default function PhoneSection() {
  const [s, setS] = useState<PhoneStatus | null>(null);
  const [code, setCode] = useState<PhoneCode | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const load = () => api.phoneStatus().then(setS, (e) => setError(String(e)));
    load();
    const un = on("phone-changed", load);
    return () => {
      un.then((f) => f());
      // A code works only while it's on screen.
      api.phoneCodeDone().catch(() => {});
    };
  }, []);

  // A phone that just joined used the code up.
  const count = s?.phones.length ?? 0;
  useEffect(() => setCode(null), [count, s?.address]);

  const run = (p: Promise<unknown>) => {
    setError(null);
    p.catch((e) => setError(String(e)));
  };
  const connect = () => run(api.phoneCode().then(setCode));
  const done = () => {
    setCode(null);
    run(api.phoneCodeDone());
  };

  if (!s) return error ? <p className="text-err-ink">{error}</p> : null;
  return (
    <>
      <Group>
        <Toggle
          label="Phone page"
          hint={`Chat with the main session from your phone and answer what waits for your yes. It goes through Tailscale, a private network of your own devices, and is open only while ${APP} is.`}
          checked={s.on}
          onChange={(v) => {
            if (!v) setCode(null);
            run(api.phoneTurn(v));
          }}
        />
        {s.on && (
          <div className="py-3">
            {s.trouble ? (
              <div role="status" className="flex items-start gap-3">
                <span className="mt-1.5">
                  <Lamp state="waiting" />
                </span>
                <div className="min-w-0 flex-1">
                  <p>{s.trouble.text}</p>
                  <p className="text-[12.5px] text-muted mt-0.5">The phone page opens by itself once that's done.</p>
                </div>
                {s.trouble.link && (
                  <Button small onClick={() => run(openUrl(s.trouble!.link!))}>
                    <ExternalLink />
                    Open the page
                  </Button>
                )}
              </div>
            ) : s.address ? (
              <div className="flex items-start gap-3">
                <span className="mt-1.5">
                  <Lamp state="running" />
                </span>
                <div className="min-w-0 flex-1">
                  <p className="font-mono [font-variant-ligatures:none] text-[12.5px] break-all select-text">{s.address}</p>
                  <p className="text-[12.5px] text-muted mt-0.5">Only for {s.login}, on devices signed in to Tailscale.</p>
                </div>
              </div>
            ) : (
              <div role="status" className="flex items-center gap-3 text-muted">
                <Lamp state="starting" />
                Opening
              </div>
            )}
          </div>
        )}
        {s.on && s.address && (
          <Row
            label="Connect a phone"
            wide={!!code}
            hint={
              code
                ? "Point the phone's camera at this. Tailscale has to be on there, signed in to the same account."
                : "Shows a picture to scan. It works once, for five minutes."
            }
          >
            {(ids) => (code ? <Code ids={ids} code={code} onDone={done} onNew={connect} /> : <Button {...ids} onClick={connect}><Smartphone />Show the code</Button>)}
          </Row>
        )}
        <Toggle
          label="Ask before every change"
          hint="Work you start on the phone asks before each change, also in folders that work freely on the computer. It goes back to normal when you write here again."
          checked={s.strict}
          disabled={!s.on}
          onChange={(v) => run(api.phoneStrict(v))}
        />
      </Group>
      {s.phones.length > 0 && (
        <Group title="Connected phones">
          {s.phones.map((p) => (
            <div key={p.id} className="flex items-center gap-3 py-2.5">
              <Smartphone className="size-4 text-muted shrink-0" />
              <div className="min-w-0 flex-1">
                <p className="truncate">{p.name}</p>
                <p className="text-[12.5px] text-muted">{p.seen ? `Last used ${ago(p.seen)}` : `Added ${ago(p.added)}`}</p>
              </div>
              <Button small tone="danger" aria-label={`Remove ${p.name}`} onClick={() => run(api.phoneForget(p.id))}>
                Remove
              </Button>
            </div>
          ))}
        </Group>
      )}
      {error && (
        <p role="alert" className="text-err-ink mt-2">
          {error}
        </p>
      )}
      <p className="text-[12.5px] leading-snug text-muted max-w-[72ch]">
        Clicks and typing on this computer can never be allowed from a phone. Lost it? Remove it here, and in Tailscale's admin page too.
      </p>
    </>
  );
}

function Code({ ids, code, onDone, onNew }: { ids: object; code: PhoneCode; onDone: () => void; onNew: () => void }) {
  const [old, setOld] = useState(false);
  useEffect(() => {
    setOld(false);
    const t = setTimeout(() => setOld(true), code.seconds * 1000);
    return () => clearTimeout(t);
  }, [code]);
  return (
    <div className="flex items-center gap-5 pt-1">
      {/* Dark on white in every theme, or cameras can't read it. */}
      <svg viewBox={`-3 -3 ${code.size + 6} ${code.size + 6}`} className={`size-44 shrink-0 rounded-lg bg-white ${old ? "opacity-10" : ""}`} role="img" aria-label="Picture to scan with the phone" shapeRendering="crispEdges">
        <path d={code.path} fill="#000" />
      </svg>
      <div className="min-w-0 space-y-3">
        {old ? (
          <p>This code has run out.</p>
        ) : (
          <div>
            <p className="text-[12.5px] text-muted">Or open the address above on the phone and type</p>
            <p className="font-mono text-[20px] tracking-[0.12em] select-text">{code.code}</p>
          </div>
        )}
        <div className="flex gap-2">
          {old && (
            <Button {...ids} small onClick={onNew}>
              New code
            </Button>
          )}
          <Button {...(old ? {} : ids)} small onClick={onDone}>
            {old ? "Close" : "Cancel"}
          </Button>
        </div>
      </div>
    </div>
  );
}

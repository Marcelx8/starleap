import { useEffect, useState } from "react";
import { APP } from "../name";
import mark from "../mark.webp";
import { codeIn, link, NoLink, phoneName } from "./link";
import { Big, box } from "./parts";

/** This phone isn't connected yet: the code from the computer, and a name. */
export function Connect({ onKey, was }: { onKey: (key: string) => void; was: boolean }) {
  const [fromPicture, setFromPicture] = useState(() => codeIn(location.hash));
  const [code, setCode] = useState(fromPicture ?? "");
  const [name, setName] = useState(() => phoneName(navigator.userAgent));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // A picture scanned while this page is already open only changes the address.
  useEffect(() => {
    const scanned = () => {
      const c = codeIn(location.hash);
      if (!c) return;
      setFromPicture(c);
      setCode(c);
      setError(null);
    };
    addEventListener("hashchange", scanned);
    return () => removeEventListener("hashchange", scanned);
  }, []);

  const go = async () => {
    setBusy(true);
    setError(null);
    try {
      const key = await link("").pair(code, name);
      // The code is used up, so it needn't stay in the address.
      history.replaceState(null, "", "/");
      onKey(key);
    } catch (e) {
      if (e instanceof NoLink) {
        setError(`Can't reach ${APP} on the computer. Is it open, with the phone page on?`);
      } else {
        // The code is no good any more, so there has to be room for another.
        setError((e as Error).message);
        setFromPicture(null);
        setCode("");
      }
      setBusy(false);
    }
  };

  return (
    <main className="min-h-full flex flex-col justify-center gap-6 px-6 py-10 max-w-md mx-auto">
      <header>
        <img src={mark} alt="" className="size-14 rounded-2xl mb-5" />
        <h1 className="text-[24px] font-semibold leading-tight">Connect this phone</h1>
        <p className="text-muted mt-2">
          {was
            ? "This phone isn't connected any more. "
            : ""}
          {fromPicture
            ? `It will be able to chat with ${APP} on your computer and answer what waits for your yes.`
            : `On the computer, open Settings, Phone in ${APP} and press Connect a phone. Scan the picture there, or type its code here.`}
        </p>
      </header>
      <form
        className="space-y-4"
        onSubmit={(e) => {
          e.preventDefault();
          if (!busy && code.trim()) go();
        }}
      >
        {!fromPicture && (
          <label className="block">
            <span className="block font-medium mb-1.5">Code</span>
            <input
              className={`${box} font-mono uppercase tracking-[0.15em]`}
              value={code}
              onChange={(e) => setCode(e.target.value)}
              placeholder="0000-0000"
              autoComplete="off"
              autoCapitalize="characters"
              spellCheck={false}
              maxLength={12}
            />
          </label>
        )}
        <label className="block">
          <span className="block font-medium mb-1.5">Name for this phone</span>
          <input className={box} value={name} onChange={(e) => setName(e.target.value)} maxLength={40} autoComplete="off" />
          <span className="block text-[13.5px] text-muted mt-1.5">You'll see it on the computer, where you can remove it.</span>
        </label>
        {error && (
          <p role="alert" className="text-err-ink">
            {error}
          </p>
        )}
        <Big tone="primary" type="submit" disabled={busy || !code.trim()} className="w-full">
          {busy ? "Connecting" : "Connect"}
        </Big>
      </form>
    </main>
  );
}

import { useEffect, useState } from "react";
import { api } from "../api";
import { rows, type Days } from "../usage";
import { Button, Row, Toggle } from "./ui";

/** A day number as a date, whatever the time zone. */
const day = (n: number, options: Intl.DateTimeFormatOptions) => new Date(n * 86_400_000).toLocaleDateString(undefined, { ...options, timeZone: "UTC" });

/** What you open and really use, day by day. */
export default function UsageSettings({ on, onChange }: { on: boolean; onChange: (on: boolean) => void }) {
  const [now, setNow] = useState<{ today: number; days: Days } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = () => api.usageRead().then(setNow, (e) => setError(String(e)));
  useEffect(() => void load(), []);
  const all = now ? rows(now.days, now.today) : [];
  const empty = !now || !Object.keys(now.days).length;
  const dates = now ? Array.from({ length: 14 }, (_, i) => now.today - 13 + i) : [];
  return (
    <>
      <Toggle checked={on} onChange={onChange} label="Count what you use" hint="How often you open and use each part, by day, for 90 days. Only numbers, kept on this computer: no names, words, folders or sites." />
      <Row wide label="What you used" hint="The last 14 days. A number is how often you used it that day, a dot is a day you only opened it. Hold the mouse on a name to see what counts.">
        {(ids) => (
          <div id={ids.id} aria-describedby={ids["aria-describedby"]} className="overflow-x-auto">
            {error && <p className="text-[12.5px] text-err-ink">{error}</p>}
            {now && (
              <table className="w-full text-[12.5px] tabular-nums">
                <thead className="text-muted">
                  <tr>
                    <th scope="col" className="py-1 pr-3 text-left font-normal">Part</th>
                    {dates.map((d) => (
                      <th key={d} scope="col" className="w-6 font-normal" title={day(d, { weekday: "long", day: "numeric", month: "long" })}>
                        {day(d, { weekday: "narrow" })}
                      </th>
                    ))}
                    <th scope="col" className="pl-3 text-right font-normal">Opened</th>
                    <th scope="col" className="pl-3 text-right font-normal">Used</th>
                  </tr>
                </thead>
                <tbody>
                  {all.map((r) => (
                    <tr key={r.id} className={`border-t border-line ${r.used ? "" : "text-muted"}`}>
                      <th scope="row" className="py-1 pr-3 text-left font-normal whitespace-nowrap" title={`Used: ${r.how}`}>{r.name}</th>
                      {r.cells.map((c, i) => (
                        <td key={dates[i]} className="text-center" title={c ? `${day(dates[i], { day: "numeric", month: "long" })}: opened ${c.opened}, used ${c.used}` : undefined}>
                          {c ? c.used || "·" : ""}
                        </td>
                      ))}
                      <td className="pl-3 text-right">{r.opens ? r.opened : ""}</td>
                      <td className="pl-3 text-right">{r.used}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        )}
      </Row>
      <Row label="Clear the counts" hint="Starts again from nothing.">
        {(ids) => (
          <Button {...ids} small disabled={empty} onClick={() => void api.usageClear().then(load, (e) => setError(String(e)))}>
            Clear
          </Button>
        )}
      </Row>
    </>
  );
}

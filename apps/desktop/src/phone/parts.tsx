import { isValidElement, memo, type ButtonHTMLAttributes } from "react";
import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";

type Tone = "plain" | "primary" | "wait" | "danger";
const tones: Record<Tone, string> = {
  plain: "bg-raised border-line text-text",
  primary: "bg-accent border-accent text-base",
  wait: "bg-wait border-wait text-[#1a1f2b]",
  danger: "bg-transparent border-line text-err-ink",
};

/** A button a thumb can hit. */
export function Big({ tone = "plain", className = "", ...rest }: ButtonHTMLAttributes<HTMLButtonElement> & { tone?: Tone }) {
  return (
    <button
      type="button"
      {...rest}
      className={`inline-flex items-center justify-center gap-2 min-h-12 rounded-xl border px-4 font-medium transition-opacity active:opacity-70 disabled:opacity-40 [&_svg]:size-[18px] [&_svg]:shrink-0 ${tones[tone]} ${className}`}
    />
  );
}

export const box =
  "w-full min-h-12 rounded-xl border border-line bg-panel px-3.5 text-text placeholder:text-muted outline-none focus:border-accent focus-visible:ring-2 focus-visible:ring-accent/35";

// The page may only load from the computer, so a picture shows as its address.
// Charts and diagrams are drawn on the computer; here their source is folded.
const COMPONENTS: Components = {
  pre: ({ children }) => {
    const code = isValidElement<{ className?: string }>(children) ? (children.props.className ?? "") : "";
    const kind = /language-(mermaid|chart)\b/.exec(code)?.[1];
    if (!kind) return <pre>{children}</pre>;
    return (
      <details className="my-3 rounded-xl border border-line px-3.5 py-2.5">
        <summary className="text-muted">{kind === "chart" ? "A chart" : "A diagram"}, drawn on the computer</summary>
        <pre>{children}</pre>
      </details>
    );
  },
  a: ({ href, children }) => (
    <a href={href} target="_blank" rel="noopener noreferrer">
      {children}
    </a>
  ),
  img: ({ src, alt }) => (
    <a href={typeof src === "string" ? src : undefined} target="_blank" rel="noopener noreferrer">
      {alt || "Picture"}
    </a>
  ),
};

export const Said = memo(function Said({ text }: { text: string }) {
  return (
    <div className="prose-claude">
      <Markdown remarkPlugins={[remarkGfm]} components={COMPONENTS}>
        {text}
      </Markdown>
    </div>
  );
});

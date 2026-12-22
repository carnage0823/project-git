import hljs from "highlight.js/lib/common";
import { useMemo } from "react";

/** Above this, colouring would make the window stutter. */
const MAX_COLOURED = 200_000;

export function CodeView({ path, text }: { path: string; text: string }) {
  const html = useMemo(() => {
    const extension = path.split(".").at(-1)?.toLowerCase() ?? "";
    if (text.length > MAX_COLOURED || !hljs.getLanguage(extension)) return null;
    // The library escapes everything in `text`; only its own colour tags are HTML.
    return hljs.highlight(text, { language: extension, ignoreIllegals: true }).value;
  }, [path, text]);
  const lines = text.replace(/\n$/, "").split("\n").length;

  return (
    <div className="flex overflow-x-auto font-mono text-xs leading-5">
      <pre aria-hidden className="shrink-0 py-3 pr-3 pl-4 text-right text-muted select-none">
        {Array.from({ length: lines }, (_, index) => index + 1).join("\n")}
      </pre>
      {html === null ? (
        <pre className="py-3 pr-4">{text}</pre>
      ) : (
        <pre className="py-3 pr-4" dangerouslySetInnerHTML={{ __html: html }} />
      )}
    </div>
  );
}

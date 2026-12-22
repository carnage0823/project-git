import type { DiffLine, FileDiff } from "../api";

function lineLook(line: DiffLine) {
  if (line.old === null) return { mark: "+", label: "Added", style: "bg-good/10" };
  if (line.new === null) return { mark: "−", label: "Removed", style: "bg-danger/10" };
  return { mark: "", label: null, style: "" };
}

export function DiffView({ diff }: { diff: FileDiff }) {
  if (diff.kind === "binary") {
    return <Remark>This isn't a text file, so its changes can't be shown line by line.</Remark>;
  }
  if (diff.parts.length === 0) {
    return <Remark>The text is the same. Only the name or the file's settings changed.</Remark>;
  }
  return (
    <div className="overflow-x-auto bg-canvas text-xs">
      <table className="w-full border-collapse font-mono leading-5">
        <caption className="sr-only">Changed lines</caption>
        {diff.parts.map((part, index) => (
          <tbody key={index} className="border-t border-line">
            {part.lines.map((line, row) => {
              const { mark, label, style } = lineLook(line);
              return (
                <tr key={row} className={style}>
                  <LineNumber value={line.old} />
                  <LineNumber value={line.new} />
                  <td className="w-5 text-center select-none">
                    <span aria-hidden>{mark}</span>
                    {label && <span className="sr-only">{label}</span>}
                  </td>
                  <td className="pr-4 whitespace-pre">{line.text}</td>
                </tr>
              );
            })}
          </tbody>
        ))}
      </table>
      {diff.shortened && (
        <Remark>This change is very long, so only the first part is shown.</Remark>
      )}
    </div>
  );
}

function LineNumber({ value }: { value: number | null }) {
  return <td className="w-12 px-2 text-right text-muted select-none">{value}</td>;
}

function Remark({ children }: { children: string }) {
  return <p className="border-t border-line px-4 py-3 font-sans text-sm text-muted">{children}</p>;
}

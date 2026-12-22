import { useState } from "react";
import * as api from "../api";
import type { Keep } from "../api";
import { type Choice, joinClashes, splitClashes } from "../clash";
import { useStore } from "../store";
import { useLoad } from "../useLoad";
import { AskButton } from "./AskButton";
import { Button } from "./Button";
import { Notice } from "./Notice";
import { Empty } from "./Section";

/** Lets the person decide what to keep in a file that both sides changed. */
export function ClashEditor({ folder, path }: { folder: string; path: string }) {
  const { propose, busy } = useStore();
  const [choices, setChoices] = useState<(Choice | undefined)[]>([]);
  const [draft, setDraft] = useState<string | null>(null);
  const { value, error } = useLoad(`${folder}\n${path}`, () => api.readClash(folder, path));

  if (error) return <Notice tone="danger">{error.message}</Notice>;
  if (!value) return <Empty>Loading…</Empty>;

  const save = (keep: Keep) => propose({ type: "resolveClash", path, keep });
  const parts = value.current === null ? [] : splitClashes(value.current);
  const clashes = parts.filter((part) => part.kind === "clash").length;
  const result = draft ?? joinClashes(parts, choices);
  const names = { ours: value.oursName, theirs: value.theirsName };
  const wholeText = (side: "ours" | "theirs") =>
    value[side] === null ? `Delete it, as in ${names[side]}` : `Keep all of ${names[side]}`;

  let clashIndex = -1;
  return (
    <div className="space-y-3 border-t border-line bg-canvas p-4 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <Button onClick={() => save({ kind: "ours" })} disabled={busy}>
          {wholeText("ours")}
        </Button>
        <Button onClick={() => save({ kind: "theirs" })} disabled={busy}>
          {wholeText("theirs")}
        </Button>
        {value.current !== null && draft === null && clashes > 0 && (
          <Button look="quiet" onClick={() => setDraft(result ?? value.current)}>
            Edit the text myself
          </Button>
        )}
        {!value.binary && (
          <AskButton
            about={{ kind: "clash", path }}
            question="What did each side change here, and how could both be kept?"
          >
            Explain
          </AskButton>
        )}
      </div>

      {draft !== null ? (
        <textarea
          aria-label={`Text of ${path}`}
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          spellCheck={false}
          className="h-80 w-full rounded-lg border border-line bg-surface p-3 font-mono text-xs leading-5"
        />
      ) : (
        clashes > 0 && (
          <>
            <p>
              {clashes === 1
                ? "Or decide it here:"
                : `Or decide each of the ${clashes} places separately:`}
            </p>
            {parts.map((part, key) => {
              if (part.kind === "same") return <Context key={key} text={part.text} />;
              clashIndex += 1;
              const index = clashIndex;
              const choose = (choice: Choice) =>
                setChoices(Object.assign([...choices], { [index]: choice }));
              return (
                <fieldset key={key} className="rounded-lg border border-line bg-surface p-3">
                  <legend className="px-1 font-medium">Place {index + 1}</legend>
                  <Version name={names.ours} text={part.ours} />
                  <Version name={names.theirs} text={part.theirs} />
                  <div className="mt-3 flex flex-wrap gap-4">
                    {(
                      [
                        ["ours", names.ours],
                        ["theirs", names.theirs],
                        ["both", "Both, one after the other"],
                      ] as const
                    ).map(([choice, label]) => (
                      <label key={choice} className="flex items-center gap-2">
                        <input
                          type="radio"
                          name={`${path}-${index}`}
                          checked={choices[index] === choice}
                          onChange={() => choose(choice)}
                        />
                        {label}
                      </label>
                    ))}
                  </div>
                </fieldset>
              );
            })}
          </>
        )
      )}

      {(clashes > 0 || draft !== null) && (
        <div className="flex justify-end gap-2">
          {draft !== null && <Button onClick={() => setDraft(null)}>Back to choices</Button>}
          <Button
            look="primary"
            disabled={busy || result === null}
            onClick={() => result !== null && save({ kind: "text", text: result })}
          >
            Save this file
          </Button>
        </div>
      )}
      {value.binary && (
        <p className="text-muted">This isn't a text file, so only a whole version can be kept.</p>
      )}
    </div>
  );
}

function Version({ name, text }: { name: string; text: string }) {
  return (
    <div className="mt-1">
      <div className="text-xs text-muted">{name}</div>
      <pre className="overflow-x-auto rounded bg-sunken p-2 font-mono text-xs leading-5">
        {text || "(nothing here)"}
      </pre>
    </div>
  );
}

/** Only the lines nearest to a clash matter for deciding it. */
function Context({ text }: { text: string }) {
  const lines = text.replace(/\n$/, "").split("\n");
  const shown = lines.length > 6 ? [...lines.slice(0, 3), "⋯", ...lines.slice(-3)] : lines;
  return (
    <pre className="overflow-x-auto px-3 font-mono text-xs leading-5 text-muted">
      {shown.join("\n")}
    </pre>
  );
}

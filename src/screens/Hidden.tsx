import { useState } from "react";
import * as api from "../api";
import type { Hide, HideFor, Overview } from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { Empty, Section } from "../ui/Section";
import { useLoad } from "../useLoad";
import { count, ruleText } from "../words";

/** Every rule that hides files from Git, in plain words. */
export function Hidden({ project }: { project: Overview }) {
  const { propose, busy } = useStore();
  const { folder, readAt } = project;
  const rules = useLoad(`${folder}\n${readAt}`, () => api.ignoreRules(folder));
  const ideas = useLoad(`${folder}\n${readAt}`, () => api.ignoreSuggestions(folder));

  return (
    <>
      <p className="text-sm text-muted">
        Hidden files stay on your computer, but Git leaves them out: they are never committed or
        uploaded. To hide something else, open it under Files.
      </p>
      <Section title="What is hidden">
        {rules.error ? (
          <Empty>{rules.error.message}</Empty>
        ) : !rules.value?.length ? (
          <Empty>Nothing is hidden in this project.</Empty>
        ) : (
          <ul className="divide-y divide-line">
            {rules.value.map(({ file, line, text, hides }) => (
              <li
                key={`${file}:${line}`}
                className="flex flex-wrap items-center gap-3 px-4 py-2 text-sm"
              >
                <div className="min-w-0 flex-1">
                  <div className="break-words">{ruleText(text)}</div>
                  <div className="text-xs text-muted">
                    {file === null
                      ? "Only for you"
                      : file === ".gitignore"
                        ? "For everyone"
                        : `For everyone, inside ${file.replace(/\/?\.gitignore$/, "")}`}
                    {", "}
                    {hides ? `hides ${count(hides, "item")} now` : "hides nothing now"}
                    {", "}
                    <code>{text}</code>
                  </div>
                </div>
                <Button
                  onClick={() => propose({ type: "removeHideRule", file, line, text })}
                  disabled={busy}
                  aria-label={`Remove the rule ${text}`}
                >
                  Remove
                </Button>
              </li>
            ))}
          </ul>
        )}
      </Section>

      {ideas.value && ideas.value.length > 0 && (
        <Section
          title="Often hidden in projects like this"
          aside={
            <Button
              disabled={busy}
              onClick={() =>
                propose({
                  type: "hide",
                  what: (ideas.value ?? []).map(({ rule }) => ({ kind: "suggested", rule })),
                  who: "everyone",
                  stopTracking: false,
                })
              }
            >
              Hide all of these
            </Button>
          }
        >
          <ul className="divide-y divide-line">
            {ideas.value.map(({ rule, reason }) => (
              <li key={rule} className="flex items-center gap-3 px-4 py-2 text-sm">
                <div className="min-w-0 flex-1">
                  <div className="break-words">{ruleText(rule)}</div>
                  <div className="text-xs text-muted">{reason}</div>
                </div>
                <Button
                  disabled={busy}
                  aria-label={`Hide ${rule}`}
                  onClick={() =>
                    propose({
                      type: "hide",
                      what: [{ kind: "suggested", rule }],
                      who: "everyone",
                      stopTracking: false,
                    })
                  }
                >
                  Hide
                </Button>
              </li>
            ))}
          </ul>
        </Section>
      )}
    </>
  );
}

/** Hides one file or its relatives, or explains why it is already hidden. */
export function HideFile({ project, path }: { project: Overview; path: string }) {
  const { propose, busy } = useStore();
  const [open, setOpen] = useState(false);
  const [who, setWho] = useState<HideFor>("everyone");
  const [stopTracking, setStopTracking] = useState(false);
  const { value: reason, error } = useLoad(`${project.folder}\n${path}\n${project.readAt}`, () =>
    api.whyHidden(project.folder, path),
  );
  if (error) return null;

  const run = (what: Hide) => propose({ type: "hide", what: [what], who, stopTracking });
  if (reason) {
    return (
      <div className="mb-3 flex flex-wrap items-center gap-3 text-sm">
        <p className="min-w-0 flex-1 text-muted">
          Hidden from Git by this rule in {reason.file}: {ruleText(reason.rule)}.
        </p>
        <Button onClick={() => run({ kind: "except", path })} disabled={busy}>
          Show it to Git again
        </Button>
      </div>
    );
  }

  const slash = path.lastIndexOf("/");
  const name = path.slice(slash + 1);
  const folder = path.slice(0, Math.max(slash, 0));
  const ending = /[^.]\.([\w-]+)$/.exec(name)?.[1];
  return (
    <div className="mb-3 text-sm">
      <Button look="quiet" aria-expanded={open} onClick={() => setOpen(!open)}>
        Hide from Git
      </Button>
      {open && (
        <div className="mt-2 space-y-3 rounded-xl border border-line bg-surface p-4">
          <div className="flex flex-wrap gap-2">
            <Button onClick={() => run({ kind: "file", path })} disabled={busy}>
              Just this file
            </Button>
            {folder && (
              <Button onClick={() => run({ kind: "folder", path: folder })} disabled={busy}>
                Everything in {folder}
              </Button>
            )}
            {ending && (
              <Button onClick={() => run({ kind: "ending", ending })} disabled={busy}>
                All files ending in .{ending}
              </Button>
            )}
          </div>
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={who === "me"}
              onChange={(event) => setWho(event.target.checked ? "me" : "everyone")}
            />
            Only for me, not for others who work on this project
          </label>
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={stopTracking}
              onChange={(event) => setStopTracking(event.target.checked)}
            />
            Stop tracking files that Git already knows
          </label>
        </div>
      )}
    </div>
  );
}

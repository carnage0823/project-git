import { type FormEvent, useState } from "react";
import type { Overview } from "../api";
import { useStore } from "../store";
import { AskButton } from "../ui/AskButton";
import { Button } from "../ui/Button";
import { ChangeList } from "../ui/ChangeList";
import { Empty, Section } from "../ui/Section";
import { count, describe } from "../words";

/** Uncommitted changes, and what can be done with them. */
export function CommitBox({ project }: { project: Overview }) {
  const { propose, busy, talker, keys, commitMessage: message, writeMessage } = useStore();
  const usesKey = talker === "key" && keys.chosen !== null;
  // Remembers what was left out, so that new changes are included by themselves.
  const [left, setLeft] = useState<ReadonlySet<string>>(new Set());
  const { changes, unfinished } = project;
  const clashing = changes.some((change) => change.kind === "conflicted");
  const chosen = changes.map(({ path }) => path).filter((path) => !left.has(path));

  function toggle(path: string) {
    const next = new Set(left);
    if (!next.delete(path)) next.add(path);
    setLeft(next);
  }

  function commit(event: FormEvent) {
    event.preventDefault();
    void propose({ type: "commit", message, paths: chosen }, () => writeMessage(""));
  }

  return (
    <Section
      title="Changes that aren't committed yet"
      aside={
        changes.length > 0 &&
        !clashing &&
        !unfinished && (
          <div className="flex">
            <Button
              look="quiet"
              disabled={busy}
              onClick={() => propose({ type: "setAside", name: message })}
            >
              Set all aside
            </Button>
            <Button
              look="quiet"
              disabled={busy || chosen.length === 0}
              onClick={() => propose({ type: "discard", paths: chosen })}
            >
              Discard chosen
            </Button>
          </div>
        )
      }
    >
      {changes.length === 0 ? (
        <Empty>Nothing right now. Edits appear here as soon as you or an AI tool makes them.</Empty>
      ) : (
        <>
          <ChangeList
            folder={project.folder}
            source={{ kind: "uncommitted" }}
            changes={changes}
            select={unfinished ? undefined : { left, toggle }}
            action={
              unfinished
                ? undefined
                : {
                    name: "Discard this change",
                    run: (path) => propose({ type: "discard", paths: [path] }),
                    hide: (change) => change.kind === "conflicted",
                  }
            }
          />
          {!unfinished && !clashing && (
            <form onSubmit={commit} className="space-y-3 border-t border-line p-4">
              <label htmlFor="commit-message" className="block text-sm font-medium">
                What did you change?
              </label>
              <textarea
                id="commit-message"
                rows={2}
                value={message}
                onChange={(event) => writeMessage(event.target.value)}
                placeholder="Describe it in a few words"
                className="w-full rounded-lg border border-line bg-surface px-3 py-2 text-sm placeholder:text-muted"
              />
              <div className="flex flex-wrap items-center justify-between gap-3">
                <p className="text-sm text-muted">
                  A commit is a saved point in the project's history.
                </p>
                {project.commits.length > 0 && project.head.kind === "branch" && (
                  <Button
                    look="quiet"
                    disabled={busy || chosen.length === 0}
                    onClick={() => propose({ type: "addToLastCommit", paths: chosen })}
                  >
                    Add to the last commit
                  </Button>
                )}
                {usesKey ? (
                  <AskButton
                    about={{ kind: "changes", paths: chosen }}
                    question="Suggest a commit for these changes, with a clear message."
                  >
                    Suggest a message
                  </AskButton>
                ) : (
                  // Made here at once: an agent in its terminal can't fill in the box.
                  <Button
                    look="quiet"
                    disabled={chosen.length === 0}
                    onClick={() =>
                      writeMessage(describe(changes.filter(({ path }) => !left.has(path))))
                    }
                  >
                    Suggest a message
                  </Button>
                )}
                <Button
                  look="primary"
                  type="submit"
                  disabled={busy || !message.trim() || chosen.length === 0}
                >
                  Commit {count(chosen.length, "file")}
                </Button>
              </div>
            </form>
          )}
        </>
      )}
    </Section>
  );
}

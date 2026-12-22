import { type FormEvent, useState } from "react";
import type { Overview } from "../api";
import { useStore } from "../store";
import { AskButton } from "../ui/AskButton";
import { Button } from "../ui/Button";
import { ChangeList } from "../ui/ChangeList";
import { Empty, Section } from "../ui/Section";
import { count } from "../words";

/** An agent reads the changes itself, and can put its message into the box. */
const forAgent = (folder: string) =>
  "Read my uncommitted changes in the files below and write a commit message for them: a short " +
  "first line that says what the change does, in plain words, and more only if it needs explaining. " +
  `Put it in Branchboard with its suggest_commit_message tool, for the folder ${folder}. ` +
  "If you don't have that tool, just show me the message. Don't commit or change anything.";

/** Uncommitted changes, and what can be done with them. */
export function CommitBox({ project }: { project: Overview }) {
  const { propose, busy, commitMessage: message, writeMessage, offeredMessage } = useStore();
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
              {offeredMessage && (
                <div className="flex items-start gap-3 rounded-lg bg-sunken p-3 text-sm">
                  <p className="min-w-0 flex-1 break-words whitespace-pre-wrap">
                    Suggested: {offeredMessage}
                  </p>
                  <Button onClick={() => writeMessage(offeredMessage)}>Use it instead</Button>
                </div>
              )}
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
                <AskButton
                  always
                  about={{ kind: "changes", paths: chosen }}
                  question="Suggest a commit for these changes, with a clear message."
                  agentQuestion={forAgent(project.folder)}
                >
                  Suggest a message
                </AskButton>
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

import { CircleCheck, TriangleAlert } from "lucide-react";
import { type ReactNode, useState } from "react";
import * as api from "../api";
import type { Branch, FileChange, Overview, Review } from "../api";
import { ChangeList } from "../ui/ChangeList";
import { Notice } from "../ui/Notice";
import { Empty, Section } from "../ui/Section";
import { useLoad } from "../useLoad";
import { count } from "../words";

/** Files that can run programs, or bring in code from elsewhere. */
const runs =
  /(^|\/)(\.github\/workflows\/|\.husky\/|\.vscode\/|\.claude\/|makefile$|dockerfile|package\.json$|build\.rs$|build\.gradle|setup\.py$|pyproject\.toml$|cargo\.toml$|requirements.*\.txt$|go\.mod$|gemfile$|composer\.json$)|\.(sh|bat|ps1|cmd)$/i;
const tests = /(^|[/._-])(tests?|specs?|__tests__)([/._-]|$)/i;

type Point = { good: boolean; text: ReactNode };

function points({ changes, combining, worries }: Review, into: string): Point[] {
  const of = (test: (change: FileChange) => boolean) =>
    changes.filter(test).map((change) => change.path);
  const list: Point[] = [];
  if (combining.kind === "clean") {
    list.push({ good: true, text: `No clash with ${into}. The result can still have mistakes.` });
  } else if (combining.kind === "clashes") {
    const files = count(combining.files.length, "file");
    list.push({ good: false, text: `Clashes with ${into} in ${files}. You will have to decide.` });
  } else {
    list.push({ good: false, text: "The app can't tell whether it clashes." });
  }
  worries.forEach((text) => list.push({ good: false, text }));
  const deleted = of((change) => change.kind === "deleted");
  if (deleted.length) {
    list.push({ good: false, text: `Deletes ${count(deleted.length, "file")}.` });
  }
  const running = of((change) => runs.test(change.path));
  if (running.length) {
    const names = running.slice(0, 5).join(", ") + (running.length > 5 ? " and more" : "");
    list.push({
      good: false,
      text: `Changes what runs by itself, or which outside code is used: ${names}.`,
    });
  }
  const tested = of((change) => tests.test(change.path)).length > 0;
  list.push(
    tested
      ? { good: true, text: "Includes changes to tests." }
      : { good: false, text: "No tests were added or changed, going by the file names." },
  );
  return list;
}

const mine = [
  "It does what was asked for, and nothing else",
  "I looked at every changed file",
  "I tried it, or someone did",
];

/** What to look at before combining a branch, for work by someone or something else. */
export function ReviewBranch({ branch, project }: { branch: Branch; project: Overview }) {
  const { folder, head, branches } = project;
  const into = head.kind === "branch" ? head.name : "";
  const here = branches.find((item) => !item.online && item.name === into)?.commit;
  const { value, error } = useLoad(JSON.stringify([folder, branch.commit, here]), () =>
    api.reviewBranch(folder, branch.fullName),
  );
  const [ticked, setTicked] = useState<string[]>([]);

  if (error) {
    return (
      <div className="mt-6">
        <Notice tone="danger" detail={error.detail}>
          {error.message}
        </Notice>
      </div>
    );
  }
  if (!value) return <Empty>Loading…</Empty>;
  if (value.commits === 0) {
    return <Empty>Everything on this branch is already part of {into}.</Empty>;
  }
  return (
    <>
      <Section title={`Before you combine it into ${into}`}>
        <ul className="space-y-2 px-4 py-3 text-sm">
          {points(value, into).map(({ good, text }, index) => (
            <li key={index} className="flex gap-2">
              {good ? (
                <CircleCheck aria-label="Good" className="mt-0.5 size-4 shrink-0 text-good" />
              ) : (
                <TriangleAlert
                  aria-label="Look at this"
                  className="mt-0.5 size-4 shrink-0 text-caution"
                />
              )}
              <span className="min-w-0 break-words">{text}</span>
            </li>
          ))}
        </ul>
        <fieldset className="space-y-2 border-t border-line px-4 py-3 text-sm">
          <legend className="sr-only">Check these yourself</legend>
          {mine.map((text) => (
            <label key={text} className="flex w-fit items-center gap-2">
              <input
                type="checkbox"
                checked={ticked.includes(text)}
                onChange={() =>
                  setTicked(
                    ticked.includes(text)
                      ? ticked.filter((one) => one !== text)
                      : [...ticked, text],
                  )
                }
              />
              {text}
            </label>
          ))}
          <p className="text-xs text-muted">
            Only a reminder for you. These ticks aren't saved, and nothing here proves that the code
            is safe.
          </p>
        </fieldset>
      </Section>
      {value.base && (
        <Section
          title={`${count(value.changes.length, "file")} changed in ${count(value.commits, "commit")}`}
        >
          <ChangeList
            folder={folder}
            source={{ kind: "between", old: value.base, new: value.commit }}
            changes={value.changes}
          />
        </Section>
      )}
    </>
  );
}

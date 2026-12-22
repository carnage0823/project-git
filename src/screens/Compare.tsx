import { useState } from "react";
import * as api from "../api";
import type { Comparison, Overview, Side } from "../api";
import { BranchSelect } from "../ui/BranchSelect";
import { ChangeList } from "../ui/ChangeList";
import { CommitList } from "../ui/CommitList";
import { Notice } from "../ui/Notice";
import { Empty, Section } from "../ui/Section";
import { useLoad } from "../useLoad";
import { count, refName } from "../words";

/** A sensible first choice: the main branch, against the open or most recent one. */
function firstChoice({ branches, head }: Overview): [string, string] {
  const names = branches.map((branch) => branch.fullName);
  const main =
    ["refs/heads/main", "refs/heads/master"].find((name) => names.includes(name)) ?? names[0] ?? "";
  const open = head.kind === "branch" ? `refs/heads/${head.name}` : "";
  return [main, open && open !== main ? open : (names.find((name) => name !== main) ?? main)];
}

export function Compare({ project }: { project: Overview }) {
  const [[ours, theirs], choose] = useState(() => firstChoice(project));
  const { folder, branches } = project;
  const same = ours === theirs;
  const { value, error } = useLoad(
    JSON.stringify([folder, ours, theirs, project.readAt]),
    async () => (same ? null : { ours, theirs, result: await api.compare(folder, ours, theirs) }),
  );

  if (branches.length < 2) {
    return <Empty>There is only one branch, so there is nothing to compare yet.</Empty>;
  }
  return (
    <>
      <div className="flex flex-wrap gap-4">
        <BranchSelect
          label="First branch"
          branches={branches}
          value={ours}
          onChange={(name) => choose([name, theirs])}
        />
        <BranchSelect
          label="Second branch"
          branches={branches}
          value={theirs}
          onChange={(name) => choose([ours, name])}
        />
      </div>
      <p className="mt-3 text-sm text-muted">
        Shows what each branch did since they went separate ways. Changes that aren't committed yet
        are not included.
      </p>
      {error && (
        <div className="mt-4">
          <Notice tone="danger" detail={error.detail}>
            {error.message}
          </Notice>
        </div>
      )}
      {same && <Empty>Choose two different branches.</Empty>}
      {value && !same && (
        <Result
          folder={folder}
          result={value.result}
          names={[refName(value.ours), refName(value.theirs)]}
        />
      )}
    </>
  );
}

type ResultProps = { folder: string; result: Comparison; names: [string, string] };

function Result({ folder, result, names }: ResultProps) {
  const { ours, theirs, combining, base } = result;
  const theirPaths = new Set(theirs.changes.map((change) => change.path));
  const shared = ours.changes.filter((change) => theirPaths.has(change.path)).length;

  return (
    <>
      <div className="mt-4 space-y-2">
        {combining.kind === "clean" && (
          <Notice tone="good">
            These branches can be combined without a clash.
            {shared > 0 && ` Both changed ${count(shared, "file")}, but in different places.`}
          </Notice>
        )}
        {combining.kind === "clashes" && (
          <Notice tone="caution">
            Combining these needs your decision, because both changed the same place in:
            <ul className="mt-1 list-disc pl-5 break-all">
              {combining.files.map((file) => (
                <li key={file}>{file}</li>
              ))}
            </ul>
          </Notice>
        )}
        {combining.kind === "unknown" && (
          <Notice tone="caution">
            {base
              ? "Git couldn't tell whether these can be combined."
              : "These branches have no history in common, so they can't be combined as usual."}
          </Notice>
        )}
      </div>
      <SideView folder={folder} side={ours} base={base} name={names[0]} />
      <SideView folder={folder} side={theirs} base={base} name={names[1]} />
    </>
  );
}

type SideProps = { folder: string; side: Side; base: string | null; name: string };

function SideView({ folder, side, base, name }: SideProps) {
  return (
    <Section
      title={`Only on ${name}`}
      aside={
        <span className="text-sm text-muted">
          {count(side.commits.length, "commit")}, {count(side.changes.length, "changed file")}
        </span>
      }
    >
      {side.commits.length === 0 ? (
        <Empty>Nothing. Everything here is already on the other branch.</Empty>
      ) : (
        <>
          {base && (
            <ChangeList
              folder={folder}
              source={{ kind: "between", old: base, new: side.commit }}
              changes={side.changes}
            />
          )}
          <details className="border-t border-line">
            <summary className="cursor-pointer px-4 py-2 text-sm text-muted">Commits</summary>
            <CommitList folder={folder} commits={side.commits} />
          </details>
        </>
      )}
    </Section>
  );
}

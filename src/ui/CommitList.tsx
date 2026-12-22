import { ChevronRight, GitBranch, Tag } from "lucide-react";
import { useState } from "react";
import * as api from "../api";
import type { Commit } from "../api";
import { useStore } from "../store";
import { useLoad } from "../useLoad";
import { ago, count, refName, shortId } from "../words";
import { CommitActions } from "./CommitActions";
import { ChangeList } from "./ChangeList";
import { CommitGraph, graphWidth, layOut } from "./CommitGraph";
import { AskButton } from "./AskButton";
import { Notice } from "./Notice";
import { Empty } from "./Section";

type Props = {
  folder: string;
  commits: Commit[];
  notUploaded?: number;
  /** Draw lines that show where branches part and join. */
  graph?: boolean;
};

/** Commits, newest first. Each one opens to show what it changed. */
export function CommitList({ folder, commits, notUploaded = 0, graph = false }: Props) {
  const [open, setOpen] = useState<string | null>(null);
  const rows = graph ? layOut(commits) : [];
  const width = graphWidth(rows);

  return (
    <ol>
      {commits.map((commit, index) => (
        <li key={commit.id} className="border-line not-first:border-t">
          <button
            type="button"
            aria-expanded={open === commit.id}
            onClick={() => setOpen(open === commit.id ? null : commit.id)}
            className="flex w-full items-stretch gap-2 px-4 text-left text-sm hover:bg-sunken"
          >
            {rows[index] ? (
              <CommitGraph row={rows[index]} width={width} />
            ) : (
              <ChevronRight
                aria-hidden
                className={`size-4 shrink-0 self-center text-muted transition-transform ${open === commit.id ? "rotate-90" : ""}`}
              />
            )}
            <span className="min-w-0 flex-1 py-2.5">
              <span className="flex flex-wrap items-center gap-1.5 break-words">
                {commit.message || "(no message)"}
                {graph && commit.labels.map((label) => <Label key={label} fullName={label} />)}
              </span>
              <span className="mt-0.5 block text-xs text-muted">
                {commit.author}, {ago(commit.time)}{" "}
                <span className="font-mono">{shortId(commit.id)}</span>
                {commit.parents.length > 1 && <span className="ml-2">Combined two branches</span>}
                {index < notUploaded && <span className="ml-2 text-caution">Not uploaded</span>}
              </span>
            </span>
          </button>
          {open === commit.id && <Details folder={folder} id={commit.id} />}
        </li>
      ))}
    </ol>
  );
}

function Label({ fullName }: { fullName: string }) {
  const Icon = fullName.startsWith("refs/tags/") ? Tag : GitBranch;
  return (
    <span className="inline-flex max-w-48 items-center gap-1 rounded-full border border-line bg-canvas px-2 text-xs">
      <Icon aria-hidden className="size-3 shrink-0" />
      <span className="truncate">{refName(fullName)}</span>
    </span>
  );
}

function Details({ folder, id }: { folder: string; id: string }) {
  const propose = useStore((state) => state.propose);
  const { value, error } = useLoad(`${folder}\n${id}`, () => api.readCommit(folder, id));
  if (error) {
    return (
      <Notice tone="danger" detail={error.detail}>
        {error.message}
      </Notice>
    );
  }
  if (!value) return <Empty>Loading…</Empty>;
  const [, ...rest] = value.message.split("\n");
  const more = rest.join("\n").trim();
  return (
    <div className="border-t border-line bg-canvas">
      {more && <p className="px-4 pt-3 text-sm whitespace-pre-wrap">{more}</p>}
      <p className="px-4 pt-3 pb-1 text-xs text-muted">
        {count(value.changes.length, "file")} changed. Full commit ID:{" "}
        <span className="font-mono break-all select-all">{id}</span>
      </p>
      <CommitActions id={id} />
      <AskButton about={{ kind: "commit", id }} question="What did this commit change, and why?">
        Explain
      </AskButton>
      <ChangeList
        folder={folder}
        source={{ kind: "commit", id }}
        changes={value.changes}
        action={{
          name: "Bring back this version of the file",
          run: (path) => propose({ type: "restoreFile", id, path }),
          hide: (change) => change.kind === "deleted",
        }}
      />
    </div>
  );
}

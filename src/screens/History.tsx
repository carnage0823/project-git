import { useState } from "react";
import * as api from "../api";
import type { Overview } from "../api";
import { BranchSelect } from "../ui/BranchSelect";
import { Button } from "../ui/Button";
import { CommitList } from "../ui/CommitList";
import { Notice } from "../ui/Notice";
import { Empty } from "../ui/Section";
import { useLoad } from "../useLoad";

const PAGE = 100;

export function History({ project }: { project: Overview }) {
  const [start, setStart] = useState("");
  const [text, setText] = useState("");
  const [pages, setPages] = useState(1);
  const search = text.trim();
  const key = JSON.stringify([project.folder, start, search, pages, project.readAt]);

  const { value, error } = useLoad(key, async () => {
    const parts = await Promise.all(
      Array.from({ length: pages }, (_, page) =>
        api.readHistory(project.folder, { start: start || null, text: search, skip: page * PAGE }),
      ),
    );
    return parts.flat();
  });

  return (
    <>
      <div className="mb-4 flex flex-wrap items-end gap-3">
        <BranchSelect
          label="Show"
          branches={project.branches}
          value={start}
          onChange={(name) => {
            setStart(name);
            setPages(1);
          }}
          all="Every branch"
        />
        <input
          type="search"
          aria-label="Search commit messages"
          placeholder="Search messages"
          value={text}
          onChange={(event) => {
            setText(event.target.value);
            setPages(1);
          }}
          className="min-h-9 w-56 rounded-lg border border-line bg-surface px-3 text-sm placeholder:text-muted"
        />
      </div>
      {error ? (
        <Notice tone="danger" detail={error.detail}>
          {error.message}
        </Notice>
      ) : (
        <div className="overflow-hidden rounded-xl border border-line bg-surface">
          {!value ? (
            <Empty>Loading…</Empty>
          ) : value.length === 0 ? (
            <Empty>
              {search ? "No commit message contains that." : "Nothing has been committed yet."}
            </Empty>
          ) : (
            // Search results skip commits, so lines between them would mislead.
            <CommitList folder={project.folder} commits={value} graph={!search} />
          )}
        </div>
      )}
      {value?.length === pages * PAGE && (
        <Button className="mt-4" onClick={() => setPages(pages + 1)}>
          Show older commits
        </Button>
      )}
    </>
  );
}

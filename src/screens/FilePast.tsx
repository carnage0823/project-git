import * as api from "../api";
import type { Overview } from "../api";
import { CommitList } from "../ui/CommitList";
import { Empty } from "../ui/Section";
import { useLoad } from "../useLoad";
import { ago, shortId } from "../words";

type Props = { project: Overview; path: string };

const MAX_LINES = 5000;

/** Who last changed each line, with the reason they gave. */
export function Origins({ project, path }: Props) {
  const { value, error } = useLoad(`${project.folder}\n${path}\n${project.readAt}`, () =>
    api.readOrigins(project.folder, path),
  );
  if (error) return <Empty>{error.message}</Empty>;
  if (!value) return <Empty>Loading…</Empty>;
  if (value.length === 0) return <Empty>This file is empty.</Empty>;
  const shown = value.filter((origin) => origin.firstLine <= MAX_LINES);
  return (
    <>
      <ol className="divide-y divide-line overflow-hidden rounded-xl border border-line bg-surface">
        {shown.map((origin) => (
          <li key={origin.firstLine} className="flex max-sm:flex-col">
            <div className="w-56 shrink-0 px-3 py-1.5 text-xs text-muted">
              {origin.commit ? (
                <>
                  <span className="block break-words text-ink">{origin.message}</span>
                  {origin.author}, {ago(origin.time)}{" "}
                  <span className="font-mono">{shortId(origin.commit)}</span>
                </>
              ) : (
                "Not committed yet"
              )}
            </div>
            <pre
              // Long lines scroll, which must also work with the keyboard.
              tabIndex={0}
              aria-label={`Lines from ${origin.firstLine}`}
              className="min-w-0 flex-1 overflow-x-auto bg-canvas px-3 py-1.5 font-mono text-xs"
            >
              {origin.lines.join("\n")}
            </pre>
          </li>
        ))}
      </ol>
      {shown.length < value.length && <Empty>Only the first lines are shown.</Empty>}
    </>
  );
}

/** Commits that changed one file. Each opens to bring the file back from it. */
export function FileHistory({ project, path }: Props) {
  const { value, error } = useLoad(`${project.folder}\n${path}\n${project.readAt}`, () =>
    api.fileHistory(project.folder, path),
  );
  if (error) return <Empty>{error.message}</Empty>;
  if (!value) return <Empty>Loading…</Empty>;
  if (value.length === 0) return <Empty>This file has not been committed yet.</Empty>;
  return (
    <div className="overflow-hidden rounded-xl border border-line bg-surface">
      <CommitList folder={project.folder} commits={value} />
    </div>
  );
}

import type { Commit } from "../api";
import { ago, shortId } from "../words";

export function CommitList({ commits, notUploaded = 0 }: { commits: Commit[]; notUploaded?: number }) {
  return (
    <ol className="divide-y divide-line">
      {commits.map((commit, index) => (
        <li key={commit.id} className="px-4 py-2.5 text-sm">
          <div className="break-words">{commit.message || "(no message)"}</div>
          <div className="mt-0.5 text-xs text-muted">
            {commit.author}, {ago(commit.time)}{" "}
            <span className="font-mono select-all">{shortId(commit.id)}</span>
            {index < notUploaded && <span className="ml-2 text-caution">Not uploaded</span>}
          </div>
        </li>
      ))}
    </ol>
  );
}

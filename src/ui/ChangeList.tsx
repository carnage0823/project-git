import {
  ArrowRight,
  FileDiff,
  FilePlus,
  FileX,
  type LucideIcon,
  TriangleAlert,
} from "lucide-react";
import { useState } from "react";
import type { ChangeKind, FileChange } from "../api";
import { changeText, count } from "../words";
import { Button } from "./Button";

const PAGE = 100;

const looks: Record<ChangeKind, { Icon: LucideIcon; color: string }> = {
  new: { Icon: FilePlus, color: "text-good" },
  edited: { Icon: FileDiff, color: "text-caution" },
  deleted: { Icon: FileX, color: "text-danger" },
  renamed: { Icon: ArrowRight, color: "text-accent" },
  conflicted: { Icon: TriangleAlert, color: "text-danger" },
};

export function ChangeLabel({ kind }: { kind: ChangeKind }) {
  const { Icon, color } = looks[kind];
  return (
    <span className={`inline-flex w-22 shrink-0 items-center gap-1.5 text-xs font-medium ${color}`}>
      <Icon aria-hidden className="size-3.5" />
      {changeText[kind]}
    </span>
  );
}

export function ChangeList({ changes }: { changes: FileChange[] }) {
  const [limit, setLimit] = useState(PAGE);
  return (
    <>
      <ul className="divide-y divide-line">
        {changes.slice(0, limit).map((change) => (
          <li key={change.path} className="flex items-baseline gap-2 px-4 py-2 text-sm">
            <ChangeLabel kind={change.kind} />
            <span className="min-w-0 break-all">
              {change.path}
              {change.previousPath && (
                <span className="text-muted"> (was {change.previousPath})</span>
              )}
            </span>
          </li>
        ))}
      </ul>
      {changes.length > limit && (
        <Button look="quiet" className="m-2" onClick={() => setLimit(limit + PAGE * 5)}>
          Show more ({count(changes.length - limit, "file")} left)
        </Button>
      )}
    </>
  );
}

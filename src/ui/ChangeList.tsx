import {
  ArrowRight,
  ChevronRight,
  FileDiff as FileEdited,
  FilePlus,
  FileX,
  type LucideIcon,
  TriangleAlert,
} from "lucide-react";
import { useState } from "react";
import * as api from "../api";
import type { ChangeKind, DiffSource, FileChange } from "../api";
import { useStore } from "../store";
import { useLoad } from "../useLoad";
import { changeText, count } from "../words";
import { AskButton } from "./AskButton";
import { Button } from "./Button";
import { ClashEditor } from "./ClashEditor";
import { DiffView } from "./DiffView";
import { Notice } from "./Notice";
import { Empty } from "./Section";

const PAGE = 100;

const looks: Record<ChangeKind, { Icon: LucideIcon; color: string }> = {
  new: { Icon: FilePlus, color: "text-good" },
  edited: { Icon: FileEdited, color: "text-caution" },
  deleted: { Icon: FileX, color: "text-danger" },
  renamed: { Icon: ArrowRight, color: "text-accent" },
  conflicted: { Icon: TriangleAlert, color: "text-danger" },
};

export function ChangeLabel({ kind }: { kind: ChangeKind }) {
  const { Icon, color } = looks[kind];
  return (
    <span className={`inline-flex shrink-0 items-center gap-1.5 text-xs font-medium ${color}`}>
      <Icon aria-hidden className="size-3.5" />
      {changeText[kind]}
    </span>
  );
}

type Props = {
  folder: string;
  source: DiffSource;
  changes: FileChange[];
  /** What can be done with one file, shown when it is open. */
  action?: { name: string; run: (path: string) => void; hide?: (change: FileChange) => boolean };
  /** Adds a checkbox to each file. */
  select?: { left: ReadonlySet<string>; toggle: (path: string) => void };
};

/** Changed files. Each one opens to show its changed lines. */
export function ChangeList({ folder, source, changes, action, select }: Props) {
  const [limit, setLimit] = useState(PAGE);
  return (
    <>
      <ul className="divide-y divide-line">
        {changes.slice(0, limit).map((change) => (
          <ChangeRow
            key={change.path}
            folder={folder}
            source={source}
            change={change}
            action={action}
            select={select}
          />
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

type RowProps = Omit<Props, "changes"> & { change: FileChange };

function ChangeRow({ folder, source, change, action, select }: RowProps) {
  const busy = useStore((state) => state.busy);
  const [open, setOpen] = useState(false);
  return (
    <li>
      <div className="flex items-center hover:bg-sunken">
        {select && (
          <input
            type="checkbox"
            aria-label={`Include ${change.path}`}
            checked={!select.left.has(change.path)}
            onChange={() => select.toggle(change.path)}
            className="ml-4 shrink-0"
          />
        )}
        <button
          type="button"
          aria-expanded={open}
          onClick={() => setOpen(!open)}
          className="flex w-full items-center gap-2 px-4 py-2 text-left text-sm"
        >
          <ChevronRight
            aria-hidden
            className={`size-4 shrink-0 text-muted transition-transform ${open ? "rotate-90" : ""}`}
          />
          <span className="flex w-20 shrink-0">
            <ChangeLabel kind={change.kind} />
          </span>
          <span className="min-w-0 break-all">
            {change.path}
            {change.previousPath && (
              <span className="text-muted"> (was {change.previousPath})</span>
            )}
          </span>
        </button>
      </div>
      {open && (
        <>
          {(action || source.kind === "uncommitted") && change.kind !== "conflicted" && (
            <div className="flex flex-wrap gap-2 px-4 pb-2 empty:hidden">
              {action && !action.hide?.(change) && (
                <Button onClick={() => action.run(change.path)} disabled={busy}>
                  {action.name}
                </Button>
              )}
              {source.kind === "uncommitted" && (
                <AskButton
                  about={{ kind: "changes", paths: [change.path] }}
                  question="Explain this change."
                >
                  Explain
                </AskButton>
              )}
            </div>
          )}
          {change.kind === "conflicted" ? (
            <ClashEditor folder={folder} path={change.path} />
          ) : (
            <ChangeDiff folder={folder} source={source} change={change} />
          )}
        </>
      )}
    </li>
  );
}

function ChangeDiff({ folder, source, change }: Omit<RowProps, "action" | "select">) {
  // Uncommitted changes can differ every time the project is read again.
  const project = useStore((state) => state.project);
  const version = source.kind === "uncommitted" ? (project?.readAt ?? 0) : 0;
  const { value, error } = useLoad(JSON.stringify([folder, source, change, version]), () =>
    api.readDiff(folder, source, change),
  );
  if (error) {
    return (
      <Notice tone="danger" detail={error.detail}>
        {error.message}
      </Notice>
    );
  }
  return value ? <DiffView diff={value} /> : <Empty>Loading…</Empty>;
}

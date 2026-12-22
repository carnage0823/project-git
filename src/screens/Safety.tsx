import { ChevronRight } from "lucide-react";
import { useState } from "react";
import * as api from "../api";
import type { Overview, Snapshot } from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { ChangeList } from "../ui/ChangeList";
import { Notice } from "../ui/Notice";
import { Empty, Section } from "../ui/Section";
import { useLoad } from "../useLoad";
import { ago, count } from "../words";

/** What was done here, and earlier versions of uncommitted work. */
export function Safety({ project }: { project: Overview }) {
  const { undo, busy, snapshots: automatic, setSnapshots } = useStore();
  const { folder, readAt } = project;
  const done = useLoad(`${folder}\n${readAt}`, () => api.listDone(folder));
  const snapshots = useLoad(`${folder}\n${readAt}`, () => api.listSnapshots(folder));

  return (
    <>
      <Section title="Things you did here">
        {done.error ? (
          <Empty>{done.error.message}</Empty>
        ) : !done.value?.length ? (
          <Empty>Nothing yet. Actions you approve in this app are listed here.</Empty>
        ) : (
          <ul className="divide-y divide-line">
            {done.value.slice(0, 20).map((item) => (
              <li key={item.id} className="flex min-h-13 items-center gap-3 px-4 py-2 text-sm">
                <span className="min-w-0 flex-1 break-words">
                  {item.message} <span className="text-muted">{ago(item.time)}</span>
                </span>
                {item.canUndo ? (
                  <Button onClick={() => undo(item.id)} disabled={busy}>
                    Undo
                  </Button>
                ) : (
                  <span className="text-xs text-muted">
                    {item.undone ? "Already undone" : "Can't be undone"}
                  </span>
                )}
              </li>
            ))}
          </ul>
        )}
      </Section>

      <Section title="Safety copies of uncommitted work">
        {snapshots.error ? (
          <Empty>{snapshots.error.message}</Empty>
        ) : !snapshots.value?.length ? (
          <Empty>None yet. One is made when there are changes that aren't committed.</Empty>
        ) : (
          <ul className="divide-y divide-line">
            {snapshots.value.map((snapshot) => (
              <SnapshotRow key={snapshot.id} folder={folder} snapshot={snapshot} />
            ))}
          </ul>
        )}
      </Section>

      <label className="mt-4 flex w-fit items-center gap-2 text-sm">
        <input
          type="checkbox"
          checked={automatic}
          disabled={busy}
          onChange={(event) => setSnapshots(event.target.checked)}
        />
        Make a copy every 5 minutes while this project is open
      </label>
      <p className="mt-2 text-sm text-muted">
        Copies stay on this computer, inside the project's hidden Git folder, for up to 14 days. The
        newest 60 are kept. Files that usually hold passwords, such as .env, and files over 50 MB are
        never copied. A copy is always made before this app changes your files.
      </p>
    </>
  );
}

function SnapshotRow({ folder, snapshot }: { folder: string; snapshot: Snapshot }) {
  const [open, setOpen] = useState(false);
  return (
    <li>
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="flex w-full items-center gap-2 px-4 py-2.5 text-left text-sm hover:bg-sunken"
      >
        <ChevronRight
          aria-hidden
          className={`size-4 shrink-0 text-muted transition-transform ${open ? "rotate-90" : ""}`}
        />
        <span className="w-32 shrink-0 font-medium">{ago(snapshot.time)}</span>
        <span className="min-w-0 break-words text-muted">
          {snapshot.reason}, on {snapshot.branch}
        </span>
      </button>
      {open && <SnapshotFiles folder={folder} id={snapshot.id} />}
    </li>
  );
}

function SnapshotFiles({ folder, id }: { folder: string; id: string }) {
  const { propose, busy } = useStore();
  const { value, error } = useLoad(`${folder}\n${id}`, () => api.readCommit(folder, id));
  if (error) {
    return (
      <Notice tone="danger" detail={error.detail}>
        {error.message}
      </Notice>
    );
  }
  if (!value) return <Empty>Loading…</Empty>;
  return (
    <div className="border-t border-line bg-canvas">
      <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 text-sm">
        <span>{count(value.changes.length, "file")} had uncommitted changes then.</span>
        <Button onClick={() => propose({ type: "restoreSnapshot", id })} disabled={busy}>
          Bring back all of them
        </Button>
      </div>
      <ChangeList
        folder={folder}
        source={{ kind: "commit", id }}
        changes={value.changes}
        action={{
          name: "Bring back this file",
          run: (path) => propose({ type: "restoreSnapshot", id, paths: [path] }),
          hide: (change) => change.kind === "deleted",
        }}
      />
    </div>
  );
}

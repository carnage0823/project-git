import { useEffect, useState } from "react";
import * as api from "../api";
import type { AppError, Branch, Commit, Overview } from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { CommitList } from "../ui/CommitList";
import { Notice } from "../ui/Notice";
import { Empty, Section } from "../ui/Section";
import { uploadText } from "../words";

/** A branch that is not open in this folder. */
export function BranchView({ branch, project }: { branch: Branch; project: Overview }) {
  const { busy, propose, openProject } = useStore();
  const [commits, setCommits] = useState<Commit[] | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const { fullName, commit, openIn } = branch;
  const { folder } = project;

  useEffect(() => {
    let current = true;
    api.readCommits(folder, commit).then(
      (list) => current && setCommits(list),
      (reason) => current && setError(api.toAppError(reason)),
    );
    return () => {
      current = false;
    };
  }, [folder, commit]);

  return (
    <>
      <p className="text-sm text-muted">
        {branch.online ? "Online branch, as of the last check" : "Branch on this computer"}
      </p>
      <h1 className="text-2xl font-semibold tracking-tight break-words">{branch.name}</h1>
      {branch.upload && <p className="mt-1 text-sm text-muted">{uploadText(branch.upload)}.</p>}

      {!branch.online && (
        <div className="mt-4">
          {openIn ? (
            <Button onClick={() => openProject(openIn)} disabled={busy}>
              Go to its working folder
            </Button>
          ) : (
            <Button
              look="primary"
              onClick={() => propose({ type: "switchBranch", name: branch.name })}
              disabled={busy}
            >
              Switch to this branch
            </Button>
          )}
        </div>
      )}

      <Section title="Recent commits">
        {error ? (
          <Notice tone="danger" detail={error.detail}>
            {error.message}
          </Notice>
        ) : commits ? (
          <CommitList key={fullName} commits={commits} />
        ) : (
          <Empty>Loading…</Empty>
        )}
      </Section>
    </>
  );
}

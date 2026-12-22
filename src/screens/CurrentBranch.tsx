import { CloudDownload, FolderOpen } from "lucide-react";
import type { Overview } from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { ChangeList } from "../ui/ChangeList";
import { CommitList } from "../ui/CommitList";
import { Notice } from "../ui/Notice";
import { Empty, Section } from "../ui/Section";
import { ProjectAccount } from "./ProjectAccount";
import { count, headName, unfinishedText, uploadText } from "../words";

export function CurrentBranch({ project }: { project: Overview }) {
  const { head, changes, commits, upload, unfinished } = project;
  const { propose, checkOnline, showFolder, busy } = useStore();
  const clashes = changes.filter((change) => change.kind === "conflicted").length;

  return (
    <>
      <p className="text-sm break-all text-muted">{project.folder}</p>
      <h1 className="text-2xl font-semibold tracking-tight break-words">{headName(head)}</h1>
      <p className="mt-1 text-sm text-muted">
        {changes.length ? `${count(changes.length, "file")} changed` : "No changes since the last commit"}
        {head.kind === "branch" && `. ${uploadText(upload)}.`}
      </p>

      <div className="mt-4 flex flex-wrap gap-2">
        {upload.kind !== "noRemote" && (
          <Button onClick={checkOnline} disabled={busy}>
            <CloudDownload aria-hidden className="size-4" />
            Check for updates
          </Button>
        )}
        <Button look="quiet" onClick={() => showFolder(project.folder)}>
          <FolderOpen aria-hidden className="size-4" />
          Show folder
        </Button>
      </div>

      <ProjectAccount project={project} />

      <div className="mt-4 space-y-2 empty:hidden">
        {unfinished && (
          <Notice tone="caution">
            {unfinishedText[unfinished]}
            {clashes > 0 && ` ${count(clashes, "file")} changed on both sides and need a decision.`}
          </Notice>
        )}
        {head.kind === "detached" && (
          <Notice tone="caution">
            An older commit is open, not a branch. Create a branch here before doing new work, so it
            is easy to find again.
          </Notice>
        )}
        {project.shallow && (
          <Notice tone="caution">
            Only the latest part of this project's history is on this computer.
          </Notice>
        )}
      </div>

      <Section
        title="Changes that aren't committed yet"
        aside={
          changes.length > 0 &&
          clashes === 0 && (
            <Button
              look="quiet"
              disabled={busy}
              onClick={() => propose({ type: "discard", paths: changes.map(({ path }) => path) })}
            >
              Discard all
            </Button>
          )
        }
      >
        {changes.length ? (
          <ChangeList
            folder={project.folder}
            source={{ kind: "uncommitted" }}
            changes={changes}
            action={{
              name: "Discard this change",
              run: (path) => propose({ type: "discard", paths: [path] }),
              hide: (change) => change.kind === "conflicted",
            }}
          />
        ) : (
          <Empty>Nothing right now. Edits appear here as soon as you or an AI tool makes them.</Empty>
        )}
      </Section>

      <Section title="Recent commits">
        {commits.length ? (
          <CommitList
            folder={project.folder}
            commits={commits}
            notUploaded={upload.kind === "linked" && !upload.behind ? upload.ahead : 0}
          />
        ) : (
          <Empty>Nothing has been committed yet.</Empty>
        )}
      </Section>
    </>
  );
}

import * as api from "../api";
import type { Branch, Overview } from "../api";
import { useStore } from "../store";
import { ReviewBranch } from "./ReviewBranch";
import { AskButton } from "../ui/AskButton";
import { Button } from "../ui/Button";
import { CommitList } from "../ui/CommitList";
import { NameForm } from "../ui/NameForm";
import { Notice } from "../ui/Notice";
import { Empty, Section } from "../ui/Section";
import { useLoad } from "../useLoad";
import { uploadText } from "../words";

/** A branch that is not open in this folder. */
export function BranchView({ branch, project }: { branch: Branch; project: Overview }) {
  const { busy, propose, openProject, view } = useStore();
  const { commit, openIn } = branch;
  const { folder } = project;
  const { value: commits, error } = useLoad(
    `${folder}
${commit}`,
    () => api.readCommits(folder, commit),
  );

  return (
    <>
      <p className="text-sm text-muted">
        {branch.online ? "Online branch, as of the last check" : "Branch on this computer"}
      </p>
      <h1 className="text-2xl font-semibold tracking-tight break-words">{branch.name}</h1>
      {branch.upload && <p className="mt-1 text-sm text-muted">{uploadText(branch.upload)}.</p>}

      <div className="mt-4 flex flex-wrap gap-2">
        {!branch.online &&
          (openIn ? (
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
          ))}
        {project.head.kind === "branch" && (
          <Button
            onClick={() => propose({ type: "combine", branch: branch.fullName })}
            disabled={busy}
          >
            Combine into {project.head.name}
          </Button>
        )}
        {!branch.online && !openIn && (
          <Button
            look="quiet"
            onClick={() => propose({ type: "deleteBranch", name: branch.name })}
            disabled={busy}
          >
            Delete
          </Button>
        )}
        {branch.online && (
          <Button
            look="quiet"
            onClick={() => propose({ type: "deleteOnlineBranch", branch: branch.fullName })}
            disabled={busy}
          >
            Delete online
          </Button>
        )}
        {!branch.online && (
          <NameForm
            open="Rename"
            label="New name"
            submit={(to) =>
              propose({ type: "renameBranch", name: branch.name, to }, () =>
                view(`refs/heads/${to}`),
              )
            }
          />
        )}
        {!branch.online && !openIn && (
          <Button
            look="quiet"
            onClick={() => propose({ type: "addFolder", branch: branch.name, create: false })}
            disabled={busy}
          >
            Open in its own folder
          </Button>
        )}
        <AskButton
          about={{ kind: "branch", name: branch.fullName }}
          question="What does this branch change, compared with the open one? Is there anything I should check before combining them?"
        >
          Explain
        </AskButton>
      </div>

      {project.head.kind === "branch" && <ReviewBranch branch={branch} project={project} />}

      <Section title="Recent commits">
        {error ? (
          <Notice tone="danger" detail={error.detail}>
            {error.message}
          </Notice>
        ) : commits ? (
          <CommitList folder={folder} commits={commits} />
        ) : (
          <Empty>Loading…</Empty>
        )}
      </Section>
    </>
  );
}

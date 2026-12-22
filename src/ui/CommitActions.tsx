import { useStore } from "../store";
import { Button } from "./Button";
import { NameForm } from "./NameForm";

/** What can be done with one commit. The preview explains when something isn't possible. */
export function CommitActions({ id }: { id: string }) {
  const { propose, busy, project } = useStore();
  if (!project) return null;
  const branch = project.head.kind === "branch" ? project.head.name : null;
  return (
    <details className="px-4 py-1 text-sm">
      <summary className="w-fit cursor-pointer rounded text-muted">
        Do something with this commit
      </summary>
      <div className="flex flex-wrap gap-2 py-2">
        {branch && (
          <>
            <Button onClick={() => propose({ type: "reverseCommit", id })} disabled={busy}>
              Reverse it
            </Button>
            <Button onClick={() => propose({ type: "copyCommit", id })} disabled={busy}>
              Copy it to {branch}
            </Button>
          </>
        )}
        <Button onClick={() => propose({ type: "openCommit", id })} disabled={busy}>
          Look at this version
        </Button>
        <NameForm
          open="New branch from here"
          label="Name of the new branch"
          submit={(name) => propose({ type: "createBranch", name, startAt: id })}
        />
        <NameForm
          open="Mark as a version"
          label="Version, such as v1.0"
          submit={(name) => propose({ type: "createTag", name, id, message: "" })}
        />
        {branch && (
          <Button look="quiet" onClick={() => propose({ type: "goBackTo", id })} disabled={busy}>
            Go back to here
          </Button>
        )}
      </div>
    </details>
  );
}

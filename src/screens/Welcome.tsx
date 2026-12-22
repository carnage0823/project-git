import { FolderOpen } from "lucide-react";
import { APP_NAME } from "../brand";
import { useStore } from "../store";
import { Button } from "../ui/Button";

export function Welcome() {
  const { git, busy, error, checkGit, chooseProject } = useStore();
  const needsGit = error?.kind === "gitMissing" || error?.kind === "gitTooOld";

  return (
    <div className="mx-auto max-w-xl overflow-y-auto p-8 pt-[12vh]">
      <h1 className="text-3xl font-semibold tracking-tight">See what's happening in your project</h1>
      <p className="mt-3 text-muted">
        {APP_NAME} works on this computer. You don't need an account, and your files stay here.
      </p>

      {needsGit ? (
        <div className="mt-8">
          <p className="text-sm">
            Install Git from <span className="font-medium select-all">git-scm.com/downloads</span>,
            then check again.
          </p>
          <Button className="mt-3" onClick={checkGit} disabled={busy}>
            Check again
          </Button>
        </div>
      ) : (
        <Button look="primary" className="mt-8" onClick={chooseProject} disabled={busy || !git}>
          <FolderOpen aria-hidden className="size-4" />
          Open a project
        </Button>
      )}

      {git && (
        <p className="mt-10 text-xs text-muted">
          Using Git {git.major}.{git.minor}
        </p>
      )}
    </div>
  );
}

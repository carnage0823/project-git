import type { Overview } from "../api";
import { useStore } from "../store";
import { BranchView } from "./BranchView";
import { CurrentBranch } from "./CurrentBranch";
import { Sidebar } from "./Sidebar";

export function Project({ project }: { project: Overview }) {
  const viewing = useStore((state) => state.viewing);
  // It may have been deleted while it was on screen.
  const branch = project.branches.find((item) => item.fullName === viewing);

  return (
    <div className="flex min-h-0 flex-1">
      <Sidebar project={project} />
      <div className="min-w-0 flex-1 overflow-y-auto p-8">
        <div className="mx-auto max-w-3xl">
          {branch ? (
            <BranchView key={branch.fullName} branch={branch} project={project} />
          ) : (
            <CurrentBranch project={project} />
          )}
        </div>
      </div>
    </div>
  );
}

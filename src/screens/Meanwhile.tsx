import type { BranchNews, Overview } from "../api";
import * as api from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { Notice } from "../ui/Notice";
import { Section } from "../ui/Section";
import { useLoad } from "../useLoad";
import { ago, count, lastPart } from "../words";

function newsText({ what }: BranchNews) {
  switch (what.kind) {
    case "deleted":
      return "Deleted";
    case "new":
      return what.commits.length ? `New, with ${commitsText(what.commits.length)}` : "New branch";
    case "moved":
      if (what.rewritten) return "Earlier commits were changed or removed";
      return `${commitsText(what.commits.length)} added`;
  }
}

/** The list stops at 20. */
const commitsText = (n: number) => (n >= 20 ? "20 or more commits" : count(n, "commit"));

/** What others did since the person last looked, and work that clashes. */
export function Meanwhile({ project }: { project: Overview }) {
  const { news, dismissNews, labels, view } = useStore();
  const { folder, workingFolders, branches } = project;
  // Looked at again when a commit or the number of changed files differs in any folder.
  const state = workingFolders.map((item) => [item.folder, item.branch, item.changedFiles]);
  const { value: alerts } = useLoad(
    JSON.stringify([folder, state, branches.map((branch) => branch.commit)]),
    async () => (workingFolders.length > 1 ? api.clashAlerts(folder) : []),
  );
  const who = (path: string) =>
    labels[path] ? `${labels[path]} (${lastPart(path)})` : lastPart(path);

  return (
    <>
      {news && (
        <Section
          title="While you were away"
          aside={
            <Button look="quiet" onClick={dismissNews}>
              Got it
            </Button>
          }
        >
          <ul className="divide-y divide-line">
            {news.branches.map((item) => {
              const branch = branches.find((one) => !one.online && one.name === item.name);
              const isOpen = project.head.kind === "branch" && project.head.name === item.name;
              return (
                <li key={item.name} className="flex items-start gap-3 px-4 py-3 text-sm">
                  <div className="min-w-0 flex-1 break-words">
                    <span className="font-medium">{item.name}</span>
                    {item.openIn && <span className="text-muted"> in {who(item.openIn)}</span>}
                    <p>{newsText(item)}</p>
                    {item.what.kind !== "deleted" && item.what.commits.length > 0 && (
                      <ul className="mt-1 list-disc pl-5 text-muted">
                        {item.what.commits.slice(0, 3).map((commit) => (
                          <li key={commit.id}>{commit.message}</li>
                        ))}
                      </ul>
                    )}
                  </div>
                  {branch && !isOpen && (
                    <Button
                      aria-label={`Look at ${item.name}`}
                      onClick={() => view(branch.fullName)}
                    >
                      Look
                    </Button>
                  )}
                </li>
              );
            })}
          </ul>
          <p className="border-t border-line px-4 py-2 text-xs text-muted">
            Since you last looked, {ago(news.since)}.
          </p>
        </Section>
      )}
      {alerts && alerts.length > 0 && (
        <div className="mt-4 space-y-2">
          {alerts.map((alert) => (
            <Notice
              key={`${alert.one}\n${alert.other}\n${alert.committed}`}
              tone="caution"
              detail={alert.files.join("\n")}
            >
              {who(alert.one)} and {who(alert.other)}{" "}
              {alert.committed
                ? `have commits that will clash in ${count(alert.files.length, "file")} when you combine them.`
                : `are both changing ${count(alert.files.length, "file")} right now.`}
            </Notice>
          ))}
        </div>
      )}
    </>
  );
}

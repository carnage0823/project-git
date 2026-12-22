import {
  FolderTree,
  GitCompare,
  History as HistoryIcon,
  EyeOff,
  House,
  LifeBuoy,
  Wrench,
} from "lucide-react";
import type { Overview } from "../api";
import { type Tab, useStore } from "../store";
import { AssistantPanel } from "./AssistantPanel";
import { BranchView } from "./BranchView";
import { Compare } from "./Compare";
import { CurrentBranch } from "./CurrentBranch";
import { Files } from "./Files";
import { Hidden } from "./Hidden";
import { History } from "./History";
import { More } from "./More";
import { Safety } from "./Safety";
import { Sidebar } from "./Sidebar";

const tabs: { tab: Tab; name: string; Icon: typeof House }[] = [
  { tab: "now", name: "Now", Icon: House },
  { tab: "files", name: "Files", Icon: FolderTree },
  { tab: "history", name: "History", Icon: HistoryIcon },
  { tab: "compare", name: "Compare", Icon: GitCompare },
  { tab: "hidden", name: "Hidden", Icon: EyeOff },
  { tab: "safety", name: "Safety", Icon: LifeBuoy },
  { tab: "more", name: "More", Icon: Wrench },
];

export function Project({ project }: { project: Overview }) {
  const { viewing, tab, show, asking, wide } = useStore();
  // It may have been deleted while it was on screen.
  const branch = project.branches.find((item) => item.fullName === viewing);

  return (
    <div className="flex min-h-0 flex-1">
      {!wide && <Sidebar project={project} />}
      <div className={wide ? "hidden" : "flex min-w-0 flex-1 flex-col"}>
        <nav aria-label="Views" className="@container border-b border-line px-6 pt-2">
          <div className="flex gap-1 overflow-x-auto">
            {tabs.map(({ tab: name, name: label, Icon }) => {
              const selected = tab === name && !branch;
              return (
                <button
                  key={name}
                  type="button"
                  aria-current={selected ? "page" : undefined}
                  onClick={() => show(name)}
                  className={`-mb-px flex items-center gap-2 border-b-2 px-3 py-2 text-sm ${selected ? "border-accent font-medium" : "border-transparent text-muted hover:text-ink"}`}
                >
                  <Icon aria-hidden className="hidden size-4 @2xl:block" />
                  {label}
                </button>
              );
            })}
          </div>
        </nav>
        <div className="min-h-0 flex-1 overflow-y-auto p-8">
          <div className="mx-auto max-w-4xl">
            {!branch && tab !== "now" && (
              <h1 className="sr-only">{tabs.find((item) => item.tab === tab)?.name}</h1>
            )}
            {branch ? (
              <BranchView key={branch.fullName} branch={branch} project={project} />
            ) : tab === "files" ? (
              <Files project={project} />
            ) : tab === "history" ? (
              <History project={project} />
            ) : tab === "compare" ? (
              <Compare project={project} />
            ) : tab === "hidden" ? (
              <Hidden project={project} />
            ) : tab === "safety" ? (
              <Safety project={project} />
            ) : tab === "more" ? (
              <More project={project} />
            ) : (
              <CurrentBranch project={project} />
            )}
          </div>
        </div>
      </div>
      {asking && <AssistantPanel key={asking.number} project={project} />}
    </div>
  );
}

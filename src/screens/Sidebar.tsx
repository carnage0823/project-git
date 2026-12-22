import { Cloud, Folder, GitBranch, Plus } from "lucide-react";
import { type FormEvent, type ReactNode, useState } from "react";
import type { Branch, Overview } from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { count, lastPart, uploadText } from "../words";

const PAGE = 30;

export function Sidebar({ project }: { project: Overview }) {
  const { openProject, busy, labels } = useStore();
  const local = project.branches.filter((branch) => !branch.online);
  const online = project.branches.filter((branch) => branch.online);

  return (
    <nav
      aria-label="Branches and folders"
      className="w-64 shrink-0 overflow-y-auto border-r border-line p-3"
    >
      {project.workingFolders.length > 1 && (
        <Group title="Working folders">
          {project.workingFolders.map((item) => (
            <Row
              key={item.folder}
              icon={<Folder aria-hidden className="size-4" />}
              name={lastPart(item.folder)}
              label={labels[item.folder]}
              note={
                !item.exists
                  ? "Folder is missing"
                  : [item.branch, item.changedFiles && count(item.changedFiles, "changed file")]
                      .filter(Boolean)
                      .join(", ")
              }
              selected={item.current}
              disabled={busy || !item.exists}
              onClick={() => !item.current && openProject(item.folder)}
            />
          ))}
        </Group>
      )}
      <Branches title="Branches" branches={local} project={project} aside={<NewBranch />} />
      {online.length > 0 && (
        <Branches title="Online branches" branches={online} project={project} />
      )}
    </nav>
  );
}

type BranchesProps = {
  title: string;
  branches: Branch[];
  project: Overview;
  aside?: ReactNode;
};

function Branches({ title, branches, project, aside }: BranchesProps) {
  const { viewing, view } = useStore();
  const [limit, setLimit] = useState(PAGE);
  const current = project.head.kind === "branch" ? `refs/heads/${project.head.name}` : null;
  // The open branch always comes first, so it is never hidden by a long list.
  const ordered = [...branches].sort(
    (a, b) => Number(b.fullName === current) - Number(a.fullName === current),
  );

  return (
    <Group title={title} aside={aside}>
      {ordered.slice(0, limit).map((branch) => {
        const isCurrent = branch.fullName === current;
        return (
          <Row
            key={branch.fullName}
            icon={
              branch.online ? (
                <Cloud aria-hidden className="size-4" />
              ) : (
                <GitBranch aria-hidden className="size-4" />
              )
            }
            name={branch.name}
            note={isCurrent ? "You are here" : branch.upload ? uploadText(branch.upload) : null}
            selected={viewing === branch.fullName || (viewing === null && isCurrent)}
            onClick={() => view(isCurrent ? null : branch.fullName)}
          />
        );
      })}
      {branches.length === 0 && (
        <p className="px-2 text-xs text-muted">Branches appear after the first commit.</p>
      )}
      {branches.length > limit && (
        <Button look="quiet" onClick={() => setLimit(limit + PAGE)}>
          Show more ({branches.length - limit})
        </Button>
      )}
    </Group>
  );
}

function Group({
  title,
  aside,
  children,
}: {
  title: string;
  aside?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="mb-5" aria-label={title}>
      <div className="mb-1 flex min-h-8 flex-wrap items-center justify-between pl-2">
        <h2 className="text-xs font-semibold text-muted">{title}</h2>
        {aside}
      </div>
      {children}
    </section>
  );
}

type RowProps = {
  icon: ReactNode;
  name: string;
  label?: string;
  note: string | null;
  selected: boolean;
  disabled?: boolean;
  onClick: () => void;
};

function Row({ icon, name, label, note, selected, disabled, onClick }: RowProps) {
  return (
    <button
      type="button"
      aria-current={selected || undefined}
      disabled={disabled}
      onClick={onClick}
      className={`flex w-full items-start gap-2 rounded-lg px-2 py-1.5 text-left text-sm disabled:opacity-60 ${selected ? "bg-sunken font-medium" : "hover:bg-sunken"}`}
    >
      <span className="mt-0.5 shrink-0 text-muted">{icon}</span>
      <span className="min-w-0">
        <span className="block truncate" title={name}>
          {name}
        </span>
        {label && (
          <span className="mr-1 inline-block max-w-full truncate rounded-full border border-line bg-surface px-2 text-xs font-medium text-accent">
            {label}
          </span>
        )}
        {note && <span className="block text-xs font-normal text-muted">{note}</span>}
      </span>
    </button>
  );
}

function NewBranch() {
  const { propose, busy } = useStore();
  const [name, setName] = useState<string | null>(null);

  async function submit(event: FormEvent) {
    event.preventDefault();
    await propose({ type: "createBranch", name: (name ?? "").trim() });
    if (!useStore.getState().error) setName(null);
  }

  if (name === null) {
    return (
      <Button look="quiet" className="min-h-7! px-2! text-xs!" onClick={() => setName("")}>
        <Plus aria-hidden className="size-3.5" />
        New
      </Button>
    );
  }
  return (
    <form onSubmit={submit} className="my-1 flex w-full flex-col gap-2">
      <input
        autoFocus
        aria-label="Name of the new branch"
        value={name}
        onChange={(event) => setName(event.target.value)}
        placeholder="new-homepage"
        autoComplete="off"
        autoCapitalize="off"
        spellCheck={false}
        className="min-h-9 w-full rounded-lg border border-line bg-surface px-3 text-sm placeholder:text-muted"
      />
      <div className="flex gap-2">
        <Button type="submit" disabled={busy || !name.trim()}>
          Preview
        </Button>
        <Button look="quiet" onClick={() => setName(null)}>
          Cancel
        </Button>
      </div>
    </form>
  );
}

import { ChevronRight, File, Folder, Link2, X } from "lucide-react";
import { type ReactNode, useState } from "react";
import * as api from "../api";
import type { Entry, FileChange, Overview } from "../api";
import { Button } from "../ui/Button";
import { ChangeLabel } from "../ui/ChangeList";
import { CodeView } from "../ui/CodeView";
import { Notice } from "../ui/Notice";
import { Empty } from "../ui/Section";
import { AskButton } from "../ui/AskButton";
import { FileHistory, Origins } from "./FilePast";
import { HideFile } from "./Hidden";
import { useLoad } from "../useLoad";
import { ago, count, sizeText } from "../words";

const icons = { folder: Folder, file: File, link: Link2 };

export function Files({ project }: { project: Overview }) {
  const [path, setPath] = useState("");
  const [file, setFile] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [showIgnored, setShowIgnored] = useState(false);
  const changes = new Map(project.changes.map((change) => [change.path, change]));

  function openFolder(next: string) {
    setPath(next);
    setFile(null);
    setSearch("");
  }

  return (
    <>
      <div className="flex flex-wrap items-center gap-3">
        <Breadcrumbs project={project} path={path} open={openFolder} />
        <input
          type="search"
          aria-label="Find a file"
          placeholder="Find a file"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
          className="min-h-9 w-52 rounded-lg border border-line bg-surface px-3 text-sm placeholder:text-muted"
        />
      </div>

      <div className="mt-4 overflow-hidden rounded-xl border border-line bg-surface">
        {search.trim() ? (
          <Found project={project} text={search.trim()} open={setFile} selected={file} />
        ) : (
          <FolderList
            project={project}
            path={path}
            changes={changes}
            showIgnored={showIgnored}
            selected={file}
            open={(entry) =>
              entry.kind === "folder" ? openFolder(entry.path) : setFile(entry.path)
            }
          />
        )}
      </div>
      <label className="mt-3 flex w-fit items-center gap-2 text-sm text-muted">
        <input
          type="checkbox"
          checked={showIgnored}
          onChange={(event) => setShowIgnored(event.target.checked)}
        />
        Show files hidden from Git
      </label>

      {file && <Preview project={project} path={file} close={() => setFile(null)} />}
    </>
  );
}

type CrumbProps = { project: Overview; path: string; open: (path: string) => void };

function Breadcrumbs({ project, path, open }: CrumbProps) {
  const parts = path ? path.split("/") : [];
  return (
    <nav aria-label="Folder" className="flex min-w-0 flex-1 flex-wrap items-center text-sm">
      {[project.name, ...parts].map((name, index) => (
        <span key={index} className="flex items-center">
          {index > 0 && <ChevronRight aria-hidden className="size-4 text-muted" />}
          <button
            type="button"
            aria-current={index === parts.length ? "location" : undefined}
            onClick={() => open(parts.slice(0, index).join("/"))}
            className={`rounded px-1.5 py-1 hover:bg-sunken ${index === parts.length ? "font-semibold" : "text-muted"}`}
          >
            {name}
          </button>
        </span>
      ))}
    </nav>
  );
}

type FolderProps = {
  project: Overview;
  path: string;
  changes: Map<string, FileChange>;
  showIgnored: boolean;
  selected: string | null;
  open: (entry: Entry) => void;
};

function FolderList({ project, path, changes, showIgnored, selected, open }: FolderProps) {
  const { value, error } = useLoad(`${project.folder}\n${path}\n${project.readAt}`, () =>
    api.listFolder(project.folder, path),
  );
  if (error) return <Empty>{error.message}</Empty>;
  if (!value) return <Empty>Loading…</Empty>;
  const shown = value.filter((entry) => showIgnored || !entry.ignored);
  if (shown.length === 0) return <Empty>Nothing to show in this folder.</Empty>;

  return (
    <ul className="divide-y divide-line">
      {shown.map((entry) => {
        const change = changes.get(entry.path);
        const inside =
          entry.kind === "folder"
            ? project.changes.filter((item) => item.path.startsWith(`${entry.path}/`)).length
            : 0;
        return (
          <FileRow
            key={entry.path}
            kind={entry.kind}
            name={entry.name}
            faded={entry.ignored}
            selected={selected === entry.path}
            open={() => open(entry)}
          >
            {change && <ChangeLabel kind={change.kind} />}
            {inside > 0 && <span className="text-xs text-caution">{count(inside, "change")}</span>}
            {entry.ignored && <span className="text-xs text-muted">Hidden from Git</span>}
            <span className="hidden w-28 text-right text-xs text-muted sm:block">
              {entry.modified !== null && ago(entry.modified)}
            </span>
            <span className="hidden w-20 text-right text-xs text-muted sm:block">
              {entry.kind === "file" && sizeText(entry.size)}
            </span>
          </FileRow>
        );
      })}
    </ul>
  );
}

type FoundProps = {
  project: Overview;
  text: string;
  selected: string | null;
  open: (path: string) => void;
};

function Found({ project, text, selected, open }: FoundProps) {
  const { value, error } = useLoad(`${project.folder}\n${text}`, () =>
    api.findFiles(project.folder, text),
  );
  if (error) return <Empty>{error.message}</Empty>;
  if (!value) return <Empty>Searching…</Empty>;
  if (value.length === 0) return <Empty>No file has that in its name.</Empty>;
  return (
    <ul className="divide-y divide-line">
      {value.map((path) => (
        <FileRow
          key={path}
          kind="file"
          name={path}
          selected={selected === path}
          open={() => open(path)}
        />
      ))}
    </ul>
  );
}

type RowProps = {
  kind: Entry["kind"];
  name: string;
  faded?: boolean;
  selected: boolean;
  open: () => void;
  children?: ReactNode;
};

function FileRow({ kind, name, faded, selected, open, children }: RowProps) {
  const Icon = icons[kind];
  return (
    <li>
      <button
        type="button"
        aria-current={selected || undefined}
        onClick={open}
        className={`flex w-full items-center gap-3 px-4 py-2 text-left text-sm hover:bg-sunken ${selected ? "bg-sunken" : ""}`}
      >
        <Icon
          aria-label={kind}
          className={`size-4 shrink-0 ${kind === "folder" ? "text-accent" : "text-muted"}`}
        />
        <span className={`min-w-0 flex-1 break-all ${faded ? "text-muted" : ""}`}>{name}</span>
        {children}
      </button>
    </li>
  );
}

type PreviewProps = { project: Overview; path: string; close: () => void };

function Preview({ project, path, close }: PreviewProps) {
  const [view, setView] = useState<"text" | "origins" | "history">("text");
  const { value, error } = useLoad(`${project.folder}\n${path}\n${project.readAt}`, () =>
    api.previewFile(project.folder, path),
  );
  let content: ReactNode;
  if (error) content = <Notice tone="danger">{error.message}</Notice>;
  else if (!value) content = <Empty>Loading…</Empty>;
  else if (value.kind === "text") content = <CodeView path={path} text={value.text} />;
  else if (value.kind === "image")
    content = <img src={value.source} alt={path} className="mx-auto max-h-96 max-w-full p-4" />;
  else
    content = (
      <Empty>
        {value.kind === "tooLarge" ? "This file is too large to preview" : "This isn't a text file"}{" "}
        ({sizeText(value.size)}).
      </Empty>
    );

  return (
    <section aria-label={`Preview of ${path}`} className="mt-6">
      <div className="mb-2 flex items-center justify-between gap-3">
        <h2 className="min-w-0 font-semibold break-all">{path}</h2>
        <Button look="quiet" aria-label="Close preview" onClick={close}>
          <X aria-hidden className="size-4" />
        </Button>
      </div>
      <div className="flex flex-wrap items-start justify-between gap-2">
        <HideFile key={path} project={project} path={path} />
        <AskButton about={{ kind: "files", paths: [path] }} question="What is this file for?">
          Explain this file
        </AskButton>
      </div>
      <div className="mb-2 flex flex-wrap gap-2" role="group" aria-label="What to show">
        {(["text", "origins", "history"] as const).map((name) => (
          <Button
            key={name}
            look={view === name ? "secondary" : "quiet"}
            aria-pressed={view === name}
            onClick={() => setView(name)}
          >
            {{ text: "File", origins: "Who changed each line", history: "Earlier versions" }[name]}
          </Button>
        ))}
      </div>
      {view === "origins" ? (
        <Origins project={project} path={path} />
      ) : view === "history" ? (
        <FileHistory project={project} path={path} />
      ) : (
        <div className="overflow-hidden rounded-xl border border-line bg-surface">{content}</div>
      )}
    </section>
  );
}

import { type FormEvent, type ReactNode, useState } from "react";
import * as api from "../api";
import type { Commit, Overview } from "../api";
import coverage from "../coverage.json";
import { type Tab, useStore } from "../store";
import { BranchSelect } from "../ui/BranchSelect";
import { Button } from "../ui/Button";
import { Field, inputLook } from "../ui/Field";
import { NameForm } from "../ui/NameForm";
import { Empty, Section } from "../ui/Section";
import { useLoad } from "../useLoad";
import { ago, count, lastPart, shortId } from "../words";

type Props = { project: Overview };

/** `words` are what people may search for, including Git's own terms. */
type Tool = { title: string; about: string; words: string; body: (props: Props) => ReactNode };

const go = (tab: Tab, name: string) =>
  function Go() {
    const show = useStore((state) => state.show);
    return <Button onClick={() => show(tab)}>Open {name}</Button>;
  };

const tools: Tool[] = [
  {
    title: "Recover lost work",
    about: "Finds commits that no branch contains any more, such as from a deleted branch.",
    words: "reflog restore deleted branch undo missing",
    body: LostWork,
  },
  {
    title: "Find what broke it",
    about: "Tries versions between one that worked and one that doesn't, until it finds the cause.",
    words: "bisect bug search",
    body: StartSearch,
  },
  {
    title: "Join the latest commits into one",
    about: "Tidies up small commits before you upload them.",
    words: "squash tidy rebase interactive clean up",
    body: JoinCommits,
  },
  {
    title: "Change the last commit's message",
    about: "Only while it isn't uploaded.",
    words: "amend reword typo",
    body: ChangeMessage,
  },
  {
    title: "Move this branch onto another",
    about: "Makes your commits start from the newest version of another branch.",
    words: "rebase onto main",
    body: MoveOnto,
  },
  {
    title: "Working folders",
    about: "Open several branches at once, each in its own folder. Useful for one agent each.",
    words: "worktree parallel agent side by side",
    body: Folders,
  },
  {
    title: "Version marks",
    about: "Give a commit a lasting name, such as v1.0.",
    words: "tag release",
    body: Versions,
  },
  {
    title: "Reverse, copy or go back to a commit",
    about: "Open a commit in the history, then choose “Do something with this commit”.",
    words: "revert cherry-pick reset hard checkout detach restore old version file",
    body: go("history", "History"),
  },
  {
    title: "See who changed a line",
    about: "Choose a file, then “Who changed each line” or “Earlier versions”.",
    words: "blame annotate file history",
    body: go("files", "Files"),
  },
  {
    title: "Replace the online copy",
    about: "For when you changed commits that were already uploaded. Others may be affected.",
    words: "push force lease overwrite",
    body: () => <Simple action="replaceOnline" name="Preview replacing it" />,
  },
  {
    title: "Download the projects inside this one",
    about: "Some projects contain others, which Git calls submodules.",
    words: "submodule update init",
    body: () => <Simple action="getParts" name="Preview the download" />,
  },
  {
    title: "Disconnect from the online copy",
    about: "This computer forgets the address. The online copy stays.",
    words: "remote remove url address",
    body: () => <Simple action="disconnect" name="Preview disconnecting" />,
  },
  {
    title: "Advanced: let AI agents ask through this app",
    about: "Most people don't need this. Agents work, and you see what they did, without it.",
    words: "mcp connect claude code codex approve robot",
    body: ManageAgents,
  },
];

const statusText = { here: "In the app", planned: "Not yet", internal: "Works behind the scenes" };
type Status = keyof typeof statusText;

/** Everything that has no button of its own elsewhere, and what Git can do besides. */
export function More({ project }: Props) {
  const [text, setText] = useState("");
  const words = text.toLowerCase().replace(/^git /, "").split(/\s+/).filter(Boolean);
  const matches = (where: string) => words.every((word) => where.toLowerCase().includes(word));
  const found = tools.filter((tool) => matches(`${tool.title} ${tool.about} ${tool.words}`));
  const commands = coverage.filter(({ command, what }) => matches(`${command} ${what}`));

  return (
    <>
      <input
        type="search"
        aria-label="Search actions"
        placeholder="What do you want to do? A Git command works too"
        value={text}
        onChange={(event) => setText(event.target.value)}
        className={inputLook}
      />
      <div className="mt-4 divide-y divide-line overflow-hidden rounded-xl border border-line bg-surface empty:hidden">
        {found.map(({ title, about, body: Body }) => (
          <details key={title} className="group text-sm">
            <summary className="cursor-pointer px-4 py-3 hover:bg-sunken">
              <span className="font-medium">{title}</span>
              <span className="mt-0.5 block pl-4 text-muted">{about}</span>
            </summary>
            <div className="border-t border-line bg-canvas p-4">
              <WhenOpen>
                <Body project={project} />
              </WhenOpen>
            </div>
          </details>
        ))}
      </div>
      <Section title="Every Git command">
        <p className="px-4 py-3 text-sm text-muted">
          What the app covers so far. Commands that work behind the scenes are used by Git or this
          app, and have nothing to offer by hand.
        </p>
        {commands.length === 0 ? (
          <Empty>Nothing found.</Empty>
        ) : (
          <ul
            // So that it can be scrolled with the keyboard.
            tabIndex={0}
            aria-label="Git commands"
            className="max-h-96 divide-y divide-line overflow-y-auto border-t border-line"
          >
            {commands.map(({ command, what, where, status }) => (
              <li key={command} className="flex flex-wrap items-baseline gap-x-3 px-4 py-2 text-sm">
                <span className="w-36 shrink-0 font-mono text-xs">{command}</span>
                <span className="min-w-0 flex-1">
                  {what}
                  {where && <span className="text-muted"> ({where})</span>}
                </span>
                <span className={status === "here" ? "text-xs text-good" : "text-xs text-muted"}>
                  {statusText[status as Status]}
                </span>
              </li>
            ))}
          </ul>
        )}
      </Section>
    </>
  );
}

/** Loads the contents only once the person opens them. */
function WhenOpen({ children }: { children: ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <div
      ref={(element) => {
        const details = element?.closest("details");
        if (!details) return;
        const listen = () => details.open && setOpen(true);
        listen();
        details.addEventListener("toggle", listen);
        return () => details.removeEventListener("toggle", listen);
      }}
    >
      {open && children}
    </div>
  );
}

type SimpleProps = {
  action: "replaceOnline" | "getParts" | "disconnect";
  name: string;
};

function Simple({ action, name }: SimpleProps) {
  const { propose, busy } = useStore();
  return (
    <Button onClick={() => propose({ type: action })} disabled={busy}>
      {name}
    </Button>
  );
}

function ManageAgents() {
  const manageAgents = useStore((state) => state.manageAgents);
  return <Button onClick={() => manageAgents(true)}>Open the settings</Button>;
}

function LostWork({ project }: Props) {
  const propose = useStore((state) => state.propose);
  const { value, error } = useLoad(`${project.folder}\n${project.readAt}`, () =>
    api.lostWork(project.folder),
  );
  if (error) return <Empty>{error.message}</Empty>;
  if (!value) return <Empty>Looking…</Empty>;
  if (!value.length) {
    return (
      <p>
        Nothing is lost: every commit that Git remembers is on a branch. For changes that were never
        committed, look under Safety.
      </p>
    );
  }
  return (
    <>
      <p>
        Give one a branch to bring it back, together with the commits before it. Git clears most of
        these after some weeks.
      </p>
      <ul className="mt-3 space-y-2">
        {value.map((commit) => (
          <li key={commit.id} className="flex flex-wrap items-center justify-between gap-2">
            <span className="min-w-0 break-words">
              {commit.message || "(no message)"}{" "}
              <span className="text-xs text-muted">
                {commit.author}, {ago(commit.time)} {shortId(commit.id)}
              </span>
            </span>
            <NameForm
              open="Bring back"
              label="Name for its branch"
              submit={(name) => propose({ type: "createBranch", name, startAt: commit.id })}
            />
          </li>
        ))}
      </ul>
    </>
  );
}

function useBranchCommits(project: Overview) {
  const branch = project.head.kind === "branch" ? `refs/heads/${project.head.name}` : null;
  return useLoad(`${project.folder}\n${branch}\n${project.readAt}`, async () =>
    branch ? api.readHistory(project.folder, { start: branch, text: "", skip: 0 }) : [],
  );
}

type PickProps = {
  label: string;
  commits: Commit[];
  value: string;
  onChange: (id: string) => void;
};

function PickCommit({ label, commits, value, onChange }: PickProps) {
  return (
    <label className="block">
      <span className="mb-1 block font-medium">{label}</span>
      <select
        className={inputLook}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      >
        <option value="">Choose a commit</option>
        {commits.map((commit) => (
          <option key={commit.id} value={commit.id}>
            {commit.message} ({ago(commit.time)})
          </option>
        ))}
      </select>
    </label>
  );
}

function StartSearch({ project }: Props) {
  const { propose, busy, show } = useStore();
  const { value: commits, error } = useBranchCommits(project);
  const [works, setWorks] = useState("");
  const [broken, setBroken] = useState("");
  if (error) return <Empty>{error.message}</Empty>;
  if (!commits) return <Empty>Loading…</Empty>;
  if (commits.length < 2) return <p>Open a branch with at least two commits first.</p>;
  const last = broken || (commits[0]?.id ?? "");
  return (
    <div className="space-y-3">
      <PickCommit label="It worked here" commits={commits} value={works} onChange={setWorks} />
      <PickCommit label="It is broken here" commits={commits} value={last} onChange={setBroken} />
      <Button
        disabled={busy || !works}
        onClick={() => propose({ type: "startSearch", works, broken: last }, () => show("now"))}
      >
        Preview
      </Button>
    </div>
  );
}

/** How many of the newest commits are not uploaded, as far as the app can tell. */
function ownCommits({ commits, upload }: Overview) {
  return upload.kind === "linked" ? commits.slice(0, upload.ahead) : commits;
}

function JoinCommits({ project }: Props) {
  const { propose, busy } = useStore();
  const commits = ownCommits(project);
  const [first, setFirst] = useState("");
  const [message, setMessage] = useState("");
  if (commits.length < 2) {
    return <p>There are fewer than two commits here that aren't uploaded yet.</p>;
  }
  const number = commits.findIndex((commit) => commit.id === first) + 1;
  function submit(event: FormEvent) {
    event.preventDefault();
    void propose({ type: "joinCommits", first, message }, () => {
      setFirst("");
      setMessage("");
    });
  }
  return (
    <form onSubmit={submit} className="space-y-3">
      <PickCommit
        label="From the newest back to"
        commits={commits.slice(1)}
        value={first}
        onChange={setFirst}
      />
      <Field
        label="Message for the joined commit"
        value={message}
        onChange={(event) => setMessage(event.target.value)}
      />
      <Button type="submit" disabled={busy || !first || !message.trim()}>
        {number ? `Preview joining ${count(number, "commit")}` : "Preview"}
      </Button>
    </form>
  );
}

function ChangeMessage({ project }: Props) {
  const { propose, busy } = useStore();
  const [last] = ownCommits(project);
  const [message, setMessage] = useState(last?.message ?? "");
  if (!last) return <p>There is no commit here that isn't uploaded yet.</p>;
  return (
    <form
      className="space-y-3"
      onSubmit={(event) => {
        event.preventDefault();
        void propose({ type: "changeMessage", message });
      }}
    >
      <label className="block">
        <span className="mb-1 block font-medium">New message</span>
        <textarea
          rows={3}
          value={message}
          onChange={(event) => setMessage(event.target.value)}
          className={`${inputLook} py-2`}
        />
      </label>
      <Button type="submit" disabled={busy || !message.trim()}>
        Preview
      </Button>
    </form>
  );
}

function MoveOnto({ project }: Props) {
  const { propose, busy } = useStore();
  const [branch, setBranch] = useState("");
  const { head } = project;
  if (head.kind !== "branch") return <p>Open the branch that you want to move first.</p>;
  const others = project.branches.filter((item) => item.fullName !== `refs/heads/${head.name}`);
  if (!others.length) return <p>There is no other branch.</p>;
  const chosen = branch || (others[0]?.fullName ?? "");
  return (
    <div className="flex flex-wrap items-end gap-3">
      <BranchSelect
        label={`Move ${head.name} onto`}
        branches={others}
        value={chosen}
        onChange={setBranch}
      />
      <Button onClick={() => propose({ type: "moveOnto", branch: chosen })} disabled={busy}>
        Preview
      </Button>
    </div>
  );
}

function Folders({ project }: Props) {
  const { propose, busy, openProject } = useStore();
  return (
    <>
      <ul className="space-y-2">
        {project.workingFolders.map((item, index) => (
          <li key={item.folder} className="flex flex-wrap items-center gap-2">
            <span className="min-w-0 flex-1 break-all">
              <span className="font-medium">{lastPart(item.folder)}</span>
              <span className="block text-xs text-muted">
                {item.exists ? item.folder : `${item.folder} (missing)`}
                {item.branch && `, on ${item.branch}`}
              </span>
            </span>
            {item.current ? (
              <span className="text-xs text-muted">Open now</span>
            ) : (
              <>
                {item.exists && (
                  <Button
                    onClick={() => openProject(item.folder)}
                    disabled={busy}
                    aria-label={`Open ${lastPart(item.folder)}`}
                  >
                    Open
                  </Button>
                )}
                {index > 0 && (
                  <Button
                    look="quiet"
                    onClick={() => propose({ type: "removeFolder", folder: item.folder })}
                    disabled={busy}
                    aria-label={`Remove ${lastPart(item.folder)}`}
                  >
                    Remove
                  </Button>
                )}
              </>
            )}
          </li>
        ))}
      </ul>
      <div className="mt-3">
        <NameForm
          open="New folder with a new branch"
          label="Name of the new branch"
          submit={(branch) => propose({ type: "addFolder", branch, create: true })}
        />
      </div>
      <p className="mt-2 text-muted">
        For a branch that exists, open its page and choose “Open in its own folder”.
      </p>
    </>
  );
}

function Versions({ project }: Props) {
  const { propose, busy } = useStore();
  const { value, error } = useLoad(`${project.folder}\n${project.readAt}`, () =>
    api.versionMarks(project.folder),
  );
  if (error) return <Empty>{error.message}</Empty>;
  if (!value) return <Empty>Loading…</Empty>;
  return (
    <>
      {value.length === 0 && <p>No version is marked yet.</p>}
      <ul className="space-y-2">
        {value.map((mark) => (
          <li key={mark.name} className="flex flex-wrap items-center gap-2">
            <span className="min-w-0 flex-1 break-words">
              <span className="font-medium">{mark.name}</span>{" "}
              <span className="text-muted">
                {mark.message}, {ago(mark.time)}
              </span>
            </span>
            {project.upload.kind !== "noRemote" && (
              <Button
                onClick={() => propose({ type: "uploadTag", name: mark.name })}
                disabled={busy}
                aria-label={`Upload ${mark.name}`}
              >
                Upload
              </Button>
            )}
            <Button
              look="quiet"
              onClick={() => propose({ type: "deleteTag", name: mark.name })}
              disabled={busy}
              aria-label={`Remove ${mark.name}`}
            >
              Remove
            </Button>
          </li>
        ))}
      </ul>
      {project.commits.length > 0 && (
        <div className="mt-3">
          <NameForm
            open="Mark the newest commit"
            label="Version, such as v1.0"
            submit={(name) => propose({ type: "createTag", name, id: "HEAD", message: "" })}
          />
        </div>
      )}
    </>
  );
}

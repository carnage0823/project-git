import { GitBranch } from "lucide-react";
import { type FormEvent, useState } from "react";
import type { Head, RepositoryInfo } from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";

function headText(head: Head) {
  switch (head.kind) {
    case "branch":
      return { title: head.name, note: "The branch you are on now" };
    case "noCommitsYet":
      return { title: head.branch, note: "Nothing has been committed here yet" };
    case "detached":
      return {
        title: `Commit ${head.commit.slice(0, 7)}`,
        note: "An older commit is open, not a branch. Create a branch here to keep new work safe.",
      };
  }
}

export function Project({ repository }: { repository: RepositoryInfo }) {
  const { busy, propose } = useStore();
  const [name, setName] = useState("");
  const current = headText(repository.head);

  function submit(event: FormEvent) {
    event.preventDefault();
    void propose({ type: "createBranch", name: name.trim() });
  }

  return (
    <div className="mx-auto max-w-2xl">
      <h1 className="text-2xl font-semibold tracking-tight break-words">{repository.name}</h1>
      <p className="mt-1 text-sm break-all text-muted">{repository.folder}</p>

      <section className="mt-8 flex items-start gap-3 rounded-xl border border-line bg-surface p-5">
        <GitBranch aria-hidden className="mt-1 size-5 shrink-0 text-accent" />
        <div className="min-w-0">
          <h2 className="font-semibold break-words">{current.title}</h2>
          <p className="mt-0.5 text-sm text-muted">{current.note}</p>
        </div>
      </section>

      <form onSubmit={submit} className="mt-8">
        <label htmlFor="branch-name" className="font-semibold">
          Create a branch
        </label>
        <p id="branch-help" className="mt-1 text-sm text-muted">
          A branch is a separate line of work. You'll see what will happen before anything changes.
        </p>
        <div className="mt-3 flex gap-2">
          <input
            id="branch-name"
            aria-describedby="branch-help"
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="new-homepage"
            autoComplete="off"
            autoCapitalize="off"
            spellCheck={false}
            className="min-h-9 min-w-0 flex-1 rounded-lg border border-line bg-surface px-3 text-sm placeholder:text-muted"
          />
          <Button type="submit" disabled={busy || !name.trim()}>
            Preview
          </Button>
        </div>
      </form>
    </div>
  );
}

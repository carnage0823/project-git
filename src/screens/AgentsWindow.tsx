import { useEffect, useState } from "react";
import * as api from "../api";
import type { AgentKind, AgentStatus, AppError } from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { Notice } from "../ui/Notice";
import { Window } from "../ui/Window";

const kinds: { kind: AgentKind; name: string; where: string }[] = [
  {
    kind: "claudeCode",
    name: "Claude Code",
    where:
      "Inside this app it connects by itself. For another terminal, paste this there once and press Enter.",
  },
  {
    kind: "codex",
    name: "Codex",
    where: "Paste it at the end of the file .codex/config.toml in your home folder.",
  },
  {
    kind: "other",
    name: "Another agent",
    where: "Paste it into the agent's settings for MCP servers. Names may differ slightly.",
  },
];

/** Lets AI agents outside the app see the open project and ask for changes. */
export function AgentsWindow() {
  const manageAgents = useStore((state) => state.manageAgents);
  const [status, setStatus] = useState<AgentStatus | null>(null);
  const [copied, setCopied] = useState<AgentKind | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [busy, setBusy] = useState(false);

  async function attempt(step: () => Promise<unknown>) {
    setBusy(true);
    setError(null);
    try {
      await step();
    } catch (reason) {
      setError(api.toAppError(reason));
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => {
    void attempt(async () => setStatus(await api.agentStatus()));
  }, []);

  const problem = error ?? status?.problem;
  return (
    <Window
      title="AI agents"
      description="Let tools such as Claude Code or Codex see the project that is open here, and ask you before they change something in Git."
      close={() => manageAgents(false)}
    >
      {problem && (
        <div className="mt-4">
          <Notice tone="danger" detail={problem.detail}>
            {problem.message}
          </Notice>
        </div>
      )}
      <label className="mt-4 flex w-fit items-center gap-2 text-sm font-medium">
        <input
          type="checkbox"
          checked={status?.on ?? false}
          disabled={busy || !status}
          onChange={(event) => {
            const on = event.target.checked;
            void attempt(async () => setStatus(await api.turnAgents(on)));
          }}
        />
        Let agents on this computer connect
      </label>
      <ul className="mt-3 list-disc space-y-1 pl-5 text-sm text-muted">
        <li>They see names of files, branches and folders, and recent commit messages.</li>
        <li>They can ask for a change. Only you can approve it.</li>
        <li>
          An agent with its own terminal can still change the project without asking. The app shows
          you what it did, but can't stop it.
        </li>
      </ul>

      {status?.on && !status.problem && (
        <>
          <h3 className="mt-6 text-sm font-semibold">Connect an agent</h3>
          <ul className="mt-2 space-y-2">
            {kinds.map(({ kind, name, where }) => (
              <li
                key={kind}
                className="flex flex-wrap items-center gap-3 rounded-xl border border-line p-4 text-sm"
              >
                <span className="min-w-0 flex-1">
                  <span className="block font-medium">{name}</span>
                  <span className="block text-muted">
                    {copied === kind ? `Copied. ${where}` : where}
                  </span>
                </span>
                <Button
                  disabled={busy}
                  aria-label={`Copy setup for ${name}`}
                  onClick={() =>
                    attempt(async () => {
                      await api.copyAgentSetup(kind);
                      setCopied(kind);
                    })
                  }
                >
                  Copy setup
                </Button>
              </li>
            ))}
          </ul>
          <p className="mt-3 text-sm text-muted">
            The setup contains a secret code. Don't share it.{" "}
            <button
              type="button"
              className="cursor-pointer rounded text-accent underline"
              disabled={busy}
              onClick={() =>
                attempt(async () => {
                  setStatus(await api.renewAgentCode());
                  setCopied(null);
                })
              }
            >
              Make a new code
            </button>{" "}
            to disconnect every agent.
          </p>
        </>
      )}
    </Window>
  );
}

import { useEffect, useState } from "react";
import * as api from "../api";
import type { AgentKind, AgentProgram, AgentStatus, AppError } from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { Notice } from "../ui/Notice";
import { Window } from "../ui/Window";

const programs: { program: AgentProgram; name: string }[] = [
  { program: "claudeCode", name: "Claude Code" },
  { program: "codex", name: "Codex" },
];

const byHand: { kind: AgentKind; name: string; where: string }[] = [
  { kind: "claudeCode", name: "Claude Code", where: "Paste it into a terminal and press Enter." },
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

/** Lets AI agents see the open project and ask for changes. One click for those the app knows. */
export function AgentsWindow() {
  const manageAgents = useStore((state) => state.manageAgents);
  const [status, setStatus] = useState<AgentStatus | null>(null);
  const [installed, setInstalled] = useState<AgentProgram[] | null>(null);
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
    }
    // Part of it may have worked.
    try {
      setStatus(await api.agentStatus());
    } catch (reason) {
      setError(api.toAppError(reason));
    }
    setBusy(false);
  }

  useEffect(() => {
    void attempt(async () => setInstalled(await api.installedAgents()));
  }, []);

  const problem = error ?? status?.problem;
  const found = programs.filter(({ program }) => installed?.includes(program));

  return (
    <Window
      title="Let AI agents ask through this app"
      description="An agent can then see the project that is open here, and ask for your approval in this window. Most people don't need this."
      close={() => manageAgents(false)}
    >
      {problem && (
        <div className="mt-4">
          <Notice tone="danger" detail={problem.detail}>
            {problem.message}
          </Notice>
        </div>
      )}
      {!installed || !status ? (
        !problem && <p className="mt-4 text-sm text-muted">Looking for your agents…</p>
      ) : (
        <ul className="mt-4 space-y-2 text-sm">
          {found.length === 0 && <li>Neither Claude Code nor Codex was found on this computer.</li>}
          {found.map(({ program, name }) => {
            const connected = status.on && status.connected.includes(program);
            return (
              <li
                key={program}
                className="flex flex-wrap items-center gap-3 rounded-xl border border-line p-4"
              >
                <span className="min-w-0 flex-1">
                  <span className="block font-medium">{name}</span>
                  {connected && (
                    <span className="block text-good">
                      Connected. If it is already open, close it and start it again.
                    </span>
                  )}
                </span>
                {!connected && (
                  <Button
                    look="primary"
                    disabled={busy}
                    onClick={() => attempt(() => api.connectAgent(program))}
                  >
                    Connect {name}
                  </Button>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {status && (status.on || status.connected.length > 0) && (
        <div className="mt-3 flex flex-wrap items-center gap-3 text-sm">
          <p className="min-w-0 flex-1 text-muted">Agents on this computer can connect.</p>
          <Button disabled={busy} onClick={() => attempt(api.disconnectAgents)}>
            Disconnect
          </Button>
        </div>
      )}
      <p className="mt-4 text-sm text-muted">
        Connecting adds this app to the agent's own settings. Only you can approve what it asks for
        here, but an agent can still change the project in its own terminal.
      </p>

      <details className="mt-4 text-sm">
        <summary className="w-fit cursor-pointer rounded text-muted">
          Set up another agent by hand
        </summary>
        <ul className="mt-2 space-y-2">
          {byHand.map(({ kind, name, where }) => (
            <li
              key={kind}
              className="flex flex-wrap items-center gap-3 rounded-xl border border-line p-4"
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
        <p className="mt-3 text-muted">
          The setup contains a secret code. Don't share it. If someone saw it,{" "}
          <button
            type="button"
            className="cursor-pointer rounded text-accent underline"
            disabled={busy}
            onClick={() =>
              attempt(async () => {
                await api.renewAgentCode();
                setCopied(null);
              })
            }
          >
            make a new code
          </button>
          . Agents set up by hand then need the new one.
        </p>
      </details>
    </Window>
  );
}

import { useEffect, useRef, useState } from "react";
import * as api from "../api";
import type { About, AgentProgram, AgentStatus, AppError } from "../api";
import {
  agentKey,
  showAgent,
  startAgent,
  stopAgent,
  suggestToAgent,
  useAgentStates,
} from "../agentTerminal";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { Notice } from "../ui/Notice";
import { lastPart } from "../words";

const programNames: Record<AgentProgram, string> = {
  claudeCode: "Claude Code",
  codex: "Codex",
};

const MAX_NAMED = 20;

/** The question of a help button, in words that an agent can use to find what it is about. */
function forAgent(about: About, question: string) {
  switch (about.kind) {
    case "project":
      return question;
    case "commit":
      return `${question} (commit ${about.id})`;
    case "branch":
      return `${question} (branch ${about.name})`;
    case "clash":
      return `${question} (file ${about.path})`;
    case "changes":
    case "files": {
      const named = about.paths.slice(0, MAX_NAMED).join(", ");
      const more = about.paths.length - MAX_NAMED;
      return `${question} (${named}${more > 0 ? `, and ${more} more` : ""})`;
    }
  }
}

type Props = {
  folder: string;
  program: AgentProgram;
  /** Null while the app is still looking. */
  installed: boolean | null;
};

/** The person's own agent, with its own sign-in, in a terminal inside the window. */
export default function AgentPanel({ folder, program, installed }: Props) {
  const { asking, manageAgents, managingAgents } = useStore();
  const key = agentKey(program, folder);
  const state = useAgentStates((states) => states[key]);
  const place = useRef<HTMLDivElement>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [starting, setStarting] = useState(false);
  const [question, setQuestion] = useState(
    asking?.question ? forAgent(asking.about, asking.question) : "",
  );
  const [link, setLink] = useState<AgentStatus | null>(null);
  const name = programNames[program];

  useEffect(() => (place.current ? showAgent(place.current, key) : undefined), [key]);

  useEffect(() => {
    // Only used for a hint.
    if (!managingAgents) api.agentStatus().then(setLink, () => {});
  }, [managingAgents]);

  async function attempt(step: () => Promise<void>) {
    setStarting(true);
    setError(null);
    try {
      await step();
    } catch (reason) {
      setError(api.toAppError(reason));
    } finally {
      setStarting(false);
    }
  }

  const start = (resume: boolean) =>
    attempt(async () => {
      if (place.current) await startAgent(place.current, program, folder, resume);
    });

  return (
    <>
      {error && (
        <div className="p-4">
          <Notice tone="danger" detail={error.detail}>
            {error.message}
          </Notice>
        </div>
      )}
      {question && (
        <div className="flex items-center gap-2 border-b border-line px-4 py-2 text-sm">
          <p className="min-w-0 flex-1 truncate" title={question}>
            {question}
          </p>
          <Button
            disabled={state !== "running"}
            onClick={() => {
              suggestToAgent(key, question);
              setQuestion("");
            }}
          >
            Fill in
          </Button>
        </div>
      )}
      {state !== "running" && (
        <div className="space-y-3 p-4 text-sm">
          {installed === false ? (
            <p>
              {name} isn't installed on this computer. Install it as its maker describes, sign in
              once, then open this panel again.
            </p>
          ) : (
            <>
              <p>
                {state === "ended"
                  ? `${name} has ended.`
                  : `Your own ${name} opens here, in ${lastPart(folder)}, with the sign-in it already has. No key is needed.`}
              </p>
              <div className="flex flex-wrap gap-2">
                <Button look="primary" onClick={() => start(false)} disabled={starting}>
                  Start {name}
                </Button>
                <Button onClick={() => start(true)} disabled={starting}>
                  Continue the last conversation
                </Button>
              </div>
              {!state && (
                <p className="text-muted">
                  It works as in any terminal: it can read and change this project by itself, and
                  asks you in its own way. This app shows you what it did.
                </p>
              )}
              {link && !link.on && (
                <p className="text-muted">
                  It can also see this window and ask for your approval here.{" "}
                  <button
                    type="button"
                    className="cursor-pointer rounded text-accent underline"
                    onClick={() => manageAgents(true)}
                  >
                    Set that up
                  </button>
                </p>
              )}
            </>
          )}
        </div>
      )}
      <div
        ref={place}
        role="group"
        aria-label={`${name}. Press F6 to leave it.`}
        onKeyDown={(event) => {
          if (event.key !== "F6") return;
          event.preventDefault();
          document.getElementById("who-answers")?.focus();
        }}
        className={state ? "min-h-0 flex-1 overflow-hidden bg-[#17181b] p-2" : "h-0"}
      />
      {state === "running" && (
        <div className="flex items-center justify-between gap-2 border-t border-line py-1 pr-2 pl-4 text-xs text-muted">
          It keeps running if you close this panel.
          <Button look="quiet" onClick={() => attempt(() => stopAgent(key))}>
            Stop
          </Button>
        </div>
      )}
    </>
  );
}

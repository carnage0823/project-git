import { KeyRound, Maximize2, Minimize2, Sparkles, X } from "lucide-react";
import { type FormEvent, lazy, Suspense, useEffect, useRef, useState } from "react";
import * as api from "../api";
import type { About, AgentProgram, AiKey, AppError, Draft, Overview, Reply } from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { Notice } from "../ui/Notice";
import { inputLook } from "../ui/Field";
import { count, lastPart } from "../words";

// The terminal is large, and many people never use it.
const AgentPanel = lazy(() => import("./AgentPanel"));

type Message =
  { from: "person"; text: string } | { from: "assistant"; reply: Reply; latest?: boolean };

function aboutText(about: About): string {
  switch (about.kind) {
    case "project":
      return "The project in general. File contents are not included.";
    case "changes":
      return `Your changes in ${about.paths.length === 1 ? about.paths[0] : count(about.paths.length, "file")}`;
    case "commit":
      return "One commit";
    case "clash":
      return `The clash in ${about.path}`;
    case "files":
      return about.paths.join(", ");
    case "branch":
      return `The branch ${about.name}`;
  }
}

const programs: { program: AgentProgram; name: string }[] = [
  { program: "claudeCode", name: "Claude Code" },
  { program: "codex", name: "Codex" },
];

/** One place to talk to an AI: the person's own agent, a key, or a model on this computer. */
export function AssistantPanel({ project }: { project: Overview }) {
  const { talker, talkTo, keys, loadKeys, manageKeys, closeAssistant, wide, widen } = useStore();
  const [installed, setInstalled] = useState<AgentProgram[] | null>(null);
  // Kept while an agent is on screen, so that a conversation isn't lost.
  const [guideOpened, setGuideOpened] = useState(talker === "key");
  const [error, setError] = useState<AppError | null>(null);
  const agent = talker === "key" ? null : talker;

  useEffect(() => {
    if (talker === "key") setGuideOpened(true);
  }, [talker]);

  useEffect(() => {
    api.installedAgents().then(setInstalled, (reason) => setError(api.toAppError(reason)));
  }, []);

  async function choose(value: string) {
    setError(null);
    const program = programs.find((item) => item.program === value)?.program;
    if (value === "add") manageKeys(true);
    else if (program) talkTo(program);
    else {
      try {
        await api.chooseKey(value);
        await loadKeys();
        talkTo("key");
      } catch (reason) {
        setError(api.toAppError(reason));
      }
    }
  }

  const option = (key: AiKey) => (
    <option key={key.id} value={key.id}>
      {key.label}, {key.model}
    </option>
  );
  const own = keys.keys.filter((key) => key.provider === "local");
  const paid = keys.keys.filter((key) => key.provider !== "local");

  return (
    <aside
      aria-label="AI assistant"
      className={`flex flex-col border-line bg-surface ${wide ? "min-w-0 flex-1" : `shrink-0 border-l ${agent ? "w-[30rem] max-lg:w-96" : "w-96 max-lg:w-80"}`}`}
    >
      <div className="flex items-center gap-1 border-b border-line py-2 pr-2 pl-4">
        {wide ? <h1 className="sr-only">Assistant</h1> : <h2 className="sr-only">Assistant</h2>}
        <select
          id="who-answers"
          aria-label="Who answers"
          className={`${inputLook} min-w-0 flex-1`}
          value={agent ?? keys.chosen ?? ""}
          onChange={(event) => void choose(event.target.value)}
        >
          {!agent && !keys.chosen && <option value="">Choose who answers</option>}
          <optgroup label="Your own agent, no key">
            {programs.map(({ program, name }) => {
              const missing = installed !== null && !installed.includes(program);
              return (
                <option key={program} value={program} disabled={missing}>
                  {name}
                  {missing && " (not installed)"}
                </option>
              );
            })}
          </optgroup>
          {own.length > 0 && <optgroup label="Free, on this computer">{own.map(option)}</optgroup>}
          {paid.length > 0 && <optgroup label="Your keys">{paid.map(option)}</optgroup>}
          <option value="add">Add a key or a free AI…</option>
        </select>
        <Button
          look="quiet"
          className="px-2.5!"
          aria-label={wide ? "Make the assistant smaller" : "Make the assistant larger"}
          onClick={() => widen(!wide)}
        >
          {wide ? (
            <Minimize2 aria-hidden className="size-4" />
          ) : (
            <Maximize2 aria-hidden className="size-4" />
          )}
        </Button>
        <Button
          look="quiet"
          className="px-2.5!"
          aria-label="AI keys"
          onClick={() => manageKeys(true)}
        >
          <KeyRound aria-hidden className="size-4" />
        </Button>
        <Button
          look="quiet"
          className="px-2.5!"
          aria-label="Close the assistant"
          onClick={closeAssistant}
        >
          <X aria-hidden className="size-4" />
        </Button>
      </div>
      {error && (
        <div className="p-4">
          <Notice tone="danger" detail={error.detail}>
            {error.message}
          </Notice>
        </div>
      )}
      {agent && (
        <Suspense fallback={<p className="p-4 text-sm text-muted">One moment…</p>}>
          <AgentPanel
            key={agent}
            folder={project.folder}
            program={agent}
            installed={installed && installed.includes(agent)}
          />
        </Suspense>
      )}
      {guideOpened && (
        <div className={agent ? "hidden" : "flex min-h-0 flex-1 flex-col"}>
          <Guide project={project} installed={installed ?? []} />
        </div>
      )}
    </aside>
  );
}

type GuideProps = { project: Overview; installed: AgentProgram[] };

/** Asks a model. Shows what will be sent first, and can only suggest changes. */
function Guide({ project, installed }: GuideProps) {
  const {
    asking,
    asked,
    talker,
    manageKeys,
    keys,
    reviewSuggestion,
    busy,
    talkTo,
    writeMessage,
    show: showTab,
  } = useStore();
  const [answering, setAnswering] = useState<AiKey | null>(null);
  const [about, setAbout] = useState<About>(asking?.about ?? { kind: "project" });
  const [question, setQuestion] = useState(asking?.question ?? "");
  const [draft, setDraft] = useState<Draft | null>(null);
  const [conversation, setConversation] = useState<number | null>(null);
  const [messages, setMessages] = useState<Message[]>([]);
  const [waiting, setWaiting] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const bottom = useRef<HTMLDivElement>(null);
  const chosen = keys.keys.find((key) => key.id === keys.chosen);

  async function attempt(step: () => Promise<void>) {
    setWaiting(true);
    setError(null);
    try {
      await step();
    } catch (reason) {
      setError(api.toAppError(reason));
    } finally {
      setWaiting(false);
    }
  }

  const prepare = (what: About, text: string) =>
    attempt(async () => setDraft(await api.startQuestion(project.folder, what, text)));

  // A help button elsewhere has already filled in the question.
  useEffect(() => {
    // Read again, because it may have been passed on a moment ago.
    const { asking } = useStore.getState();
    if (!asking?.question || !chosen || talker !== "key") return;
    asked();
    void prepare(asking.about, asking.question);
  }, [chosen?.id, talker]);

  useEffect(() => {
    bottom.current?.scrollIntoView?.({ block: "end" });
  }, [messages, draft, waiting]);

  function show(text: string, reply: Reply) {
    setMessages((before) => [...before, { from: "person", text }, { from: "assistant", reply }]);
    setQuestion("");
  }

  const send = () =>
    attempt(async () => {
      if (!draft) return;
      const reply = await api.sendQuestion(draft.id);
      setConversation(draft.id);
      setAnswering(draft.key);
      setDraft(null);
      show(draft.question, reply);
    });

  function submit(event: FormEvent) {
    event.preventDefault();
    if (conversation === null) void prepare(about, question);
    else void attempt(async () => show(question, await api.followUp(conversation, question)));
  }

  function restart() {
    for (const id of [conversation, draft?.id]) if (id != null) void api.endConversation(id);
    setConversation(null);
    setAnswering(null);
    setDraft(null);
    setMessages([]);
    setError(null);
    setAbout({ kind: "project" });
  }

  return (
    <>
      {answering && (
        <div className="flex items-center justify-between gap-2 border-b border-line py-1 pr-2 pl-4 text-xs text-muted">
          <span className="min-w-0 break-words">
            {answering.label} answers this conversation.
            {chosen && chosen.id !== answering.id && ` Choose New to ask ${chosen.label}.`}
          </span>
          <Button look="quiet" onClick={restart} disabled={waiting}>
            New
          </Button>
        </div>
      )}

      <div className="min-h-0 flex-1 space-y-4 overflow-y-auto p-4 text-sm" aria-live="polite">
        {!chosen && conversation === null ? (
          <div className="space-y-3">
            <p>
              Ask about your project in your own words. Choose who answers. Everything else in the
              app works without this.
            </p>
            {programs
              .filter(({ program }) => installed.includes(program))
              .map(({ program, name }) => (
                <Button key={program} className="w-full" onClick={() => talkTo(program)}>
                  I already use {name}
                </Button>
              ))}
            <Button className="w-full" onClick={() => manageKeys(true)}>
              {keys.keys.length ? "Choose a key" : "Add a key, or a free AI on this computer"}
            </Button>
          </div>
        ) : (
          messages.length === 0 &&
          !draft && (
            <p className="text-muted">
              You will see exactly what is sent before it is sent. The assistant can suggest
              changes, but only you can approve them.
            </p>
          )
        )}

        {messages.map((message, index) =>
          message.from === "person" ? (
            <p key={index} className="rounded-xl bg-sunken p-3 break-words whitespace-pre-wrap">
              {message.text}
            </p>
          ) : (
            <div key={index} className="space-y-2">
              <p className="break-words whitespace-pre-wrap">{message.reply.text}</p>
              {message.reply.sources.length > 0 && (
                <p className="text-xs break-words text-muted">
                  Based on: {message.reply.sources.join(", ")}
                </p>
              )}
              {message.reply.message && (
                <Button
                  onClick={() => {
                    writeMessage(message.reply.message ?? "");
                    showTab("now");
                  }}
                >
                  Use this message
                </Button>
              )}
              {message.reply.hasAction &&
                index === messages.length - 1 &&
                conversation !== null && (
                  <Button onClick={() => reviewSuggestion(conversation)} disabled={busy || waiting}>
                    <Sparkles aria-hidden className="size-4" />
                    Look at the suggested step
                  </Button>
                )}
            </div>
          ),
        )}

        {draft && <Preview draft={draft} />}
        {waiting && (
          <p className="text-muted">{draft ? "Waiting for an answer…" : "One moment…"}</p>
        )}
        {error && (
          <Notice tone="danger" detail={error.detail}>
            {error.message}
          </Notice>
        )}
        <div ref={bottom} />
      </div>

      {draft ? (
        <div className="flex justify-end gap-2 border-t border-line p-4">
          <Button onClick={restart} disabled={waiting}>
            Don't send
          </Button>
          <Button look="primary" onClick={send} disabled={waiting}>
            Send
          </Button>
        </div>
      ) : (
        (chosen || conversation !== null) && (
          <form onSubmit={submit} className="space-y-2 border-t border-line p-4">
            {conversation === null && (
              <p className="text-xs break-words text-muted">About: {aboutText(about)}</p>
            )}
            <textarea
              aria-label="Your question"
              rows={3}
              value={question}
              onChange={(event) => setQuestion(event.target.value)}
              placeholder={
                messages.length
                  ? "Ask more about this"
                  : `What is going on in ${lastPart(project.folder)}?`
              }
              className="w-full rounded-lg border border-line bg-surface px-3 py-2 text-sm placeholder:text-muted"
            />
            <div className="flex items-center justify-between gap-2">
              <span className="min-w-0 truncate text-xs text-muted">
                {conversation === null && chosen && `${chosen.label}, ${chosen.model}`}
              </span>
              <Button look="primary" type="submit" disabled={waiting || !question.trim()}>
                {conversation === null ? "See what will be sent" : "Send"}
              </Button>
            </div>
          </form>
        )
      )}
    </>
  );
}

const providerNames = {
  anthropic: "Anthropic",
  openAi: "OpenAI",
  gemini: "Google",
  local: "Ollama on this computer",
};

function Preview({ draft }: { draft: Draft }) {
  const hidden = draft.parts.reduce((sum, part) => sum + part.hidden, 0);
  return (
    <section aria-label="What will be sent" className="space-y-2 rounded-xl border border-line p-3">
      <p>
        This goes to <strong>{providerNames[draft.key.provider]}</strong> ({draft.key.label},{" "}
        {draft.key.model}):
      </p>
      <p className="rounded-lg bg-sunken p-2 break-words whitespace-pre-wrap">{draft.question}</p>
      {draft.parts.map((part) => (
        <details key={part.name}>
          <summary className="cursor-pointer rounded break-words">
            {part.name}
            {part.shortened && <span className="text-muted"> (shortened)</span>}
          </summary>
          <pre className="mt-1 max-h-60 overflow-auto rounded-lg bg-sunken p-2 font-mono text-xs whitespace-pre-wrap">
            {part.text}
          </pre>
        </details>
      ))}
      {draft.leftOut.length > 0 && (
        <p className="break-words text-muted">Left out: {draft.leftOut.join(", ")}</p>
      )}
      <p className="text-xs text-muted">
        {hidden > 0 &&
          `${count(hidden, "likely password or key", "likely passwords or keys")} replaced. `}
        The app can miss some, so take a look. Basic instructions for the assistant are sent too.
      </p>
    </section>
  );
}

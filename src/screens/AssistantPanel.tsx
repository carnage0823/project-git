import { KeyRound, Sparkles, X } from "lucide-react";
import { type FormEvent, useEffect, useRef, useState } from "react";
import * as api from "../api";
import type { About, AppError, Draft, Overview, Reply } from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { Notice } from "../ui/Notice";
import { count, lastPart } from "../words";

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

/** Asks the AI. Shows what will be sent first, and can only suggest changes. */
export function AssistantPanel({ project }: { project: Overview }) {
  const { asking, closeAssistant, manageKeys, keys, reviewSuggestion, busy } = useStore();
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
    if (asking?.question && chosen) void prepare(asking.about, asking.question);
  }, []);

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
    setDraft(null);
    setMessages([]);
    setError(null);
    setAbout({ kind: "project" });
  }

  return (
    <aside
      aria-label="AI assistant"
      className="flex w-96 shrink-0 flex-col border-l border-line bg-surface max-lg:w-80"
    >
      <div className="flex items-center gap-1 border-b border-line py-2 pr-2 pl-4">
        <h2 className="mr-auto text-sm font-semibold">Assistant</h2>
        {(messages.length > 0 || draft) && (
          <Button look="quiet" onClick={restart} disabled={waiting}>
            New
          </Button>
        )}
        <Button look="quiet" aria-label="AI keys" onClick={() => manageKeys(true)}>
          <KeyRound aria-hidden className="size-4" />
        </Button>
        <Button look="quiet" aria-label="Close the assistant" onClick={closeAssistant}>
          <X aria-hidden className="size-4" />
        </Button>
      </div>

      <div className="min-h-0 flex-1 space-y-4 overflow-y-auto p-4 text-sm" aria-live="polite">
        {!chosen && conversation === null ? (
          <div className="space-y-3">
            <p>
              Ask about your project in your own words. This needs a key from Anthropic, OpenAI or
              Google. Everything else in the app works without one.
            </p>
            <Button look="primary" onClick={() => manageKeys(true)}>
              {keys.keys.length ? "Choose a key" : "Add a key"}
            </Button>
          </div>
        ) : (
          messages.length === 0 &&
          !draft && (
            <p className="text-muted">
              You will see exactly what is sent before it leaves this computer. The assistant can
              suggest changes, but only you can approve them.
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
    </aside>
  );
}

const providerNames = { anthropic: "Anthropic", openAi: "OpenAI", gemini: "Google" };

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

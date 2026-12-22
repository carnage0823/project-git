import { type FormEvent, useState } from "react";
import * as api from "../api";
import type { AiKey, AppError, Provider } from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { Field, inputLook } from "../ui/Field";
import { Notice } from "../ui/Notice";
import { Window } from "../ui/Window";

const providers: { provider: Provider; name: string; page: string }[] = [
  { provider: "anthropic", name: "Anthropic (Claude)", page: "platform.claude.com" },
  { provider: "openAi", name: "OpenAI (GPT)", page: "platform.openai.com" },
  { provider: "gemini", name: "Google (Gemini)", page: "aistudio.google.com" },
];

/** AI keys: paste one to use that provider, keep several, choose between them. */
export function KeysWindow() {
  const { keys, loadKeys, manageKeys, talkTo } = useStore();
  const [error, setError] = useState<AppError | null>(null);
  const [busy, setBusy] = useState(false);

  const own = keys.keys.find((key) => key.provider === "local");
  /** Chooses who answers from now on. */
  const choose = (step: () => Promise<unknown>) =>
    attempt(async () => {
      await step();
      talkTo("key");
    });

  async function attempt(step: () => Promise<unknown>) {
    setBusy(true);
    setError(null);
    try {
      await step();
      await loadKeys();
      return true;
    } catch (reason) {
      setError(api.toAppError(reason));
      return false;
    } finally {
      setBusy(false);
    }
  }

  return (
    <Window
      title="AI keys"
      description="Keys stay in this computer's keychain, and the provider bills you directly."
      close={() => manageKeys(false)}
    >
      {error && (
        <div className="mt-4">
          <Notice tone="danger" detail={error.detail}>
            {error.message}
          </Notice>
        </div>
      )}
      <ul className="mt-4 space-y-2 empty:hidden">
        {keys.keys.map((key) => (
          <KeyRow
            key={key.id}
            item={key}
            chosen={key.id === keys.chosen}
            busy={busy}
            attempt={attempt}
            choose={choose}
          />
        ))}
      </ul>
      {!own && (
        <section className="mt-6 text-sm">
          <h3 className="font-semibold">Free, on this computer</h3>
          <p className="mt-1 text-muted">
            Ollama is a free program that runs AI models on your own computer. Nothing you ask
            leaves it. Download a model in Ollama first. Answers are slower and usually weaker than
            with a key, and a large model needs a strong computer.
          </p>
          <div className="mt-3 flex flex-wrap gap-2">
            <Button disabled={busy} onClick={() => choose(() => api.addKey("", "local", ""))}>
              Use Ollama
            </Button>
            <Button look="quiet" onClick={() => attempt(() => api.openPage("getOllama"))}>
              Get Ollama
            </Button>
          </div>
        </section>
      )}
      <AddKey busy={busy} attempt={choose} />
    </Window>
  );
}

type Attempt = (step: () => Promise<unknown>) => Promise<boolean>;
type RowProps = { item: AiKey; chosen: boolean; busy: boolean; attempt: Attempt; choose: Attempt };

function KeyRow({ item, chosen, busy, attempt, choose }: RowProps) {
  const [models, setModels] = useState<string[] | null>(null);
  const [leaving, setLeaving] = useState(false);

  return (
    <li className="rounded-xl border border-line p-4 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <label className="flex min-w-0 flex-1 items-center gap-3">
          <input
            type="radio"
            name="chosen-key"
            checked={chosen}
            disabled={busy}
            onChange={() => choose(() => api.chooseKey(item.id))}
          />
          <span className="min-w-0">
            <span className="block font-medium break-words">{item.label}</span>
            <span className="block break-words text-muted">
              {providers.find(({ provider }) => provider === item.provider)?.name ?? "Ollama"},{" "}
              {item.model}
            </span>
          </span>
        </label>
        <Button
          disabled={busy}
          aria-label={`Test and choose model for ${item.label}`}
          onClick={() => attempt(async () => setModels(await api.listModels(item.id)))}
        >
          Test and choose model
        </Button>
        <Button
          look="quiet"
          disabled={busy}
          aria-label={`Remove ${item.label}`}
          onClick={() => setLeaving(true)}
        >
          Remove
        </Button>
      </div>
      {models && (
        <label className="mt-3 block">
          <span className="mb-1 block font-medium">This works. Model to use:</span>
          <select
            className={inputLook}
            value={item.model}
            disabled={busy}
            onChange={(event) =>
              attempt(() => api.updateKey(item.id, item.label, event.target.value))
            }
          >
            {[...new Set([item.model, ...models])].map((model) => (
              <option key={model}>{model}</option>
            ))}
          </select>
        </label>
      )}
      {leaving && (
        <div className="mt-3 flex flex-wrap items-center gap-2">
          <p className="min-w-0 flex-1">Remove this from the app?</p>
          <Button onClick={() => setLeaving(false)}>Keep</Button>
          <Button
            look="primary"
            disabled={busy}
            onClick={() => attempt(() => api.removeKey(item.id))}
          >
            Remove it
          </Button>
        </div>
      )}
    </li>
  );
}

function AddKey({ busy, attempt }: { busy: boolean; attempt: Attempt }) {
  const [secret, setSecret] = useState("");
  const [label, setLabel] = useState("");
  const [provider, setProvider] = useState<Provider | "">("");

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (await attempt(() => api.addKey(label, provider || null, secret))) {
      setSecret("");
      setLabel("");
      setProvider("");
    }
  }

  return (
    <form onSubmit={submit} className="mt-6 space-y-3">
      <h3 className="text-sm font-semibold">Add a key</h3>
      <Field
        label="Key"
        type="password"
        value={secret}
        onChange={(event) => setSecret(event.target.value)}
        help={`Make one at ${providers.map(({ page }) => page).join(", ")}. The app asks the provider which models it can use, and sends nothing from your projects.`}
      />
      <div className="flex flex-wrap gap-3">
        <Field
          label="Name (optional)"
          placeholder="Work"
          className="min-w-40 flex-1"
          value={label}
          onChange={(event) => setLabel(event.target.value)}
        />
        <label className="min-w-40 flex-1 text-sm">
          <span className="mb-1 block font-medium">Provider</span>
          <select
            className={inputLook}
            value={provider}
            onChange={(event) => setProvider(event.target.value as Provider | "")}
          >
            <option value="">Recognise it from the key</option>
            {providers.map((item) => (
              <option key={item.provider} value={item.provider}>
                {item.name}
              </option>
            ))}
          </select>
        </label>
      </div>
      <div className="flex justify-end">
        <Button look="primary" type="submit" disabled={busy || !secret.trim()}>
          Test and add
        </Button>
      </div>
    </form>
  );
}

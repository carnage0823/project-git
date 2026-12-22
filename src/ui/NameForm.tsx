import { type FormEvent, useState } from "react";
import { useStore } from "../store";
import { Button } from "./Button";
import { inputLook } from "./Field";

type Props = { open: string; label: string; submit: (name: string) => Promise<void> };

/** A button that asks for a name before it goes on. */
export function NameForm({ open, label, submit }: Props) {
  const busy = useStore((state) => state.busy);
  const [name, setName] = useState<string | null>(null);

  async function send(event: FormEvent) {
    event.preventDefault();
    await submit((name ?? "").trim());
    if (!useStore.getState().error) setName(null);
  }

  if (name === null) {
    return (
      <Button look="quiet" onClick={() => setName("")} disabled={busy}>
        {open}
      </Button>
    );
  }
  return (
    <form onSubmit={send} className="flex flex-wrap items-center gap-2">
      <input
        autoFocus
        aria-label={label}
        placeholder={label}
        value={name}
        onChange={(event) => setName(event.target.value)}
        autoComplete="off"
        autoCapitalize="off"
        spellCheck={false}
        className={`${inputLook} w-48!`}
      />
      <Button type="submit" disabled={busy || !name.trim()}>
        Preview
      </Button>
      <Button look="quiet" onClick={() => setName(null)}>
        Cancel
      </Button>
    </form>
  );
}

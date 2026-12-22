import { CloudUpload } from "lucide-react";
import { type FormEvent, useId, useState } from "react";
import type { Overview } from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { Field, inputLook } from "../ui/Field";
import { lastPart } from "../words";

/** Makes a project on GitHub and uploads the open branch to it. */
export function PutOnline({ project }: { project: Overview }) {
  const { accounts, manageAccounts, propose, busy } = useStore();
  const [open, setOpen] = useState(false);
  const [name, setName] = useState(() =>
    lastPart(project.folder)
      .replace(/[^\w.-]+/g, "-")
      .replace(/^-+|-+$/g, ""),
  );
  const [chosen, setChosen] = useState("");
  const [everyone, setEveryone] = useState(false);
  const id = useId();
  // With several accounts, guessing could put work in the wrong one.
  const account = accounts.length === 1 ? accounts[0]!.id : chosen;

  function submit(event: FormEvent) {
    event.preventDefault();
    void propose({ type: "publish", account, name: name.trim(), private: !everyone });
  }

  if (!open || accounts.length === 0) {
    return (
      <Button
        look="primary"
        onClick={() => {
          setOpen(true);
          if (accounts.length === 0) manageAccounts(true);
        }}
        disabled={busy}
      >
        <CloudUpload aria-hidden className="size-4" />
        Put on GitHub
      </Button>
    );
  }
  return (
    <form
      onSubmit={submit}
      aria-label="Put on GitHub"
      className="w-full space-y-4 rounded-xl border border-line bg-surface p-4 text-sm"
    >
      <Field
        label="Name on GitHub"
        value={name}
        onChange={(event) => setName(event.target.value)}
        help="Letters, numbers, dots, dashes and underscores."
      />
      {accounts.length > 1 ? (
        <div>
          <label htmlFor={id} className="mb-1 block font-medium">
            Account
          </label>
          <select
            id={id}
            value={chosen}
            onChange={(event) => setChosen(event.target.value)}
            className={inputLook}
          >
            <option value="">Choose an account</option>
            {accounts.map(({ id, label, login }) => (
              <option key={id} value={id}>
                {label} ({login})
              </option>
            ))}
          </select>
        </div>
      ) : (
        <p>
          In your <strong>{accounts[0]!.label}</strong> account ({accounts[0]!.login}).
        </p>
      )}
      <fieldset>
        <legend className="mb-1 font-medium">Who can see it?</legend>
        {[false, true].map((value) => (
          <label key={String(value)} className="flex items-center gap-2 py-1">
            <input
              type="radio"
              name={`${id}-who`}
              checked={everyone === value}
              onChange={() => setEveryone(value)}
            />
            {value ? "Everyone on the internet" : "Only you, and people you invite"}
          </label>
        ))}
      </fieldset>
      <div className="flex gap-2">
        <Button look="primary" type="submit" disabled={busy || !account || !name.trim()}>
          Preview
        </Button>
        <Button look="quiet" onClick={() => setOpen(false)}>
          Cancel
        </Button>
      </div>
    </form>
  );
}

import { UserRound } from "lucide-react";
import { type FormEvent, useState } from "react";
import * as api from "../api";
import type { Overview } from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { Field } from "../ui/Field";
import { useLoad } from "../useLoad";

/** Which account this project uses, and who its commits are from. */
export function ProjectAccount({ project }: { project: Overview }) {
  const { accounts, busy, propose, manageAccounts } = useStore();
  const [open, setOpen] = useState(false);
  const { folder, readAt } = project;
  const { value: identity } = useLoad(`${folder}\n${readAt}`, () => api.readIdentity(folder));
  if (!identity) return null;
  const account = accounts.find(({ id }) => id === identity.account);

  return (
    <section
      aria-label="Account"
      className="mt-4 rounded-xl border border-line bg-surface p-4 text-sm"
    >
      <div className="flex flex-wrap items-center gap-3">
        <UserRound aria-hidden className="size-4 shrink-0 text-muted" />
        <p className="min-w-0 flex-1 break-words">
          {account ? (
            <>
              Uses your <strong>{account.label}</strong> account ({account.login}).{" "}
            </>
          ) : identity.account ? (
            <span className="text-caution">The account chosen here is signed out. </span>
          ) : null}
          {identity.name && identity.email
            ? `Commits are from ${identity.name}, ${identity.email}.${
                identity.guessed
                  ? " Git made that up from this computer's name. Set your own if GitHub should show commits as yours."
                  : ""
              }`
            : "Nobody is set as the author of commits yet."}
        </p>
        <Button onClick={() => setOpen(!open)} aria-expanded={open}>
          Change
        </Button>
      </div>
      {open && (
        <div className="mt-4 space-y-5 border-t border-line pt-4">
          <Choices
            address={identity.address}
            current={identity.account}
            choose={(id) => propose({ type: "useAccount", id })}
          />
          <Button look="quiet" onClick={() => manageAccounts(true)}>
            {accounts.length ? "Manage accounts" : "Sign in to GitHub"}
          </Button>
          <NameForm
            name={identity.name ?? ""}
            // A made-up address isn't worth keeping for good.
            email={(!identity.guessed && identity.email) || ""}
            busy={busy}
            save={(name, email) => propose({ type: "setIdentity", name, email })}
          />
        </div>
      )}
    </section>
  );
}

type ChoicesProps = {
  address: string | null;
  current: string | null;
  choose: (id: string | null) => void;
};

function Choices({ address, current, choose }: ChoicesProps) {
  const { accounts, busy } = useStore();
  const ids = accounts.map(({ id }) => id).join();
  const { value: seen } = useLoad(`${address}\n${ids}`, async () =>
    address && ids ? api.whoCanSee(address) : [],
  );
  if (accounts.length === 0) return null;
  return (
    <ul className="space-y-2">
      {accounts.map(({ id, label, login }) => {
        const allowed = seen?.find((answer) => answer.account === id)?.allowed;
        return (
          <li key={id} className="flex flex-wrap items-center gap-2">
            <span className="min-w-0 flex-1 break-words">
              {label} <span className="text-muted">({login})</span>
              {allowed === true && <span className="ml-2 text-good">Can see this project</span>}
              {allowed === false && (
                <span className="ml-2 text-caution">Can't see this project</span>
              )}
            </span>
            {id === current ? (
              <Button look="quiet" onClick={() => choose(null)} disabled={busy}>
                Stop using
              </Button>
            ) : (
              <Button onClick={() => choose(id)} disabled={busy} aria-label={`Use ${label}`}>
                Use
              </Button>
            )}
          </li>
        );
      })}
    </ul>
  );
}

type NameProps = {
  name: string;
  email: string;
  busy: boolean;
  save: (name: string, email: string) => void;
};

function NameForm(props: NameProps) {
  const [name, setName] = useState(props.name);
  const [email, setEmail] = useState(props.email);

  function submit(event: FormEvent) {
    event.preventDefault();
    props.save(name, email);
  }

  return (
    <form onSubmit={submit} className="flex flex-wrap items-end gap-3">
      <Field
        label="Name on commits"
        className="min-w-40 flex-1"
        value={name}
        onChange={(event) => setName(event.target.value)}
      />
      <Field
        label="Email on commits"
        className="min-w-40 flex-1"
        value={email}
        onChange={(event) => setEmail(event.target.value)}
      />
      <Button type="submit" disabled={props.busy || !name.trim() || !email.trim()}>
        Save for this project
      </Button>
    </form>
  );
}

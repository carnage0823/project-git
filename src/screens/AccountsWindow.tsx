import { type FormEvent, useEffect, useState } from "react";
import * as api from "../api";
import type { Account, AppError } from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { Field } from "../ui/Field";
import { Notice } from "../ui/Notice";
import { Window } from "../ui/Window";

export function AccountsWindow() {
  const { accounts, loadAccounts, manageAccounts } = useStore();
  const [error, setError] = useState<AppError | null>(null);
  const [busy, setBusy] = useState(false);

  /** Returns whether it worked. */
  async function attempt(step: () => Promise<unknown>) {
    setBusy(true);
    setError(null);
    try {
      await step();
      await loadAccounts();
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
      title="GitHub accounts"
      description="Stay signed in to as many as you like. Each project remembers which one it uses."
      close={() => manageAccounts(false)}
    >
      {error && (
        <div className="mt-4">
          <Notice tone="danger" detail={error.detail}>
            {error.message}
          </Notice>
        </div>
      )}
      <ul className="mt-4 space-y-2 empty:hidden">
        {accounts.map((account) => (
          <AccountRow key={account.id} account={account} busy={busy} attempt={attempt} />
        ))}
      </ul>
      <SignIn busy={busy} attempt={attempt} first={accounts.length === 0} />
    </Window>
  );
}

type Attempt = (step: () => Promise<unknown>) => Promise<boolean>;

type RowProps = { account: Account; busy: boolean; attempt: Attempt };

function AccountRow({ account, busy, attempt }: RowProps) {
  const [draft, setDraft] = useState<Account | null>(null);
  const [leaving, setLeaving] = useState(false);

  async function save(event: FormEvent) {
    event.preventDefault();
    if (!draft) return;
    const { label, name, email, sshKey } = draft;
    if (await attempt(() => api.updateAccount(account.id, { label, name, email, sshKey }))) {
      setDraft(null);
    }
  }

  async function chooseKey() {
    const file = await api.chooseFile("Choose the private key for this account");
    if (file && draft) setDraft({ ...draft, sshKey: file });
  }

  return (
    <li className="rounded-xl border border-line p-4 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <div className="min-w-0 flex-1">
          <div className="font-medium break-words">{account.label}</div>
          <div className="break-all text-muted">
            {account.login}, commits as {account.name}, {account.email}
          </div>
        </div>
        {!draft && !leaving && (
          <>
            <Button onClick={() => setDraft(account)} aria-label={`Edit ${account.label}`}>
              Edit
            </Button>
            <Button
              look="quiet"
              onClick={() => setLeaving(true)}
              aria-label={`Sign out of ${account.label}`}
            >
              Sign out
            </Button>
          </>
        )}
      </div>

      {leaving && (
        <div className="mt-3 flex flex-wrap items-center gap-2">
          <p className="min-w-0 flex-1">
            Sign out of {account.label} on this computer? Projects that use it will need another
            account for uploads.
          </p>
          <Button onClick={() => setLeaving(false)}>Keep</Button>
          <Button
            look="primary"
            disabled={busy}
            onClick={() => attempt(() => api.removeAccount(account.id))}
          >
            Sign out
          </Button>
        </div>
      )}

      {draft && (
        <form onSubmit={save} className="mt-4 space-y-3">
          <Field
            label="Label"
            value={draft.label}
            onChange={(event) => setDraft({ ...draft, label: event.target.value })}
          />
          <Field
            label="Name on commits"
            value={draft.name}
            onChange={(event) => setDraft({ ...draft, name: event.target.value })}
          />
          <Field
            label="Email on commits"
            help="Anyone who can see a project can see this. Projects that already use this account keep the old name and email until you choose it for them again."
            value={draft.email}
            onChange={(event) => setDraft({ ...draft, email: event.target.value })}
          />
          <div>
            <div className="font-medium">SSH key, only for addresses starting with git@</div>
            <div className="mt-1 flex flex-wrap items-center gap-2">
              <span className="min-w-0 flex-1 break-all text-muted">
                {draft.sshKey ?? "None. The computer's own keys are used."}
              </span>
              <Button onClick={chooseKey}>Choose</Button>
              {draft.sshKey && (
                <Button look="quiet" onClick={() => setDraft({ ...draft, sshKey: null })}>
                  Clear
                </Button>
              )}
            </div>
          </div>
          <div className="flex justify-end gap-2">
            <Button onClick={() => setDraft(null)}>Cancel</Button>
            <Button look="primary" type="submit" disabled={busy}>
              Save
            </Button>
          </div>
        </form>
      )}
    </li>
  );
}

function SignIn({ busy, attempt, first }: { busy: boolean; attempt: Attempt; first: boolean }) {
  const [label, setLabel] = useState("");
  const [token, setToken] = useState("");
  const [withBrowser, setWithBrowser] = useState(false);
  const [code, setCode] = useState<string | null>(null);

  useEffect(() => {
    // If this can't be answered, signing in with a token is still offered.
    api.canSignInWithBrowser().then(setWithBrowser, () => setWithBrowser(false));
  }, []);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (await attempt(() => api.addAccount(label, token))) {
      setLabel("");
      setToken("");
    }
  }

  async function useBrowser() {
    await attempt(async () => {
      const started = await api.startSignIn();
      setCode(started.code);
      try {
        await api.openPage("signIn");
        while (!(await api.checkSignIn(label))) {
          await new Promise((resolve) => setTimeout(resolve, started.seconds * 1000));
        }
        setLabel("");
      } finally {
        setCode(null);
      }
    });
  }

  return (
    <form onSubmit={submit} className="mt-6 space-y-4 border-t border-line pt-5">
      <h3 className="font-semibold">{first ? "Sign in" : "Add another account"}</h3>
      <Field
        label="Label"
        placeholder="Work"
        help="Your own name for this account."
        value={label}
        onChange={(event) => setLabel(event.target.value)}
      />
      {withBrowser && (
        <div>
          <Button look="primary" onClick={useBrowser} disabled={busy}>
            Sign in with the browser
          </Button>
          {code && (
            <p className="mt-2 text-sm" role="status">
              Enter this code on the GitHub page that opened:{" "}
              <strong className="font-mono text-base select-all">{code}</strong>
            </p>
          )}
        </div>
      )}
      <Field
        label="GitHub token"
        type="password"
        placeholder="ghp_…"
        help="Kept in this computer's keychain and sent only to GitHub."
        value={token}
        onChange={(event) => setToken(event.target.value)}
      />
      <div className="flex flex-wrap items-center justify-between gap-2">
        <Button look="quiet" onClick={() => attempt(() => api.openPage("tokens"))}>
          Create a token on GitHub
        </Button>
        <Button look="primary" type="submit" disabled={busy || !token.trim()}>
          Sign in
        </Button>
      </div>
      <p className="text-xs text-muted">
        On GitHub, keep the suggested permissions, choose Generate token, then copy it here. Before
        you do, check at the top right that you are in the right account.
      </p>
    </form>
  );
}

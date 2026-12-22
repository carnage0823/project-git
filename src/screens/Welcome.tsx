import { Download, FolderOpen } from "lucide-react";
import { type FormEvent, useId, useState } from "react";
import * as api from "../api";
import { APP_NAME } from "../brand";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { Field, inputLook } from "../ui/Field";
import { lastPart } from "../words";

export function Welcome() {
  const { git, busy, error, plainFolder, checkGit, chooseProject, startProject, openPractice } =
    useStore();
  const needsGit = error?.kind === "gitMissing" || error?.kind === "gitTooOld";

  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="mx-auto max-w-xl p-8 pt-[10vh]">
        <h1 className="text-3xl font-semibold tracking-tight">
          See what's happening in your project
        </h1>
        <p className="mt-3 text-muted">
          {APP_NAME} works on this computer. You don't need an account, and your files stay here
          unless you choose to upload them.
        </p>

        {plainFolder && (
          <section className="mt-6 rounded-xl border border-line bg-surface p-4 text-sm">
            <h2 className="font-semibold">Start using Git in “{lastPart(plainFolder)}”?</h2>
            <p className="mt-1 text-muted">
              Git will keep the history of this folder, so you can see and undo changes. It adds one
              hidden folder called .git. Your files stay as they are.
            </p>
            <Button look="primary" className="mt-3" onClick={startProject} disabled={busy}>
              Start using Git here
            </Button>
          </section>
        )}

        {needsGit ? (
          <div className="mt-8 flex gap-2">
            <Button look="primary" onClick={() => api.openPage("getGit")}>
              Get Git
            </Button>
            <Button onClick={checkGit} disabled={busy}>
              Check again
            </Button>
          </div>
        ) : (
          <>
            <Button
              look={plainFolder ? "secondary" : "primary"}
              className="mt-8"
              onClick={chooseProject}
              disabled={busy || !git}
            >
              <FolderOpen aria-hidden className="size-4" />
              Open a project
            </Button>
            <p className="mt-3 text-sm text-muted">
              New here?{" "}
              <button
                type="button"
                className="rounded font-medium text-accent underline underline-offset-2"
                onClick={openPractice}
                disabled={busy || !git}
              >
                Try everything on a practice project
              </button>{" "}
              first. Nothing you do there touches your own work.
            </p>
            <Clone />
          </>
        )}

        {git && (
          <p className="mt-10 text-xs text-muted">
            Using Git {git.major}.{git.minor}
          </p>
        )}
      </div>
    </div>
  );
}

function Clone() {
  const { git, busy, accounts, cloneProject, manageAccounts } = useStore();
  const [address, setAddress] = useState("");
  const [account, setAccount] = useState("");
  const id = useId();

  function submit(event: FormEvent) {
    event.preventDefault();
    void cloneProject(address.trim(), account || null);
  }

  return (
    <form onSubmit={submit} className="mt-10 space-y-3 border-t border-line pt-6">
      <h2 className="font-semibold">Download an online project</h2>
      <Field
        label="Web address"
        placeholder="https://github.com/owner/project"
        value={address}
        onChange={(event) => setAddress(event.target.value)}
      />
      <div className="flex flex-wrap items-end gap-3">
        <div className="min-w-48 flex-1">
          <label htmlFor={id} className="mb-1 block text-sm font-medium">
            Account
          </label>
          <select
            id={id}
            value={account}
            onChange={(event) => setAccount(event.target.value)}
            className={inputLook}
          >
            <option value="">This computer's saved login, or none</option>
            {accounts.map((item) => (
              <option key={item.id} value={item.id}>
                {item.label} ({item.login})
              </option>
            ))}
          </select>
        </div>
        <Button type="submit" disabled={busy || !git || !address.trim()}>
          <Download aria-hidden className="size-4" />
          {busy ? "Working…" : "Choose folder and download"}
        </Button>
      </div>
      <Button look="quiet" onClick={() => manageAccounts(true)}>
        {accounts.length ? "Manage accounts" : "Sign in to GitHub for private projects"}
      </Button>
    </form>
  );
}

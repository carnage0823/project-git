import { CloudDownload, CloudUpload, Download, FolderOpen } from "lucide-react";
import { type FormEvent, useState } from "react";
import type { Overview } from "../api";
import { useStore } from "../store";
import { AskButton } from "../ui/AskButton";
import { Button } from "../ui/Button";
import { CommitList } from "../ui/CommitList";
import { Field } from "../ui/Field";
import { NameForm } from "../ui/NameForm";
import { Notice } from "../ui/Notice";
import { Empty, Section } from "../ui/Section";
import { ago, count, headName, unfinishedText, uploadText } from "../words";
import { CommitBox } from "./CommitBox";
import { FolderLabel } from "./FolderLabel";
import { Meanwhile } from "./Meanwhile";
import { PutOnline } from "./PutOnline";
import { ProjectAccount } from "./ProjectAccount";
import { SearchPanel } from "./SearchPanel";

export function CurrentBranch({ project }: { project: Overview }) {
  const { propose, checkOnline, showFolder, busy } = useStore();
  const { head, changes, commits, upload, unfinished, asides } = project;
  const clashes = changes.filter((change) => change.kind === "conflicted").length;
  const canUpload =
    !unfinished &&
    head.kind === "branch" &&
    (upload.kind === "notLinked" ||
      upload.kind === "gone" ||
      (upload.kind === "linked" && upload.ahead > 0 && upload.behind === 0));

  return (
    <>
      <p className="text-sm break-all text-muted">{project.folder}</p>
      <h1 className="text-2xl font-semibold tracking-tight break-words">{headName(head)}</h1>
      <p className="mt-1 text-sm text-muted">
        {changes.length
          ? `${count(changes.length, "file")} changed`
          : "No changes since the last commit"}
        {head.kind === "branch" && `. ${uploadText(upload)}.`}
      </p>

      <div className="mt-4 flex flex-wrap gap-2">
        {canUpload && (
          <Button look="primary" onClick={() => propose({ type: "upload" })} disabled={busy}>
            <CloudUpload aria-hidden className="size-4" />
            Upload
          </Button>
        )}
        {upload.kind === "noRemote" &&
          !unfinished &&
          head.kind === "branch" &&
          commits.length > 0 && <PutOnline project={project} />}
        {!unfinished && upload.kind === "linked" && upload.behind > 0 && (
          <Button look="primary" onClick={() => propose({ type: "getUpdates" })} disabled={busy}>
            <Download aria-hidden className="size-4" />
            Get updates
          </Button>
        )}
        {upload.kind !== "noRemote" && (
          <Button onClick={checkOnline} disabled={busy}>
            <CloudDownload aria-hidden className="size-4" />
            Check for updates
          </Button>
        )}
        <Button look="quiet" onClick={() => showFolder(project.folder)}>
          <FolderOpen aria-hidden className="size-4" />
          Show folder
        </Button>
        {head.kind === "branch" && commits.length > 0 && (
          <NameForm
            open="Rename"
            label="New name"
            submit={(to) => propose({ type: "renameBranch", name: head.name, to })}
          />
        )}
        <AskButton
          about={{ kind: "project" }}
          question="Where does this project stand, and what should I do next?"
        >
          What next?
        </AskButton>
      </div>

      <div className="mt-4 space-y-2 empty:hidden">
        {unfinished === "bisect" && <SearchPanel project={project} />}
        {unfinished && unfinished !== "bisect" && (
          <Notice
            tone="caution"
            action={
              <div className="flex flex-wrap gap-2">
                <Button onClick={() => propose({ type: "cancelUnfinished" })} disabled={busy}>
                  Cancel it
                </Button>
                <Button
                  look="primary"
                  onClick={() => propose({ type: "finish" })}
                  disabled={busy || clashes > 0}
                >
                  Finish
                </Button>
              </div>
            }
          >
            {unfinishedText[unfinished]}
            {clashes > 0 &&
              ` ${count(clashes, "file")} changed on both sides. Open each one below to decide.`}
          </Notice>
        )}
        {head.kind === "detached" && !unfinished && (
          <Notice tone="caution">
            An older commit is open, not a branch. Create a branch here before doing new work, so it
            is easy to find again.
          </Notice>
        )}
        {project.shallow && (
          <Notice
            tone="caution"
            action={
              <Button onClick={() => propose({ type: "getFullHistory" })} disabled={busy}>
                Download the rest
              </Button>
            }
          >
            Only the latest part of this project's history is on this computer.
          </Notice>
        )}
      </div>

      <Meanwhile project={project} />
      <FolderLabel folder={project.folder} />
      <ProjectAccount project={project} />
      <CommitBox project={project} />

      {asides.length > 0 && (
        <Section title="Set aside for later">
          <ul className="divide-y divide-line">
            {asides.map((aside) => (
              <li key={aside.id} className="flex items-center gap-3 px-4 py-2 text-sm">
                <span className="min-w-0 flex-1 break-words">
                  {aside.name} <span className="text-muted">{ago(aside.time)}</span>
                </span>
                <Button
                  look="quiet"
                  onClick={() => propose({ type: "removeAside", id: aside.id })}
                  disabled={busy}
                  aria-label={`Remove ${aside.name}`}
                >
                  Remove
                </Button>
                <Button
                  onClick={() => propose({ type: "bringBack", id: aside.id })}
                  disabled={busy}
                  aria-label={`Bring back ${aside.name}`}
                >
                  Bring back
                </Button>
              </li>
            ))}
          </ul>
        </Section>
      )}

      <Section title="Recent commits">
        {commits.length ? (
          <CommitList
            folder={project.folder}
            commits={commits}
            notUploaded={upload.kind === "linked" && !upload.behind ? upload.ahead : 0}
          />
        ) : (
          <Empty>Nothing has been committed yet.</Empty>
        )}
      </Section>

      {upload.kind === "noRemote" && <Connect />}
    </>
  );
}

function Connect() {
  const { propose, busy } = useStore();
  const [address, setAddress] = useState("");

  function submit(event: FormEvent) {
    event.preventDefault();
    void propose({ type: "connect", address }, () => setAddress(""));
  }

  return (
    <details className="mt-6 text-sm">
      <summary className="w-fit cursor-pointer rounded text-muted">
        Already online somewhere? Connect to it
      </summary>
      <form onSubmit={submit} className="mt-3 flex flex-wrap items-end gap-3">
        <Field
          label="Web address of an empty online project"
          placeholder="https://github.com/owner/project"
          className="min-w-64 flex-1"
          value={address}
          onChange={(event) => setAddress(event.target.value)}
        />
        <Button type="submit" disabled={busy || !address.trim()}>
          Preview
        </Button>
      </form>
    </details>
  );
}

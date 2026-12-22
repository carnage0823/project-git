import { Dialog } from "radix-ui";
import { useEffect, useRef, useState } from "react";
import type { Requester } from "../api";
import { useStore } from "../store";
import { Button } from "./Button";
import { Details, Notice } from "./Notice";

function requesterText(requester: Requester) {
  switch (requester.kind) {
    case "person":
      return "You asked for this.";
    case "assistant":
      return "The AI assistant suggested this.";
    case "agent":
      return `An outside tool calling itself “${requester.name}” asked for this.`;
  }
}

/** The one place where changes are approved, whoever proposed them. */
export function ActionReview() {
  const { proposal, busy, approve, cancel, later } = useStore();
  const cancelButton = useRef<HTMLButtonElement>(null);
  const [sure, setSure] = useState(false);
  useEffect(() => setSure(false), [proposal]);
  if (!proposal) return null;
  const { preview, folder, requester } = proposal;

  return (
    <Dialog.Root open onOpenChange={(open) => !open && later()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 bg-black/40" />
        <Dialog.Content
          // Pressing Enter by habit must not approve anything.
          onOpenAutoFocus={(event) => {
            event.preventDefault();
            cancelButton.current?.focus();
          }}
          className="fixed top-1/2 left-1/2 max-h-[85vh] w-[min(32rem,calc(100vw-2rem))] -translate-1/2 overflow-y-auto rounded-2xl border border-line bg-surface p-6 shadow-xl"
        >
          <Dialog.Title className="text-lg font-semibold break-words">{preview.title}</Dialog.Title>
          <Dialog.Description className="mt-1 text-sm break-words text-muted">
            {requesterText(requester)} Project folder: {folder}
          </Dialog.Description>

          <h3 className="mt-5 text-sm font-semibold">What will happen</h3>
          <ul className="mt-2 list-disc space-y-1.5 pl-5 text-sm break-words">
            {preview.whatHappens.map((line) => (
              <li key={line}>{line}</li>
            ))}
          </ul>

          <div className="mt-4 space-y-2">
            {preview.cautions.map((line) => (
              <Notice key={line} tone="caution">
                {line}
              </Notice>
            ))}
          </div>

          <p className="mt-4 text-sm text-muted">
            {preview.canUndo ? "You can undo this afterwards." : "This can't be undone from here."}
          </p>
          {preview.danger && (
            <label className="mt-4 flex items-start gap-2 rounded-xl border border-danger p-4 text-sm font-medium">
              <input
                type="checkbox"
                className="mt-0.5"
                checked={sure}
                onChange={(event) => setSure(event.target.checked)}
              />
              I have read what could be lost, and want this.
            </label>
          )}
          <Details>{preview.gitCommands.join("\n")}</Details>

          <div className="mt-6 flex justify-end gap-2">
            {requester.kind === "agent" && (
              <Button look="quiet" onClick={later} disabled={busy}>
                Decide later
              </Button>
            )}
            <Button ref={cancelButton} onClick={cancel} disabled={busy}>
              {requester.kind === "agent" ? "Decline" : "Cancel"}
            </Button>
            <Button
              look="primary"
              onClick={() => approve(sure)}
              disabled={busy || (preview.danger && !sure)}
            >
              Approve
            </Button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

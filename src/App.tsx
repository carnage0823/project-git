import { Moon, RefreshCw, Sparkles, Sun, UserRound } from "lucide-react";
import { useEffect } from "react";
import { onAgentAsked, onMessageOffered, onProjectChanged, onSnapshotFailed } from "./api";
import { APP_NAME } from "./brand";
import { AccountsWindow } from "./screens/AccountsWindow";
import { AgentsWindow } from "./screens/AgentsWindow";
import { KeysWindow } from "./screens/KeysWindow";
import { Project } from "./screens/Project";
import { Welcome } from "./screens/Welcome";
import { useStore } from "./store";
import { useTheme } from "./theme";
import { ActionReview } from "./ui/ActionReview";
import { Button } from "./ui/Button";
import { Notice } from "./ui/Notice";

export function App() {
  const {
    project,
    outcome,
    error,
    stale,
    busy,
    checkGit,
    refresh,
    sync,
    loadAccounts,
    loadLabels,
    loadKeys,
    loadWaiting,
    offerMessage,
    waiting,
    review,
    catchUp,
    managingAgents,
    managingKeys,
    asking,
    ask,
    closeAssistant,
    managingAccounts,
    manageAccounts,
    closeProject,
    undo,
  } = useStore();
  const { theme, toggle } = useTheme();
  const undoId = outcome?.undoId ?? null;

  useEffect(() => {
    void checkGit();
    void loadAccounts();
    void loadLabels();
    void loadKeys();
  }, [checkGit, loadAccounts, loadLabels, loadKeys]);

  useEffect(() => {
    const listening = onProjectChanged(() => void sync());
    return () => void listening.then((stop) => stop());
  }, [sync]);

  useEffect(() => {
    const listening = onSnapshotFailed((failure) => useStore.setState({ error: failure }));
    return () => void listening.then((stop) => stop());
  }, []);

  useEffect(() => {
    const listening = onAgentAsked(() => void loadWaiting());
    return () => void listening.then((stop) => stop());
  }, [loadWaiting]);

  useEffect(() => {
    const listening = onMessageOffered(offerMessage);
    return () => void listening.then((stop) => stop());
  }, [offerMessage]);

  const folder = project?.folder;
  useEffect(() => {
    if (!folder) return;
    void loadWaiting();
    void catchUp();
    window.addEventListener("focus", catchUp);
    return () => window.removeEventListener("focus", catchUp);
  }, [folder, loadWaiting, catchUp]);

  return (
    <div className="flex h-screen flex-col">
      <header className="flex items-center gap-1 border-b border-line bg-surface px-4 py-2">
        <span className="mr-auto min-w-0 truncate font-semibold">{project?.name ?? APP_NAME}</span>
        {project && (
          <>
            <Button look="quiet" onClick={closeProject} disabled={busy}>
              Close project
            </Button>
            <Button look="quiet" onClick={refresh} disabled={busy} aria-label="Refresh">
              <RefreshCw aria-hidden className="size-4" />
            </Button>
          </>
        )}
        {project && (
          <Button
            look="quiet"
            aria-expanded={asking !== null}
            onClick={() => (asking ? closeAssistant() : ask({ kind: "project" }, ""))}
          >
            <Sparkles aria-hidden className="size-4" />
            Assistant
          </Button>
        )}
        <Button look="quiet" onClick={() => manageAccounts(true)} aria-label="GitHub accounts">
          <UserRound aria-hidden className="size-4" />
        </Button>
        <Button
          look="quiet"
          onClick={toggle}
          aria-label={theme === "dark" ? "Use light theme" : "Use dark theme"}
        >
          {theme === "dark" ? (
            <Sun aria-hidden className="size-4" />
          ) : (
            <Moon aria-hidden className="size-4" />
          )}
        </Button>
      </header>

      <main className="flex min-h-0 flex-1 flex-col">
        <div className="mx-auto w-full max-h-[40vh] max-w-3xl shrink-0 space-y-2 overflow-y-auto px-4 pt-4 empty:hidden">
          {error && (
            <Notice tone="danger" detail={error.detail}>
              {error.message}
            </Notice>
          )}
          {outcome && (
            <Notice
              tone="good"
              action={
                undoId !== null && (
                  <Button onClick={() => undo(undoId)} disabled={busy}>
                    Undo
                  </Button>
                )
              }
            >
              {outcome.message}
            </Notice>
          )}
          {waiting.map((request) => (
            <Notice
              key={request.id}
              tone="caution"
              action={
                <Button onClick={() => review(request)} disabled={busy}>
                  Review
                </Button>
              }
            >
              {request.requester.kind === "agent" && `“${request.requester.name}” asks: `}
              {request.preview.title}
            </Notice>
          ))}
          {project && stale && <Notice tone="caution">{stale}</Notice>}
        </div>
        {project ? <Project key={project.folder} project={project} /> : <Welcome />}
      </main>

      {managingAccounts && <AccountsWindow />}
      {managingAgents && <AgentsWindow />}
      {managingKeys && <KeysWindow />}
      <ActionReview />
    </div>
  );
}

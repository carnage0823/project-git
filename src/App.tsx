import { Moon, RefreshCw, Sun } from "lucide-react";
import { useEffect } from "react";
import { APP_NAME } from "./brand";
import { Project } from "./screens/Project";
import { Welcome } from "./screens/Welcome";
import { useStore } from "./store";
import { useTheme } from "./theme";
import { ActionReview } from "./ui/ActionReview";
import { Button } from "./ui/Button";
import { Notice } from "./ui/Notice";

export function App() {
  const { repository, outcome, error, busy, checkGit, refresh, closeRepository, undo } = useStore();
  const { theme, toggle } = useTheme();
  const undoId = outcome?.undoId ?? null;

  useEffect(() => {
    void checkGit();
  }, [checkGit]);

  return (
    <div className="flex h-screen flex-col">
      <header className="flex items-center gap-1 border-b border-line bg-surface px-4 py-2">
        <span className="mr-auto font-semibold">{APP_NAME}</span>
        {repository && (
          <>
            <Button look="quiet" onClick={closeRepository} disabled={busy}>
              Close project
            </Button>
            <Button look="quiet" onClick={refresh} disabled={busy} aria-label="Refresh">
              <RefreshCw aria-hidden className="size-4" />
            </Button>
          </>
        )}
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

      <main className="flex-1 overflow-y-auto p-8">
        <div className="mx-auto mb-6 max-w-2xl">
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
        </div>
        {repository ? <Project key={repository.folder} repository={repository} /> : <Welcome />}
      </main>

      <ActionReview />
    </div>
  );
}

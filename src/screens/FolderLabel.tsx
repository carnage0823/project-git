import { useStore } from "../store";

const common = ["Claude", "Codex", "Human"];

/** Who works in this folder, according to the person. The app never guesses. */
export function FolderLabel({ folder }: { folder: string }) {
  const { labels, setLabel } = useStore();
  const label = labels[folder] ?? "";
  return (
    <form
      // Starts afresh when the saved label changes.
      key={`${folder}\n${label}`}
      className="mt-4 flex flex-wrap items-center gap-2 text-sm"
      onSubmit={(event) => {
        event.preventDefault();
        void setLabel(folder, String(new FormData(event.currentTarget).get("label")));
      }}
    >
      <label htmlFor="folder-label">Who works in this folder?</label>
      <input
        id="folder-label"
        name="label"
        list="folder-labels"
        defaultValue={label}
        maxLength={40}
        placeholder="Not set"
        autoComplete="off"
        onBlur={(event) =>
          event.target.value.trim() !== label && event.target.form?.requestSubmit()
        }
        className="min-h-8 w-40 rounded-lg border border-line bg-surface px-3 placeholder:text-muted"
      />
      <datalist id="folder-labels">
        {common.map((name) => (
          <option key={name} value={name} />
        ))}
      </datalist>
    </form>
  );
}

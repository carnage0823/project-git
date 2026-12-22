import { useId } from "react";
import type { Branch } from "../api";

type Props = {
  label: string;
  branches: Branch[];
  value: string;
  onChange: (fullName: string) => void;
  /** Adds a choice for all branches together, with an empty value. */
  all?: string;
};

export function BranchSelect({ label, branches, value, onChange, all }: Props) {
  const id = useId();
  const group = (title: string, online: boolean) => {
    const items = branches.filter((branch) => branch.online === online);
    return (
      items.length > 0 && (
        <optgroup label={title}>
          {items.map((branch) => (
            <option key={branch.fullName} value={branch.fullName}>
              {branch.name}
            </option>
          ))}
        </optgroup>
      )
    );
  };
  return (
    <div className="min-w-0">
      <label htmlFor={id} className="mb-1 block text-xs font-medium text-muted">
        {label}
      </label>
      <select
        id={id}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        className="min-h-9 w-60 max-w-full rounded-lg border border-line bg-surface px-2 text-sm"
      >
        {all && <option value="">{all}</option>}
        {group("On this computer", false)}
        {group("Online", true)}
      </select>
    </div>
  );
}

import { type ComponentProps, type ReactNode, useId } from "react";

export const inputLook =
  "min-h-9 w-full rounded-lg border border-line bg-surface px-3 text-sm placeholder:text-muted";

type Props = ComponentProps<"input"> & { label: string; help?: ReactNode };

export function Field({ label, help, className = "", ...rest }: Props) {
  const id = useId();
  return (
    <div className={className}>
      <label htmlFor={id} className="mb-1 block text-sm font-medium">
        {label}
      </label>
      <input
        id={id}
        aria-describedby={help ? `${id}-help` : undefined}
        autoComplete="off"
        autoCapitalize="off"
        spellCheck={false}
        className={inputLook}
        {...rest}
      />
      {help && (
        <p id={`${id}-help`} className="mt-1 text-xs text-muted">
          {help}
        </p>
      )}
    </div>
  );
}

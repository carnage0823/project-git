import { CircleCheck, CircleX, TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";

const tones = {
  good: { Icon: CircleCheck, color: "text-good" },
  caution: { Icon: TriangleAlert, color: "text-caution" },
  danger: { Icon: CircleX, color: "text-danger" },
};

type Props = {
  tone: keyof typeof tones;
  children: ReactNode;
  /** Technical wording, folded away by default. */
  detail?: string | null;
  action?: ReactNode;
};

export function Notice({ tone, children, detail, action }: Props) {
  const { Icon, color } = tones[tone];
  return (
    <div
      role={tone === "danger" ? "alert" : "status"}
      className={`flex gap-3 rounded-xl border border-line bg-surface p-4 text-sm ${detail ? "items-start" : "items-center"}`}
    >
      <Icon aria-hidden className={`${detail ? "mt-0.5" : ""} size-4 shrink-0 ${color}`} />
      <div className="min-w-0 flex-1">
        <div>{children}</div>
        {detail && <Details>{detail}</Details>}
      </div>
      {action}
    </div>
  );
}

export function Details({ children }: { children: ReactNode }) {
  return (
    <details className="mt-2 text-sm text-muted">
      <summary className="w-fit cursor-pointer rounded">Details</summary>
      <pre className="mt-2 overflow-x-auto rounded-lg bg-sunken p-3 font-mono text-xs whitespace-pre-wrap">
        {children}
      </pre>
    </details>
  );
}

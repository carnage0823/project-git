/** Turns facts about Git into plain language. */
import type { ChangeKind, FileChange, Head, Overview, Upload } from "./api";

export const count = (n: number, one: string, many = `${one}s`) =>
  `${n.toLocaleString()} ${n === 1 ? one : many}`;

export const shortId = (id: string) => id.slice(0, 7);

export const lastPart = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;

export function sizeText(bytes: number): string {
  if (bytes < 1024) return count(bytes, "byte");
  const units = ["KB", "MB", "GB"];
  let size = bytes / 1024;
  let unit = 0;
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024;
    unit += 1;
  }
  return `${size.toFixed(size < 10 ? 1 : 0)} ${units[unit]}`;
}

/** A line of a `.gitignore` file in plain words. */
export function ruleText(rule: string): string {
  if (rule.startsWith("!")) return `Except: ${ruleText(rule.slice(1))}`;
  const plain = rule.replace(/\\(.)/g, "$1").trimEnd();
  if (/[*?[]/.test(rule.replace(/^\*\./, "").replace(/\\./g, "")))
    return `Everything that matches ${plain}`;
  if (rule.startsWith("*.")) return `All files ending in ${plain.slice(1)}`;
  const name = plain.replace(/^\/|\/$/g, "");
  const oneplace = plain.replace(/\/$/, "").includes("/");
  if (plain.endsWith("/")) return oneplace ? `The folder ${name}` : `Every folder called ${name}`;
  return oneplace ? `Only ${name}` : `Everything called ${name}`;
}

/** `refs/heads/main` as `main`. */
export const refName = (fullName: string) => fullName.replace(/^refs\/(heads|remotes|tags)\//, "");

export const headName = (head: Head) =>
  head.kind === "branch"
    ? head.name
    : head.kind === "noCommitsYet"
      ? head.branch
      : `Commit ${shortId(head.commit)}`;

export function uploadText(upload: Upload): string {
  switch (upload.kind) {
    case "noRemote":
      return "Only on this computer";
    case "notLinked":
      return "Never uploaded";
    case "gone":
      return "Online copy was deleted";
    case "linked": {
      const { ahead, behind } = upload;
      const parts = [];
      if (ahead) parts.push(`${count(ahead, "commit")} not uploaded`);
      if (behind) parts.push(`${count(behind, "commit")} to download`);
      return parts.join(", ") || "Matches the online copy";
    }
  }
}

export const unfinishedText: Record<NonNullable<Overview["unfinished"]>, string> = {
  merge: "Two branches are being combined, and it isn't finished.",
  rebase: "Commits are being moved onto another branch, and it isn't finished.",
  cherryPick: "A commit is being copied here, and it isn't finished.",
  revert: "A commit is being reversed, and it isn't finished.",
  bisect: "A search for the commit that caused a problem is still running.",
};

export const changeText: Record<ChangeKind, string> = {
  new: "New",
  edited: "Edited",
  deleted: "Deleted",
  renamed: "Renamed",
  conflicted: "Clash",
};

const relative = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });
const steps = [
  ["year", 31_536_000],
  ["month", 2_592_000],
  ["day", 86_400],
  ["hour", 3_600],
  ["minute", 60],
] as const;

export function ago(time: number, now = Date.now() / 1000): string {
  const seconds = time - now;
  for (const [unit, size] of steps) {
    if (Math.abs(seconds) >= size) return relative.format(Math.trunc(seconds / size), unit);
  }
  return "just now";
}

/** A plain message for a commit, from nothing but the names of the changed files. */
export function describe(changes: FileChange[]): string {
  const verbs = { new: "add", deleted: "delete", renamed: "move" } as Partial<
    Record<string, string>
  >;
  const groups = new Map<string, string[]>();
  for (const { kind, path } of changes) {
    const verb = verbs[kind] ?? "edit";
    groups.set(verb, [...(groups.get(verb) ?? []), lastPart(path)]);
  }
  const parts = [...groups].map(([verb, names]) => {
    const list = names.length > 2 ? count(names.length, "file") : names.join(" and ");
    return `${verb} ${list}`;
  });
  const text = parts.join(", ");
  return text.charAt(0).toUpperCase() + text.slice(1);
}

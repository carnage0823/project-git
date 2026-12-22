/** Splits a file with Git's clash marks into parts that agree and parts that need a decision. */
export type Part = { kind: "same"; text: string } | { kind: "clash"; ours: string; theirs: string };

export type Choice = "ours" | "theirs" | "both";

export function splitClashes(text: string): Part[] {
  const parts: Part[] = [];
  let same = "";
  let clash: { ours: string; theirs: string } | null = null;
  let side: "ours" | "base" | "theirs" = "ours";
  let raw = "";

  // Keeps each line's own ending, so nothing else in the file changes.
  for (const line of text.split(/(?<=\n)/)) {
    if (!clash) {
      if (line.startsWith("<<<<<<< ")) {
        if (same) parts.push({ kind: "same", text: same });
        same = "";
        clash = { ours: "", theirs: "" };
        side = "ours";
        raw = line;
      } else {
        same += line;
      }
      continue;
    }
    raw += line;
    if (line.startsWith("||||||| ") && side === "ours") side = "base";
    else if (/^=======\r?\n?$/.test(line) && side !== "theirs") side = "theirs";
    else if (line.startsWith(">>>>>>> ") && side === "theirs") {
      parts.push({ kind: "clash", ...clash });
      clash = null;
    } else if (side !== "base") clash[side] += line;
  }
  // Marks that never end are ordinary text.
  if (clash) same += raw;
  if (same) parts.push({ kind: "same", text: same });
  return parts;
}

/** The finished text, or null while a decision is missing. */
export function joinClashes(parts: Part[], choices: (Choice | undefined)[]): string | null {
  let index = 0;
  let text = "";
  for (const part of parts) {
    if (part.kind === "same") {
      text += part.text;
      continue;
    }
    const choice = choices[index++];
    if (!choice) return null;
    if (choice !== "theirs") text += part.ours;
    // Without this, the last line of one side would run into the first of the other.
    if (choice === "both" && part.ours && !part.ours.endsWith("\n")) text += "\n";
    if (choice !== "ours") text += part.theirs;
  }
  return text;
}

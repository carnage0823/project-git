/** What is in the agent's text box: the last line that starts with its mark. */
export function textBox(lines: string[]) {
  const marked = lines.map((line) => /^[\s│]*[❯›>](?:\s+(.*?))?[\s│]*$/.exec(line));
  const last = marked.filter((found) => found !== null).at(-1);
  return last ? (last[1] ?? "") : null;
}

/** Whether a line of the box is the start of this text, or stands for a long one. */
export function holds(box: string | null, text: string) {
  if (!box) return false;
  return (box.length >= 10 && text.startsWith(box)) || /^\[Pasted text #\d+[^\]]*\]$/.test(box);
}

/**
 * Whether the text has just landed in an empty box, so that Enter sends it and nothing else. If
 * the agent is asking something, the text doesn't show up, and Enter would answer for the person.
 */
export const landed = (text: string, before: string | null, after: string | null) =>
  before !== after && holds(after, text);

import { expect, test } from "vitest";
import { landed, textBox } from "./agentScreen";

const question = "Read my uncommitted changes in the files below and write a commit message.";
const line = "─".repeat(60);
// As Claude Code 2.1.356 draws them.
const empty = [line, "❯  ", line, "  ⏵⏵ auto mode on (shift+tab to cycle)"];
const filled = [
  line,
  "❯ Read my uncommitted changes in the files below and write",
  "  a commit message. ",
  line,
];
const asks = [" Trust this folder?", " ❯ No, exit", "   Yes, I trust this folder"];

const sends = (before: string[], after: string[]) =>
  landed(question, textBox(before), textBox(after));

test("a question is sent only from a text box that held nothing else", () => {
  expect(sends(empty, filled)).toBe(true);
  expect(sends(empty, [line, "❯ [Pasted text #1] ", line])).toBe(true);
  expect(sends(empty, empty)).toBe(false);
  expect(sends(["❯ my own words"], ["❯ my own words" + question])).toBe(false);
  expect(sends([], ["loading"])).toBe(false);
});

test("Enter is never pressed while the agent is asking something", () => {
  expect(sends(asks, asks)).toBe(false);
  expect(sends(empty, asks)).toBe(false);
  // The same question was sent earlier, and is still on the screen above.
  expect(sends([...filled, ...asks], [...filled, ...asks])).toBe(false);
  expect(sends([...filled, ...empty], [...filled, ...asks])).toBe(false);
  expect(sends(filled, filled)).toBe(false);
});

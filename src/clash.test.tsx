import { expect, test } from "vitest";
import { joinClashes, splitClashes } from "./clash";

const file = "top\r\n<<<<<<< HEAD\nmine\n=======\nyours\n>>>>>>> other\nend";

test("splits a clash from the rest and puts any choice back together", () => {
  const parts = splitClashes(file);
  expect(parts).toEqual([
    { kind: "same", text: "top\r\n" },
    { kind: "clash", ours: "mine\n", theirs: "yours\n" },
    { kind: "same", text: "end" },
  ]);
  expect(joinClashes(parts, [])).toBeNull();
  expect(joinClashes(parts, ["ours"])).toBe("top\r\nmine\nend");
  expect(joinClashes(parts, ["theirs"])).toBe("top\r\nyours\nend");
  expect(joinClashes(parts, ["both"])).toBe("top\r\nmine\nyours\nend");
});

test("leaves out the original version if Git includes it", () => {
  const parts = splitClashes("<<<<<<< a\n1\n||||||| b\n0\n=======\n2\n>>>>>>> c\n");
  expect(parts).toEqual([{ kind: "clash", ours: "1\n", theirs: "2\n" }]);
});

test("keeps text that only looks like a clash", () => {
  for (const text of ["Title\n=======\ntext\n", "<<<<<<< a\nnever ends\n", ""]) {
    expect(joinClashes(splitClashes(text), [])).toBe(text);
  }
});

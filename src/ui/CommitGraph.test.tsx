import { expect, test } from "vitest";
import { layOut } from "./CommitGraph";

const commit = (id: string, ...parents: string[]) => ({ id, parents });

test("a single line of work stays in one column", () => {
  const rows = layOut([commit("c", "b"), commit("b", "a"), commit("a")]);
  expect(rows.map((row) => row.column)).toEqual([0, 0, 0]);
  expect(rows[0]!.above).toEqual([]);
  expect(rows[2]!.below).toEqual([]);
});

test("a merge opens a second column that joins again", () => {
  const rows = layOut([
    commit("merge", "left", "right"),
    commit("right", "base"),
    commit("left", "base"),
    commit("base"),
  ]);
  expect(rows.map((row) => row.column)).toEqual([0, 1, 0, 0]);
  expect(rows[0]!.below).toEqual([
    [0, 0],
    [0, 1],
  ]);
  // Both lines arrive at the commit they share.
  expect(new Set(rows[3]!.above.map(([, to]) => to))).toEqual(new Set([0]));
  expect(rows[3]!.below).toEqual([]);
});

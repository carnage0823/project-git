import { expect, test } from "vitest";
import coverage from "./coverage.json";

const headings = {
  here: "In the app",
  planned: "Not yet",
  internal: "Behind the scenes",
};

/** The public list is made from the one that the app shows. `npx vitest run -u` updates it. */
test("the public list of Git commands is up to date", async () => {
  const names = coverage.map(({ command }) => command);
  expect(new Set(names).size).toBe(names.length);
  let text = `# What the app covers

Every command of Git, and whether the app offers it. Made from \`src/coverage.json\`.
`;
  for (const [status, heading] of Object.entries(headings)) {
    const items = coverage.filter((item) => item.status === status);
    text += `\n## ${heading} (${items.length})\n\n`;
    if (status === "internal") {
      text += `Used by Git itself, by servers or by this app. There is nothing to offer by hand.\n\n`;
      text += `${items.map(({ command }) => `\`${command}\``).join(", ")}\n`;
      continue;
    }
    for (const { command, what, where } of items) {
      expect(what, command).not.toBe("");
      expect(where !== "", command).toBe(status === "here");
      text += `- \`${command}\`: ${what}${where && ` (${where})`}\n`;
    }
  }
  await expect(text).toMatchFileSnapshot("../docs/git-coverage.md");
});

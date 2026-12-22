// Writes CREDITS.md: everything that ships inside the app, with its licence texts.
// Run `npm run credits` after adding or updating a dependency.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const run = (program, ...args) =>
  execFileSync(program, args, { encoding: "utf8", maxBuffer: 1 << 28 });
const lines = (text) => [...new Set(text.split("\n").filter(Boolean))];

function licenceTexts(folder) {
  return readdirSync(folder)
    .filter((name) => /^(licen[cs]e|copying|notice|unlicense)/i.test(name))
    .filter((name) => !/\.(rs|js|json)$/i.test(name))
    .flatMap((name) => {
      try {
        return [readFileSync(join(folder, name), "utf8").replace(/\r/g, "").trim()];
      } catch {
        return []; // A folder of licences.
      }
    })
    .filter(Boolean);
}

const metadata = JSON.parse(run("cargo", "metadata", "--format-version", "1", "--locked"));
const shipped = new Set(
  lines(
    run(
      "cargo",
      "tree",
      "--locked",
      "-p",
      "branchboard",
      "-e",
      "normal",
      "--target",
      "all",
      "--prefix",
      "none",
      "--format",
      "{p}",
    ),
  ).map((line) => line.split(" ").slice(0, 2).join(" ")),
);
const rust = metadata.packages
  .filter((item) => item.source && shipped.has(`${item.name} v${item.version}`))
  .map((item) => ({
    name: item.name,
    version: item.version,
    licence: item.license ?? "see its text",
    link: item.repository ?? `https://crates.io/crates/${item.name}`,
    texts: licenceTexts(dirname(item.manifest_path)),
  }));

const npm = process.platform === "win32" ? "npm.cmd" : "npm";
const web = lines(run(npm, "ls", "--omit=dev", "--all", "--parseable"))
  .slice(1)
  .filter((folder) => existsSync(join(folder, "package.json")))
  .map((folder) => {
    const item = JSON.parse(readFileSync(join(folder, "package.json"), "utf8"));
    return {
      name: item.name,
      version: item.version,
      licence: item.license ?? "see its text",
      link: `https://www.npmjs.com/package/${item.name}`,
      texts: licenceTexts(folder),
    };
  });

const byName = (a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0);
const list = (items) =>
  items
    .sort(byName)
    .map((item) => `- [${item.name}](${item.link}) ${item.version}: ${item.licence}`)
    .join("\n");

// Many share the same text word for word.
const users = new Map();
for (const { name, texts } of [...web.sort(byName), ...rust.sort(byName)]) {
  for (const text of texts) users.set(text, [...(users.get(text) ?? []), name]);
}
const texts = [...users]
  .map(([text, names]) => `### ${[...new Set(names)].join(", ")}\n\n~~~~text\n${text}\n~~~~`)
  .join("\n\n");

const missing = [...web, ...rust].filter((item) => item.texts.length === 0);

writeFileSync(
  "CREDITS.md",
  `# Credits

Branchboard is built on the work of many people who share their code for free. Thank you.

The main ones are [Tauri](https://tauri.app), [React](https://react.dev),
[Tailwind CSS](https://tailwindcss.com), [Radix](https://www.radix-ui.com),
[Lucide](https://lucide.dev) for the icons, [xterm.js](https://xtermjs.org) and
[highlight.js](https://highlightjs.org). The app uses the [Git](https://git-scm.com) that is
installed on the computer, and doesn't include it.

This file is made by \`npm run credits\`. It lists what ships inside the app on any system.

## In the window

${list(web)}

## In the program

${list(rust)}

## Licence texts

These name their licence but come without its text, which is behind their links above:
${[...new Set(missing.map(({ name }) => name))].join(", ")}.

${texts}
`,
);
console.log(`${web.length + rust.length} listed, ${users.size} different licence texts.`);

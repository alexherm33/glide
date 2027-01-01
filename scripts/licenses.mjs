/** Collects the licences of everything that ends up in the program. */
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const packages = [];
const texts = (dir) =>
  readdirSync(dir)
    .filter(
      (f) => /^(licen[cs]e|copying|notice|unlicense)/i.test(f) && /(^[^.]*|\.(md|txt))$/i.test(f),
    )
    .map((f) => readFileSync(join(dir, f), "utf8").replace(/\r\n/g, "\n").trim());

// Rust: what the Windows program links, without build tools and tests.
const cargo = JSON.parse(
  execFileSync(
    "cargo",
    [
      "metadata",
      "--format-version",
      "1",
      "--locked",
      "--filter-platform",
      "x86_64-pc-windows-msvc",
    ],
    { maxBuffer: 1 << 28 },
  ),
);
const nodes = new Map(cargo.resolve.nodes.map((n) => [n.id, n]));
const wanted = new Set();
const visit = (id) => {
  if (wanted.has(id)) return;
  wanted.add(id);
  for (const dep of nodes.get(id).deps) {
    if (dep.dep_kinds.some((k) => k.kind === null)) visit(dep.pkg);
  }
};
visit(cargo.packages.find((p) => p.name === "glide-desktop").id);
for (const p of cargo.packages) {
  if (!wanted.has(p.id) || p.source === null) continue;
  packages.push({
    name: p.name,
    version: p.version,
    licence: p.license ?? "see text",
    texts: texts(dirname(p.manifest_path)),
  });
}

// JavaScript: production packages, plus what the builds copy into the pages.
const lock = JSON.parse(readFileSync("package-lock.json", "utf8")).packages;
const copied = ["node_modules/@noble/hashes", "node_modules/tailwindcss"];
for (const [path, p] of Object.entries(lock)) {
  if (!path || (p.dev && !copied.includes(path)) || p.optional || !existsSync(path)) continue;
  packages.push({
    name: path.replace(/^.*node_modules\//, ""),
    version: p.version,
    licence: p.license ?? "see text",
    texts: texts(path),
  });
}

packages.sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
const shared = new Map();
for (const p of packages) {
  for (const text of p.texts)
    shared.set(text, [...(shared.get(text) ?? []), `${p.name} ${p.version}`]);
}
const rule = "=".repeat(72);
const output = [
  "Glide uses the following open-source software.",
  "",
  ...packages.map((p) => `${p.name} ${p.version}: ${p.licence}`),
  ...[...shared].map(([text, users]) => `\n${rule}\n${users.join(", ")}\n${rule}\n\n${text}`),
  "",
].join("\n");
mkdirSync("public", { recursive: true });
writeFileSync("public/licenses.txt", output);
const silent = packages.filter((p) => p.texts.length === 0).length;
console.log(`licences: ${packages.length} packages, ${silent} without a separate licence file`);

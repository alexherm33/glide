/** Collects the installer, the portable ZIP and their checksums in `release/`. */
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";

const { version } = JSON.parse(readFileSync("package.json", "utf8"));
const portable = `target/portable/Glide-${version}`;
mkdirSync("release", { recursive: true });
mkdirSync(portable, { recursive: true });

const installer = `Glide_${version}_x64-setup.exe`;
copyFileSync(`target/release/bundle/nsis/${installer}`, `release/${installer}`);

copyFileSync("target/release/Glide.exe", `${portable}/Glide.exe`);
copyFileSync("LICENSE", `${portable}/LICENSE.txt`);
writeFileSync(`${portable}/glide-portable.txt`, "Glide keeps its settings in this folder.\r\n");
const zip = `Glide_${version}_x64-portable.zip`;
execFileSync("powershell", [
  "-NoProfile",
  "-Command",
  `Compress-Archive -Path '${portable}' -DestinationPath 'release/${zip}' -Force`,
]);

const sums = [installer, zip].map(
  (name) =>
    `${createHash("sha256")
      .update(readFileSync(`release/${name}`))
      .digest("hex")}  ${name}`,
);
writeFileSync("release/SHA256SUMS.txt", `${sums.join("\n")}\n`);
console.log(sums.join("\n"));

/**
 * Measures the release build: start, idle use, speed and memory.
 *
 * Needs `npx tauri build --no-bundle`. The client runs on the same computer, so
 * this shows what Glide can do at most, not the speed of a Wi-Fi network.
 *
 * Usage: node tests/bench/run.mjs [size in GB, default 0.5]
 */
import { execFile, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import {
  closeSync,
  copyFileSync,
  fsyncSync,
  mkdirSync,
  openSync,
  rmSync,
  statSync,
  writeFileSync,
  writeSync,
} from "node:fs";
import { request } from "node:http";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { promisify } from "node:util";
import { chromium } from "playwright";

const run = promisify(execFile);
const MB = 1024 * 1024;
const CHUNK = 16 * MB;
const size = Math.round(Number(process.argv[2] ?? 0.5) * 1024) * MB;
const home = resolve("target/bench");
const data = join(home, "Glide data");
// One fixed folder: if a run is stopped by hand, the next one cleans up after it.
const work = join(tmpdir(), "glide-bench");
rmSync(work, { recursive: true, force: true });
mkdirSync(work);
const program = join(home, "Glide.exe");
mkdirSync(home, { recursive: true });
copyFileSync(resolve("target/release/Glide.exe"), program);
writeFileSync(join(home, "glide-portable.txt"), "");
rmSync(data, { recursive: true, force: true });
mkdirSync(data);
writeFileSync(
  join(data, "settings.json"),
  JSON.stringify({
    language: "en",
    checkUpdates: false,
    downloadDir: join(work, "received"),
    notifications: false,
    sounds: false,
  }),
);

const started = performance.now();
let status = async () => "unknown";
const app = spawn(program, [], {
  env: {
    ...process.env,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9334",
    WEBVIEW2_USER_DATA_FOLDER: join(work, "webview"),
  },
});
const closed = new Promise((done) => app.once("exit", done));

/** Memory and processor time of Glide itself, without the window's browser parts. */
async function usage() {
  const { stdout } = await run("powershell", [
    "-NoProfile",
    "-Command",
    `$p = Get-Process -Id ${app.pid}; "$([long]$p.PrivateMemorySize64) $([long]$p.PeakWorkingSet64) $([long]$p.TotalProcessorTime.TotalMilliseconds)"`,
  ]);
  const [memory, peak, cpu] = stdout.trim().split(" ").map(Number);
  return { memory: memory / MB, peak: peak / MB, cpu };
}

const http = (origin, method, path, headers = {}, body) =>
  new Promise((done, fail) => {
    const req = request(origin + path, { method, headers: { origin, ...headers } }, done);
    req.once("error", fail);
    req.end(body);
  });
const json = async (reply) => {
  const parts = [];
  for await (const part of reply) parts.push(part);
  const text = Buffer.concat(parts).toString();
  if (reply.statusCode >= 300) throw new Error(`${reply.statusCode} ${text}`);
  return text ? JSON.parse(text) : null;
};

try {
  let browser;
  while (!browser) {
    browser = await chromium.connectOverCDP("http://127.0.0.1:9334").catch(() => null);
    if (performance.now() - started > 20_000)
      throw new Error("the window did not open. Close Glide first if it is already running");
  }
  const window = browser.contexts()[0].pages()[0];
  await window.getByText("Scan to connect").waitFor();
  console.log(`start until the code is visible   ${Math.round(performance.now() - started)} ms`);
  const call = (command, args) =>
    window.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [command, args]);

  status = async () => JSON.stringify((await call("snapshot")).server);
  const { server, pairing } = await call("snapshot");
  const origin = server.address.replace(/\/$/, "");
  const type = { "content-type": "application/json" };
  const claim = await json(
    await http(
      origin,
      "POST",
      "/api/pair",
      type,
      JSON.stringify({ token: pairing.url.split("#")[1] }),
    ),
  );
  await call("decide", { id: claim.id, approve: true, remember: false });
  const approved = await http(origin, "GET", `/api/pair/${claim.id}`, {
    "x-glide-pairing": claim.secret,
  });
  const cookie = approved.headers["set-cookie"].map((c) => c.split(";")[0]).join("; ");
  await json(approved);
  const session = await json(await http(origin, "GET", "/api/session", { cookie }));
  const auth = { cookie, "x-glide-csrf": session.csrf };

  // Starting up takes a moment, so each part is shown separately.
  const loads = [];
  let idle = await usage();
  for (let i = 0; i < 5; i++) {
    const from = performance.now();
    await new Promise((r) => setTimeout(r, 4000));
    const next = await usage();
    loads.push((((next.cpu - idle.cpu) / (performance.now() - from)) * 100).toFixed(1));
    idle = next;
  }
  console.log(`processor use without transfers   ${loads.join(", ")} % of one core, per 4 s`);
  console.log(`idle memory of Glide.exe          ${idle.memory.toFixed(0)} MB`);

  // The same block is sent over and over: making data must not slow the test down.
  const block = Buffer.alloc(CHUNK, createHash("sha512").update("glide").digest());
  let highest = 0;
  const sampling = setInterval(
    () => void usage().then((u) => (highest = Math.max(highest, u.memory))),
    2000,
  );
  const speed = (start) => `${Math.round(size / 1e6 / ((performance.now() - start) / 1000))} MB/s`;

  let start = performance.now();
  const plain = join(work, "plain.bin");
  const handle = openSync(plain, "w");
  for (let offset = 0; offset < size; offset += CHUNK) {
    writeSync(handle, block, 0, Math.min(CHUNK, size - offset));
  }
  fsyncSync(handle);
  closeSync(handle);
  console.log(`this drive alone, for comparison  ${speed(start)}`);
  rmSync(plain);

  const [job] = await json(
    await http(
      origin,
      "POST",
      "/api/uploads",
      { ...auth, ...type },
      JSON.stringify({ files: [{ path: "big.bin", size, modified: 0 }] }),
    ),
  );
  start = performance.now();
  const pieces = [];
  for (let offset = 0; offset < size; offset += CHUNK) {
    const body = block.subarray(0, Math.min(CHUNK, size - offset));
    const sent = performance.now();
    await json(
      await http(
        origin,
        "PUT",
        `/api/uploads/${job.id}?offset=${offset}`,
        { ...auth, "content-length": body.length },
        body,
      ),
    );
    pieces.push(body.length / 1000 / (performance.now() - sent));
  }
  await json(
    await http(origin, "POST", `/api/uploads/${job.id}/complete`, { ...auth, ...type }, "{}"),
  );
  console.log(`phone to computer, ${size / MB / 1024} GB          ${speed(start)}`);
  const mean = (list) => Math.round(list.reduce((a, b) => a + b, 0) / list.length);
  console.log(
    `  first and last ten pieces       ${mean(pieces.slice(0, 10))} and ${mean(pieces.slice(-10))} MB/s`,
  );
  const file = join(work, "received", "big.bin");
  if (statSync(file).size !== size) throw new Error("wrong size");

  await call("share", { device: session.device.id, paths: [file] });
  const offer = (await call("snapshot")).transfers.find((t) => t.direction === "send");
  start = performance.now();
  let got = 0;
  for await (const part of await http(origin, "GET", `/api/files/${offer.id}`, { cookie }))
    got += part.length;
  if (got !== size) throw new Error(`received ${got} bytes`);
  console.log(`computer to phone, ${size / MB / 1024} GB          ${speed(start)}`);
  clearInterval(sampling);
  console.log(`highest memory during transfers   ${highest.toFixed(0)} MB`);
  await call("plugin:window|close", { label: "main" }).catch(() => undefined);
} catch (error) {
  console.error("FAILED:", error, "\nserver now:", await status().catch(String));
  process.exitCode = 1;
} finally {
  const quit = await Promise.race([
    closed.then(() => true),
    new Promise((r) => setTimeout(() => r(false), 5000)),
  ]);
  if (!quit) app.kill();
  await closed;
  await new Promise((r) => setTimeout(r, 500));
  // Only the temporary folder that this run created.
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
  process.exit();
}

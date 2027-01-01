/**
 * Drives the real Windows application together with a simulated phone.
 *
 * Needs a build: `npx tauri build --debug --no-bundle`. Settings and received
 * files go to a temporary folder, never to the user's own.
 *
 * Usage: node tests/e2e/run.mjs [chrome|webkit] [folder for screenshots]
 */
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { chromium, devices, webkit } from "playwright";

const engine = process.argv[2] ?? "chrome";
const shots = process.argv[3] && resolve(process.argv[3]);
const DEBUG_PORT = 9333;
// A fixed place, because Windows Firewall remembers programs by their path.
const home = resolve("target/e2e");
mkdirSync(home, { recursive: true });
const work = mkdtempSync(join(tmpdir(), "glide-e2e-"));
const received = join(work, "received");
const program = join(home, "Glide.exe");
const data = join(home, "Glide data");
const sha = (data) => createHash("sha256").update(data).digest("hex");

copyFileSync(resolve("target/debug/Glide.exe"), program);
writeFileSync(join(home, "glide-portable.txt"), "");
rmSync(data, { recursive: true, force: true });
mkdirSync(data);
writeFileSync(
  join(data, "settings.json"),
  JSON.stringify({
    language: "en",
    checkUpdates: false,
    theme: "dark",
    downloadDir: received,
    sounds: false,
    notifications: false,
  }),
);

const app = spawn(program, [], {
  env: {
    ...process.env,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${DEBUG_PORT}`,
    WEBVIEW2_USER_DATA_FOLDER: join(work, "webview"),
  },
});
const closed = new Promise((done) => app.once("exit", done));
app.stderr.on("data", (text) => process.stderr.write(text));
const cleanup = [];

async function step(name, action) {
  const start = performance.now();
  const result = await action();
  console.log(`ok  ${name} (${Math.round(performance.now() - start)} ms)`);
  return result;
}

async function connect() {
  // The very first start of WebView2 on a computer can take long.
  for (let i = 0; i < 240; i++) {
    if (app.exitCode !== null) {
      throw new Error(
        `Glide stopped with code ${app.exitCode}. Close Glide first if it is running`,
      );
    }
    try {
      const browser = await chromium.connectOverCDP(`http://127.0.0.1:${DEBUG_PORT}`);
      // The browser may be ready before the window has its page.
      const page = browser.contexts()[0]?.pages()[0];
      if (page) return page;
      await browser.close();
    } catch {
      // Not ready yet.
    }
    await new Promise((r) => setTimeout(r, 250));
  }
  throw new Error("the window did not open within a minute");
}

try {
  const window = await step("the window opens", connect);
  const problems = [];
  const watch = (page, name) => {
    page.on("pageerror", (e) => problems.push(`${name}: ${e.message}`));
    page.on("console", (m) => {
      if (m.type() === "error" && !m.text().includes("401")) problems.push(`${name}: ${m.text()}`);
    });
  };
  watch(window, "desktop");
  await window.getByText("Scan to connect").waitFor();
  const call = (command, args) =>
    window.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [command, args]);
  const shot = async (page, name) => {
    if (!shots) return;
    mkdirSync(shots, { recursive: true });
    await new Promise((r) => setTimeout(r, 250)); // Let colour transitions finish.
    await page.screenshot({ path: join(shots, `${name}.png`) });
  };
  await shot(window, "desktop-1-start");

  const browser =
    engine === "webkit" ? await webkit.launch() : await chromium.launch({ channel: "chrome" });
  cleanup.push(() => browser.close());
  const phoneContext = await browser.newContext({
    ...devices["iPhone 15"],
    locale: "nl-BE",
    colorScheme: "light",
  });
  const phone = await phoneContext.newPage();
  watch(phone, "phone");
  // Without the hidden line that repeats changes for screen readers.
  const screen = phone.locator("#app");

  const snapshot = await call("snapshot");
  await step("a stranger sees only the code form", async () => {
    await phone.goto(snapshot.server.address);
    await screen.getByText("Scan de code op je computer").waitFor();
    await shot(phone, "phone-1-scan");
  });

  await step("scanning, comparing the code and approving", async () => {
    await phone.goto(snapshot.pairing.url);
    await screen.getByText("Keur goed op").waitFor();
    assert.equal(new URL(phone.url()).hash, "", "the token must leave the address bar");
    const code = await phone.locator(".code").textContent();
    await window.getByRole("dialog").getByText(code).waitFor();
    await shot(phone, "phone-2-approve");
    await shot(window, "desktop-2-approve");
    await window.getByRole("button", { name: "Allow" }).click();
    await screen.getByText("Verbonden", { exact: true }).waitFor();
    await window.getByText("iPhone", { exact: true }).waitFor();
  });
  await shot(phone, "phone-3-home");

  const big = randomBytes(40 * 1024 * 1024);
  await step("phone to computer, 40 MB and a small file", async () => {
    await phone.locator("#pick-files").setInputFiles([
      { name: "Vakantie été.mov", mimeType: "video/quicktime", buffer: big },
      { name: "nota.txt", mimeType: "text/plain", buffer: Buffer.from("hallo") },
    ]);
    await screen.getByText("Bewaard en gecontroleerd").nth(1).waitFor({ timeout: 30_000 });
    assert.equal(sha(readFileSync(join(received, "Vakantie été.mov"))), sha(big));
    assert.equal(readFileSync(join(received, "nota.txt"), "utf8"), "hallo");
    await window.getByText("Received and checked").nth(1).waitFor();
  });

  const source = join(work, "Rapport.bin");
  writeFileSync(source, big);
  const photo = resolve("src-tauri/icons/icon.png");
  await step("computer to phone, and the same bytes arrive", async () => {
    const device = (await call("snapshot")).devices[0].id;
    await call("share", { device, paths: [source, photo] });
    await screen.getByText("Rapport.bin").waitFor();
    const [download] = await Promise.all([
      phone.waitForEvent("download"),
      phone.getByRole("link", { name: "Downloaden: Rapport.bin" }).click(),
    ]);
    assert.equal(sha(readFileSync(await download.path())), sha(big));
    await window.getByText("Sent to the browser on iPhone").waitFor();
    await phone.locator(".row-icon img").waitFor();
  });

  await step("text in both directions", async () => {
    await phone.getByRole("button", { name: "Tekst sturen" }).click();
    await phone.getByPlaceholder("Tekst of een link").fill("https://example.com/a");
    await phone.getByRole("button", { name: "Sturen", exact: true }).click();
    await window.getByText("https://example.com/a").waitFor();
    const device = (await call("snapshot")).devices[0].id;
    await call("send_text", { device, text: "<b>Hallo</b> vanaf de pc" });
    await screen.getByText("<b>Hallo</b> vanaf de pc").waitFor();
  });
  await shot(phone, "phone-4-busy");
  await shot(window, "desktop-3-transfers");
  await phone.emulateMedia({ colorScheme: "dark" });
  await shot(phone, "phone-5-dark");

  await step("the phone page survives a refresh", async () => {
    await phone.reload();
    await screen.getByText("Verbonden", { exact: true }).waitFor();
    await screen.getByText("Rapport.bin").waitFor();
  });

  await step("settings, history and the connection check open", async () => {
    await window.keyboard.press("Control+,");
    await window.getByRole("dialog", { name: "Settings" }).waitFor();
    for (const tab of [
      "Transfers",
      "Network",
      "Privacy and security",
      "Keyboard",
      "About",
      "General",
    ]) {
      await window.getByRole("dialog").getByRole("button", { name: tab, exact: true }).click();
      await shot(window, `desktop-settings-${tab.split(" ")[0].toLowerCase()}`);
    }
    await window.getByRole("dialog").getByRole("button", { name: "Network", exact: true }).click();
    await window.getByLabel("Encryption", { exact: true }).selectOption("automatic");
    await window.getByLabel("Name", { exact: true }).fill("not a name");
    await window.getByLabel("Token", { exact: true }).fill("x");
    await window.getByRole("checkbox").check();
    await window.getByRole("button", { name: "Set up encryption" }).click();
    await window.getByText("DuckDNS does not accept this name and token").waitFor();
    await window.getByLabel("Encryption", { exact: true }).selectOption("off");
    await window.getByRole("dialog").getByRole("button", { name: "About", exact: true }).click();
    await window.getByRole("button", { name: "Show", exact: true }).click();
    const licences = window.getByRole("dialog", { name: "Open-source licences" });
    await licences.getByText("Glide uses the following open-source software").waitFor();
    await shot(window, "desktop-8-licences");
    await window.keyboard.press("Escape");
    await licences.waitFor({ state: "detached" });
    await window.getByRole("dialog").getByRole("button", { name: "General", exact: true }).click();
    await window.getByLabel("Language", { exact: true }).selectOption("nl");
    await window.getByRole("dialog", { name: "Instellingen" }).waitFor();
    await window.getByLabel("Thema", { exact: true }).selectOption("light");
    await window.keyboard.press("Escape");
    await shot(window, "desktop-4-light-dutch");
    await window.keyboard.press("Control+h");
    await window.getByRole("dialog", { name: "Geschiedenis" }).getByText("nota.txt").waitFor();
    await shot(window, "desktop-5-history");
    await window.keyboard.press("Escape");
    await window.getByTitle("Verbinding controleren").click();
    await window.getByText("Glide is klaar op").waitFor();
    await shot(window, "desktop-6-diagnostics");
    await window.keyboard.press("Escape");
  });

  await step("a narrow window still offers the code", async () => {
    await window.setViewportSize({ width: 400, height: 640 });
    await window.getByRole("button", { name: "Toestel verbinden" }).waitFor();
    await shot(window, "desktop-7-narrow");
    await window.getByRole("button", { name: "Toestel verbinden" }).click();
    await window.getByText("Scan om te verbinden").waitFor();
    await window.setViewportSize({ width: 920, height: 640 });
  });

  await step("disconnecting reaches the phone", async () => {
    await window.getByRole("button", { name: "Verbinding verbreken: iPhone" }).click();
    await screen.getByText("Verbinding verbroken").waitFor();
    await phone.reload();
    await screen.getByText("Scan de code op je computer").waitFor();
  });

  assert.deepEqual(problems, []);
  await step("closing leaves nothing behind", async () => {
    await call("plugin:window|close", { label: "main" }).catch(() => undefined);
    await Promise.race([
      closed,
      new Promise((_, no) => setTimeout(() => no(new Error("still running")), 8000)),
    ]);
    assert.ok(!existsSync(join(received, ".glide-partial")), readdirSync(received).join());
  });
  console.log("\nAll end-to-end checks passed.");
} catch (error) {
  console.error("\nFAILED:", error);
  process.exitCode = 1;
} finally {
  for (const action of cleanup) await action();
  if (app.exitCode === null) app.kill();
  await closed;
  // Only the temporary folder that this run created.
  await new Promise((r) => setTimeout(r, 500));
  try {
    rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
  } catch {
    console.log(`Could not remove ${work}`);
  }
  process.exit();
}

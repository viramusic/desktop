// Publishes a new version of Vira, which people are then offered inside the app.
//
//   npm run release -- 0.3.0 "What's new, shown in the popup"
//
// This builds it into ../api/public (the api folder next to desktop/). People get it once that's pushed and pulled on the server.
import { execSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const [version, notes = ""] = process.argv.slice(2);
const fail = (text) => {
  console.error(text);
  process.exit(1);
};

const signingKey = join(homedir(), ".tauri/vira.key");

const confFile = join(root, "src-tauri/tauri.conf.json");
const current = JSON.parse(readFileSync(confFile, "utf8")).version;
const number = (v) => v.split(".").reduce((sum, n) => sum * 1000 + Number(n), 0);
if (!/^\d+\.\d+\.\d+$/.test(version ?? "")) fail(`Give a version higher than ${current}, such as: npm run release -- ${current.replace(/\d+$/, (n) => +n + 1)} "What's new"`);
if (number(version) < number(current)) fail(`${version} is lower than the current version, ${current}. People would never be offered it.`);
if (!existsSync(signingKey)) fail(`The signing key is missing: ${signingKey}\nInstalled apps only accept updates signed with it, so restore it from your backup.`);

// The version is written in three places.
const replace = (file, pattern) => {
  const path = join(root, file);
  const text = readFileSync(path, "utf8");
  if (!pattern.test(text)) fail(`No version found in ${file}`);
  writeFileSync(path, text.replace(pattern, (_, a, b) => a + version + b));
};
replace("src-tauri/tauri.conf.json", /("version": ")[\d.]+(")/);
replace("package.json", /("version": ")[\d.]+(")/);
replace("src-tauri/Cargo.toml", /(^version = ")[\d.]+(")/m);

execSync(`npx tauri build --config "{\\"bundle\\":{\\"createUpdaterArtifacts\\":true}}"`, {
  cwd: root,
  stdio: "inherit",
  env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY: readFileSync(signingKey, "utf8"), TAURI_SIGNING_PRIVATE_KEY_PASSWORD: process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? "" },
});

const file = `Vira_${version}_x64-setup.exe`;
const built = join(root, "src-tauri/target/release/bundle/nsis", file);
const out = join(root, "../api/public");
mkdirSync(out, { recursive: true });
// Only the newest one is ever offered, so older installers are cleared out.
for (const old of readdirSync(out)) if (/^Vira_[\d.]+_x64-setup\.exe$/.test(old)) rmSync(join(out, old));
copyFileSync(built, join(out, file));
writeFileSync(
  join(out, "latest.json"),
  JSON.stringify({ version, notes, date: new Date().toISOString(), file, signature: readFileSync(`${built}.sig`, "utf8").trim() }, null, 2),
);
console.log(`
Built api/public/${file}

To send it to everyone:
  1. In the api folder:  git add -A && git commit -m "Vira ${version}" && git push
  2. On the server:      cd ~/vira-api && git pull

Open apps offer it within two hours, others when they start.`);

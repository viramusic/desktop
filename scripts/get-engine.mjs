// Downloads what the player engine needs (Python and yt-dlp) into src-tauri/engine.
// Runs before `tauri dev` and `tauri build`; does nothing if everything is already there.
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

// Change a version and its checksum together.
const PARTS = [
  { to: ".", url: "https://www.python.org/ftp/python/3.14.11/python-3.14.11-embed-amd64.zip", sha256: "52b9775fe08eb7344068fb2ea161482cd78fdccbbe921603271cd60aaaec5964" },
  { to: "lib", pypi: "yt-dlp", version: "2026.12.12", sha256: "76b13e5485f34841bf10807be1103bb9d8e0551c0aef9aedbfd0e8eb69d9d974" },
  { to: "lib", pypi: "certifi", version: "2026.11.20", sha256: "7422df25243767b9877031a2248cb14d09ddac9beee846f4cef3d5c9191d488f" },
];

const dir = join(dirname(fileURLToPath(import.meta.url)), "../src-tauri/engine");
const stamp = join(dir, "parts.json");
if (process.platform !== "win32") {
  const linuxStamp = join(dir, "linux-parts.json");
  const wantedLinux = JSON.stringify({ packages: ["yt-dlp", "certifi"] });
  if (existsSync(linuxStamp) && readFileSync(linuxStamp, "utf8") === wantedLinux) process.exit(0);
  mkdirSync(join(dir, "lib"), { recursive: true });
  execFileSync("python3", ["-m", "pip", "install", "--disable-pip-version-check", "--target", join(dir, "lib"), "yt-dlp", "certifi"], { stdio: "inherit" });
  writeFileSync(linuxStamp, wantedLinux);
  process.exit(0);
}
const wanted = JSON.stringify(PARTS);
if (existsSync(stamp) && readFileSync(stamp, "utf8") === wanted) process.exit(0);

const get = async (url) => {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url} answered ${res.status}`);
  return res;
};

rmSync(dir, { recursive: true, force: true });
for (const part of PARTS) {
  let { url } = part;
  if (part.pypi) {
    const release = await (await get(`https://pypi.org/pypi/${part.pypi}/${part.version}/json`)).json();
    url = release.urls.find((u) => u.packagetype === "bdist_wheel").url;
  }
  console.log("Downloading", url);
  const data = Buffer.from(await (await get(url)).arrayBuffer());
  const sha256 = createHash("sha256").update(data).digest("hex");
  if (sha256 !== part.sha256) throw new Error(`Wrong checksum for ${url}: ${sha256}`);
  const to = join(dir, part.to);
  mkdirSync(to, { recursive: true });
  const zip = join(dir, "part.zip");
  writeFileSync(zip, data);
  // Windows' own tar opens zip files; the one in Git Bash doesn't.
  execFileSync(join(process.env.SystemRoot ?? "C:/Windows", "System32/tar.exe"), ["-xf", zip, "-C", to]);
  rmSync(zip);
}
writeFileSync(stamp, wanted);

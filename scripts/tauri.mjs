// `npm run tauri …`: the Tauri CLI with rustup's cargo on PATH. On a Mac with Homebrew it isn't
// there by default. Written in Node because Windows can't run `PATH=… tauri`.
import { spawnSync } from "node:child_process";
import { createRequire } from "node:module";
import { homedir } from "node:os";
import { delimiter, join } from "node:path";

const env = { ...process.env };
if (process.platform !== "win32") {
  env.PATH = ["/opt/homebrew/opt/rustup/bin", join(homedir(), ".cargo/bin"), env.PATH].join(delimiter);
}
const cli = createRequire(import.meta.url).resolve("@tauri-apps/cli/tauri.js");
const result = spawnSync(process.execPath, [cli, ...process.argv.slice(2)], { stdio: "inherit", env });
process.exit(result.status ?? 1);

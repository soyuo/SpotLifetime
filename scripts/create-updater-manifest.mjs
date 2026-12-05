import { readFile, readdir, writeFile } from "node:fs/promises";
import { join } from "node:path";

const root = "src-tauri/target/release/bundle";
const version = process.env.RELEASE_TAG;
if (!/^v\d+\.\d+\.\d+(?:[-+][\w.-]+)?$/.test(version ?? "")) throw new Error("RELEASE_TAG must be a semantic version tag");
const releaseVersion = version.slice(1);
const installers = (await readdir(join(root, "nsis"))).filter((name) => name.startsWith(`SpotLifetime_${releaseVersion}_`) && name.endsWith("-setup.exe"));
if (installers.length !== 1) throw new Error(`Expected one NSIS setup executable for ${version}, found ${installers.length}`);

const installer = installers[0];
const signature = await readFile(join(root, "nsis", `${installer}.sig`), "utf8");

const manifest = {
  version,
  notes: `SpotLifetime ${version}`,
  pub_date: new Date().toISOString(),
  platforms: {
    "windows-x86_64": {
      url: `https://github.com/soyuo/SpotLifetime/releases/download/${version}/${installer}`,
      signature: signature.trim(),
    },
  },
};
await writeFile(join(root, "latest.json"), `${JSON.stringify(manifest, null, 2)}\n`);

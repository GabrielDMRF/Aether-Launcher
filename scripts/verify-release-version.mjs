import { readFileSync } from "node:fs";

const appVersion = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8")).version;
const packageVersion = JSON.parse(readFileSync("package.json", "utf8")).version;
const cargoVersion = readFileSync("src-tauri/Cargo.toml", "utf8")
  .match(/^version\s*=\s*"([^"]+)"/m)?.[1];
const tag = process.env.RELEASE_TAG ?? process.env.GITHUB_REF_NAME;
const taggedVersion = tag?.replace(/^(beta-|critical-)?v/, "");
const isBetaTag = tag?.startsWith("beta-") ?? false;
const isPrereleaseVersion = appVersion.includes("-");

if (
  !tag
  || !cargoVersion
  || appVersion !== packageVersion
  || appVersion !== cargoVersion
  || appVersion !== taggedVersion
  || isBetaTag !== isPrereleaseVersion
) {
  console.error("La versión del tag, package.json, Cargo.toml y tauri.conf.json debe coincidir.");
  if (isBetaTag !== isPrereleaseVersion) {
    console.error("Los tags beta-v requieren una versión prerelease (por ejemplo, 0.2.0-beta.1).");
  }
  console.error(`tag=${tag ?? "(ausente)"} package=${packageVersion} cargo=${cargoVersion ?? "(ausente)"} tauri=${appVersion}`);
  process.exit(1);
}

console.log(`Versiones alineadas para publicar ${appVersion}.`);

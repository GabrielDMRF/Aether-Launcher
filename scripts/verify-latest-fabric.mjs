const timeoutMs = 20_000;
const attempts = 3;

async function fetchJson(url) {
  let lastError;
  for (let attempt = 1; attempt <= attempts; attempt += 1) {
    try {
      const response = await fetch(url, {
        headers: { accept: "application/json" },
        signal: AbortSignal.timeout(timeoutMs),
      });
      if (!response.ok) throw new Error(`${response.status} ${response.statusText}`);
      return await response.json();
    } catch (error) {
      lastError = error;
      if (attempt < attempts) await new Promise((resolve) => setTimeout(resolve, attempt * 1_000));
    }
  }
  throw new Error(`No se pudo verificar ${url} después de ${attempts} intentos: ${lastError}`);
}

function requireValue(value, label) {
  if (value === undefined || value === null || value === "") {
    throw new Error(`El catálogo oficial no contiene ${label}.`);
  }
  return value;
}

const manifest = await fetchJson("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json");
const latestRelease = requireValue(manifest.latest?.release, "la última versión estable de Minecraft");
const version = manifest.versions?.find((entry) => entry.id === latestRelease);
if (!version?.url) throw new Error(`No se encontró el manifiesto de Minecraft ${latestRelease}.`);

const game = await fetchJson(version.url);
if (game.id !== latestRelease) throw new Error(`El manifiesto devuelto no corresponde a ${latestRelease}.`);
requireValue(game.downloads?.client?.url, "la descarga del cliente");
requireValue(game.downloads?.client?.sha1, "el SHA-1 del cliente");
requireValue(game.assetIndex?.url, "el índice de assets");
requireValue(game.javaVersion?.majorVersion, "la versión principal de Java");
if (!Array.isArray(game.libraries) || !Array.isArray(game.arguments?.game) || !Array.isArray(game.arguments?.jvm)) {
  throw new Error(`Los metadatos de Minecraft ${latestRelease} no tienen argumentos o bibliotecas compatibles.`);
}

const loaders = await fetchJson(`https://meta.fabricmc.net/v2/versions/loader/${encodeURIComponent(latestRelease)}`);
if (!Array.isArray(loaders)) throw new Error("Fabric devolvió una lista de loaders no válida.");
const selected = loaders.find((entry) => entry.loader?.stable) ?? loaders[0];
const loaderVersion = requireValue(selected?.loader?.version, `un loader Fabric para Minecraft ${latestRelease}`);
const profileUrl = `https://meta.fabricmc.net/v2/versions/loader/${encodeURIComponent(latestRelease)}/${encodeURIComponent(loaderVersion)}/profile/json`;
const profile = await fetchJson(profileUrl);
if (profile.inheritsFrom !== latestRelease) {
  throw new Error(`El perfil Fabric ${profile.id ?? ""} no hereda de Minecraft ${latestRelease}.`);
}
requireValue(profile.id, "el ID del perfil Fabric");
requireValue(profile.mainClass, "la clase principal del perfil Fabric");
if (!Array.isArray(profile.libraries) || !profile.libraries.length) {
  throw new Error(`El perfil Fabric ${loaderVersion} no declara bibliotecas.`);
}
if (profile.arguments && (
  !Array.isArray(profile.arguments.game)
  || !Array.isArray(profile.arguments.jvm)
)) {
  throw new Error(`Los argumentos del perfil Fabric ${loaderVersion} no tienen el formato esperado.`);
}

console.log(
  `Verificado Minecraft ${latestRelease} (Java ${game.javaVersion.majorVersion}) `
  + `con Fabric ${loaderVersion}, ${profile.libraries.length} bibliotecas y perfil de lanzamiento válido.`,
);

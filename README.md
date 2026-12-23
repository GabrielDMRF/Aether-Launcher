# Aether Launcher — fases A, B, C, D y E

Launcher de escritorio para Minecraft Java Edition con Tauri 2, Rust y React/TypeScript. Se eligió Tauri por su menor consumo y tamaño de distribución frente a Electron; la lógica de sistema y credenciales permanece en Rust.

Incluye autenticación oficial Microsoft/Xbox/Minecraft, selector de versiones release del manifiesto Mojang, instalación Vanilla con verificación SHA-1, descarga concurrente reanudable, extracción de natives, compatibilidad con coordenadas Maven de versiones antiguas, detección de Java instalado, consola en vivo y gestión de instancias.

Cada instancia tiene su propio directorio de juego para mundos, capturas y ajustes, además de su versión, memoria y argumentos JVM. Las librerías y assets se comparten como caché para ahorrar espacio. Clonar una instancia copia su configuración, no los mundos. Quitar una instancia elimina su carpeta de juego y sus portadas personalizadas; las cachés compartidas se conservan.

## Requisitos para desarrollo

- Node.js 20.19+ o 22.12+ y npm.
- Rust estable y Cargo (`rustup`).
- Dependencias del sistema Tauri 2 para el SO:
  - Windows: Microsoft C++ Build Tools y WebView2 Runtime.
  - macOS: Xcode Command Line Tools.
  - Linux: WebKitGTK 4.1, OpenSSL, librerías GTK/ayatana-appindicator y Secret Service.
- Para ejecutar y compilar en cada sistema operativo, hazlo en un host de ese sistema.

## Registrar la aplicación Microsoft

1. En Microsoft Entra, registra una aplicación para **cuentas personales Microsoft** (o cuentas organizativas y personales si corresponde al producto).
2. Configura la plataforma **Mobile and desktop applications** y habilita el flujo de cliente público.
3. Usa el endpoint de autoridad `/consumers`; el launcher usa autorización OAuth 2.0 Authorization Code con PKCE y abre el navegador predeterminado. No se usa ni se debe distribuir un `client_secret`.
4. Copia el Application (client) ID en `.env.local`:

   ```dotenv
   VITE_MICROSOFT_CLIENT_ID=tu-client-id-publico
   ```

   `VITE_MICROSOFT_CLIENT_ID` no es una credencial secreta. No pongas tokens ni client secrets en ese archivo.

5. Si el tenant exige registrar redirect URIs explícitos, registra el loopback `http://localhost` bajo la plataforma de escritorio. El launcher asigna un puerto local aleatorio en cada inicio OAuth.

La autenticación solicita `XboxLive.signin` y `offline_access`, intercambia los tokens con Xbox Live/XSTS y Minecraft Services, y comprueba el perfil de Minecraft Java. Un error de cuenta sin perfil se muestra al usuario.

## Ejecutar

```powershell
npm install
npm run tauri dev
```

La interfaz web aislada, útil para iterar solo en el frontend, se ejecuta con `npm run dev`, pero los botones de cuenta requieren el runtime Tauri.

Para empaquetar el launcher en el sistema actual:

```powershell
npm run tauri build
```

Las pruebas unitarias Rust se ejecutan con:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml
```

La suite unitaria cubre autenticación PKCE, migración y selección de cuentas en el almacén seguro, validación de skins estándar y heredadas, manifiestos, hashes, argumentos de lanzamiento, resolución de Maven, loaders, instancias, perfil de Minecraft, capturas y necesidades de Artemis.

Las versiones instaladas se guardan bajo el directorio de datos de la aplicación, en `game/vanilla`. Si no existe una instancia, la pantalla Jugar ofrece crearla; al crear o clonar una, queda seleccionada y se abre su detalle. Cada detalle reúne resumen, mods, capturas y ajustes; el tiempo jugado se registra al cerrar Minecraft. La configuración de instancias se guarda en `instances/instances.json`; los datos de juego de cada una están en `instances/<id>/.minecraft`. Antes de jugar, Aether comprueba que existe el cliente y que su SHA-1 corresponde al manifiesto. Las librerías y assets comparten caché entre versiones. Si una descarga se interrumpe, se conserva su archivo temporal y se intenta reanudarla en el siguiente intento.

La creación de instancias usa un modal de una sola pantalla para nombre, versión, loader y portada; la memoria (512 MB–32 GB), Java y los argumentos JVM quedan agrupados en ajustes avanzados. En el detalle, los ajustes se organizan por subsecciones y la RAM se configura con el mismo slider. Los argumentos JVM se introducen uno por línea; Aether reserva la memoria, el classpath y la ruta de natives para evitar que un argumento sobrescriba la configuración de lanzamiento.

Minecraft ejecuta con el Java requerido por los metadatos de esa versión. Cada instancia puede usar un ejecutable Java personalizado o detectar Java desde `JAVA_HOME` o `PATH`; al iniciar, Aether comprueba que cumpla la versión mínima. Si Java no está instalado o no es compatible, el launcher informa del requisito. La descarga automática del runtime se añadirá en una fase posterior.

La instalación de Minecraft puede ocupar varios GB según la versión y los assets que se compartan; la caché del juego se mantiene separada del instalador del launcher.

## Seguridad de la sesión

El frontend nunca recibe tokens: solo recibe el nombre, UUID, URL/modelo de skin activa y la lista pública de capas que posee la cuenta. El flujo usa `state` aleatorio y PKCE S256; el callback acepta loopback local y expira a los cinco minutos. Los tokens Microsoft/Minecraft se serializan dentro de la credencial del sistema operativo mediante `keyring` (Windows Credential Manager, macOS Keychain o Secret Service en Linux). La renovación se hace en Rust; se pueden guardar varias cuentas y cerrar sesión elimina del almacén solo la cuenta activa. Las sesiones antiguas de cuenta única se migran al nuevo formato al guardar cambios.

En Linux, el entorno de escritorio debe tener Secret Service disponible. Si no está accesible, el launcher informa del error en lugar de guardar tokens en texto plano como alternativa.

Las imágenes y nombres de la biblioteca de skins se guardan en `skins/` dentro de la carpeta de datos de Aether; no contienen tokens de cuenta.

## Fase D: loaders y contenido

Dentro del detalle de cada instancia, **Ajustes** permite instalar o cambiar entre Vanilla, Fabric, Forge, NeoForge y Quilt con versiones compatibles consultadas a sus servicios oficiales. Al crear una instancia también se puede seleccionar un loader, que se instala automáticamente; la opción de modpack abre el catálogo filtrado para esa instancia. Los perfiles se combinan con los metadatos Vanilla y el lanzamiento usa el loader seleccionado. Las carpetas de mods y overrides permanecen aisladas por instancia.

Explorar carga recomendaciones de mods y modpacks desde Modrinth y CurseForge sin exigir una búsqueda inicial. Permite elegir por separado el proveedor y el tipo de contenido, y filtra por versión y loader de la instancia elegida. Antes de instalar, permite seleccionar entre las instancias compatibles. CurseForge lee `CURSEFORGE_API_KEY` del entorno del proceso; la clave no se solicita en Preferencias ni se incluye en el código distribuido. Las claves guardadas por versiones anteriores siguen funcionando. Para publicar el launcher, usa un proxy de servidor en vez de distribuir una clave de API dentro de una aplicación de escritorio. Dentro de una instancia, **Añadir mods** abre un catálogo lateral con resultados precargados y filtrados. Los mods se pueden activar, desactivar y quitar desde el detalle de su instancia. Los proyectos instalados desde catálogos se registran por instancia para actualizar sus versiones y dependencias; los archivos añadidos manualmente no se modifican. También importa modpacks `.mrpack` y ZIP de CurseForge, valida la versión de Minecraft y el loader requeridos, descarga sus dependencias y aplica overrides. Las descargas usan HTTPS, límites de tamaño y verifican SHA-1 cuando el catálogo lo proporciona.

Para desarrollo local en PowerShell, define la variable en la sesión que inicia Tauri:

```powershell
$env:CURSEFORGE_API_KEY = "<tu-clave-de-desarrollo>"
npm run tauri dev
```

No guardes la clave en el frontend, en archivos versionados ni en mensajes.

## Fase E: experiencia y utilidades

El panel de noticias consume las notas oficiales de Minecraft Java Edition. Cada instancia muestra sus capturas PNG/JPEG con límites de lectura. **Mi perfil** muestra la cuenta y su UUID copiable, permite cambiar entre cuentas guardadas y previsualiza skins y capas en 3D. Su biblioteca local permite guardar PNG de 64 × 64 o 64 × 32 heredados, importarlos por nombre público de jugador o URL oficial de textura, renombrarlos, quitarlos y aplicar una skin a la cuenta mediante Minecraft Services. También permite cambiar Classic/Slim en la skin activa sin seleccionar otra de la biblioteca. La búsqueda por nick usa Minecraft Services y el endpoint Mojang compatible; NameMC se abre como sitio externo para consultar el perfil. Las capas que ya posee la cuenta se pueden previsualizar, activar o quitar y sincronizar con el perfil. No incluye herramientas de dibujo. **Preferencias** permite personalizar el color de acento y consultar atajos.

La barra lateral principal contiene Jugar, Instancias, Explorar, Noticias y Preferencias, y añade Notificaciones justo encima del perfil. El perfil se abre desde el usuario en su parte inferior; las capturas se consultan desde la instancia. Atajos globales: `Ctrl/⌘+1` Jugar, `2` Instancias, `3` Explorar, `4` Noticias, `5` Preferencias y `,` Preferencias. `Ctrl/⌘+Enter` instala o inicia Minecraft desde la pantalla Jugar. Artemis, una gata carey en pixel art, recorre una línea de suelo: en Jugar usa el paisaje de la tarjeta y, al cambiar de sección, se desplaza a una zona inferior adecuada para esa vista. Alterna de forma autónoma las animaciones disponibles, incluidas `jump` y `climb`; comer, beber y dormir responden a sus necesidades. El playback es más pausado, responde al clic y el doble clic reproduce la secuencia fija `screen_leap → screen_slide → screen_return`. Sus necesidades se guardan en `artemis-state.json` en el directorio de datos de la aplicación y decaen según el tiempo transcurrido; durante instalaciones y lanzamientos usa animaciones de actividad. La barra lateral se puede contraer y recuerda su estado. Con movimiento reducido, Artemis permanece visible en reposo; el resto de la interfaz respeta la preferencia del sistema.

## Notificaciones y autoactualización

La sección **Notificaciones** consulta las releases públicas del repositorio, mantiene el historial de cambios y comprueba el canal Stable o Beta al iniciar. Las actualizaciones normales se instalan manualmente desde esa sección; una actualización marcada al inicio de sus notas con `[CRITICAL]` bloquea el lanzamiento de Minecraft hasta instalarla. El actualizador Tauri valida la firma antes de instalar. La descarga o validación fallida deja intactos el launcher instalado y los datos de las instancias; el actualizador solo sustituye archivos de la aplicación, no modifica mundos, mods ni carpetas de Minecraft.

El publicador debe conservar la clave privada fuera del repositorio y configurar los secretos **Actions → Secrets and variables → Actions**:

- `TAURI_SIGNING_PRIVATE_KEY`: contenido del archivo de clave privado.
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: contraseña de la clave.

En Windows, esta instalación guarda el par de firma en `%USERPROFILE%\.tauri\` y la contraseña protegida por DPAPI para el usuario actual. Para configurar los secretos, copia localmente el contenido de `aether-launcher` y recupera la contraseña con:

```powershell
$encrypted = Get-Content "$env:USERPROFILE\.tauri\aether-launcher-password.dpapi" | ConvertTo-SecureString
[Net.NetworkCredential]::new("", $encrypted).Password
```

No publiques esos valores ni los pongas en archivos versionados. El workflow `.github/workflows/release.yml` requiere tags `vX.Y.Z` para Stable, `beta-vX.Y.Z-beta.N` para Beta y `critical-vX.Y.Z` para una actualización crítica Stable. Antes de crear el tag, alinea la versión en `package.json`, `src-tauri/Cargo.toml` y `src-tauri/tauri.conf.json`; el workflow lo comprueba, compila Windows/macOS/Linux, firma los artefactos y publica los manifests. Beta mantiene un puntero de release estable llamado `beta`; Stable usa el `latest.json` de la última release no preliminar. Comparte el instalador NSIS (`.exe`) en Windows para que reciba updates firmadas. Para volver de Beta a Stable, cambia el canal en Notificaciones y comprueba/instala la release Stable.

La primera actualización solo estará disponible después de configurar esos secretos y publicar una release firmada. Los jugadores con una versión anterior, que no contiene el actualizador ni esta clave pública, deberán instalar manualmente una vez el nuevo `.exe`; las siguientes versiones ya podrán actualizarse desde el launcher. Si la instalación del sistema operativo falla, el launcher informa del error y conserva los datos de Minecraft; la recuperación automática de un instalador interrumpido depende del instalador del sistema y no se modifica ni elimina ninguna instancia como parte de este proceso.

## Fases

- [x] A — autenticación Microsoft/Xbox/Minecraft y UI inicial.
- [x] B — manifiesto oficial, descarga verificada y lanzamiento vanilla.
- [x] C — crear, clonar, editar y quitar instancias con configuración y carpeta de juego aisladas.
- [x] D — instalación de loaders y gestión/importación/actualización de mods y modpacks.
- [x] E — noticias, capturas, preferencias, perfil/skins, accesibilidad y pulido visual.

La integración local está lista; las actualizaciones distribuidas empezarán cuando el código se publique en GitHub, se configuren los dos secretos de firma y se publique la primera release.

# Aether Launcher

Un launcher de escritorio para **Minecraft: Java Edition**. Crea partidas separadas, elige versiones y loaders, instala mods y conserva la configuración de cada instancia por separado.

## Descargar

Descarga el instalador desde [Releases de Aether Launcher](https://github.com/GabrielDMRF/Aether-Launcher/releases). En Windows, usa el archivo `.exe` terminado en `setup.exe`. Descarga el instalador únicamente desde el repositorio oficial.

Si todavía no aparece un instalador en Releases, la publicación está pendiente; el código fuente y una etiqueta de versión no son un instalador.

## Primer inicio

1. Instala y abre Aether Launcher.
2. Inicia sesión con la cuenta Microsoft que tenga **Minecraft: Java Edition**.
3. En **Jugar** o **Instancias**, crea una instancia y elige una versión de Minecraft. Puedes usar Vanilla o elegir Fabric, Forge, NeoForge o Quilt.
4. Pulsa **Jugar**. Aether descargará y comprobará los archivos de Minecraft que falten.

La primera descarga puede tardar y ocupar varios gigabytes. Se necesita una versión de Java compatible con la versión elegida de Minecraft. Aether comprueba Java y avisa si no encuentra una versión adecuada; por ahora, Java no se descarga automáticamente.

## Instancias, mods y modpacks

Cada instancia mantiene su propia configuración y carpeta de juego. Esto permite separar mundos, mods, capturas y ajustes entre partidas. Crear una instancia no altera las otras. Al clonar se copia la configuración, no los mundos.

- **Instancias:** crea, clona, edita o elimina tus partidas.
- **Explorar:** busca mods, modpacks y resource packs de Modrinth para una instancia. Los mods y modpacks requieren un loader compatible; los resource packs no.
- **Mods y resource packs:** administra el contenido instalado desde el detalle de la instancia. Los resource packs se guardan por separado y se activan dentro de Minecraft, en **Opciones > Paquetes de recursos**.
- **Logs:** abre el detalle de una instancia y selecciona **Logs** para ver la salida de Minecraft; desde **Jugar** puedes ir directamente a esa sección.
- **Noticias y capturas:** consulta noticias de Minecraft Java y capturas de tus instancias.

Para instalar mods, la instancia normalmente necesita un loader compatible. Modrinth está disponible desde el catálogo. La búsqueda de CurseForge depende de que el servicio esté configurado para esa instalación; si no está disponible, prueba Modrinth.

Los datapacks todavía no se administran desde Aether: Minecraft los instala por mundo, así que requieren elegir el mundo de destino.

## Perfil y skins

En **Mi perfil** puedes ver tu cuenta, administrar skins guardadas y aplicar una skin a tu perfil de Minecraft. Las acciones de cuenta y skins requieren iniciar sesión.

## Notificaciones y actualizaciones

**Notificaciones** muestra el historial de versiones y permite elegir Stable o Beta. Aether comprueba si hay actualizaciones al iniciar; las versiones normales se instalan desde esa sección. Una actualización crítica debe instalarse antes de iniciar Minecraft.

Las actualizaciones verifican la firma antes de instalarse y reemplazan archivos del launcher, no los mundos, mods ni carpetas de tus instancias. Si ya tienes una versión anterior sin el actualizador, instala manualmente una versión actual desde Releases; las siguientes podrán actualizarse desde el launcher.

## Privacidad

El inicio de sesión usa la autenticación oficial de Microsoft, Xbox y Minecraft. Los tokens se guardan en el almacén seguro del sistema operativo y no se muestran a la interfaz del launcher. No compartas archivos de sesión, credenciales ni tokens.

## Ayuda

Si algo falla, vuelve a intentarlo y revisa que la cuenta tenga Minecraft: Java Edition y que haya suficiente espacio disponible. Para pedir ayuda, indica tu sistema operativo, la versión de Aether, la versión de Minecraft y el mensaje de error. **No incluyas contraseñas, tokens ni claves privadas.**

## Para desarrolladores

Requisitos: Node.js 20.19+ (o 22.12+), Rust estable y las dependencias de Tauri 2 para tu sistema operativo.

```powershell
npm install
npm run tauri dev
```

Para compilar el instalador del sistema actual, ejecuta `npm run tauri build`. Para ejecutar las pruebas de Rust, usa `cargo test --manifest-path src-tauri/Cargo.toml`.

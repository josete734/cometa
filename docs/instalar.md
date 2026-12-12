# Instalar y actualizar Cometa

Cometa se distribuye como un único ejecutable de Windows (`cometa.exe`) más su suma SHA-256. No hay instalador ni zip completo: instalar es copiar el exe a una carpeta y dejar a su lado las librerías que necesita. En macOS y Linux no hay binarios publicados: se compila desde el repositorio.

Esta guía corresponde a Cometa 0.6.0. Consulta las [novedades de cada versión](../CHANGELOG.md).

## Windows (Legion Go o PC)

### 1. Descargar

En la página de [releases](https://github.com/josete734/cometa/releases) de la última versión descarga solo dos ficheros:

- `cometa.exe`
- `cometa.exe.sha256`

### 2. Verificar el SHA-256

El fichero `.sha256` contiene una línea `<hash>  cometa.exe` con el hash en minúsculas. En PowerShell, desde la carpeta de la descarga:

```powershell
$esperado = (Get-Content .\cometa.exe.sha256).Split(' ')[0]
$real = (Get-FileHash .\cometa.exe -Algorithm SHA256).Hash.ToLower()
if ($real -eq $esperado) { "OK: coincide" } else { "NO COINCIDE: no lo ejecutes" }
```

Qué garantiza y qué no: detecta una descarga corrupta o cortada. El `.sha256` sale de la misma release que el exe, así que no protege frente a una cuenta de GitHub comprometida, y el exe no está firmado.

### 3. Dejar las librerías junto al exe

La release no incluye ninguna librería ni modelo: hay que ponerlos a mano en la misma carpeta que `cometa.exe` (por ejemplo `%LOCALAPPDATA%\Programs\cometa`).

| Qué | Para qué | Obligatorio |
| --- | --- | --- |
| DLL de FFmpeg 9.1 (`avcodec-*.dll`, `avformat-*.dll`, `avutil-*.dll`, `swscale-*.dll` y el resto de la carpeta `bin` de la build) | Decodificar el vídeo HEVC y remuxar las grabaciones a MP4 | Sí: el exe está enlazado dinámicamente con FFmpeg |
| `onnxruntime.dll` | Detección de VISIÓN | No |
| `DirectML.dll` | Aceleración por GPU de la detección. En Windows Cometa intenta DirectML y, si la sesión no se crea, usa CPU | No |
| `models\` (con `manifest.json` y los `.onnx`) | Modelos de detección | No |

Notas:

- Descarga [FFmpeg 9.1 para Windows x64 de BtbN](https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-12-10-15-30/ffmpeg-n9.1-34-g0cad0744d7-win64-gpl-shared-9.1.zip) y copia todas las DLL de la carpeta `bin`. Su SHA-256 figura en el [proceso de compilación](https://github.com/josete734/cometa/blob/v0.6.0/.github/workflows/release.yml). Si actualizas desde Cometa 0.5.0, conserva tus DLL de FFmpeg 9.1. El panel Acerca de solo muestra si hay algún `avcodec-*.dll`.
- Sin `onnxruntime.dll` o sin modelos, Cometa arranca igual y la detección figura como no disponible con el motivo en pantalla. Alternativa a la DLL junto al exe: la variable `ORT_DYLIB_PATH`.
- Cometa no descarga modelos ni DLL, y la release no los distribuye. La detección es experimental y está apagada por defecto: ver [vision.md](vision.md) y [MODELO-REGISTRO.md](MODELO-REGISTRO.md).
- Para comprobar qué ha encontrado Cometa: Ajustes › Sistema › Acerca de indica si hay `onnxruntime.dll`, `DirectML.dll` y un `avcodec-*.dll` junto al exe (no mira `ORT_DYLIB_PATH` ni comprueba que carguen) y lista los modelos detectados.

### 4. SmartScreen

El exe no está firmado, así que Windows SmartScreen puede mostrar «Windows protegió su PC». Tras verificar el SHA-256, pulsa «Más información» y «Ejecutar de todas formas».

### 5. Primer arranque

1. Ejecuta `cometa.exe`. En Windows abre a pantalla completa; F11 alterna.
2. Cometa arranca en SEGURO (los sticks no llegan al dron) hasta que lo quitas a mano en esa sesión. Es el estado esperado; la única excepción es `--demo`, que no tiene dron.
3. Si es la primera vez, sigue con [primer-vuelo.md](primer-vuelo.md) para conectar el dron.
4. Para probar la interfaz sin dron: `cometa.exe --demo` (sesión simulada).

Fuera de `--demo` y de los modos de diagnóstico (`--selftest`, `--firefight`, `--usb`), solo se admite una instancia a la vez: una segunda copia sale con un aviso (código 3).

### 6. Comprobar la instalación con `--selftest`

El exe de release es de subsistema GUI: no escribe en consola salvo que redirijas la salida, y `&` en PowerShell no lo espera. Usa:

```powershell
Start-Process .\cometa.exe -ArgumentList '--selftest' -Wait -NoNewWindow `
  -RedirectStandardOutput selftest.txt
Get-Content .\selftest.txt
```

Imprime líneas `[selftest]` con versión y sistema, UDP en loopback, conversión de vídeo, WLAN, detección, HID de la Legion, fuentes y carpetas (config, vuelos, unidad extraíble). Termina con `OK` y código 0 si pasa la prueba UDP, o con `FALLO` y código 1 si no. Solo UDP decide el código de salida: vídeo, WLAN y detección son informativos.

`cometa.exe --version` (misma técnica de redirección) imprime la versión.

## Actualizar desde la app

Abre **Ajustes (F6) › Sistema › Actualizaciones**. Si actualizas desde la 0.5.0, **Actualizaciones** y **Acerca de** aparecen directamente en **Ajustes**.

1. **BUSCAR** consulta la última release en GitHub. Con el interruptor «Buscar al arrancar» (activo por defecto) lo hace al abrir; GitHub ve tu IP. Puedes desactivarlo. En demo no consulta.
2. Si hay una versión nueva, pulsa **Novedad** en la barra superior para ver sus notas en **Ajustes › Sistema**.
3. **ACTUALIZAR A X.Y.Z** (solo en Windows) descarga primero `cometa.exe.sha256`, luego `cometa.exe`, y aborta si el hash no coincide. Solo acepta descargas de `github.com/josete734/cometa/releases/download/`.
4. Al terminar aparece **REINICIAR AHORA**: Cometa se relanza con los mismos argumentos.

Qué sustituye: solo `cometa.exe`. El exe anterior queda como `cometa.exe.old` (se borra en el siguiente arranque). Las DLL de FFmpeg, ONNX Runtime, DirectML y los modelos no se actualizan: si una versión nueva exigiera otras DLL, hay que reponerlas a mano.

Cuándo se bloquea: con el dron conectado o posiblemente en vuelo, los botones ACTUALIZAR y REINICIAR están desactivados («Desconecta el dron para actualizar: el reinicio corta el enlace»). BUSCAR sigue disponible.

Errores habituales: «GitHub limita las consultas» (espera un rato), «sin conexión con GitHub», o el hash no coincide (no se instala nada).

Si la actualización no es posible, descarga el exe nuevo, verifica su SHA-256 y sustituye el anterior a mano.

## macOS y Linux: compilar desde el repositorio

No hay binarios ni actualizador integrado fuera de Windows (AJUSTES lo indica: «aquí se compila desde el repo»). Necesitas Rust (toolchain estable; no hay versión mínima declarada), las librerías de desarrollo de FFmpeg y libclang (la CI de Windows lo fija con `LIBCLANG_PATH`). En Linux no hay receta probada: probablemente también hagan falta las librerías de desarrollo de D-Bus y udev.

```sh
# solo macOS, sin verificar en campo
brew install ffmpeg pkg-config
git clone https://github.com/josete734/cometa.git && cd cometa
cargo build --release
./target/release/cometa --demo
```

La compilación del ejecutable necesita FFmpeg: compilar sin él no está soportado.

Limitaciones fuera de Windows:

- Se decodifica por software (D3D11VA es solo Windows) y la ventana no arranca a pantalla completa.
- La Wi-Fi automática del dron solo existe en macOS (`networksetup`); en Linux hay que gestionarla a mano y usar `--no-wifi`.
- `--usb`, el HID de la Legion y el BLE por WinRT son solo Windows. macOS y Linux usan `btleplug`.
- ONNX Runtime se busca como `libonnxruntime.dylib` (también en Linux) o en `ORT_DYLIB_PATH`.
- Estos sistemas no se han verificado en campo con el dron; el uso probado es Windows.

## Dónde guarda los datos

En Windows son dos carpetas distintas; en macOS/Linux, sin unidad extraíble, ambas son `~/.cometa-rs`. `COMETA_HOME` las fuerza a una sola ruta. El nombre `cometa-rs` es el de las carpetas, no el del producto.

| Carpeta | Windows | macOS / Linux | Contenido |
| --- | --- | --- | --- |
| Configuración | `%LOCALAPPDATA%\cometa-rs` | `~/.cometa-rs` | `settings.json`, `perfiles.json`, `wifi_creds.json`, `ble_identity.json`, `cometa.log`, `crash.log`, `paused_profiles.json` (solo mientras hay perfiles Wi-Fi pausados), `keys\` del asistente; en macOS/Linux también el bloqueo de instancia única (`cometa-rs.lock`) |
| Datos de vuelo | `Documentos\cometa-rs`, o `<unidad>\cometa` en la primera unidad extraíble | `~/.cometa-rs`, o `/Volumes/<u>/cometa` / `/media/...` | Grabaciones `.hevc`/`.mp4`, fotos `foto-*.png`, `telemetria-*.csv`, `captura-*.pcap`, `diagnostico-*.txt`, `informe-*.md`, `avistamientos\` |

La carpeta de vuelo se elige una vez por arranque, por este orden: carpeta fijada en los ajustes, variable `COMETA_FLIGHTS`, unidad extraíble, carpeta de usuario. En Windows solo cuentan las unidades marcadas como extraíbles; un disco USB que Windows declara fijo no se detecta. El registro de arranque indica cuál se usó. Detalle de los ficheros: [uso.md](uso.md).

Dos precauciones:

- `wifi_creds.json` contiene la clave Wi-Fi del dron y la clave del asistente (si usas uno) se guarda en texto plano en `keys\`. No compartas la carpeta de configuración.
- Si algo falla, Ajustes › Sistema › Acerca de › COPIAR DIAGNÓSTICO genera un texto en el que tu carpeta de usuario se sustituye, pero incluye el registro de la sesión (hasta 800 líneas): revísalo antes de pegarlo en público; `cometa.log` rota a `cometa.log.1` a los 5 MB.

## Desinstalar

Cometa no instala servicios, entradas de registro ni accesos propios. Excepción: Windows conserva el perfil Wi-Fi del dron (DJI-NEO-…) que Cometa añadió al conectar; bórralo con `netsh wlan delete profile name="<SSID>"` o desde Ajustes de Windows.

1. Cierra Cometa.
2. Borra la carpeta donde dejaste `cometa.exe` y las DLL.
3. Opcional: borra la carpeta de configuración (pierdes ajustes, perfiles y credenciales Wi-Fi guardadas) y la de datos de vuelo (pierdes grabaciones e informes).

Si Cometa pausó perfiles Wi-Fi de Windows durante una conexión y se cerró de golpe, los restaura en el siguiente arranque.

## Ver también

[README.md](../README.md) · [primer-vuelo.md](primer-vuelo.md) · [FAQ.md](FAQ.md) · [THIRD-PARTY.md](../THIRD-PARTY.md) (licencias de FFmpeg, ONNX Runtime y DirectML)

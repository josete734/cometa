# Instalar y actualizar Cometa

[Documentación](../README.es.md) · [English](en/install.md)

Cometa funciona en Windows de 64 bits y en Mac con Apple Silicon. Los modelos de visión se descargan después, desde la aplicación.

## Mac con Apple Silicon

Con **macOS 14 o posterior**, descarga [Cometa-macOS-arm64.zip](https://github.com/josete734/cometa/releases/download/v2.3.1/Cometa-macOS-arm64.zip), descomprímelo, arrastra `Cometa.app` a **Aplicaciones** o a `~/Applications` y ábrela desde allí. Está firmada con Developer ID y notarizada por Apple. No necesitas Rust ni Homebrew. Más detalle en la [guía de Mac](macos.md#instalación-en-mac).

## Windows (Legion Go o PC)

Descarga [Cometa-Setup-x64.exe](https://github.com/josete734/cometa/releases/download/v2.3.1/Cometa-Setup-x64.exe), cierra Cometa si está abierta y ejecuta el instalador. Instala Cometa para tu usuario, con FFmpeg y ONNX Runtime, y crea un acceso en Inicio. Para reparar archivos que falten, ejecútalo otra vez. Se desinstala desde las aplicaciones de Windows.

El ejecutable no lleva firma Authenticode: si SmartScreen muestra «Windows protegió su PC», comprueba la descarga y pulsa **Más información** y **Ejecutar de todas formas**.

Dos componentes de Microsoft que puede pedir:

- **WebView2** dibuja la interfaz. Viene con Windows 11 y con casi todos los Windows 10. Si falta, Cometa te lo dice al abrir y ofrece la descarga de Microsoft. Instálalo y vuelve a abrir Cometa.
- **Visual C++ x64.** El instalador lo comprueba y, si falta, te pide permiso para descargarlo de Microsoft. Hace falta conexión y puede pedir permiso de administrador.

Si vas a usar el equipo sin Internet, instala antes los dos: [Visual C++ x64](https://aka.ms/vc14/vc_redist.x64.exe) y [WebView2](https://go.microsoft.com/fwlink/p/?LinkId=2124703).

Si Windows dice que falta una DLL, usa el instalador o extrae el ZIP entero. No descargues DLL sueltas.

## Versión portátil

Descarga [Cometa-Windows-x64.zip](https://github.com/josete734/cometa/releases/download/v2.3.1/Cometa-Windows-x64.zip) y su [SHA-256](https://github.com/josete734/cometa/releases/download/v2.3.1/Cometa-Windows-x64.zip.sha256) en la misma carpeta, sin cambiarles el nombre. Abre PowerShell allí y pega el bloque entero.

```powershell
& {
    $ErrorActionPreference = 'Stop'
    $folder = '.\Cometa'
    $zip = '.\Cometa-Windows-x64.zip'
    $expected = (Get-Content -LiteralPath "$zip.sha256" -TotalCount 1).Split(' ')[0]
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $expected) { throw 'El SHA-256 no coincide' }
    $dest = New-Item -ItemType Directory -Path $folder -ErrorAction Stop
    Expand-Archive -LiteralPath $zip -DestinationPath $dest.FullName -ErrorAction Stop
    Start-Process -FilePath (Join-Path $dest.FullName 'cometa.exe') -WorkingDirectory $dest.FullName
}
```

Si la carpeta `Cometa` ya existe, el bloque se detiene: cambia `$folder` por un nombre libre. Deja los archivos juntos en una carpeta donde puedas escribir.

## Instalación manual con el ejecutable suelto

El `cometa.exe` suelto es para el actualizador. Úsalo solo si sabes qué bibliotecas necesita.

### 1. Descargar

En la [publicación de GitHub](https://github.com/josete734/cometa/releases/tag/v2.3.1) están `cometa.exe`, `cometa.exe.sha256` y su firma Ed25519, `cometa.exe.sha256.sig`.

### 2. Verificar el SHA-256

```powershell
& {
    $ErrorActionPreference = 'Stop'
    $expected = (Get-Content -LiteralPath .\cometa.exe.sha256 -TotalCount 1).Split(' ')[0]
    $actual = (Get-FileHash -LiteralPath .\cometa.exe -Algorithm SHA256).Hash
    if ($actual -ne $expected) { throw 'El SHA-256 no coincide' }
    'SHA-256 OK'
}
```

Esto detecta una descarga dañada. La firma la comprueba el actualizador con la clave que lleva Cometa dentro.

### 3. Poner las bibliotecas junto al ejecutable

| Qué | Para qué | Obligatorio |
| --- | --- | --- |
| DLL de la carpeta `bin` de [FFmpeg 9.1 de BtbN](https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-11-30-12-45/ffmpeg-n9.1-7-gb19b76de55-win64-gpl-shared-9.1.zip) | Vídeo y grabaciones | Sí |
| `onnxruntime.dll` | Visión | No |

El SHA-256 del ZIP de FFmpeg está en el [flujo de compilación](https://github.com/josete734/cometa/blob/main/.github/workflows/build-artifact.yml). Sin `onnxruntime.dll`, Cometa arranca y Visión dice por qué no está disponible. La variable `ORT_DYLIB_PATH` permite tenerla en otra ruta.

## Visión con la tarjeta gráfica en Windows

El instalador y el ZIP traen el motor que usa el procesador. Para que la visión use la tarjeta gráfica hacen falta un modelo descargado y ningún dron conectado:

1. En **Visión › En directo**, baja hasta **Tarjeta gráfica** y pulsa **Descargar** (25 MB). Cometa comprueba el archivo y prueba la pieza con los modelos que usas, en un proceso aparte. Si la tarjeta no pasa la prueba, la borra y la visión sigue en el procesador. Un modelo que no pueda con la tarjeta sigue en el procesador; **Modelos en uso** dice dónde va cada uno. Si conectas el dron antes de que acabe, se cancela.
2. Si aparece **Reiniciar ahora**, púlsalo. Enciende Visión: **Modelos en uso** pasa a decir «DirectML».
3. Prueba la visión en el simulador antes de volar con ella.

Es [onnxruntime-directml 1.24.4](https://pypi.org/project/onnxruntime-directml/1.24.4/#files), de Microsoft. No viene en el paquete porque DirectML tiene [su propia licencia](https://www.nuget.org/packages/Microsoft.AI.DirectML/1.15.4/License). Actualizar o reinstalar Cometa la conserva y **Quitar** la borra. Está en `%LOCALAPPDATA%\cometa-rs\directml`: si Cometa se cerrase al encender la visión, borra esa carpeta.

En un equipo sin conexión se puede poner a mano. El archivo que acaba en `cp312-cp312-win_amd64.whl` es un ZIP: copia `onnxruntime.dll` y `DirectML.dll`, de `onnxruntime\capi`, a la carpeta de `cometa.exe`. Con esas DLL a mano, el botón no sale. El instalador y el ZIP vuelven a poner el `onnxruntime.dll` del procesador: cópialas otra vez o usa el botón.

## Primer arranque

1. Abre Cometa. En Windows ocupa toda la pantalla; **F11** alterna.
2. Sin dron, abre en **Conexión**. Para probarla, elige **Simulador** y pulsa **Volar**.
3. Antes de conectar un dron, lee [primer-vuelo.md](primer-vuelo.md). Cometa arranca siempre en **Seguro**: las palancas no llegan al dron hasta que lo quitas.

Solo puede haber una copia abierta.

Para comprobar la instalación sin abrir la ventana, ejecuta en la carpeta de `cometa.exe`:

```powershell
Start-Process .\cometa.exe -ArgumentList '--selftest' -Wait -NoNewWindow `
  -RedirectStandardOutput selftest.txt
Get-Content .\selftest.txt
```

**OK LOCAL** confirma el UDP local y la conversión de vídeo. No prueba el enlace con el dron ni la cámara. Con `--version` obtienes la versión de la misma manera.

## Actualizar

Cuando hay una versión nueva sale en la barra lateral **Actualizar a** y el número. No aparece con un dron o el simulador en marcha. Te lleva a **Ajustes › Sistema**, donde también están **Buscar actualizaciones** y **Buscar al abrir Cometa** (activado; GitHub ve tu IP).

- **Windows.** Pulsa **Actualizar a la** versión y después **Reiniciar ahora**. Cometa comprueba la firma Ed25519 y el SHA-256 antes de cambiar nada. Solo sustituye `cometa.exe`: el anterior queda como `cometa.exe.old` hasta el siguiente arranque. Si una versión necesita otras bibliotecas o tras actualizar algo falla, instala el Setup completo.
- **Mac.** Es manual: cierra Cometa y sustituye `Cometa.app` por la del ZIP nuevo. [Pasos](macos.md#instalación-en-mac).

Si el botón está apagado, debajo pone el motivo: sal del simulador, detén la grabación, desconecta el dron, cierra el vídeo externo o el banco USB, o guarda la ruta del planificador.

## Compilar

En Mac, sigue la [guía de compilación](macos.md#compilar-desde-el-código-fuente). En Windows y Linux, [CONTRIBUTING.md](../CONTRIBUTING.md#preparar-el-entorno). Linux no está probado.

## Tus datos y desinstalar

La configuración está en `%LOCALAPPDATA%\cometa-rs` (Windows) o `~/.cometa-rs` (Mac). Los vuelos, en `Documentos\cometa-rs`, en `~/.cometa-rs` o en una unidad extraíble. **Ajustes › Sistema › Detalles** muestra las rutas; los nombres de cada archivo están en [uso.md](uso.md).

Para desinstalar, cierra Cometa y usa el desinstalador de Windows, borra la carpeta portátil o borra `Cometa.app`. Tus ajustes y vuelos se quedan; bórralos a mano si no los quieres. Windows conserva el perfil Wi-Fi del dron (`DJI-NEO-…`): bórralo desde los ajustes de Wi-Fi.

## Ver también

[Preguntas frecuentes](FAQ.md) · [Licencias de terceros](../THIRD-PARTY.md)

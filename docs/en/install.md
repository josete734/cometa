# Install and update Cometa

[Documentation](README.md) · [Castellano](../instalar.md)

Cometa runs on 64-bit Windows and on Apple Silicon Macs. Vision models are downloaded later, from the app.

## Mac with Apple Silicon

On **macOS 14 or later**, download [Cometa-macOS-arm64.zip](https://github.com/josete734/cometa/releases/download/v2.3.2/Cometa-macOS-arm64.zip), extract it, drag `Cometa.app` to **Applications** or `~/Applications` and open it there. It is signed with Developer ID and notarized by Apple. You don’t need Rust or Homebrew. More in the [Mac guide](../macos.md).

## Windows x64 installer

Download [Cometa-Setup-x64.exe](https://github.com/josete734/cometa/releases/download/v2.3.2/Cometa-Setup-x64.exe), quit Cometa if it is running and run Setup. It installs Cometa for your user account, with FFmpeg and ONNX Runtime, and adds it to Start. Run it again to repair missing files. Uninstall it from Windows Settings under Installed apps.

The executable has no Authenticode signature: if SmartScreen warns you, check the download, then choose **More info** and **Run anyway**.

Two Microsoft components it may ask for:

- **WebView2** draws the interface. It comes with Windows 11 and with almost every Windows 10. If it is missing, Cometa says so on launch and offers Microsoft’s download. Install it and open Cometa again.
- **Visual C++ x64.** Setup checks for it and, if it is missing, asks before downloading it from Microsoft. This needs internet and may need administrator approval.

To use the computer offline, install both first: [Visual C++ x64](https://aka.ms/vc14/vc_redist.x64.exe) and [WebView2](https://go.microsoft.com/fwlink/p/?LinkId=2124703).

If Windows reports a missing DLL, use Setup or extract the whole ZIP. Don’t download single DLLs.

## Portable option

Download [Cometa-Windows-x64.zip](https://github.com/josete734/cometa/releases/download/v2.3.2/Cometa-Windows-x64.zip) and its [SHA-256 file](https://github.com/josete734/cometa/releases/download/v2.3.2/Cometa-Windows-x64.zip.sha256) into the same folder, keeping their names. Open PowerShell there and paste the whole block.

```powershell
& {
    $ErrorActionPreference = 'Stop'
    $folder = '.\Cometa'
    $zip = '.\Cometa-Windows-x64.zip'
    $expected = (Get-Content -LiteralPath "$zip.sha256" -TotalCount 1).Split(' ')[0]
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $expected) { throw 'Checksum mismatch' }
    $dest = New-Item -ItemType Directory -Path $folder -ErrorAction Stop
    Expand-Archive -LiteralPath $zip -DestinationPath $dest.FullName -ErrorAction Stop
    Start-Process -FilePath (Join-Path $dest.FullName 'cometa.exe') -WorkingDirectory $dest.FullName
}
```

If a `Cometa` folder already exists, the block stops: change `$folder` to a free name. Keep the files together in a folder you can write to.

## Standalone executable for existing Windows installations

The separate `cometa.exe` is for the updater. Use it only if you know which libraries it needs.

### Manual setup

1. Download `cometa.exe` and `cometa.exe.sha256` from the [GitHub release](https://github.com/josete734/cometa/releases/tag/v2.3.2). Its Ed25519 signature is `cometa.exe.sha256.sig`.
2. Check the file before running it. This detects a damaged download; the updater checks the signature with the key built into Cometa.

   ```powershell
   & {
       $ErrorActionPreference = 'Stop'
       $expected = (Get-Content -LiteralPath .\cometa.exe.sha256 -TotalCount 1).Split(' ')[0]
       $actual = (Get-FileHash -LiteralPath .\cometa.exe -Algorithm SHA256).Hash
       if ($actual -ne $expected) { throw 'Checksum mismatch' }
       'SHA-256 OK'
   }
   ```

3. Put next to it the DLLs from the `bin` folder of [BtbN’s FFmpeg 9.1](https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-11-30-12-45/ffmpeg-n9.1-7-gb19b76de55-win64-gpl-shared-9.1.zip) (its SHA-256 is in the [build workflow](https://github.com/josete734/cometa/blob/main/.github/workflows/build-artifact.yml)). Vision also needs `onnxruntime.dll`. `ORT_DYLIB_PATH` can point elsewhere.

## Vision on the graphics card, on Windows

Setup and the ZIP bring the engine that uses the processor. For vision to use the graphics card you need a downloaded model and no drone connected:

1. In **Vision › Live**, scroll down to **Graphics card** and press **Download** (25 MB). Cometa checks the file and tries the engine with the models you use, in a process of its own. If the card fails the trial, Cometa deletes it and vision stays on the processor. A model that cannot run on the card stays on the processor; **Models in use** says where each one runs. Connecting the drone before it finishes cancels it.
2. If **Restart now** appears, press it. Turn Vision on: **Models in use** then says “DirectML”.
3. Try vision in the simulator before flying with it.

It is [onnxruntime-directml 1.24.4](https://pypi.org/project/onnxruntime-directml/1.24.4/#files), by Microsoft. The package does not bring it because DirectML has [its own licence](https://www.nuget.org/packages/Microsoft.AI.DirectML/1.15.4/License). Updating or reinstalling Cometa keeps it, and **Remove** deletes it. It is in `%LOCALAPPDATA%\cometa-rs\directml`: if Cometa ever closes when you turn vision on, delete that folder.

On a computer with no connection you can add it by hand. The file that ends in `cp312-cp312-win_amd64.whl` is a ZIP: copy `onnxruntime.dll` and `DirectML.dll` from `onnxruntime\capi` to the folder of `cometa.exe`. With those files in place, the button does not appear. The installer and the ZIP put the processor `onnxruntime.dll` back: copy them again or use the button.

## First start

1. Open Cometa. On Windows it fills the screen; **F11** toggles.
2. With no drone it opens on **Connection**. To try it, pick **Simulator** and press **Fly**.
3. Before connecting a drone, read the [first-session checklist](first-session.md). Cometa always starts in **Safe mode**: the sticks don’t reach the drone until you turn it off.

Only one copy can be open.

## Check the installation

To check without opening the window, run this in the folder with `cometa.exe`:

```powershell
Start-Process .\cometa.exe -ArgumentList '--selftest' -Wait -NoNewWindow `
  -RedirectStandardOutput selftest.txt
Get-Content .\selftest.txt
```

**OK LOCAL** confirms local UDP and video conversion. It leaves the drone link and the camera untested. `--version` prints the version the same way.

## Update from the app

When there is a new version, the sidebar shows **Update to** and its number. It does not appear while a drone or the simulator is running. It opens **Settings › System**, which also has **Check for updates** and **Check when Cometa opens** (on by default; GitHub sees your IP address).

- **Windows.** Press **Update to** the version, then **Restart now**. Cometa checks the Ed25519 signature and the SHA-256 before changing anything. It replaces `cometa.exe` only: the old one stays as `cometa.exe.old` until the next start. If a version needs other libraries, or something fails after updating, run the full Setup.
- **Mac.** Manual: quit Cometa and replace `Cometa.app` with the one in the new ZIP. [Mac guide](../macos.md).

If the button is disabled, the reason is written below it: leave the simulator, stop recording, disconnect the drone, close external video or the USB bench, or save the planned route.

## Build from source

On a Mac, follow the [Mac build steps](../macos.md#install-from-source). On Windows and Linux, see [Contributing](../../CONTRIBUTING.md#set-up-and-check-a-change). Linux is unverified.

## Your data and uninstalling

Settings live in `%LOCALAPPDATA%\cometa-rs` (Windows) or `~/.cometa-rs` (Mac). Flights go to `Documents\cometa-rs`, `~/.cometa-rs` or a removable drive. **Settings › System › Details** shows the paths; see [Controls and settings](use.md).

To uninstall, quit Cometa and use the Windows uninstaller, delete the portable folder or delete `Cometa.app`. Settings and flights stay; delete them by hand if you don’t want them. Windows keeps the drone’s Wi-Fi profile (`DJI-NEO-…`): remove it in Wi-Fi settings.

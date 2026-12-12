# Install and update Cometa

[Documentation](README.md) · [Castellano](../instalar.md)

The Windows release contains `cometa.exe` and its SHA-256 checksum. Install it by putting the executable and its matching FFmpeg DLLs in the same folder.

## Windows PC or handheld

1. Download `cometa.exe` and `cometa.exe.sha256` from the [latest release](https://github.com/josete734/cometa/releases/latest).
2. Verify the checksum in PowerShell before running the executable.

   ```powershell
   $expected = ((Get-Content .\cometa.exe.sha256 -TotalCount 1) -split '\s+')[0]
   $actual = (Get-FileHash .\cometa.exe -Algorithm SHA256).Hash
   if ($actual -ne $expected) { throw "Checksum mismatch" }
   ```

3. Use the Windows x64 shared GPL build of FFmpeg pinned for your release. For v0.6.0, use the [BtbN FFmpeg 9.1 archive](https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-12-10-15-30/ffmpeg-n9.1-34-g0cad0744d7-win64-gpl-shared-9.1.zip). Copy the DLLs from its `bin` folder next to `cometa.exe`. The [release workflow](https://github.com/josete734/cometa/blob/v0.6.0/.github/workflows/release.yml) records the archive's checksum.
4. Run `cometa.exe --demo` to try the flight deck without hardware. The app opens fullscreen on Windows. Press **F11** to switch to a window.

The executable is unsigned, so Windows SmartScreen may show a prompt. The release checksum lets you verify the downloaded file against the value published on GitHub.

For experimental Vision, install ONNX Runtime, the models and optionally DirectML from their respective projects. See [Local Vision setup](use.md#local-vision) for paths.

## Check the installation

The release is a Windows GUI executable. Use this PowerShell command to wait for the self-test and capture its output:

```powershell
Start-Process .\cometa.exe -ArgumentList '--selftest' -Wait -NoNewWindow `
  -RedirectStandardOutput selftest.txt
Get-Content .\selftest.txt
```

Read the individual results for video, Wi-Fi, Vision and other components. The exit code reflects the UDP loopback test.

## Update from the app

Open **Ajustes › Sistema › Actualizaciones** to check GitHub for a new build. If you are upgrading from 0.5.0, **Actualizaciones** and **Acerca de** are directly under **Ajustes**. The app shows the release notes, verifies the download against its SHA-256 and offers to restart. Updating and restarting are blocked during a connected flight session. The updater replaces the executable only. Use the matching DLLs if a release changes them.

**Ajustes › Sistema › Acerca de** shows the installed version, commit, detected libraries and models, and data directories. You can turn off checks at startup under **Buscar al arrancar**.

## Build from source

Windows is the release platform. The macOS demo has been tested from a local build. The Linux build remains unverified. For macOS, install stable Rust, `ffmpeg` and `pkg-config`.

```sh
git clone https://github.com/josete734/cometa.git
cd cometa
cargo build --release
./target/release/cometa --demo
```

On Windows, see [Contributing](../../CONTRIBUTING.md) for the FFmpeg and Clang build settings.

## Data locations

On Windows, configuration lives in `%LOCALAPPDATA%\cometa-rs`. Flight files default to `Documents\cometa-rs` or the `cometa` folder on an available removable drive. **Ajustes › Sistema › Acerca de** displays the actual paths. On macOS, the default is `~/.cometa-rs`. Use the same data folders when updating an existing installation.

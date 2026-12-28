"""Package the verified FFmpeg build, Cometa and the CPU runtime. No weights."""

import argparse
import os
import subprocess
import time
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib.request import urlopen
from zipfile import ZIP_DEFLATED, ZipFile

from verify_release import (
    BASE_VERSION, EXE, ROOT, SETUP, ZIP, check_upgrade_version, checksum,
    ui_licenses, verify_package, verify_portable, version,
)

# SHA-256 from the signed ZIP checksum in the previous stable release.
# Check the archive before extracting or executing any of its contents.
BASE_SHA256 = "153ee6fcbb8317e1b037c55ff1928ce2fff05ec23cfbd5f7e6c1c49e76ed8ec1"

WHEEL_URL = (
    "https://files.pythonhosted.org/packages/a9/3e/"
    "27039badc39a1b01628b6b40b1ff1bf4a886e6dfb2f311c483606b7c86f7/"
    "onnxruntime-1.32.0-cp312-cp312-win_amd64.whl"
)
WHEEL_SHA = "efe7456952c243a05a53d5b8732953625144642c2f3989094277f6217f0c0c40"
ORT = {
    "onnxruntime/capi/onnxruntime.dll": "onnxruntime.dll",
    "onnxruntime/capi/onnxruntime_providers_shared.dll": "onnxruntime_providers_shared.dll",
    "onnxruntime/LICENSE": "licenses/onnxruntime.txt",
    "onnxruntime/ThirdPartyNotices.txt": "licenses/onnxruntime-notices.txt",
}


def scratch():
    # WebView2 may keep files of the profile open for a moment after closing.
    return TemporaryDirectory(ignore_cleanup_errors=True)


def package(dist, ffmpeg, wheel):
    if sha256(wheel.read_bytes()).hexdigest() != WHEEL_SHA:
        raise ValueError("Unexpected ONNX Runtime archive")
    archive = dist / ZIP
    dlls = sorted((ffmpeg / "bin").glob("*.dll"))
    for prefix in ("avcodec-", "avformat-", "avutil-", "swscale-", "avdevice-"):
        if not any(dll.name.startswith(prefix) for dll in dlls):
            raise FileNotFoundError(prefix)
    with ZipFile(archive, "w", ZIP_DEFLATED) as out, ZipFile(wheel) as ort:
        out.write(dist / "cometa.exe", "cometa.exe")
        for dll in dlls:
            out.write(dll, dll.name)
        for src, dst in ORT.items():
            out.writestr(dst, ort.read(src))
        for name in ("LICENSE", "THIRD-PARTY.md", "CHANGELOG.md"):
            out.write(ROOT / name, "licenses/" + name)
        for name, source in ui_licenses().items():
            out.write(source, name)
        for file in ffmpeg.iterdir():
            if file.is_file() and file.name.lower().startswith(("license", "copying")):
                out.write(file, "licenses/ffmpeg-" + file.name)
    for path in (dist / "cometa.exe", archive):
        path.with_name(path.name + ".sha256").write_bytes(checksum(path))
    verify_portable(dist)
    return archive


def compile_installer(compiler, payload, output, *, probe=False):
    flags = ["/DCometaTestRuntime", "/FCometa-TestVC"] if probe else []
    subprocess.run(
        [compiler, *flags, "/DCometaVersion=" + version(),
         "/DFileVersion=" + version().split("-")[0] + ".0",
         "/DPayloadDir=" + str(payload), "/O" + str(output),
         ROOT / "scripts" / "windows-installer.iss"],
        check=True, timeout=360,
    )


def build_installer(dist, compiler):
    verify_portable(dist)
    target = dist / SETUP
    with TemporaryDirectory() as work:
        root = Path(work)
        payload = root / "Windows payload"
        with ZipFile(dist / ZIP) as z:
            z.extractall(payload)
        # A fresh output directory prevents reuse of an old installer if ISCC
        # succeeds without producing the expected name.
        compile_installer(compiler, payload, root)
        target.write_bytes((root / SETUP).read_bytes())
    (dist / (SETUP + ".sha256")).write_bytes(checksum(target))
    verify_package(dist)


def check(archive, root):
    fresh = root / "Fresh install"
    with ZipFile(archive) as zipped:
        zipped.extractall(fresh)
    exercise(fresh, root, version())


def exercise(fresh, root, expected_version, *, check_profile=False):
    # Remove the runner's FFmpeg and development tools from the loader search.
    env = dict(
        os.environ,
        PATH=os.path.join(os.environ["SystemRoot"], "System32"),
        COMETA_HOME=str(root / "home"),
        COMETA_FLIGHTS=str(root / "flights"),
    )
    for key in ("ORT_DYLIB_PATH", "COMETA_MODELS_DIR", "FFMPEG_BIN", "COMETA_LANG"):
        env.pop(key, None)
    output = subprocess.check_output(
        [fresh / "cometa.exe", "--version"], env=env, cwd=fresh, timeout=30
    )
    if not output.startswith(f"Cometa {expected_version} ".encode("ascii")):
        raise RuntimeError(f"Unexpected application version: {output!r}")
    if check_profile:
        # --selftest returns before normal settings and language handling.
        probe = subprocess.run(
            [fresh / EXE, "--check-upgrade-profile", root / "home"],
            env=env, cwd=fresh, capture_output=True, timeout=30,
        )
        if probe.returncode or probe.stdout.strip() != b"OK UPGRADE PROFILE":
            raise RuntimeError("Candidate could not load the upgrade test profile")
    result = subprocess.run(
        [fresh / "cometa.exe", "--selftest"],
        cwd=fresh,
        env=env,
        capture_output=True,
        timeout=90,
        check=True,
    )
    for expected in [b"ONNX Runtime: OK", b"OK LOCAL"]:
        if expected not in result.stdout:
            raise RuntimeError(
                f"Portable test failed: {result.stdout!r} {result.stderr!r}"
            )
    if any(root.rglob("*.onnx")):
        raise RuntimeError("Fresh profile should have no preinstalled weights")
    if expected_version == version():
        open_window(fresh, root, env)
    print(f"Cometa {expected_version} passed isolated version, video, UDP and ONNX Runtime checks.")


def open_window(fresh, root, env):
    """The demo opens its window and closes by itself. The log says whether
    WebView2 loaded the interface and the interface reached the core."""
    subprocess.run(
        [fresh / EXE, "--demo"], cwd=fresh, check=True, timeout=120,
        env=dict(env, COMETA_DEMO_CLOSE="12", COMETA_NO_AUDIO="1"),
    )
    log = (root / "home" / "cometa.log").read_text(encoding="utf-8", errors="replace")
    if "[ui] page_ready" not in log:
        raise RuntimeError("The interface never loaded:\n" + log[-4000:])


def compare_payload(archive, installed):
    with ZipFile(archive) as z:
        for name in z.namelist():
            path = installed / name
            if not path.is_file() or path.read_bytes() != z.read(name):
                raise RuntimeError(f"Installed file differs from the verified ZIP: {name}")


def check_prerequisite(compiler, root, silent):
    """Prove that a missing runtime blocks silent setup and that opt-in
    downloads the exact pinned Microsoft package. Never remove a system DLL."""
    payload = root / "probe"
    payload.mkdir()
    (payload / "fixture.txt").write_bytes(b"Not for distribution")
    compile_installer(compiler, payload, root, probe=True)
    for consent in (False, True):
        logfile = root / f"probe-{int(consent)}.log"
        result = subprocess.run(
            [root / "Cometa-TestVC.exe", *silent, "/SP-", f"/LOG={logfile}",
             f"/TESTCONSENT={int(consent)}"],
            timeout=300,
        )
        log = logfile.read_text(encoding="utf-8-sig", errors="replace")
        # Both invocations deliberately stop in PrepareToInstall, before the
        # placeholder payload is copied. A generic setup failure cannot pass.
        if result.returncode != 7 or "Cometa VC missing or outdated" not in log:
            raise RuntimeError(f"Unexpected VC++ probe result {result.returncode}")
        if consent:
            if "Cometa VC verified download" not in log or "Cometa VC probe passed" not in log:
                raise RuntimeError("VC++ download or System32 validation failed")
        elif "Cometa VC consent required" not in log or "Cometa VC verified download" in log:
            raise RuntimeError("Setup did not stop for missing Visual C++ without consent")
    print("Verified VC++ consent gate, Microsoft download SHA-256 and System32 versions.")


def test_installer(dist, compiler):
    """Run only on a fresh hosted machine. Setup uses real per-user Windows paths."""
    if (os.name != "nt" or os.getenv("GITHUB_ACTIONS") != "true"
            or os.getenv("COMETA_RUNNER_ENVIRONMENT") != "github-hosted"):
        raise RuntimeError("Installer tests require a disposable GitHub-hosted Windows runner")
    import winreg

    verify_package(dist)
    installed = Path(os.environ["LOCALAPPDATA"]) / "Programs" / "Cometa"
    shortcut = Path(os.environ["APPDATA"]) / r"Microsoft\Windows\Start Menu\Programs\Cometa.lnk"
    reg = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\io.github.josete734.cometa_is1"
    uninstaller = installed / "unins000.exe"
    silent = ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]

    def registered(hive):
        try:
            with winreg.OpenKey(hive, reg, 0, winreg.KEY_READ | winreg.KEY_WOW64_64KEY):
                return True
        except FileNotFoundError:
            return False

    user, machine = winreg.HKEY_CURRENT_USER, winreg.HKEY_LOCAL_MACHINE
    if installed.exists() or shortcut.exists() or registered(user) or registered(machine):
        raise RuntimeError("Refusing to touch an existing installation")
    with scratch() as work:
        root = Path(work)
        check_prerequisite(compiler, root, silent)
        if installed.exists() or shortcut.exists() or registered(user) or registered(machine):
            raise RuntimeError("VC++ probe modified the Cometa installation")
        markers = (
            Path(os.environ["LOCALAPPDATA"]) / "cometa-rs" / "preserve-test.json",
            Path(os.environ["USERPROFILE"]) / "Documents" / "cometa-rs" / "preserve-test.csv",
            installed / "models" / "user-file.txt",
        )

        def verify_markers():
            if any(not p.is_file() or p.read_bytes() != b"{}" for p in markers):
                raise RuntimeError("User data was changed or removed")

        try:
            for attempt in range(2):
                logfile = root / f"install-{attempt}.log"
                subprocess.run([dist / SETUP, "/SP-", *silent, f"/LOG={logfile}"],
                               check=True, timeout=180)
                log = logfile.read_text(encoding="utf-8-sig", errors="replace")
                if "Cometa VC already available" not in log or "Cometa VC verified download" in log:
                    raise RuntimeError("An existing runtime must not require another download")
                if registered(machine) or not uninstaller.is_file() or not shortcut.is_file():
                    raise RuntimeError("Missing or invalid per-user installation")
                with winreg.OpenKey(user, reg, 0, winreg.KEY_READ | winreg.KEY_WOW64_64KEY) as key:
                    if winreg.QueryValueEx(key, "DisplayVersion")[0] != version():
                        raise RuntimeError("Incorrect version under Installed apps")
                subprocess.run(
                    ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
                     "$link = (New-Object -ComObject WScript.Shell).CreateShortcut($env:LINK_PATH); "
                     "if ($link.TargetPath -ne $env:EXPECTED_PATH) { exit 1 }"],
                    env=dict(os.environ, LINK_PATH=str(shortcut), EXPECTED_PATH=str(installed / EXE)),
                    check=True, timeout=30,
                )
                compare_payload(dist / ZIP, installed)
                if not attempt:
                    exercise(installed, root, version())
                    for marker in markers:
                        marker.parent.mkdir(parents=True, exist_ok=True)
                        with marker.open("xb") as f:
                            f.write(b"{}")
                    # A second install must repair a missing library.
                    (installed / "onnxruntime.dll").unlink()
                else:
                    verify_markers()
        finally:
            if uninstaller.is_file():
                subprocess.run([uninstaller, *silent], check=True, timeout=180)
        if shortcut.exists() or registered(user) or registered(machine):
            raise RuntimeError("Uninstall left a shortcut or registry entry")
        with ZipFile(dist / ZIP) as z:
            if any((installed / name).exists() for name in z.namelist()):
                raise RuntimeError("Uninstall left installed payload files behind")
        verify_markers()
    print("Verified per-user installation, shortcut, repair, uninstall and user data retention.")


def replace_with_retry(source, target, timeout=20.0):
    """Windows can keep a just-exited executable locked for a moment."""
    deadline = time.monotonic() + timeout
    while True:
        try:
            source.replace(target)
            return
        except PermissionError:
            if time.monotonic() >= deadline:
                raise
            time.sleep(0.5)


def check_upgrade(baseline, dist, root):
    """Run the actual candidate EXE with the old ZIP's DLLs, then restore it."""
    candidate = version()
    check_upgrade_version(candidate, BASE_VERSION, rehearsal=True)
    verify_portable(dist)
    if sha256(baseline.read_bytes()).hexdigest() != BASE_SHA256:
        raise ValueError(f"Expected the official Cometa {BASE_VERSION} ZIP")
    installed = root / "Previous install"
    installed.mkdir()
    with ZipFile(baseline) as z:
        z.extractall(installed)
    exe = installed / EXE

    def snapshot():
        return {p.relative_to(installed): sha256(p.read_bytes()).digest()
                for p in installed.rglob("*") if p.is_file()}

    home = root / "home"
    home.mkdir()
    # Windows stores user models beside the executable. Use a binary marker,
    # not an ONNX file, so the no-bundled-weights assertion remains strict.
    models = installed / "models"
    models.mkdir(exist_ok=True)
    profile = {
        home / "settings.json": b'{"check_updates":false,"fast_render":true}\n',
        home / "language": b"ca",
        models / "preserve-test.bin": b"\x00Cometa model marker\xff",
    }
    for path, data in profile.items():
        with path.open("xb") as f:
            f.write(data)
    original = snapshot()

    def profile_intact():
        return all(path.is_file() and not path.is_symlink() and path.read_bytes() == data
                   for path, data in profile.items())

    exercise(installed, root, BASE_VERSION)
    if not profile_intact():
        raise RuntimeError("The previous version modified the test profile or models")
    # Keep the rollback copy outside the app folder. Startup can remove .old.
    backup = root / "original.exe"
    replace_with_retry(exe, backup)
    try:
        # Keep every other file from the baseline, including its runtime DLLs.
        exe.write_bytes((dist / EXE).read_bytes())
        exercise(installed, root, candidate, check_profile=True)
        if not profile_intact():
            raise RuntimeError("The upgrade modified the test profile or models")
    finally:
        replace_with_retry(backup, exe)
    exercise(installed, root, BASE_VERSION)
    if snapshot() != original or not profile_intact():
        raise RuntimeError("Rollback failed to restore the previous package, profile or models")
    print(f"EXE-only rehearsal {BASE_VERSION} -> {candidate} passed with "
          f"{len(original)} restored files including the user model marker.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check-upgrade-from", type=Path, metavar="PREVIOUS_ZIP",
                      help="Test the existing dist against the previous signed ZIP")
    mode.add_argument("--build-installer", type=Path, metavar="ISCC",
                      help="Build a per-user installer from the verified portable ZIP")
    mode.add_argument("--test-installer", type=Path, metavar="ISCC",
                      help="Exercise install, reinstall and uninstall on a disposable GitHub runner")
    args = parser.parse_args()
    if args.build_installer:
        build_installer(Path("dist"), args.build_installer)
        return
    if args.test_installer:
        test_installer(Path("dist").resolve(), args.test_installer)
        return
    if args.check_upgrade_from:
        with scratch() as work:
            check_upgrade(args.check_upgrade_from, Path("dist"), Path(work))
        return
    print(f"Building unsigned Windows package for Cometa {version()}")
    with scratch() as work:
        root = Path(work)
        wheel = root / "ort.whl"
        with urlopen(WHEEL_URL, timeout=90) as response:
            wheel.write_bytes(response.read())
        check(package(Path("dist"), Path(os.environ["FFMPEG_DIR"]), wheel), root)


if __name__ == "__main__":
    main()

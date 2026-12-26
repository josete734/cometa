"""Check Windows builds. Only signed stable releases require OpenSSL 3 or later."""

import argparse
import os
import re
import subprocess
from datetime import date
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
# Keep in sync with the pinned ZIP in windows-portable.py and build-artifact.yml.
BASE_VERSION = "2.3.0"
PUBLIC_KEY = bytes.fromhex("8fb57eec8bdb595ce136402c2b8de49e3bee1017499537502343783159235854")
EXE = "cometa.exe"
ZIP = "Cometa-Windows-x64.zip"
SETUP = "Cometa-Setup-x64.exe"
SETUP_SINCE = (1, 1, 1)
# Keep the update artifacts within the download limits in core/src/update.rs.
# The portable ZIP itself is installed separately.
MAX_EXE_BYTES = 150 * 1024 * 1024
MAX_CHECKSUM_BYTES = 1024
# Deliberately strict. Review all runtime changes for compatibility with the
# older ZIP before allowing them to ship via the EXE-only updater.
MEMBERS = {
    EXE, "avcodec-63.dll", "avdevice-63.dll", "avfilter-12.dll",
    "avformat-63.dll", "avutil-61.dll", "swresample-7.dll", "swscale-10.dll",
    "onnxruntime.dll", "onnxruntime_providers_shared.dll",
    "licenses/onnxruntime.txt", "licenses/onnxruntime-notices.txt",
    "licenses/LICENSE", "licenses/THIRD-PARTY.md", "licenses/CHANGELOG.md",
    "licenses/ffmpeg-LICENSE.txt",
}


NUMBER = r"(0|[1-9][0-9]*)"
STABLE = rf"{NUMBER}\.{NUMBER}\.{NUMBER}"
PREVIEW = rf"-(?:alpha|beta|rc)\.{NUMBER}"


def version_numbers(value, *, stable):
    match = re.fullmatch(STABLE if stable else rf"{STABLE}(?:{PREVIEW})?", value)
    if not match or any(int(n) >= 2**64 for n in match.groups("0")):
        raise ValueError("Expected stable X.Y.Z" if stable else "Unsupported workspace version")
    return tuple(map(int, match.groups()[:3]))


def check_upgrade_version(candidate, baseline, *, rehearsal=False):
    """Only a local EXE rehearsal may use a preview of a newer base version."""
    target = version_numbers(candidate, stable=not rehearsal)
    if target <= version_numbers(baseline, stable=True):
        raise ValueError(f"Cometa {candidate} must be newer than the stable baseline {baseline}")


def version(*, stable=False):
    # Read only the canonical workspace.package field, never an unrelated
    # dependency version. Keep this usable on Python 3.9 without tomllib.
    manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    tables = re.findall(r"^\[workspace\.package\][ \t]*\n(.*?)(?=^\[|\Z)", manifest, re.M | re.S)
    if len(tables) != 1:
        raise ValueError("Missing or duplicate workspace.package")
    versions = re.findall(r'^version[ \t]*=[ \t]*"([^"\n]+)"[ \t]*$', tables[0], re.M)
    if len(versions) != 1:
        raise ValueError("Missing or duplicate workspace version")
    version_numbers(versions[0], stable=stable)
    return versions[0]


def check_tag(tag):
    """Check a tag against its checkout, including historical releases."""
    expected = version(stable=True)
    if tag != "v" + expected:
        raise ValueError("Release tag must match the stable workspace version")
    body = check_release_notes(expected, (ROOT / "CHANGELOG.md").read_text(encoding="utf-8"))
    check_mac_guide(tag, (ROOT / "docs" / "macos.md").read_text(encoding="utf-8"))
    return body


def check_publication_tag(tag):
    body = check_tag(tag)
    check_upgrade_version(tag[1:], BASE_VERSION)
    return body


def check_branch(branch):
    # A final candidate must be publishable under the version in the branch
    # name. Preview branches can still point to the current stable Mac guide.
    candidate = re.fullmatch(r"release/([0-9]+\.[0-9]+\.[0-9]+)", branch)
    if candidate:
        check_publication_tag("v" + candidate[1])
    else:
        check_release_notes(version(), (ROOT / "CHANGELOG.md").read_text(encoding="utf-8"))


def check_release_notes(expected, notes):
    # About opens the first section. The draft extracts the section for the
    # exact tag. Both must show the same notes, even with earlier alphas below.
    sections = re.split(r"^## ", notes, flags=re.M)[1:]
    label = f"[{expected}]"
    prefix = label + " — "
    if (not sections or not sections[0].startswith(prefix)
            or any(section.startswith(label) for section in sections[1:])):
        raise ValueError(f"Expected unique release notes for {expected} in first position")
    heading, _, body = sections[0].partition("\n")
    if not body.strip():
        raise ValueError(f"Empty release notes for {expected}")
    stamp = heading[len(prefix):].rstrip()
    if not ("-" in expected and stamp == "Unreleased"):
        try:
            if date.fromisoformat(stamp).isoformat() != stamp:
                raise ValueError
        except ValueError:
            raise ValueError(f"Expected YYYY-MM-DD in release notes for {expected}") from None
    return body.strip()


def check_mac_guide(tag, guide):
    # Source installs still need the exact checkout for this tag, even
    # when the release page also offers a notarized Mac app.
    repo = "https://github.com/josete734/cometa"
    folder = f"cometa-{tag[1:]}"
    clones = re.findall(r"^\s*git clone --depth 1 --branch (\S+) (\S+) (\S+)", guide, re.M)
    folders = re.findall(r"^\s*cd (cometa-\S+)", guide, re.M)
    zips = re.findall(r"\]\(([^)]+/archive/refs/tags/[^)]+\.zip)\)", guide)
    if clones != [(tag, repo + ".git", folder)] or folders != [folder]:
        raise ValueError("Mac clone command and folder must match the release tag")
    if zips != [f"{repo}/archive/refs/tags/{tag}.zip"] * 2:
        raise ValueError("Mac source ZIP links must both match the release tag")


def check_exe_size(size):
    if size > MAX_EXE_BYTES:
        raise ValueError(f"{EXE} exceeds the updater limit of {MAX_EXE_BYTES} bytes")


def checksum(path):
    if path.name == EXE:
        check_exe_size(path.stat().st_size)
    digest = sha256(path.read_bytes()).hexdigest()
    return f"{digest}  {path.name}\n# cometa v{version()}\n".encode("ascii")


def assets():
    if version_numbers(version(), stable=False) >= SETUP_SINCE:
        return EXE, ZIP, SETUP
    return EXE, ZIP


def verify_checksums(dist, names):
    for name in names:
        sha = dist / (name + ".sha256")
        if any(p.is_symlink() or not p.is_file() for p in (sha, dist / name)):
            raise ValueError(f"Missing or invalid asset or checksum for {name}")
        if sha.stat().st_size > MAX_CHECKSUM_BYTES:
            raise ValueError(f"{sha.name} exceeds the checksum size limit")
        if sha.read_bytes() != checksum(dist / name):
            raise ValueError(f"{name} checksum, file name or version mismatch")


def ui_licenses():
    """Notices of the fonts, the icons and the packages inside the interface."""
    if version_numbers(version(), stable=False) < (1, 2, 0):
        return {}
    assets = ROOT / "crates/cometa/assets"
    sources = ["fonts/OFL.txt", "fonts/OFL-BigShoulders.txt", "fonts/OFL-Inter.txt",
               "grafito/Lucide.txt", "ui/interface-licenses.md"]
    return {"licenses/" + Path(s).name: assets / s for s in sources}


def verify_portable(dist):
    verify_checksums(dist, (EXE, ZIP))
    with ZipFile(dist / ZIP) as z:
        notices = ui_licenses()
        expected = MEMBERS.union(notices)
        if set(z.namelist()) != expected or len(z.namelist()) != len(expected):
            raise ValueError(f"Unexpected ZIP contents: {z.namelist()}")
        check_exe_size(z.getinfo(EXE).file_size)
        if (any(i.file_size <= 0 for i in z.infolist())
                or sum(i.file_size for i in z.infolist()) > 512 * 1024 * 1024
                or z.testzip() is not None):
            raise ValueError("Invalid archive")
        if not z.read(EXE).startswith(b"MZ") or z.read(EXE) != (dist / EXE).read_bytes():
            raise ValueError("Portable executable must be the same binary as the update")
        for name, source in notices.items():
            if z.read(name).replace(b"\r\n", b"\n") != source.read_bytes().replace(b"\r\n", b"\n"):
                raise ValueError(f"Portable {name} differs from the release checkout")
        # Windows can check out CRLF while the signing job checks out LF.
        # A matching version heading alone does not identify the release notes.
        for doc in ("CHANGELOG.md", "LICENSE", "THIRD-PARTY.md"):
            archived = z.read("licenses/" + doc).replace(b"\r\n", b"\n")
            if archived != (ROOT / doc).read_bytes().replace(b"\r\n", b"\n"):
                raise ValueError(f"Portable {doc} differs from the release checkout")
            if doc == "CHANGELOG.md":
                check_release_notes(version(), archived.decode("utf-8"))


def verify_package(dist):
    verify_portable(dist)
    if SETUP in assets():
        verify_checksums(dist, (SETUP,))
        # The Windows job tests installation and compares each unpacked file.
        # Reject a wrong target architecture on the signing host as well.
        with (dist / SETUP).open("rb") as f:
            header = f.read(64)
            f.seek(int.from_bytes(header[60:64], "little"))
            if not header.startswith(b"MZ") or f.read(6) != b"PE\0\0\x64\x86":
                raise ValueError("Expected a Windows x64 setup executable")
        if (dist / (SETUP + ".sha256")).read_bytes()[:64] == (dist / (EXE + ".sha256")).read_bytes()[:64]:
            raise ValueError("Installer cannot be a copy of the update executable")


def verify_signed(dist):
    version(stable=True)
    names = assets()
    expected = {n + s for n in names for s in ("", ".sha256", ".sha256.sig")}
    if {p.name for p in dist.iterdir()} != expected or any(
        p.is_symlink() or not p.is_file() for p in dist.iterdir()
    ):
        raise ValueError(f"Expected exactly {len(names)} assets with checksums and signatures")
    check_exe_size((dist / EXE).stat().st_size)
    with TemporaryDirectory() as work:
        key = Path(work) / "release.der"
        # DER SubjectPublicKeyInfo header for Ed25519.
        key.write_bytes(bytes.fromhex("302a300506032b6570032100") + PUBLIC_KEY)
        for name in names:
            sha = dist / (name + ".sha256")
            sig = dist / (name + ".sha256.sig")
            if sig.stat().st_size != 64 or sha.stat().st_size > MAX_CHECKSUM_BYTES:
                raise ValueError("Invalid signature or checksum size")
            subprocess.run(
                [os.environ.get("OPENSSL", "openssl"), "pkeyutl", "-verify", "-rawin",
                 "-keyform", "DER", "-pubin", "-inkey", key, "-in", sha, "-sigfile", sig],
                check=True,
            )
    verify_package(dist)
    print(f"Verified {len(names)} signatures, digests and ZIP contents for Cometa {version()}")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check-branch", metavar="BRANCH", help="Check release/X.Y.Z before tagging")
    mode.add_argument("--check-tag", metavar="TAG", help="Require a newer matching stable release tag")
    mode.add_argument("--check-historical-tag", metavar="TAG", help="Check archived tag metadata only")
    mode.add_argument("--package-only", action="store_true", help="Verify an unsigned test build")
    parser.add_argument("--notes-file", type=Path, help="Write the checked tag's release notes")
    parser.add_argument("dist", nargs="?", type=Path, default=Path("dist"))
    args = parser.parse_args(argv)
    if args.notes_file is not None and args.check_tag is None:
        parser.error("--notes-file requires --check-tag")
    if args.check_branch is not None:
        check_branch(args.check_branch)
    elif args.check_tag is not None:
        notes = check_publication_tag(args.check_tag)
        if args.notes_file is not None:
            args.notes_file.write_bytes((notes + "\n").encode("utf-8"))
    elif args.check_historical_tag is not None:
        check_tag(args.check_historical_tag)
    elif args.package_only:
        verify_package(args.dist)
        print(f"Verified package and digests for Cometa {version()} (signatures not checked)")
    else:
        verify_signed(args.dist)


if __name__ == "__main__":
    main()

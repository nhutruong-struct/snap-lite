"""Builds SnapLite for macOS and packs it into dist/SnapLite-<version>-macos-arm64.dmg, signed and, for a release, notarized.

    python3 tools/macos-package.py                      to try it here: other Macs refuse to open it
    python3 tools/macos-package.py --notarize PROFILE   for a release: sends the disk image to Apple and waits for the answer

It signs with the "Developer ID Application" certificate in the keychain; SNAPLITE_SIGN names another one. PROFILE is the name under
which the credentials for Apple are in the keychain. Their owner stores them there once, and nothing else ever sees them:

    xcrun notarytool store-credentials PROFILE
"""
import argparse
import json
import os
import pathlib
import re
import shutil
import subprocess
import tempfile

root = pathlib.Path(__file__).resolve().parent.parent
here = root / "tools" / "macos"
SYSTEM = "aarch64-apple-darwin"
OLDEST = "15.0"  # the same as in Info.plist

arguments = argparse.ArgumentParser(description="Packs SnapLite for macOS into a disk image.")
arguments.add_argument("--notarize", metavar="PROFILE", help="the name of the credentials in the keychain")
profile = arguments.parse_args().notarize

version = re.search(r'^version = "(.+)"', (root / "rust" / "Cargo.toml").read_text(encoding="utf-8"), re.M)[1]
target = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", root / "rust" / "target"))
certificate = os.environ.get("SNAPLITE_SIGN", "Developer ID Application")
image = root / "dist" / f"SnapLite-{version}-macos-arm64.dmg"


def run(*command, **more):
    return subprocess.run([str(part) for part in command], check=True, **more)


def build():
    # The program names files of the code for when it crashes. Without this, it would name the folder of whoever builds it as well.
    crates = pathlib.Path(os.environ.get("CARGO_HOME", pathlib.Path.home() / ".cargo")) / "registry" / "src"
    flags = {"CARGO_ENCODED_RUSTFLAGS": f"--remap-path-prefix={crates}=crates", "MACOSX_DEPLOYMENT_TARGET": OLDEST}
    run("cargo", "build", "--release", "--locked", "-p", "snaplite", "--target", SYSTEM, "--target-dir", target,
        cwd=root / "rust", env=os.environ | flags)
    return target / SYSTEM / "release" / "snaplite"


def sign(what, *more):
    # The time stamp of Apple keeps the signature valid after the certificate has run out.
    run("codesign", "--force", "--timestamp", "--sign", certificate, *more, what)


def bundle(program, folder):
    contents = folder / "SnapLite.app" / "Contents"
    (contents / "MacOS").mkdir(parents=True)
    (contents / "Resources").mkdir()
    shutil.copy(program, contents / "MacOS" / "SnapLite")
    for file in [here / "SnapLite.icns", root / "LICENSE", root / "THIRD-PARTY.txt"]:
        shutil.copy(file, contents / "Resources")
    about = (here / "Info.plist").read_text(encoding="utf-8").replace("@VERSION@", version)
    assert f"<string>{OLDEST}</string>" in about, "Info.plist names another oldest macOS"
    (contents / "Info.plist").write_text(about, encoding="utf-8")
    sign(contents.parent, "--options", "runtime", "--entitlements", here / "SnapLite.entitlements")
    run("codesign", "--verify", "--strict", "--deep", contents.parent)


def notarize():
    answer = run("xcrun", "notarytool", "submit", image, "--keychain-profile", profile, "--wait", "--output-format", "json",
                 stdout=subprocess.PIPE, encoding="utf-8").stdout
    answer = json.loads(answer)
    if answer["status"] != "Accepted":
        run("xcrun", "notarytool", "log", answer["id"], "--keychain-profile", profile)
        raise SystemExit(f"Apple says: {answer['status']}")
    # With the answer in it, the image opens on a Mac without a network too.
    run("xcrun", "stapler", "staple", image)
    run("spctl", "--assess", "--type", "open", "--context", "context:primary-signature", "--verbose", image)


program = build()
image.parent.mkdir(exist_ok=True)
with tempfile.TemporaryDirectory() as folder:
    folder = pathlib.Path(folder)
    folder.chmod(0o755)  # as the image will have it
    bundle(program, folder)
    # To install the app, one drags it onto this.
    (folder / "Applications").symlink_to("/Applications")
    run("hdiutil", "create", "-quiet", "-ov", "-volname", "SnapLite", "-srcfolder", folder, "-fs", "HFS+", "-format", "ULFO", image)
sign(image)
if profile:
    notarize()
print(f"{image.relative_to(root)}: {image.stat().st_size / 1e6:.1f} MB" + ("" if profile else ", not notarized: only to try it here"))

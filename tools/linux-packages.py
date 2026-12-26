"""Builds SnapLite for Linux and packs it into dist/: .deb, .rpm (where rpmbuild is installed) and an archive for all others.

    python3 tools/linux-packages.py [folder instead of dist]

The program runs on the system that it was built on and on newer ones, so a release is built on an old one: see `packages` in
.github/workflows/rust.yml.
"""
import io
import os
import pathlib
import re
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile

root = pathlib.Path(__file__).resolve().parent.parent
ID = "io.github.nhutruong_struct.SnapLite"
HOME = "https://github.com/nhutruong-struct/snap-lite"
SUMMARY = "Screenshots with drawing tools, and screen recording"
TEXT = """SnapLite captures a region, a window or the full screen, lets you draw on
the picture, and copies, saves or pins it. It records the screen as MP4, WebM
or GIF, with sound and pauses."""
ICONS = [16, 24, 32, 48, 64, 256]  # the sizes that desktops look for

version = re.search(r'^version = "(.+)"', (root / "rust" / "Cargo.toml").read_text(encoding="utf-8"), re.M)[1]
# Named as the files for Windows and macOS are, and as the updater in platform/linux/replace.rs looks for them; the folder in the
# archive too. Inside the packages, `snaplite` keeps the lower case that their systems ask for.
NAME = f"SnapLite-{version}-linux-x64"
target = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", root / "rust" / "target"))
out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else root / "dist")
# The same sources make the same files.
when = int(os.environ.get("SOURCE_DATE_EPOCH") or subprocess.run(
    ["git", "-c", f"safe.directory={root}", "-C", str(root), "log", "-1", "--format=%ct"], capture_output=True, text=True).stdout or 0)


def build():
    # The program names files of the code for when it crashes. Without this, it would name the folder of whoever builds it as well.
    crates = pathlib.Path(os.environ.get("CARGO_HOME", pathlib.Path.home() / ".cargo")) / "registry" / "src"
    flags = {"CARGO_ENCODED_RUSTFLAGS": f"--remap-path-prefix={crates}=crates"}
    subprocess.run(["cargo", "build", "--release", "--locked", "-p", "snaplite", "--target-dir", str(target)],
                   cwd=root / "rust", env=os.environ | flags, check=True)
    return (target / "release" / "snaplite").read_bytes()


def icons():
    file = (root / "rust" / "crates" / "snaplite" / "assets" / "app.ico").read_bytes()
    for i in range(struct.unpack_from("<H", file, 4)[0]):
        width, length, start = struct.unpack_from("<B7xII", file, 6 + 16 * i)
        if (size := width or 256) in ICONS:
            yield f"icons/hicolor/{size}x{size}/apps/{ID}.png", file[start:start + length]


def libc():
    """The oldest version of the C library that has all that the program asks for."""
    minors = [int(minor) for minor in re.findall(rb"GLIBC_2\.(\d+)", program)]
    return f"2.{max(minors)}"


def tar(files, mode):
    """`files` are pairs of a path and what is in it."""
    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode=mode, format=tarfile.GNU_FORMAT) as archive:
        folders = {str(p) for path, _ in files for p in pathlib.PurePosixPath(path).parents if str(p) != "."}
        for path, content in sorted([*((f, None) for f in folders), *files]):
            entry = tarfile.TarInfo(path)
            entry.mtime = when
            entry.uname = entry.gname = "root"
            if content is None:
                entry.type, entry.mode = tarfile.DIRTYPE, 0o755
            else:
                entry.size, entry.mode = len(content), 0o755 if content[:2] in (b"\x7fE", b"#!") else 0o644
            archive.addfile(entry, content and io.BytesIO(content))
    return packed.getvalue()


def deb(files):
    size = sum(len(content) for _, content in files) // 1024 + 1
    text = "\n".join(f" {line}" for line in TEXT.splitlines())
    control = f"""Package: snaplite
Version: {version}
Architecture: amd64
Maintainer: nhutruong-struct <nhutruong-struct@users.noreply.github.com>
Homepage: {HOME}
Section: graphics
Priority: optional
Installed-Size: {size}
Depends: libc6 (>= {libc()}), libgcc-s1, libpango-1.0-0, libpangocairo-1.0-0, libcairo2, libxkbcommon0
Recommends: xwayland, xdg-desktop-portal, gstreamer1.0-plugins-base, gstreamer1.0-plugins-good, gstreamer1.0-plugins-bad, gstreamer1.0-plugins-ugly, gstreamer1.0-pipewire, libpulse0, libcanberra0
Description: {SUMMARY}
{text}
"""
    parts = [("debian-binary", b"2.0\n"), ("control.tar.xz", tar([("control", control.encode())], "w:xz")),
             ("data.tar.xz", tar(files, "w:xz"))]
    package = b"!<arch>\n"
    for name, content in parts:
        package += f"{name:<16}{when:<12}{0:<6}{0:<6}{100644:<8}{len(content):<10}`\n".encode() + content + b"\n" * (len(content) % 2)
    write(f"{NAME}.deb", package)


def rpm(files):
    if not shutil.which("rpmbuild"):
        return print("no .rpm: rpmbuild is not installed")
    libraries = (f"libc.so.6(GLIBC_{libc()})", "libpango-1.0.so.0()", "libpangocairo-1.0.so.0()", "libcairo.so.2()", "libxkbcommon.so.0()")
    others = ("xorg-x11-server-Xwayland xdg-desktop-portal gstreamer1-plugins-base gstreamer1-plugins-good gstreamer1-plugins-bad-free "
              "gstreamer1-plugin-openh264 pipewire-gstreamer pulseaudio-libs libcanberra").split()
    with tempfile.TemporaryDirectory() as folder:
        top = pathlib.Path(folder)
        (top / "files.tar").write_bytes(tar(files, "w:"))
        listed = "\n".join(f"/{path}" for path, _ in files)
        (top / "snaplite.spec").write_text(f"""%global debug_package %{{nil}}
%global __os_install_post %{{nil}}
%global _build_id_links none
%global use_source_date_epoch_as_buildtime 1
%global clamp_mtime_to_source_date_epoch 1
Name: snaplite
Version: {version}
Release: 1
Summary: {SUMMARY}
License: MIT
URL: {HOME}
AutoReqProv: no
{chr(10).join(f"Requires: {name}(64bit)" for name in libraries)}
{chr(10).join(f"Recommends: {name}" for name in others)}

%description
{TEXT}

%install
mkdir -p %{{buildroot}}
tar -xf {top}/files.tar -C %{{buildroot}} --no-same-owner

%files
%defattr(-,root,root,-)
{listed}
""", encoding="utf-8")
        subprocess.run(["rpmbuild", "-bb", "--quiet", "--target", "x86_64", "--define", f"_topdir {top}", str(top / "snaplite.spec")],
                       env=os.environ | {"SOURCE_DATE_EPOCH": str(when)}, check=True)
        made, = (top / "RPMS" / "x86_64").iterdir()
        write(f"{NAME}.rpm", made.read_bytes())


def write(name, content):
    out.mkdir(parents=True, exist_ok=True)
    (out / name).write_bytes(content)
    print(f"{len(content):>9} {out / name}")


program = build()
# What ends in .desktop and .sh keeps the line ends of Linux wherever it was checked out.
entry, script = ((root / "tools" / "linux" / name).read_bytes().replace(b"\r\n", b"\n") for name in (f"{ID}.desktop", "install.sh"))
licences = [(name, (root / name).read_bytes().replace(b"\r\n", b"\n")) for name in ("LICENSE", "THIRD-PARTY.txt")]
system = [("usr/bin/snaplite", program), (f"usr/share/applications/{ID}.desktop", entry),
          ("usr/share/doc/snaplite/copyright", b"\n\n".join(content for _, content in licences)),
          *((f"usr/share/{path}", picture) for path, picture in icons())]
deb(system)
rpm(system)
write(f"{NAME}.tar.gz", tar([(f"{NAME}/{path}", content) for path, content in (
    ("snaplite", program), ("install.sh", script), (f"{ID}.desktop", entry), *licences, *icons())], "w:gz"))

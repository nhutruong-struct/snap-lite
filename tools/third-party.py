"""Writes THIRD-PARTY.txt: whose code is in SnapLite besides its own, and under which licences.

    python tools/third-party.py

Run it again when a crate is added or updated. The file goes with every release, as the licences ask for.
"""
import json
import pathlib
import re
import subprocess

root = pathlib.Path(__file__).resolve().parent.parent
SYSTEMS = ["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu", "aarch64-apple-darwin"]
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files \
(the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, \
publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do \
so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF \
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE \
FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN \
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""
# Crates that leave the file with their licence in the repository, all of them under MIT: whose they are, as it says there.
WITHOUT_FILE = {"https://github.com/madsmtm/objc2": "Copyright 2026 Mads Marquart"}


def cargo(*args):
    return subprocess.run(["cargo", *args, "--locked", "--manifest-path", str(root / "rust" / "Cargo.toml")], check=True,
                          capture_output=True, encoding="utf-8").stdout


def licence(crate):
    """The text of the MIT licence where a crate offers it, otherwise all that it has."""
    folder = pathlib.Path(crate["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir() if f.is_file() and re.match(r"(licen[cs]e|copying|notice)", f.name, re.I))
    files = [f for f in files if "mit" in f.name.lower()] or files
    if not files and "MIT" in crate["license"] and (whose := WITHOUT_FILE.get(crate["repository"])):
        return f"{whose}\n\n{MIT}"
    assert files, f"{crate['name']} has no file with its licence"
    texts = ["\n".join(line.rstrip() for line in f.read_text(encoding="utf-8").strip().splitlines()) for f in files]
    return "\n\n".join(texts)


# What is linked into the program on one of the systems, without what only runs while it is built.
linked = {crate for system in SYSTEMS for crate in re.findall(
    r"^(\S+) v(\S+)", cargo("tree", "--target", system, "-e", "normal,no-proc-macro", "--prefix", "none"), re.M)}
crates = [c for c in json.loads(cargo("metadata", "--format-version", "1"))["packages"]
          if c["source"] and (c["name"], c["version"]) in linked]

same = {}
for crate in sorted(crates, key=lambda c: (c["name"], c["version"])):
    same.setdefault(licence(crate), []).append(crate)

parts = ["SnapLite contains code of the projects below, not all of them on every system. SnapLite itself is under the MIT licence, see LICENSE.\n\n"
         "This software is based in part on the work of the Independent JPEG Group."]
for text, group in same.items():
    names = "\n".join(f"{c['name']} {c['version']} ({c['license']})" + (f", {c['repository']}" if c["repository"] else "") for c in group)
    parts.append(f"{names}\n\n{text}")
parts.append("The standard library of Rust (MIT OR Apache-2.0), https://github.com/rust-lang/rust\n\n"
             f"Copyright (c) The Rust Project Contributors\n\n{MIT}")
(root / "THIRD-PARTY.txt").write_bytes((f"\n\n{'-' * 80}\n\n".join(parts) + "\n").encode())
print(f"wrote THIRD-PARTY.txt with {len(crates)} crates")

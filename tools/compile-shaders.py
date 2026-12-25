"""Compiles scale.hlsl of the recorder into the .bin files beside it, with fxc from the Windows SDK.

The compiled code is kept in the repository, so that building SnapLite does not need this step.
"""
import glob
import pathlib
import subprocess

folder = pathlib.Path(__file__).resolve().parent.parent / "rust/crates/snaplite/src/platform/windows/recording/shaders"
fxc = sorted(glob.glob(r"C:\Program Files (x86)\Windows Kits\10\bin\*\x64\fxc.exe"))[-1]

for entry, target in {"Vertex": "vs_4_0", "Pixel": "ps_4_0", "Pointer": "ps_4_0"}.items():
    subprocess.run([fxc, "/nologo", "/O3", "/Qstrip_debug", "/Qstrip_reflect", "/T", target, "/E", entry,
                    "/Fo", str(folder / f"{entry.lower()}.bin"), str(folder / "scale.hlsl")], check=True, stdout=subprocess.DEVNULL)
print("wrote the shaders in", folder)

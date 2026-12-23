"""Compiles src/SnapLite/Recording/Scale.hlsl into ScaleShaders.cs with fxc from the Windows SDK.

The compiled code is kept in the repository, so that building SnapLite does not need this step.
"""
import glob
import pathlib
import subprocess
import tempfile

folder = pathlib.Path(__file__).resolve().parent.parent / "src" / "SnapLite" / "Recording"
fxc = sorted(glob.glob(r"C:\Program Files (x86)\Windows Kits\10\bin\*\x64\fxc.exe"))[-1]


def compile(entry, target):
    with tempfile.TemporaryDirectory() as temp:
        out = pathlib.Path(temp) / "shader.bin"
        subprocess.run([fxc, "/nologo", "/O3", "/Qstrip_debug", "/Qstrip_reflect", "/T", target, "/E", entry, "/Fo", str(out),
                        str(folder / "Scale.hlsl")], check=True, stdout=subprocess.DEVNULL)
        return out.read_bytes()


def property(name, code):
    rows = [", ".join(str(b) for b in code[i:i + 32]) for i in range(0, len(code), 32)]
    return f"    public static ReadOnlySpan<byte> {name} =>\n    [\n" + "".join(f"        {row},\n" for row in rows) + "    ];\n"


text = f"""namespace SnapLite.Recording;

/// <summary>Scale.hlsl, compiled by tools/compile-shaders.py. Do not edit.</summary>
internal static class ScaleShaders
{{
{property("Vertex", compile("Vertex", "vs_4_0"))}
{property("Pixel", compile("Pixel", "ps_4_0"))}
{property("Pointer", compile("Pointer", "ps_4_0"))}}}
"""
(folder / "ScaleShaders.cs").write_text(text, encoding="utf-8", newline="\n")
print("wrote ScaleShaders.cs")

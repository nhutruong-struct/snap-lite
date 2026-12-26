//! Puts the icon, the version and the manifest into the exe for Windows. The linker takes them as they are, so that no resource
//! compiler and no crate for one are needed. Tells it too which DLLs to load only once they are used.

use std::path::Path;
use std::{env, fs};

const ICON: &str = "assets/app.ico";
const MANIFEST: &str = "assets/app.manifest";
/// The number that Windows has for the icon of an app.
const ICON_ID: u16 = 32512;
const ENGLISH: u16 = 0x409;
/// What an app that waits in the tray does without. Some editions of Windows have no Media Foundation, and SnapLite has to start
/// there too.
const LOADED_LATE: [&str; 8] =
    ["bcryptprimitives.dll", "comdlg32.dll", "d3d11.dll", "dwmapi.dll", "dxgi.dll", "mfplat.dll", "mfreadwrite.dll", "winmm.dll"];

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={ICON}");
    println!("cargo::rerun-if-changed={MANIFEST}");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let root = env::var("CARGO_MANIFEST_DIR").unwrap();
    let resources = Path::new(&env::var("OUT_DIR").unwrap()).join("app.res");
    let mut all = resource(0, 0, 0, &[]); // how such a file begins
    all.extend(icon(&fs::read(ICON).unwrap()));
    all.extend(resource(16, 1, ENGLISH, &version(&env::var("CARGO_PKG_VERSION").unwrap())));
    fs::write(&resources, all).unwrap();
    println!("cargo::rustc-link-arg-bins={}", resources.display());
    println!("cargo::rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo::rustc-link-arg-bins=/MANIFESTINPUT:{}", Path::new(&root).join(MANIFEST).display());
    // Of the C runtime, the exe brings along only what is not a part of Windows.
    println!("cargo::rustc-link-arg-bins=/NODEFAULTLIB:libucrt.lib");
    println!("cargo::rustc-link-arg-bins=/DEFAULTLIB:ucrt.lib");
    println!("cargo::rustc-link-arg-bins=delayimp.lib");
    println!("cargo::rustc-link-arg-bins=/IGNORE:4199"); // tests do not use all of them
    for library in LOADED_LATE {
        println!("cargo::rustc-link-arg-bins=/DELAYLOAD:{library}");
    }
}

fn resource(kind: u16, id: u16, language: u16, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let flags = if kind == 0 { 0 } else { 0x1030 };
    for part in [data.len() as u32, 32, kind_of(kind), kind_of(id), 0, (language as u32) << 16 | flags, 0, 0] {
        out.extend(part.to_le_bytes());
    }
    out.extend(data);
    out.resize(out.len().next_multiple_of(4), 0);
    out
}

/// A type or a name that is a number.
fn kind_of(number: u16) -> u32 {
    (number as u32) << 16 | 0xFFFF
}

/// Every size of an .ico file on its own, and a list of them that says which is which.
fn icon(file: &[u8]) -> Vec<u8> {
    let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes([file[4], file[5]]);
    let mut list = file[..6].to_vec();
    let mut out = Vec::new();
    for i in 1..=count {
        let entry = 6 + (i as usize - 1) * 16;
        let (size, start) = (number(entry + 8), number(entry + 12));
        out.extend(resource(3, i, ENGLISH, &file[start..start + size]));
        list.extend(&file[entry..entry + 12]);
        list.extend(i.to_le_bytes());
    }
    out.extend(resource(14, ICON_ID, ENGLISH, &list));
    out
}

/// What the properties of the exe show.
fn version(text: &str) -> Vec<u8> {
    let mut parts = text.split(['.', '-']).map(|n| n.parse::<u16>().unwrap_or(0));
    let mut next = || parts.next().unwrap_or(0) as u32;
    let (high, low) = (next() << 16 | next(), next() << 16);
    let fixed: Vec<u8> =
        [0xFEEF_04BD, 0x1_0000, high, low, high, low, 0x3F, 0, 0x4_0004, 1, 0, 0, 0].iter().flat_map(|n: &u32| n.to_le_bytes()).collect();
    let string = |key: &str, value: &str| {
        let value: Vec<u8> = value.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        node(key, true, &value, &[])
    };
    let strings = [
        string("FileDescription", "SnapLite"),
        string("FileVersion", text),
        string("InternalName", "SnapLite"),
        string("LegalCopyright", "MIT License"),
        string("OriginalFilename", &format!("SnapLite-{text}-windows-x64.exe")),
        string("ProductName", "SnapLite"),
        string("ProductVersion", text),
    ];
    let table = node("StringFileInfo", true, &[], &[node("040904B0", true, &[], &strings)]);
    let languages = node("VarFileInfo", true, &[], &[node("Translation", false, &0x04B0_0409u32.to_le_bytes(), &[])]);
    node("VS_VERSION_INFO", false, &fixed, &[table, languages])
}

fn node(key: &str, is_text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let pad = |out: &mut Vec<u8>| out.resize(out.len().next_multiple_of(4), 0);
    let mut out = vec![0; 6];
    out.extend(key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    pad(&mut out);
    out.extend(value);
    for child in children {
        pad(&mut out);
        out.extend(child);
    }
    let value_length = if is_text { value.len() / 2 } else { value.len() };
    let head = [out.len() as u16, value_length as u16, is_text as u16];
    out[..6].copy_from_slice(&head.map(u16::to_le_bytes).concat());
    out
}

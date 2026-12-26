//! Puts `assets/icon.ico` into the program as icon number 1, the manifest, and the name and version
//! that Windows shows in notifications, Task Manager and file properties. The linker takes a compiled
//! resource file, which is simple enough to write without the resource compiler.

use std::{env, fs, path::Path};

/// Today's buttons in message boxes, and no administrator rights for a file called setup.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
<requestedExecutionLevel level="asInvoker" uiAccess="false"/>
</requestedPrivileges></security></trustInfo>
<dependency><dependentAssembly>
<assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
 processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
</dependentAssembly></dependency>
</assembly>"#;

fn main() {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=build.rs");
    let mut res = vec![];
    // Every resource file starts with an empty one
    add(&mut res, 0, 0, &[]);
    icon(&mut res, 1, "assets/icon.ico");
    // While recording
    icon(&mut res, 2, "assets/recording.ico");
    add(&mut res, 24, 1, MANIFEST.as_bytes());
    add(&mut res, 16, 1, &version());
    let out = Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).join("icon.res");
    fs::write(&out, res).expect("icon.res");
    println!("cargo:rustc-link-arg-bins={}", out.display());
    // Only a copy that looks for updates needs the first two, only setup the third, and only one
    // that records the rest; the others don't even load them
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
    for dll in [
        "winhttp.dll",
        "bcrypt.dll",
        "comctl32.dll",
        "mfplat.dll",
        "mfreadwrite.dll",
    ] {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{dll}");
    }
}

fn icon(res: &mut Vec<u8>, number: u16, file: &str) {
    let ico = fs::read(file).expect(file);
    let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
    let mut group = ico[..6].to_vec();
    for (i, e) in ico[6..].as_chunks::<16>().0.iter().take(count).enumerate() {
        let n = |at: usize| u32::from_le_bytes([e[at], e[at + 1], e[at + 2], e[at + 3]]) as usize;
        let id = number * 100 + i as u16;
        add(res, 3, id, &ico[n(12)..][..n(8)]);
        // The same entry, with a number where the file has a position
        group.extend(&e[..12]);
        group.extend(id.to_le_bytes());
    }
    add(res, 14, number, &group);
}

/// Without a description Windows calls the program "FlintScreen.exe".
fn version() -> Vec<u8> {
    let version = env::var("CARGO_PKG_VERSION").expect("version");
    let n: Vec<u32> = version
        .split('.')
        .map(|n| n.parse().expect("number"))
        .collect();
    let (high, low) = (n[0] << 16 | n[1], n[2] << 16);
    // Signature, layout, file and product version, flags, then a program for Windows
    let fixed = [
        0xfeef_04bd,
        0x1_0000,
        high,
        low,
        high,
        low,
        0x3f,
        0,
        0x4_0004,
        1,
        0,
        0,
        0,
    ];
    let fixed: Vec<u8> = fixed.into_iter().flat_map(u32::to_le_bytes).collect();
    let strings = [
        ("FileDescription", "FlintScreen"),
        ("ProductName", "FlintScreen"),
        ("FileVersion", &version),
        ("ProductVersion", &version),
        ("OriginalFilename", "FlintScreen.exe"),
    ];
    let strings = strings.map(|(name, s)| block(name, true, &utf16(s), &[]));
    // US English in Unicode; there is only this one
    let table = block("040904b0", true, &[], &strings);
    let info = block("StringFileInfo", true, &[], &[table]);
    let language = block("Translation", false, &[0x09, 0x04, 0xb0, 0x04], &[]);
    let languages = block("VarFileInfo", true, &[], &[language]);
    block("VS_VERSION_INFO", false, &fixed, &[info, languages])
}

/// Sizes, a name, a value and the blocks in it, each starting at a multiple of four.
fn block(name: &str, text: bool, value: &[u8], inside: &[Vec<u8>]) -> Vec<u8> {
    let count = if text { value.len() / 2 } else { value.len() };
    let mut b = vec![0, 0];
    b.extend((count as u16).to_le_bytes());
    b.extend(u16::from(text).to_le_bytes());
    b.extend(utf16(name));
    for part in std::iter::once(value).chain(inside.iter().map(Vec::as_slice)) {
        if !part.is_empty() {
            b.resize(b.len().next_multiple_of(4), 0);
            b.extend(part);
        }
    }
    let size = b.len() as u16;
    b[..2].copy_from_slice(&size.to_le_bytes());
    b
}
fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn add(res: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    res.extend((data.len() as u32).to_le_bytes());
    res.extend(32u32.to_le_bytes());
    for n in [0xffff, kind, 0xffff, id] {
        res.extend(n.to_le_bytes());
    }
    // Versions and language: none; 0x1030 is what the resource compiler writes for icons
    let flags: u32 = if kind == 0 { 0 } else { 0x1030 };
    for n in [0, flags, 0, 0] {
        res.extend(n.to_le_bytes());
    }
    res.extend(data);
    res.resize(res.len().next_multiple_of(4), 0);
}

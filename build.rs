//! Puts `assets/icon.ico` into the program as icon number 1, and the manifest. The linker takes a
//! compiled resource file, which is simple enough to write without the resource compiler.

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
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    let ico = fs::read("assets/icon.ico").expect("assets/icon.ico");
    let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
    let mut res = vec![];
    // Every resource file starts with an empty one
    add(&mut res, 0, 0, &[]);
    let mut group = ico[..6].to_vec();
    for (i, e) in ico[6..].as_chunks::<16>().0.iter().take(count).enumerate() {
        let n = |at: usize| u32::from_le_bytes([e[at], e[at + 1], e[at + 2], e[at + 3]]) as usize;
        let id = i as u16 + 1;
        add(&mut res, 3, id, &ico[n(12)..][..n(8)]);
        // The same entry, with a number where the file has a position
        group.extend(&e[..12]);
        group.extend(id.to_le_bytes());
    }
    add(&mut res, 14, 1, &group);
    add(&mut res, 24, 1, MANIFEST.as_bytes());
    let out = Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).join("icon.res");
    fs::write(&out, res).expect("icon.res");
    println!("cargo:rustc-link-arg-bins={}", out.display());
    // Only a copy that looks for updates needs the first two, and only setup the last; the others
    // don't even load them
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
    for dll in ["winhttp.dll", "bcrypt.dll", "comctl32.dll"] {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{dll}");
    }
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

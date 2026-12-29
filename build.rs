//! Compiles src/bluetooth.swift (passkeys on a phone) into a static library linked into the gnomac binary.
use std::process::Command;

fn out(cmd: &[&str]) -> String {
    let o = Command::new(cmd[0]).args(&cmd[1..]).output().expect("xcrun");
    assert!(o.status.success(), "{cmd:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn main() {
    println!("cargo:rerun-if-changed=src/bluetooth.swift");
    let dir = std::env::var("OUT_DIR").unwrap();
    out(&[
        "xcrun",
        "swiftc",
        "-O",
        "-parse-as-library",
        "-emit-library",
        "-static",
        "-module-name",
        "GnomacBluetooth",
        "-target",
        "arm64-apple-macos14.0",
        "src/bluetooth.swift",
        "-o",
        &format!("{dir}/libgnomacbluetooth.a"),
    ]);
    println!("cargo:rustc-link-search=native={dir}");
    println!("cargo:rustc-link-lib=static=gnomacbluetooth");
    // The Swift runtime ships with macOS (/usr/lib/swift); link against the SDK's stubs and the toolchain's shims.
    let sdk = out(&["xcrun", "--show-sdk-path"]);
    let swiftc = out(&["xcrun", "--find", "swiftc"]);
    println!("cargo:rustc-link-search=native={sdk}/usr/lib/swift");
    println!("cargo:rustc-link-search=native={}/../lib/swift/macosx", std::path::Path::new(&swiftc).parent().unwrap().display());
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
}

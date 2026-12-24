//! Leaves spare room in the macOS executable's Mach-O header so the binary can be code-signed
//! after linking. Apple's linker signs as it links; a cross-linker (zig, on Linux) leaves the
//! Intel slice unsigned and unpadded, and signing it then fails for lack of header space.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo::rustc-link-arg-bins=-Wl,-headerpad,0x1000");
    }
}

//! Two jobs.
//!
//! **The build number.** `MONEY_BUILD` is compiled into the binary (`env!("MONEY_BUILD")`,
//! read by `menu.rs` for About Money: "Version <version> (<build>)"). It is the `MONEY_BUILD`
//! environment variable when that is a number (`packaging/package-mac.sh` exports the one it
//! also writes to `Info.plist`, so the two agree), otherwise the number of commits
//! (`git rev-list --count HEAD`), otherwise `0` (no git, or not a checkout: said by nobody,
//! the build just carries 0).
//!
//! **Mach-O header room.** Leaves spare room in the macOS executable's Mach-O header so the
//! binary can be code-signed after linking. Apple's linker signs as it links; a cross-linker
//! (zig, on Linux) leaves the Intel slice unsigned and unpadded, and signing it then fails for
//! lack of header space.

use std::path::Path;
use std::process::{Command, Stdio};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=MONEY_BUILD");
    println!("cargo::rustc-env=MONEY_BUILD={}", build_number());
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo::rustc-link-arg-bins=-Wl,-headerpad,0x1000");
    }
}

/// A build number is digits and nothing else.
fn number(text: &str) -> Option<String> {
    let t = text.trim();
    (!t.is_empty() && t.len() <= 9 && t.bytes().all(|b| b.is_ascii_digit())).then(|| t.to_owned())
}

/// What git prints for `args`, when it runs and succeeds. Its complaints go nowhere.
fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn build_number() -> String {
    if let Some(n) = std::env::var("MONEY_BUILD").ok().as_deref().and_then(number) {
        return n;
    }
    // The count changes with every commit: `logs/HEAD` gains a line then (and on a checkout),
    // `HEAD` and `packed-refs` cover a checkout without reflogs. A path that doesn't exist
    // would make cargo rerun this every time, so only the ones that are there are named.
    if let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        for file in ["logs/HEAD", "HEAD", "packed-refs"] {
            let path = Path::new(&dir).join(file);
            if path.exists() {
                println!("cargo::rerun-if-changed={}", path.display());
            }
        }
    }
    git(&["rev-list", "--count", "HEAD"]).as_deref().and_then(number).unwrap_or_else(|| "0".to_owned())
}

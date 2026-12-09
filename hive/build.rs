//! The commit and day hive was built from, for `hive --version` and `/api/version`: what is
//! running is then never a guess. `HIVE_COMMIT` wins (a build without git); else git; else
//! "unknown".

use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    let s = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success() && !s.is_empty()).then_some(s)
}

fn main() {
    let commit = std::env::var("HIVE_COMMIT")
        .ok()
        .or_else(|| git(&["rev-parse", "--short", "HEAD"]))
        .unwrap_or_else(|| "unknown".into());
    let day = git(&["log", "-1", "--format=%cs"]).unwrap_or_else(|| "?".into());
    println!("cargo:rustc-env=HIVE_COMMIT={commit}");
    println!("cargo:rustc-env=HIVE_COMMIT_DAY={day}");
    println!("cargo:rerun-if-env-changed=HIVE_COMMIT");
    println!("cargo:rerun-if-changed=../.git/HEAD");
    println!("cargo:rerun-if-changed=../.git/refs/heads");
}

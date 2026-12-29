//! Development and verification commands. Only the two product binaries ship.
mod desktop;
mod notices;
mod package;
mod parity;
mod verify;

use anyhow::{bail, ensure, Result};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn sha(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut result = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(&mut result, "{byte:02x}").unwrap();
    }
    result
}
fn digest(path: &Path) -> Result<String> {
    Ok(sha(&fs::read(path)?))
}
fn cargo() -> Command {
    Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}
fn build(packages: &[&str], qa: bool) -> Result<PathBuf> {
    let mut cmd = cargo();
    cmd.args(["build", "--release", "--locked"]);
    for package in packages {
        cmd.args(["-p", package]);
    }
    if qa {
        cmd.args(["--features", "samewave-island/qa"]);
    }
    ensure!(cmd.status()?.success(), "Release build failed");
    release()
}
fn release() -> Result<PathBuf> {
    let metadata = cargo()
        .args(["metadata", "--locked", "--no-deps", "--format-version", "1"])
        .output()?;
    ensure!(metadata.status.success(), "Cargo workspace unavailable");
    let value: serde_json::Value = serde_json::from_slice(&metadata.stdout)?;
    Ok(Path::new(value["target_directory"].as_str().unwrap()).join("release"))
}
const PRODUCT: &[&str] = &["samewave-island", "samewave-business"];
fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    // A shared Cargo target may still contain a driver from a different checkout.
    // Never redirect a start, stop, package or replay there.
    let here = env::current_dir()?;
    let current = here.ancestors().find(|p| {
        p.join("xtask/Cargo.toml").is_file() && p.join("native-island/Cargo.toml").is_file()
    });
    ensure!(
        current.map(fs::canonicalize).transpose()?.as_ref() == Some(&root.canonicalize()?),
        "run cargo xtask in the checkout that built this driver"
    );
    env::set_current_dir(root)?;
    let args: Vec<_> = env::args().skip(1).collect();
    const USAGE:&str= "cargo xtask verify | package | start [flags] | stop | parity <baseline-qa.exe> <new-run-name> | parity-pair <before> <after> <new-run-name> | smoke [--input|--messages] | smoke-pair <product-dir> <mock-dir> [--input|--messages]";
    match args.first().map(String::as_str) {
        Some("package") if args.len() == 1 => package::publish(&build(PRODUCT, false)?)?,
        Some("start") => {
            let dir = build(PRODUCT, false)?;
            let pid = desktop::start(&dir, &args[1..])?;
            println!("Island launch requested (PID {pid})");
        }
        Some("stop") if args.len() == 1 => desktop::stop(&release()?)?,
        Some("verify") if args.len() == 1 => verify::run()?,
        Some("parity-pair") if args.len() == 4 => {
            let reference = fs::canonicalize(&args[1])?;
            let candidate = fs::canonicalize(&args[2])?;
            parity::run(&reference, &candidate, &args[3])?
        }
        Some("parity") if args.len() == 3 => {
            let reference = fs::canonicalize(&args[1])?;
            let exe = build(&["samewave-island"], true)?.join("samewave-island.exe");
            parity::run(&reference, &exe, &args[2])?
        }
        Some("smoke")
            if args.len() == 1
                || (args.len() == 2 && matches!(args[1].as_str(), "--input" | "--messages")) =>
        {
            build(&["samewave-mock"], false)?;
            let dir = build(PRODUCT, false)?;
            desktop::smoke(&dir, &dir, args.get(1).map(String::as_str))?
        }
        Some("smoke-pair")
            if args.len() == 3
                || (args.len() == 4 && matches!(args[3].as_str(), "--input" | "--messages")) =>
        {
            let pair = fs::canonicalize(&args[1])?;
            let mock = fs::canonicalize(&args[2])?;
            for bin in PRODUCT {
                let file = pair.join(format!("{bin}.exe"));
                println!("{bin} {}", digest(&file)?);
            }
            desktop::smoke(&pair, &mock, args.get(3).map(String::as_str))?;
        }
        _ => bail!(USAGE),
    }
    Ok(())
}

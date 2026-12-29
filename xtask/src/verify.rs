//! Validate the installed Windows dependency graph and the versioned QA inputs.
use crate::{cargo, digest};
use anyhow::{ensure, Context, Result};
use std::{fs, path::Path};

fn check_text(name: &Path, body: &str) -> Result<()> {
    for retired in [
        "npm run ",
        "npm ci",
        "npx ",
        "node scripts/",
        "scripts/qa-",
        "--studio",
        "--legacy",
        "src-tauri/",
        "workbench/src-",
        "node_modules/",
        "samewave-workbench.exe",
    ] {
        ensure!(
            !body.contains(retired),
            "retired route in {}: {retired}",
            name.display()
        );
    }
    for item in body.split("](").skip(1) {
        let target = item
            .split(')')
            .next()
            .unwrap()
            .split('#')
            .next()
            .unwrap()
            .trim_matches(['<', '>']);
        if target.is_empty() || target.starts_with("https://") || target.starts_with("http://") {
            continue;
        }
        let path = name.parent().unwrap().join(target.replace("%20", " "));
        ensure!(path.exists(), "broken link in {}: {target}", name.display());
    }
    Ok(())
}

fn guides(dir: &Path, index: &str) -> Result<usize> {
    let mut count = 0;
    for item in fs::read_dir(dir)? {
        let path = item?.path();
        let name = path.file_name().unwrap().to_string_lossy();
        if matches!(name.as_ref(), "prd" | "protype" | "retrospectives")
            || name.starts_with("Windows ")
        {
            continue;
        }
        if path.is_dir() {
            count += guides(&path, index)?;
        } else if path.extension().is_some_and(|s| s == "md") {
            let relative = path
                .strip_prefix("docs")?
                .to_string_lossy()
                .replace('\\', "/");
            ensure!(
                relative == "README.md" || index.contains(&format!("]({relative})")),
                "unindexed guide {relative}"
            );
            check_text(&path, &fs::read_to_string(&path)?)?;
            count += 1;
        }
    }
    Ok(count)
}
fn banned(package: &str) -> bool {
    matches!(
        package,
        "wry"
            | "tauri"
            | "tao"
            | "napi"
            | "nodejs"
            | "node-sys"
            | "webview2"
            | "react"
            | "vite"
            | "typescript"
    ) || package.starts_with("tauri-")
        || package.starts_with("webview2-")
}
pub fn run() -> Result<()> {
    for old in [
        "package.json",
        "package-lock.json",
        "src-tauri",
        "workbench",
        "vite.config.ts",
        "tsconfig.json",
        "scripts",
        "server",
        "index.html",
    ] {
        ensure!(!Path::new(old).exists(), "retired path present: {old}");
    }
    let mut inputs = std::collections::BTreeSet::new();
    for line in include_str!("../inputs.sha256").lines() {
        let (hash, name) = line.split_once("  ").context("input manifest")?;
        ensure!(
            digest(Path::new(name))? == hash,
            "immutable design or fixture drift: {name}"
        );
        ensure!(inputs.insert(name), "duplicate fixture: {name}");
    }
    for root in [
        "native-island/assets",
        "native-island/tests/timelines",
        "docs/protype",
    ] {
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let relative = format!("{root}/{}", entry.file_name().to_string_lossy());
            ensure!(
                inputs.contains(relative.as_str()),
                "unverified input: {relative}"
            );
        }
    }
    let inputs = inputs.len();
    ensure!(inputs >= 40, "missing fixture checks");
    let index = fs::read_to_string("docs/README.md")?;
    let documents = guides(Path::new("docs"), &index)?;
    for name in [
        "README.md",
        "GLOSSARY.md",
        "AGENTS.md",
        "CODING_STANDARDS.md",
        ".github/workflows/validate.yml",
    ] {
        check_text(Path::new(name), &fs::read_to_string(name)?)?;
    }
    let result = cargo()
        .args([
            "tree",
            "--locked",
            "--workspace",
            "--all-features",
            "--target",
            "x86_64-pc-windows-msvc",
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])
        .output()?;
    ensure!(
        result.status.success(),
        "cargo tree: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let graph = String::from_utf8(result.stdout)?;
    ensure!(
        graph.contains("gpui-kit v1.1.0") && graph.contains("gpui v0.3.0"),
        "unexpected GPU dependencies"
    );
    for name in graph.lines().filter_map(|l| l.split_whitespace().next()) {
        ensure!(!banned(name), "retired dependency: {name}");
    }
    println!(
        "Verified {inputs} immutable inputs, {} guides and the Windows dependency graph",
        documents + 5
    );
    Ok(())
}
#[test]
fn retired_routes_and_dangling_links_fail_verification() {
    for body in [
        "npm run check",
        "[Test](missing-document.md)",
        "--studio",
        "samewave-workbench.exe",
    ] {
        assert!(check_text(Path::new("README.md"), body).is_err());
    }
    for package in ["tauri", "webview2-com", "wry", "tauri-build", "napi"] {
        assert!(banned(package));
    }
    assert!(!banned("tokio"));
}

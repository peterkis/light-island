//! Notice selection follows the locked Windows graph, never the developer's
//! global registry inventory or a historical release manifest.
use crate::cargo;
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
};

fn text(path: &Path) -> Result<String> {
    Ok(fs::read_to_string(path)?
        .trim_start_matches('\u{feff}')
        .trim()
        .replace("\r\n", "\n"))
}
pub fn generate(out: &Path) -> Result<()> {
    let output = cargo()
        .args([
            "metadata",
            "--locked",
            "--filter-platform",
            "x86_64-pc-windows-msvc",
            "--format-version",
            "1",
        ])
        .output()?;
    ensure!(
        output.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let packages = metadata["packages"].as_array().unwrap();
    let nodes: HashMap<_, _> = metadata["resolve"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v["id"].as_str().unwrap(), v))
        .collect();
    let mut todo: Vec<_> = packages
        .iter()
        .filter(|p| crate::PRODUCT.contains(&p["name"].as_str().unwrap()))
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    ensure!(todo.len() == 2);
    let mut included = BTreeSet::new();
    while let Some(id) = todo.pop() {
        if !included.insert(id) {
            continue;
        }
        for dep in nodes[id]["deps"].as_array().unwrap() {
            if dep["dep_kinds"]
                .as_array()
                .unwrap()
                .iter()
                .any(|kind| kind["kind"] != "dev")
            {
                todo.push(dep["pkg"].as_str().unwrap());
            }
        }
    }
    let mut graph: Vec<_> = packages
        .iter()
        .filter(|p| {
            included.contains(p["id"].as_str().unwrap())
                && !crate::PRODUCT.contains(&p["name"].as_str().unwrap())
        })
        .collect();
    graph.sort_by_key(|v| v["id"].as_str().unwrap());
    let dir = |v: &Value| {
        PathBuf::from(v["manifest_path"].as_str().unwrap())
            .parent()
            .unwrap()
            .to_path_buf()
    };
    let package = |name: &str| {
        graph
            .iter()
            .find(|item| item["name"] == name)
            .map(|v| dir(v))
            .context("missing upstream package")
    };
    fs::create_dir_all(out)?;
    fs::copy(
        package("gpui-kit-assets")?.join("LICENSE-LUCIDE"),
        out.join("KIT-LUCIDE-LICENSE"),
    )?;
    let i18n = text(&package("rust-i18n")?.join("LICENSE"))?;
    let apache = text(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../vendor/gpui_renderer_d3d11/LICENSE-APACHE"),
    )?;
    let taffy = include_str!("../taffy.txt");
    let mut unique = Vec::<String>::new();
    let mut notices=String::from("Samewave Windows x64. Product and build dependencies. Numbers refer to the deduplicated texts below.\n");
    for info in graph {
        let name = info["name"].as_str().unwrap();
        let version = info["version"].as_str().unwrap();
        let license = info["license"].as_str().unwrap_or("see notice");
        let origin = if info["source"].is_null() {
            "local"
        } else {
            "upstream"
        };
        let mut files = BTreeSet::new();
        for file in fs::read_dir(dir(info))? {
            let path = file?.path();
            let file = path.file_name().unwrap().to_string_lossy().to_uppercase();
            if path.is_file()
                && ["LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT"]
                    .iter()
                    .any(|p| file.starts_with(p))
            {
                files.insert(path);
            }
        }
        let mut texts = files.iter().map(|p| text(p)).collect::<Result<Vec<_>>>()?;
        if texts.is_empty() || name == "gpui-kit-assets" {
            let fallback = match name {
                "taffy" => taffy,
                "seahash" => &taffy[taffy.find("Permission is hereby granted").unwrap()..],
                "rust-i18n-macro" | "rust-i18n-support" => &i18n,
                _ if license.contains("Apache-2.0") => &apache,
                _ => anyhow::bail!("review notice for {name} {version}"),
            };
            texts.push(fallback.into());
        }
        notices.push_str(&format!("\n{name} {version} ({origin}) {license}"));
        for body in texts {
            let i = if let Some(index) = unique.iter().position(|other| other == &body) {
                index + 1
            } else {
                unique.push(body);
                unique.len()
            };
            notices.push_str(&format!(" [{i}]"));
        }
        for author in info["authors"].as_array().unwrap() {
            let name = author.as_str().unwrap().split('<').next().unwrap().trim();
            if !name.is_empty() {
                notices.push_str(&format!("\n    {name}"));
            }
        }
        if let Some(repo) = info["repository"].as_str() {
            notices.push_str(&format!("\n    {repo}"));
        }
        notices.push('\n');
    }
    for (i, body) in unique.iter().enumerate() {
        notices.push_str(&format!("\n----- [{}] -----\n\n{}\n", i + 1, body));
    }
    fs::write(out.join("THIRD-PARTY-NOTICES.txt"), notices)?;
    Ok(())
}
#[test]
fn release_graph_keeps_upstream_and_adapted_renderer_notices() {
    let dir = std::env::temp_dir().join(format!(
        "samewave-notices-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    generate(&dir).unwrap();
    let content = fs::read_to_string(dir.join("THIRD-PARTY-NOTICES.txt")).unwrap();
    for package in [
        "gpui-kit 1.1.0",
        "gpui_renderer_d3d11 0.3.0 (local)",
        "gpui_renderer_d3d11 0.3.0 (upstream)",
    ] {
        assert!(content.contains(package), "missing {package}");
    }
    assert!(dir.join("KIT-LUCIDE-LICENSE").is_file());
    for file in ["KIT-LUCIDE-LICENSE", "THIRD-PARTY-NOTICES.txt"] {
        fs::remove_file(dir.join(file)).unwrap();
    }
    fs::remove_dir(dir).unwrap();
}

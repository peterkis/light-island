use crate::{digest, sha};
use anyhow::{ensure, Result};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

const ISLAND: &str = "samewave-island.exe";
const HOST: &str = "samewave-business.exe";

pub fn publish(build: &Path) -> Result<()> {
    let notices = build.join("samewave-notices");
    crate::notices::generate(&notices)?;
    let files = [
        (
            "THIRD-PARTY-NOTICES.txt",
            notices.join("THIRD-PARTY-NOTICES.txt"),
        ),
        ("KIT-LUCIDE-LICENSE", notices.join("KIT-LUCIDE-LICENSE")),
        (ISLAND, build.join(ISLAND)),
        (HOST, build.join(HOST)),
        ("README.md", "docs/PORTABLE.md".into()),
        ("LUCIDE-LICENSE", "native-island/LUCIDE-LICENSE".into()),
        (
            "LICENSE-APACHE",
            "vendor/gpui_renderer_d3d11/LICENSE-APACHE".into(),
        ),
        (
            "GPUI-RENDERER.md",
            "vendor/gpui_renderer_d3d11/README.md".into(),
        ),
    ];
    let mut manifest = String::new();
    for (name, path) in &files {
        manifest.push_str(&format!("{}  {name}\n", digest(path)?));
    }
    let label = format!("samewave-windows-x64-{}", &sha(manifest.as_bytes())[..12]);
    let root = Path::new("dist");
    fs::create_dir_all(root)?;
    let dir = root.join(&label);
    let archive = dir.with_extension("zip");
    if !dir.exists() {
        fs::create_dir(&dir)?;
        for (name, path) in &files {
            fs::copy(path, dir.join(name))?;
        }
        fs::write(dir.join("SHA256SUMS"), &manifest)?;
    }
    let names: Vec<_> = files
        .iter()
        .map(|(n, _)| *n)
        .chain(["SHA256SUMS"])
        .collect();
    ensure!(
        fs::read_dir(&dir)?.count() == names.len(),
        "unexpected package entries"
    );
    for (name, path) in &files {
        ensure!(
            digest(path)? == digest(&dir.join(name))?,
            "package changed: {name}"
        );
    }
    ensure!(
        fs::read_to_string(dir.join("SHA256SUMS"))? == manifest,
        "manifest changed"
    );
    if !archive.exists() {
        let mut zip = ZipWriter::new(File::create_new(&archive)?);
        for name in &names {
            zip.start_file(
                *name,
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
            )?;
            zip.write_all(&fs::read(dir.join(name))?)?;
        }
        zip.finish()?.sync_all()?;
    }
    let mut zip = ZipArchive::new(File::open(&archive)?)?;
    ensure!(zip.len() == names.len(), "unexpected ZIP entries");
    for name in names {
        let mut bytes = Vec::new();
        zip.by_name(name)?.read_to_end(&mut bytes)?;
        ensure!(bytes == fs::read(dir.join(name))?, "ZIP mismatch: {name}");
    }
    println!("{}  {}", digest(&archive)?, archive.display());
    Ok(())
}

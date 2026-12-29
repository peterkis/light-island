//! Replay identical synthetic inputs on two independently built QA executables.
use crate::{digest, sha};
use anyhow::{ensure, Context, Result};
use flate2::read::GzDecoder;
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs,
    io::{Cursor, Read},
    path::Path,
    process::Command,
};

const SCENES: &[&str] = &[
    "activity", "dock", "lab", "reduced", "reverse", "stack", "swipe", "timer",
];
const DRAGS: &[&str] = &[
    "activity", "drag", "light", "pair2", "reduced", "solo", "solo2",
];

fn pixels(data: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(Cursor::new(data)).read_info()?;
    let mut buffer = vec![0; decoder.output_buffer_size()];
    let info = decoder.next_frame(&mut buffer)?;
    ensure!(
        info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight,
        "expected RGBA8"
    );
    buffer.truncate(info.buffer_size());
    Ok((info.width, info.height, buffer))
}
fn delta(a: &[u8], b: &[u8]) -> Result<usize> {
    let (w, h, a) = pixels(a)?;
    let (x, y, b) = pixels(b)?;
    ensure!((w, h) == (x, y), "canvas size changed");
    Ok(a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0.iter())
        .filter(|(a, b)| a != b)
        .count())
}
fn read(file: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(file)?)?)
}
fn replay(
    exe: &Path,
    renderer: &str,
    effects: &str,
    timeline: &Path,
    out: &Path,
) -> Result<(Value, Vec<Value>)> {
    ensure!(!out.exists(), "output exists");
    let status = Command::new(exe)
        .arg("--render-parity")
        .arg(timeline)
        .arg(out)
        .env("SAMEWAVE_PARITY_RENDERER", renderer)
        .env("SAMEWAVE_PARITY_EFFECTS", effects)
        .status()?;
    ensure!(status.success(), "{} failed: {status}", exe.display());
    let backend = read(&out.join("renderer.json"))?;
    ensure!(
        backend["renderer"] == renderer && backend["effects"] == effects,
        "wrong backend"
    );
    Ok((
        backend,
        serde_json::from_slice(&fs::read(out.join("geometry.json"))?)?,
    ))
}
pub fn run(reference: &Path, candidate: &Path, label: &str) -> Result<()> {
    ensure!(
        !label.is_empty()
            && label
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-'),
        "unsafe run name"
    );
    ensure!(
        reference != fs::canonicalize(candidate)?,
        "use an independent reference binary"
    );
    let dir = Path::new("evidence").join(label);
    fs::create_dir(&dir)?;
    let mut runs = vec![];
    let mut frames = 0;
    let mut differences = 0;
    let old = digest(reference)?;
    let new = digest(candidate)?;
    for backend in ["cpu", "gpu"] {
        let tracks = SCENES
            .iter()
            .flat_map(|s| [(s.to_string(), "classic"), (s.to_string(), "standard")]);
        for (name, effect) in tracks.chain(DRAGS.iter().map(|s| {
            (
                format!("tether-{s}"),
                if *s == "light" { "liquid" } else { "standard" },
            )
        })) {
            let root = dir.join("temp").join(format!("{backend}-{effect}-{name}"));
            fs::create_dir_all(&root)?;
            let path = root.join("timeline.json");
            let mut input = Vec::new();
            GzDecoder::new(fs::File::open(format!(
                "native-island/tests/timelines/{name}.json.gz"
            ))?)
            .read_to_end(&mut input)?;
            fs::write(&path, &input)?;
            let data: Value = serde_json::from_slice(&input)?;
            let timeline = data["frames"].as_array().context("missing frames")?;
            let a = root.join("before");
            let b = root.join("after");
            let (prev, ga) = replay(reference, backend, effect, &path, &a)?;
            let (next, gb) = replay(candidate, backend, effect, &path, &b)?;
            ensure!(
                prev == next && ga.len() == timeline.len() && gb.len() == ga.len(),
                "submission path or frame count changed"
            );
            let mut seen = HashSet::new();
            let mut changed = vec![];
            let mut hashes = String::new();
            let mut candidate_hashes = String::new();
            let mut bytes_matched = 0;
            for (i, f) in timeline.iter().enumerate() {
                let id = f["id"].as_str().context("missing id")?;
                ensure!(
                    seen.insert(id) && ga[i]["id"] == id && gb[i]["id"] == id,
                    "invalid frame order"
                );
                let frame = format!("{id}.png");
                let x = fs::read(a.join(&frame))?;
                let y = fs::read(b.join(&frame))?;
                let n = if x == y { 0 } else { delta(&x, &y)? };
                let hash = sha(&x);
                hashes.push_str(&hash);
                if x == y {
                    bytes_matched += 1;
                    candidate_hashes.push_str(&hash);
                } else {
                    candidate_hashes.push_str(&sha(&y));
                }
                if n > 0 || ga[i] != gb[i] {
                    changed.push(json!({"id":id,"pixels":n,"geometry":ga[i]!=gb[i]}));
                }
            }
            frames += timeline.len();
            differences += changed.len();
            runs.push(json!({"name":name,"timeline":sha(&input),"backend":prev,"frames":timeline.len(),
                "geometryBefore":digest(&a.join("geometry.json"))?,"geometryAfter":digest(&b.join("geometry.json"))?,
                "referenceImages":sha(hashes.as_bytes()),"candidateImages":sha(candidate_hashes.as_bytes()),"identicalPngs":bytes_matched,"differences":changed}));
            let result = json!({"before":old,"after":new,"frames":frames,"differentFrames":differences,"runs":runs});
            fs::write(
                dir.join("results.json"),
                serde_json::to_vec_pretty(&result)?,
            )?;
            println!("{backend} {effect} {name}: {frames} frames, {differences} differences");
        }
    }
    ensure!(
        frames == 13112 && differences == 0 && runs.len() == 46,
        "parity regression or incomplete coverage"
    );
    ensure!(
        digest(reference)? == old && digest(candidate)? == new,
        "build changed during comparison"
    );
    Ok(())
}
#[test]
fn transparent_differences_count_and_dimensions_must_match() {
    fn encode(w: u32, v: &[u8]) -> Vec<u8> {
        let mut bytes = vec![];
        let mut encoder = png::Encoder::new(&mut bytes, w, 2 / w);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().unwrap().write_image_data(v).unwrap();
        bytes
    }
    let before = encode(2, &[0; 8]);
    assert_eq!(
        delta(&before, &encode(2, &[1, 2, 3, 0, 0, 0, 0, 0])).unwrap(),
        1
    );
    assert!(delta(&before, &encode(1, &[0; 8])).is_err());
}

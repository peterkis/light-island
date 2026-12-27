mod candidate;
mod control;
mod draw {
    pub fn quantize_channel(value: f64) -> u8 {
        let norm = (value / 255.) as f32;
        (f32::from_bits(norm.to_bits() & !511) * 255.).round() as u8
    }
}
use std::{env, fs, hint::black_box, path::Path, time::Instant};
use tiny_skia::Pixmap;
struct Case {
    id: String,
    src: Pixmap,
    sigma: f64,
    center: (f64, f64),
    alpha: f64,
}
fn run(q: &Case, original: bool, buf: &mut Pixmap) {
    buf.data_mut().copy_from_slice(q.src.data());
    if original {
        if !control::blur_and_fade(buf, q.sigma, q.center, q.alpha) {
            control::gaussian(buf, q.sigma)
        }
    } else if !candidate::blur_and_fade(buf, q.sigma, q.center, q.alpha) {
        candidate::gaussian(buf, q.sigma)
    }
    black_box(buf.data());
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ar: Vec<_> = env::args().collect();
    let dir = Path::new(&ar[1]).join("dump26");
    let mut frames = vec![];
    for tr in ["timer", "stack", "lab", "activity", "swipe", "dock"] {
        let mut files: Vec<_> = fs::read_dir(dir.join(tr))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        files.sort();
        for p in files {
            let g: serde_json::Value = serde_json::from_slice(&fs::read(&p)?)?;
            let f = |k: &str| g[k].as_f64().unwrap();
            let w = g["w"].as_u64().unwrap() as u32;
            let h = g["h"].as_u64().unwrap() as u32;
            let src = Pixmap::from_vec(
                fs::read(p.with_extension("raw"))?,
                tiny_skia::IntSize::from_wh(w, h).unwrap(),
            )
            .unwrap();
            let q = Case {
                id: format!("{}/{}", tr, g["id"].as_str().unwrap()),
                src,
                sigma: f("sigma"),
                center: (f("cx"), f("cy")),
                alpha: f("alpha"),
            };
            let mut a = q.src.clone();
            let mut b = q.src.clone();
            run(&q, true, &mut a);
            run(&q, false, &mut b);
            if a.data() != b.data() {
                let i = a
                    .data()
                    .iter()
                    .zip(b.data())
                    .position(|(x, y)| x != y)
                    .unwrap();
                panic!(
                    "mismatch: {} byte {} {} {}",
                    q.id,
                    i,
                    a.data()[i],
                    b.data()[i]
                )
            }
            frames.push(q);
        }
    }
    let mut data = vec![];
    let loops = ar[2].parse::<u32>()?;
    for (name, min, max) in [
        ("small", 0.25, 2. / 3.),
        ("medium", 2. / 3., 4.),
        ("wide", 4., 100.),
    ] {
        let group: Vec<_> = frames
            .iter()
            .filter(|t| t.sigma > min && t.sigma <= max)
            .collect();
        let mut bufs: Vec<_> = group.iter().map(|q| q.src.clone()).collect();
        let mut times = vec![];
        for original in [true, false, false, true, false, true, true, false] {
            let start = Instant::now();
            for _ in 0..loops {
                for (i, q) in group.iter().enumerate() {
                    run(q, original, &mut bufs[i])
                }
            }
            let us = start.elapsed().as_secs_f64() * 1e6 / (loops as f64 * group.len() as f64);
            times.push(serde_json::json!({"original":original,"us":us}));
        }
        println!("{}: {} frames", name, group.len());
        data.push(serde_json::json!({"name":name,"frames":group.len(),"samples":times}));
    }
    let result = serde_json::json!({"total":frames.len(),"pixels":frames.iter().map(|q|q.src.width()as u64*q.src.height()as u64).sum::<u64>(),"loops":loops,"groups":data});
    fs::write(&ar[3], serde_json::to_vec_pretty(&result)?)?;
    Ok(())
}

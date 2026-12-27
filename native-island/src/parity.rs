//! Offline only, built with --features qa. Inputs are events and synthetic
//! presentation data, never reference images or recorded path geometry.
use crate::{
    draw::Ink,
    motion::Layout,
    scene::Scene,
    state::{Action, State},
    window::{Appearance, Env, Event},
};
use serde_json::{json, Value};
use std::{fs, path::Path};

/// The desktop consumes premultiplied bytes. Convert those losslessly to
/// straight RGBA for the reference capture's PNG representation. The order
/// of normalization, reciprocal and final rounding matters at half steps.
fn straight([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    if a == 0 || a == 255 {
        return [r, g, b, a];
    }
    let scale = 1_f32 / 255.;
    let inv = 1. / (f32::from(a) * scale);
    let channel = |v: u8| (f32::from(v) * scale * inv * 255.).round_ties_even() as u8;
    [channel(r), channel(g), channel(b), a]
}

fn export(
    bitmap: tiny_skia::Pixmap,
    height: u32,
    file: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let width = bitmap.width();
    let mut rgba = bitmap.take();
    for p in rgba.as_chunks_mut::<4>().0 {
        *p = straight(*p);
    }
    rgba.resize((width * height * 4) as usize, 0);
    let mut encoder = png::Encoder::new(
        std::io::BufWriter::new(fs::File::create(file)?),
        width,
        height,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&rgba)?;
    writer.finish()?;
    Ok(())
}

pub fn render(timeline: &Path, output: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let data: Value = serde_json::from_slice(&fs::read(timeline)?)?;
    let width = data["width"].as_f64().ok_or("width")?;
    let height = data["height"].as_f64().ok_or("height")?;
    let scale = data["scale"].as_f64().unwrap_or(1.);
    if !(0.5..=4.).contains(&scale)
        || !(1.0..=4096.).contains(&(width * scale))
        || !(1.0..=4096.).contains(&(height * scale))
    {
        return Err("invalid render dimensions".into());
    }
    // GPU requests are strict here. A failed device must never be
    // reported as hardware evidence using the software retry path.
    let mut gpu = match std::env::var("SAMEWAVE_PARITY_RENDERER").as_deref() {
        Ok("gpu") => Some(crate::gpu::Offscreen::new((
            (width * scale).round() as u32,
            (height * scale).round() as u32,
        ))?),
        Ok("cpu") | Err(std::env::VarError::NotPresent) => None,
        _ => return Err("Invalid parity renderer".into()),
    };
    let effects = match std::env::var("SAMEWAVE_PARITY_EFFECTS") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => "standard".to_owned(),
        Err(error) => return Err(error.into()),
    };
    let appearance = Appearance::parse(&effects)?;
    let mut scene = Scene::default();
    let shadows = data["interactions"] == true && data["shadows"] == true;
    let mut companion = None;
    let mut companion_frames = 0usize;
    let mut geometry = vec![];
    fs::create_dir_all(output)?;
    for input in data["frames"].as_array().ok_or("frames")? {
        let id = input["id"].as_str().ok_or("frame id")?;
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err("invalid frame id".into());
        }
        let now = input["now"].as_f64().ok_or("frame time")?;
        let env = Env {
            liquid: appearance == Appearance::Liquid,
            fusion: appearance != Appearance::Classic,
            gpu: gpu.is_some(),
            now,
            available: width,
            available_height: height,
            width: (width * scale).round() as u32,
            height: (height * scale).round() as u32,
            scale,
            dark: input["rim"] == true,
            ..Default::default()
        };
        let layout = Layout {
            available: width,
            height,
            canvas_width: width,
            key: input["key"].as_u64().ok_or("key")?,
            surface: serde_json::from_value(input["surface"].clone())?,
            text_scale: input["textScale"].as_f64().unwrap_or(1.),
            floating: input["floating"] == true,
            reduced: input["reduced"] == true,
            peek: input["peek"] == true,
            pressed: input["pressed"] == true,
            satellite: input["satellite"] == true,
            shift: input["shift"].as_f64().unwrap_or_default(),
            dragging: input["dragging"] == true,
            drag_velocity: input["velocity"].as_f64().unwrap_or_default(),
            dismissing: input["dismissing"] == true,
            ..Default::default()
        };
        let mut state = State::fixture(input);
        if let Some(p) = input["pointer"].as_array() {
            let x = p.get(1).and_then(Value::as_f64).unwrap_or(0.);
            let y = p.get(2).and_then(Value::as_f64).unwrap_or(0.);
            let event = match p.first().and_then(Value::as_str) {
                Some("down") => Event::Down(x, y),
                Some("move") => Event::Move(x, y),
                Some("up") => Event::Up(x, y),
                Some("cancel") => Event::Cancel,
                Some("home") => Event::ReturnUnit,
                _ => return Err("Unknown pointer event".into()),
            };
            if !scene.tether.event(&mut state, event, &env) {
                return Err(format!("Missed a pointer action in {id}").into());
            }
        }
        let ink = Ink {
            keyboard: true,
            now,
            pressed: (input["button"] == "start").then_some(Action::Personal("start")),
            ..Default::default()
        };
        let render = scene.paint(&state, &env, layout, ink);
        let mut bitmap = if let Some(g) = gpu.as_mut() {
            g.read(&render)?
        } else {
            render.pixmap.ok_or("failed to draw frame")?
        };
        let origin = render.companion.as_ref().map(|p| p.origin);
        if let Some(target) = render.companion {
            let layer = target
                .frame
                .pixmap
                .as_ref()
                .ok_or("Missing floating layer")?;
            let size = (layer.width(), layer.height());
            let layer = if gpu.is_some() {
                let (_, device) = if let Some(pair) = companion.as_mut().filter(|(s, _)| *s == size)
                {
                    pair
                } else {
                    companion.insert((size, crate::gpu::Offscreen::new(size)?))
                };
                device.read(&target.frame)?
            } else {
                target.frame.pixmap.ok_or("Missing floating pixels")?
            };
            let mut merged =
                tiny_skia::Pixmap::new(env.width, env.height).ok_or("Invalid viewport")?;
            let mut put = |p: (i32, i32), src: &tiny_skia::Pixmap| {
                merged.draw_pixmap(
                    p.0,
                    p.1,
                    src.as_ref(),
                    &Default::default(),
                    tiny_skia::Transform::identity(),
                    None,
                );
            };
            put((0, 0), &bitmap);
            put(target.origin, &layer);
            bitmap = merged;
            companion_frames += 1;
        }
        if shadows {
            bitmap = composite_shadows(bitmap, &env, render.shadow, render.pill_shadow)?;
        }
        // Reconstruct the same transparent tail as the retained native DIB.
        // Always export and compare the full viewport, including empty rows.
        let file = output.join(format!("{id}.png"));
        if bitmap.width() != env.width || bitmap.height() > env.height {
            return Err("Unexpected render dimensions".into());
        }
        export(bitmap, env.height, &file)?;
        let f = &scene.frame;
        geometry.push(json!({"id":id,"width":f.shape.width,"height":f.shape.height,"origin":f.origin(width),"frame":f}));
        if data["interactions"] == true {
            let latest = geometry.last_mut().ok_or("Missing frame")?;
            latest["unit"] = json!(scene.tether.status());
            latest["outboard"] = json!(origin);
            latest["contours"] = json!(render.polygons);
        }
    }
    fs::write(output.join("geometry.json"), serde_json::to_vec(&geometry)?)?;
    let mut backend = if let Some(g) = gpu {
        json!({"renderer":"gpu","engine":"gpui_renderer_d3d11","gpuiFrames":g.gpui_frames(),"adapter":g.adapter()?,"frames":g.frames,"panels":g.panels,"filters":g.filters})
    } else {
        json!({"renderer":"cpu","frames":geometry.len()})
    };
    backend["effects"] = effects.into();
    backend["companionFrames"] = companion_frames.into();
    backend["shadows"] = shadows.into();
    fs::write(
        output.join("renderer.json"),
        serde_json::to_vec_pretty(&backend)?,
    )?;
    Ok(())
}

/// Only explicit gesture recordings request the separate shadow surfaces.
/// Pixel comparisons with the original transparent client omit them.
fn composite_shadows(
    ink: tiny_skia::Pixmap,
    env: &Env,
    main: Option<crate::window::Shadow>,
    pill: Option<crate::window::Shadow>,
) -> Result<tiny_skia::Pixmap, Box<dyn std::error::Error>> {
    use crate::window::{pill_plan, shadow_raster};
    use tiny_skia::{Pixmap, Transform};
    if main.is_none() && pill.is_none() {
        return Ok(ink);
    }
    let scale = env.scale;
    let mut out = Pixmap::new(env.width, env.height).ok_or("Invalid shadow viewport")?;
    let margin = (48. * scale).ceil() as i32;
    for ((x, y), (width, height), s) in [
        pill.map(|s| pill_plan(scale, s)),
        main.map(|s| {
            (
                ((s.shift * scale).round() as i32, 0),
                (env.width as i32, env.height as i32),
                s,
            )
        }),
    ]
    .into_iter()
    .flatten()
    {
        let (w, h) = ((width + 2 * margin) as u32, (height + margin) as u32);
        let mut shadow = Pixmap::new(w, h).ok_or("Invalid shadow dimensions")?;
        let spec = shadow_raster::ShadowSpec {
            canvas_width: w as usize,
            canvas_height: h as usize,
            scale,
            width: s.width,
            height: s.height,
            radius: s.radius,
            top: s.top,
            alpha: s.alpha,
        };
        let mut alpha = vec![0; w as usize * h as usize];
        shadow_raster::render(&mut alpha, &spec)?;
        for (rgba, a) in shadow
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(alpha)
        {
            rgba[3] = (a >> 24) as u8;
        }
        out.draw_pixmap(
            x - margin,
            y,
            shadow.as_ref(),
            &Default::default(),
            Transform::identity(),
            None,
        );
    }
    out.draw_pixmap(
        0,
        0,
        ink.as_ref(),
        &Default::default(),
        Transform::identity(),
        None,
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::straight;
    #[test]
    fn exported_pixels_recover_every_valid_premultiplied_byte() {
        for alpha in 0..=255_u8 {
            for x in 0..=alpha {
                let pixel = [x, alpha - x, alpha, alpha];
                let rgba = straight(pixel);
                assert_eq!(rgba[3], alpha);
                for channel in 0..3 {
                    let recovered = (u16::from(rgba[channel]) * u16::from(alpha) + 127) / 255;
                    assert_eq!(recovered, u16::from(pixel[channel]));
                }
            }
        }
        assert_eq!(straight([5, 7, 11, 30]), [42, 59, 93, 30]);
        assert_eq!(straight([3, 7, 0, 10]), [77, 179, 0, 10]);
    }
}

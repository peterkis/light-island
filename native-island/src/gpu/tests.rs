use super::*;
use std::rc::Rc;
use tiny_skia::{Color, Mask, Pixmap};

fn sample(sigma: f64, alpha: f64, y: f32, m: bool, h: u32) -> Frame {
    let mut base = Pixmap::new(151, h).unwrap();
    base.fill(Color::from_rgba8(12, 59, 74, 241));
    let mut image = Pixmap::new(107, 61).unwrap();
    for (n, p) in image
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let a = (n * 13 + 9) % 256;
        p.copy_from_slice(&[(a / 2) as u8, (a * n % (a + 1)) as u8, a as u8, a as u8]);
    }
    let mut mask = Mask::new(base.width(), base.height()).unwrap();
    for (i, b) in mask.data_mut().iter_mut().enumerate() {
        *b = (i * 17) as u8;
    }
    Frame {
        pixmap: Some(base),
        panel: Some(Panel {
            image,
            mask: m.then(|| Rc::new(mask)),
            left: 9,
            top: y,
            center: (53.7, 27.2),
            sigma,
            alpha,
        }),
        opacity: Some(217),
        ..Default::default()
    }
}

#[test]
fn failing_over_consumes_the_unfiltered_layer_exactly_once() {
    let mut frame = sample(6.7, 0.53, 3.7, true, 75);
    let initial = frame.pixmap.as_ref().unwrap().clone();
    frame.finish_cpu();
    assert!(frame.panel.is_none() && frame.opacity.is_none());
    let result = frame.pixmap.as_ref().unwrap().clone();
    assert_ne!(result.data(), initial.data());
    frame.finish_cpu();
    assert_eq!(result.data(), frame.pixmap.as_ref().unwrap().data());
}

#[test]
#[ignore = "Requires a real D3D11 adapter. Run separately on the Windows test host."]
fn gpui_body_and_ink_share_opacity_and_discard_the_previous_surface() {
    let mut gpu = Offscreen::new((123, 86)).unwrap();
    for (epoch, h, alpha) in [
        (0, 74, None),
        (0, 20, Some(129)),
        (1, 33, Some(3)),
        (1, 43, Some(0)),
        (2, 12, None),
    ] {
        for liquid in [false, true] {
            let mut image = Pixmap::new(123, h).unwrap();
            let shell = (0..h)
                .map(|y| {
                    let left = if y < 4 { 13 - y as u16 } else { 10 };
                    [left, 103]
                })
                .collect::<Vec<_>>();
            // A partially transparent edge, an opaque span and two
            // overlapping colors. The GPUI pass must supply the black body.
            for row in image.data_mut().as_chunks_mut::<{ 123 * 4 }>().0 {
                row[4 * 9 + 3] = 96;
                row[4 * 51..4 * 52].copy_from_slice(&[41, 116, 119, 149]);
            }
            let mut frame = Frame {
                pixmap: Some(image),
                shell,
                opacity: alpha,
                epoch,
                light: liquid.then(|| crate::lighting::Light::new(h, false)),
                ..Default::default()
            };
            let rendered = gpu.read(&frame).unwrap();
            frame.finish_cpu();
            let expected = frame.pixmap.unwrap();
            let len = expected.data().len();
            assert_eq!(
                rendered.data()[..len]
                    .iter()
                    .zip(expected.data())
                    .position(|(a, b)| a != b),
                None,
                "epoch={epoch} alpha={alpha:?} liquid={liquid}"
            );
            assert!(rendered.data()[len..].iter().all(|b| *b == 0));
        }
    }
    assert!(gpu.gpui_frames() >= 8);
}

#[test]
#[ignore = "Requires a real D3D11 adapter. Run separately on the Windows test host."]
fn hardware_readback_matches_software_on_independent_layers() {
    let mut hardware = Offscreen::new((151, 85)).unwrap();
    println!("GPU: {}", hardware.adapter().unwrap());
    let mut failures = 0;
    for sigma in [
        0., 0.24, 0.25, 0.34, 0.665, 0.67, 2.75, 4., 4.01, 8.9, 11.4, 24., 48.,
    ] {
        for (alpha, top, mask, h) in [
            (1., 0., false, 85),
            (0.863, -8.7, true, 75),
            (0.5, 7.4, true, 53),
            (0.3125, 3.5, false, 75),
        ] {
            let mut frame = sample(sigma, alpha, top, mask, h);
            let gpu = hardware.read(&frame).unwrap();
            frame.finish_cpu();
            let cpu = frame.pixmap.unwrap();
            if let Some((at, (g, c))) = gpu
                .data()
                .iter()
                .zip(cpu.data())
                .enumerate()
                .find(|(_, (g, c))| g != c)
            {
                failures += 1;
                println!("sigma={sigma} alpha={alpha} top={top} at byte {at}: GPU {g} CPU {c}");
            }
            assert!(gpu.data()[cpu.data().len()..].iter().all(|&b| b == 0));
        }
    }
    assert_eq!(
        (hardware.frames, hardware.panels, hardware.filters),
        (52, 52, 44)
    );
    assert_eq!(failures, 0);
}

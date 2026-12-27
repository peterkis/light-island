use super::*;
use crate::state::can_view;

const INK: Color = 0x2e4440ff;
const TEXT: Color = 0x74877bff;
const LINE: Color = 0xe5ece7ff;

/// Standalone read-only source view. Scrolling moves the source card's
/// contents, never the HWND or the personal island's own scroll position.
pub fn source(c: &mut Canvas, s: &State, width: f64, height: f64) -> f64 {
    c.rect(rect(0., 0., width, height), 0., 0xf4f7f7ff);
    let w = (width - 48.).clamp(1., 680.);
    let viewport = rect((width - w) / 2., 24., w, (height * 0.9).min(height - 48.));
    c.rect(viewport, 16., WHITE);
    c.save();
    c.clip(viewport);
    let top = viewport.y - c.ink.scroll;
    let x = viewport.x + 28.;
    let w = w - 56.;
    let y = top + 28.;
    let caption = Text::new(12., 16., 400, 0x718d7cff, 1.);
    c.icon(
        "arrow-up-right",
        rect(x, y + 7., 18., 18.),
        2.,
        caption.color,
    );
    caption.put(
        c,
        "模拟来源边界 · 非真实 HIS / LIS",
        rect(x + 24., y, w - 92., 32.),
        Left,
    );
    let button = rect(x + w - 58., y, 58., 32.);
    control(c, button, Action::CloseSource, true, 6., 0, |c| {
        let style = Text {
            color: 0x35604aff,
            ..caption
        };
        c.icon(
            "arrow-left",
            rect(button.x + 6., y + 8., 16., 16.),
            2.,
            style.color,
        );
        style.put(c, "返回", rect(button.x + 28., y, 30., 32.), Left);
    });
    c.rect(rect(x, y + 50., w, 1.), 0., LINE);
    let heading = Text::new(24., 32., 550, INK, 1.);
    let body = Text::new(14., 25.2, 400, TEXT, 1.);
    let mut y = y + 76.;
    if let Some(a) = s
        .source
        .as_ref()
        .filter(|a| s.connection == "online" && can_view(a, &s.settings))
    {
        Text::new(9., 12., 650, 0x6a8982ff, 1.).at(c, "SOURCE OBJECT / READ ONLY", x, y, w);
        y = heading.paragraph(c, string(&a["title"]), x, y + 26., w);
        y = body.paragraph(c, string(&a["patient"]), x, y + 14., w) + 25.;
        let start = y;
        y += 10.;
        let identity = &a["identity"];
        let version = format!("v{}", a["version"]);
        for (label, value) in [
            ("来源", string(&identity["source"])),
            ("院区", string(&identity["campus"])),
            ("原始就诊", string(&identity["encounter"])),
            ("来源对象", string(&identity["object"])),
            ("来源版本", &version),
            ("来源状态", string(&a["sourceState"])),
        ] {
            Text {
                color: 0x8ba08fff,
                ..caption
            }
            .at(c, label, x + 16., y + 10., 100.);
            y = Text {
                color: INK,
                ..caption
            }
            .paragraph(c, value, x + 134., y + 10., w - 150.)
                + 10.;
        }
        y += 10.;
        c.stroke(rect(x, start, w, y - start), 10., 1., LINE);
        y = body.paragraph(c, string(&a["body"]), x, y + 25., w);
        if let Some(report) = &s.source_report {
            let left = x + 16.;
            let inner = w - 32.;
            let metadata = format!(
                "{}　{}　{}",
                string(&report["maskedName"]),
                string(&report["specimen"]),
                string(&report["reportedAt"])
            );
            let title = Text::new(24., 32., 600, WHITE, 1.);
            let heading = title.lines(c, string(&report["title"]), inner);
            let meta = body.lines(c, &metadata, inner);
            let h = 32.
                + title.line * heading.len() as f64
                + body.line * meta.len() as f64
                + lab::rows_height(report, 1.);
            c.rect(rect(x, y, w, h), 16., BLACK);
            y += 16.;
            for (style, lines) in [(title, heading), (body, meta)] {
                for line in lines {
                    style.at(c, line, left, y, inner);
                    y += style.line;
                }
            }
            let area = rect(left, y, inner, viewport.h);
            y = lab::rows(c, report, area, 1., None, viewport) + 16.;
        }
        y += 25.;
        let guard="这里仅验证“跳转到正确对象”的原型链路。未连接真实医疗系统，未完成临床接收、复核、处置或任务转移。";
        let style = Text::new(12., 21.6, 400, TEXT, 1.);
        let lines = style.lines(c, guard, w - 68.);
        let h = 36. + style.line * lines.len() as f64;
        c.rect(rect(x, y, w, h), 10., 0xedf4edff);
        c.icon(
            "shield-check",
            rect(x + 18., y + 18., 20., 20.),
            2.,
            0x628366ff,
        );
        for (i, line) in lines.iter().enumerate() {
            style.at(c, line, x + 50., y + 18. + i as f64 * style.line, w - 68.);
        }
        y += h;
    } else {
        heading.at(c, "来源详情未显示", x, y, w);
        let error = if s.source_error.is_empty() {
            "正在核对对象、版本与演示权限…"
        } else {
            s.source_error
        };
        y = body.paragraph(c, error, x, y + 46., w);
        y = caption.paragraph(c, "来源对象或权限变化后，请返回重新打开。", x, y, w);
    }
    c.restore();
    scrollbar(c, viewport, y - top + 28., 0xb7c6beff);
    c.feedback.scroll_max
}

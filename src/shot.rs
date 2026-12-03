use std::time::{Duration, SystemTime};

use crate::editor::{Editor, Tool};
use crate::gdip::{
    rgb, Bitmap, Graphics, PointF, RectI, COMPOSITING_MODE_SOURCE_OVER, PIXEL_FORMAT_32BPP_ARGB,
};
use crate::history::{self, Clip};
use crate::overlay::Overlay;
use crate::toast;
use crate::ui;

pub fn backdrop(w: i32, h: i32, path: Option<&str>) -> Option<Bitmap> {
    let b = Bitmap::new_pargb(w, h)?;
    if let Some(g) = Graphics::from_bitmap(&b) {
        match path {
            None => g.clear(rgb(200, 205, 215)),
            Some(p) => {
                if let Some(src) = Bitmap::from_file(p) {
                    g.draw_image_rect(&src, 0, 0, w, h);
                }
            }
        }
    }
    Some(b)
}

pub fn run(out_path: &str, backdrop_path: Option<&str>, drawer: bool, markup: bool) {
    let (w, h) = match backdrop_path {
        None => (900, 600),
        Some(p) => match Bitmap::from_file(p) {
            Some(im) => (im.width(), im.height()),
            None => (900, 600),
        },
    };
    let all = RectI::new(0, 0, w, h);

    if markup {
        let part = RectI::new(w * 6 / 100, h * 24 / 100, w * 60 / 100, h * 26 / 100);
        if let Some(full) = backdrop(w, h, backdrop_path) {
            if let Some(crop) = full.clone_area(part, PIXEL_FORMAT_32BPP_ARGB) {
                let mut ed = Editor::new(&crop, false);
                let pw = part.w as f32;
                let ph = part.h as f32;
                ed.add_mark(
                    Tool::Box,
                    &[
                        PointF { x: pw * 0.07, y: ph * 0.36 },
                        PointF { x: pw * 0.52, y: ph * 0.56 },
                    ],
                );
                ed.add_mark(
                    Tool::Arrow,
                    &[
                        PointF { x: pw * 0.86, y: ph * 0.9 },
                        PointF { x: pw * 0.56, y: ph * 0.52 },
                    ],
                );
                if let Some(out_b) = Bitmap::new_argb(ed.width(), ed.height()) {
                    if let Some(g) = Graphics::from_bitmap(&out_b) {
                        ed.draw(&g);
                    }
                    out_b.save_png(out_path);
                }
            }
        }
        return;
    }

    let Some(shot_bmp) = backdrop(w, h, backdrop_path) else {
        return;
    };
    let mut o = Overlay::new(shot_bmp, all, all, all, false);
    o.sel = RectI::new(w * 18 / 100, h * 22 / 100, w * 56 / 100, h * 34 / 100);

    if drawer {
        history::clear();
        if let Some(full) = backdrop(w, h, backdrop_path) {
            let now = SystemTime::now();
            let mut demo: Vec<Clip> = vec![
                Clip::from_text("Meeting moved to 15:30, same room".to_string()),
                Clip::from_image(
                    full.clone_area(RectI::new(0, 0, w, h / 3), PIXEL_FORMAT_32BPP_ARGB)
                        .expect("demo img 1"),
                ),
                Clip::from_text("https://github.com/nihat3371/snip".to_string()),
                Clip::from_text("def greet(name, n=3):\n    return f\"Hello {name}! \" * n".to_string()),
                Clip::from_image(
                    full.clone_area(o.sel, PIXEL_FORMAT_32BPP_ARGB)
                        .expect("demo img 2"),
                ),
            ];
            let mins = [0u64, 2, 9, 25, 70];
            for (i, c) in demo.iter_mut().enumerate() {
                c.at = now - Duration::from_secs(mins[i] * 60);
            }
            while let Some(c) = demo.pop() {
                history::add(c);
            }
        }
        o.sel = RectI::EMPTY;
        o.anim = 1.0;
    }

    if let Some(out_b) = Bitmap::new_argb(w, h) {
        if let Some(g) = Graphics::from_bitmap(&out_b) {
            o.draw(&g, all);
            if drawer {
                out_b.save_png(out_path);
                return;
            }
            if let Some(full) = backdrop(w, h, backdrop_path) {
                if let Some(crop) = full.clone_area(o.sel, PIXEL_FORMAT_32BPP_ARGB) {
                    let sub = format!("{} × {}", crop.width(), crop.height());
                    let hint = ui::t("Click to mark up", "Tıkla, işaretle");
                    if let Some(t) = toast::render(Some(&crop), &sub, Some(hint)) {
                        g.set_compositing(COMPOSITING_MODE_SOURCE_OVER);
                        g.draw_image_rect(
                            &t,
                            (w - t.width()) / 2,
                            h - t.height() - ui::px(28.0),
                            t.width(),
                            t.height(),
                        );
                    }
                }
            }
        }
        out_b.save_png(out_path);
    }
}

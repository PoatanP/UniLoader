//! UniLoader's look: dark graphite with one green accent, plus a few
//! reusable widgets (badges, tiles, toggles, primary buttons).

use egui::{
    self, Align2, Color32, CornerRadius, FontId, Rect, Response, RichText, Sense, Stroke, TextureHandle, Ui, Vec2,
};

pub const RAIL: Color32 = Color32::from_rgb(0x0C, 0x0D, 0x10);
pub const BG: Color32 = Color32::from_rgb(0x12, 0x14, 0x18);
pub const HEADER: Color32 = Color32::from_rgb(0x16, 0x19, 0x1E);
pub const SURFACE: Color32 = Color32::from_rgb(0x1A, 0x1D, 0x22);
pub const SURFACE2: Color32 = Color32::from_rgb(0x1E, 0x21, 0x27);
pub const CHIP: Color32 = Color32::from_rgb(0x23, 0x27, 0x2E);
pub const BORDER: Color32 = Color32::from_rgb(0x26, 0x2A, 0x31);
pub const LINE: Color32 = Color32::from_rgb(0x1F, 0x22, 0x28);
pub const TEXT: Color32 = Color32::from_rgb(0xE8, 0xEA, 0xED);
pub const TEXT2: Color32 = Color32::from_rgb(0xC3, 0xC8, 0xCF);
pub const MUTED: Color32 = Color32::from_rgb(0x8A, 0x90, 0x99);
pub const FAINT: Color32 = Color32::from_rgb(0x6F, 0x76, 0x80);
pub const ACCENT: Color32 = Color32::from_rgb(0x3D, 0xDC, 0x97);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x6B, 0xE8, 0xB1);
pub const ACCENT_BG: Color32 = Color32::from_rgb(0x23, 0x33, 0x2C);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x0C, 0x0D, 0x10);
pub const WARN: Color32 = Color32::from_rgb(0xF0, 0xB4, 0x5B);
pub const WARN_BG: Color32 = Color32::from_rgb(0x2A, 0x24, 0x18);
pub const ERR: Color32 = Color32::from_rgb(0xF2, 0x8B, 0x82);
pub const ERR_BG: Color32 = Color32::from_rgb(0x3A, 0x1F, 0x1F);
pub const MR: Color32 = Color32::from_rgb(0x5F, 0xD6, 0xA4);
pub const MR_BG: Color32 = Color32::from_rgb(0x18, 0x30, 0x2A);
pub const CF: Color32 = Color32::from_rgb(0xF2, 0xA3, 0x6B);
pub const CF_BG: Color32 = Color32::from_rgb(0x2E, 0x23, 0x1B);

pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = SURFACE;
    v.extreme_bg_color = SURFACE;
    v.faint_bg_color = HEADER;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(10);
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = ACCENT_BG;
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    let r = CornerRadius::same(9);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = r;
    }
    v.widgets.noninteractive.bg_fill = SURFACE;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT2);
    v.widgets.inactive.bg_fill = SURFACE2;
    v.widgets.inactive.weak_bg_fill = SURFACE2;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.bg_fill = CHIP;
    v.widgets.hovered.weak_bg_fill = CHIP;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x3A, 0x3F, 0x47));
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.active.bg_fill = Color32::from_rgb(0x2A, 0x2E, 0x36);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(0x2A, 0x2E, 0x36);
    v.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    v.slider_trailing_fill = true;
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(14.0, 7.0);
        s.spacing.interact_size.y = 32.0;
        s.spacing.slider_width = 260.0;
        s.spacing.window_margin = egui::Margin::same(18);
        use egui::{FontFamily::Proportional, TextStyle};
        s.text_styles.insert(TextStyle::Heading, FontId::new(22.0, Proportional));
        s.text_styles.insert(TextStyle::Body, FontId::new(14.0, Proportional));
        s.text_styles.insert(TextStyle::Button, FontId::new(14.0, Proportional));
        s.text_styles.insert(TextStyle::Small, FontId::new(12.0, Proportional));
    });
}

/// Filled green call-to-action button.
pub fn primary(ui: &mut Ui, text: &str, height: f32, enabled: bool) -> Response {
    let b =
        egui::Button::new(RichText::new(text).color(ON_ACCENT).strong().size(if height >= 48.0 { 17.0 } else { 14.0 }))
            .fill(ACCENT)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(if height >= 48.0 { 12 } else { 9 }))
            .min_size(Vec2::new(0.0, height));
    ui.add_enabled(enabled, b)
}

/// Quiet button on a surface.
pub fn secondary(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    ui.add_enabled(enabled, egui::Button::new(text).min_size(Vec2::new(0.0, 36.0)))
}

/// Tinted button (e.g. "Update all").
pub fn tinted(ui: &mut Ui, text: &str, fg: Color32, bg: Color32, enabled: bool) -> Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).color(fg).strong())
            .fill(bg)
            .stroke(Stroke::NONE)
            .min_size(Vec2::new(0.0, 36.0)),
    )
}

pub fn badge(ui: &mut Ui, text: impl Into<String>, fg: Color32, bg: Color32) {
    egui::Frame::new().fill(bg).corner_radius(CornerRadius::same(6)).inner_margin(egui::Margin::symmetric(8, 3)).show(
        ui,
        |ui| {
            ui.label(RichText::new(text.into()).color(fg).size(12.0));
        },
    );
}

pub fn chip(ui: &mut Ui, text: impl Into<String>) {
    badge(ui, text, TEXT2, CHIP);
}

/// Card container.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| ui.vertical(add).inner)
}

/// Stable, pleasant tile color from a name.
pub fn tile_color(name: &str) -> Color32 {
    const PALETTE: [Color32; 10] = [
        Color32::from_rgb(0x2B, 0x4C, 0x7E),
        Color32::from_rgb(0x2F, 0x5A, 0x3E),
        Color32::from_rgb(0x6B, 0x4A, 0x23),
        Color32::from_rgb(0x5A, 0x2E, 0x4C),
        Color32::from_rgb(0x3D, 0x3A, 0x6B),
        Color32::from_rgb(0x2B, 0x6B, 0x8C),
        Color32::from_rgb(0x7A, 0x3A, 0x3A),
        Color32::from_rgb(0x3E, 0x7A, 0x3A),
        Color32::from_rgb(0x5B, 0x3C, 0x8C),
        Color32::from_rgb(0x4A, 0x3B, 0x2A),
    ];
    let h = name.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    PALETTE[(h as usize) % PALETTE.len()]
}

/// Square icon: the image if loaded, otherwise a colored tile with a letter.
pub fn tile(ui: &mut Ui, size: f32, name: &str, icon: Option<&TextureHandle>) -> Response {
    let radius = (size * 0.22).round() as u8;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    match icon {
        Some(tex) => {
            egui::Image::new(tex).corner_radius(CornerRadius::same(radius)).paint_at(ui, rect);
        }
        None => {
            ui.painter().rect_filled(rect, CornerRadius::same(radius), tile_color(name));
            let letter = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_ascii_uppercase()).unwrap_or('?');
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                letter,
                FontId::proportional(size * 0.42),
                Color32::from_rgb(0xF2, 0xF3, 0xF5),
            );
        }
    }
    resp
}

/// iOS-style on/off switch.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let size = Vec2::new(40.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_responsive(resp.id, *on);
        let bg = lerp(Color32::from_rgb(0x3A, 0x3F, 0x47), ACCENT, t);
        ui.painter().rect_filled(rect, CornerRadius::same(11), bg);
        let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
        ui.painter().circle_filled(egui::pos2(x, rect.center().y), 8.0, Color32::from_rgb(0xF2, 0xF3, 0xF5));
    }
    resp.on_hover_text(if *on { "Enabled" } else { "Disabled" })
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Segmented control; returns true if the value changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(3))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                for (v, label) in options {
                    let sel = *value == *v;
                    let text = RichText::new(*label).color(if sel { TEXT } else { MUTED });
                    let b = egui::Button::new(if sel { text.strong() } else { text })
                        .fill(if sel { Color32::from_rgb(0x2A, 0x2E, 0x36) } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .min_size(Vec2::new(0.0, 30.0));
                    if ui.add(b).clicked() && !sel {
                        *value = *v;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// Underlined tab strip.
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, String)]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 26.0;
        for (v, label) in options {
            let sel = *value == *v;
            let text = RichText::new(label).size(14.0).color(if sel { TEXT } else { MUTED });
            let resp = ui.add(egui::Label::new(if sel { text.strong() } else { text }).sense(Sense::click()));
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            if sel {
                let r = resp.rect;
                ui.painter().rect_filled(
                    Rect::from_min_max(
                        egui::pos2(r.left(), r.bottom() + 8.0),
                        egui::pos2(r.right(), r.bottom() + 10.0),
                    ),
                    CornerRadius::same(1),
                    ACCENT,
                );
            }
            if resp.clicked() {
                *value = *v;
            }
        }
    });
}

/// Icons drawn with the painter, so we don't need an icon font.
#[derive(Clone, Copy)]
pub enum Glyph {
    Grid,
    Search,
    Gear,
    Folder,
    Play,
    Dots,
}

pub fn glyph(ui: &Ui, rect: Rect, g: Glyph, color: Color32) {
    let p = ui.painter();
    let s = Stroke::new(1.8, color);
    let c = rect.center();
    let u = rect.width() / 24.0;
    let pt = |x: f32, y: f32| egui::pos2(rect.left() + x * u, rect.top() + y * u);
    match g {
        Glyph::Grid => {
            for (x, y) in [(3.0, 3.0), (14.0, 3.0), (3.0, 14.0), (14.0, 14.0)] {
                p.rect_stroke(
                    Rect::from_min_size(pt(x, y), Vec2::splat(7.0 * u)),
                    CornerRadius::same(2),
                    s,
                    egui::StrokeKind::Middle,
                );
            }
        }
        Glyph::Search => {
            p.circle_stroke(pt(11.0, 11.0), 7.0 * u, s);
            p.line_segment([pt(16.5, 16.5), pt(21.0, 21.0)], s);
        }
        Glyph::Gear => {
            p.circle_stroke(c, 3.2 * u, s);
            p.circle_stroke(c, 7.0 * u, s);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = Vec2::angled(a);
                p.line_segment([c + d * 7.0 * u, c + d * 9.5 * u], Stroke::new(2.6, color));
            }
        }
        Glyph::Folder => {
            let pts = vec![
                pt(3.0, 6.0),
                pt(9.0, 6.0),
                pt(11.0, 8.0),
                pt(21.0, 8.0),
                pt(21.0, 19.0),
                pt(3.0, 19.0),
                pt(3.0, 6.0),
            ];
            p.add(egui::Shape::line(pts, s));
        }
        Glyph::Play => {
            p.add(egui::Shape::convex_polygon(vec![pt(7.0, 4.0), pt(20.0, 12.0), pt(7.0, 20.0)], color, Stroke::NONE));
        }
        Glyph::Dots => {
            for x in [5.0, 12.0, 19.0] {
                p.circle_filled(pt(x, 12.0), 1.8 * u, color);
            }
        }
    }
}

/// Square icon-only button with a painted glyph.
pub fn icon_button(ui: &mut Ui, g: Glyph, size: f32, selected: bool, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let resp = resp.on_hover_text(tooltip).on_hover_cursor(egui::CursorIcon::PointingHand);
    let bg = if selected {
        SURFACE2
    } else if resp.hovered() {
        Color32::from_rgb(0x18, 0x1B, 0x20)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(12), bg);
    let color = if selected {
        ACCENT
    } else if resp.hovered() {
        TEXT
    } else {
        MUTED
    };
    glyph(ui, Rect::from_center_size(rect.center(), Vec2::splat(22.0)), g, color);
    resp
}

/// Bordered square button with a glyph (folder, more...).
pub fn square_button(ui: &mut Ui, g: Glyph, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::click());
    let resp = resp.on_hover_text(tooltip).on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().rect(
        rect,
        CornerRadius::same(12),
        if resp.hovered() { CHIP } else { SURFACE2 },
        Stroke::new(1.0, Color32::from_rgb(0x2C, 0x30, 0x38)),
        egui::StrokeKind::Inside,
    );
    glyph(ui, Rect::from_center_size(rect.center(), Vec2::splat(20.0)), g, TEXT2);
    resp
}

/// Big green Play button with a triangle.
pub fn play_button(ui: &mut Ui, height: f32, label: &str, enabled: bool) -> Response {
    let font = FontId::proportional(if height >= 52.0 {
        18.0
    } else if height >= 40.0 {
        15.0
    } else {
        13.0
    });
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, ON_ACCENT);
    let icon = height * 0.36;
    let w = galley.size().x + icon + height * 0.9 + 8.0;
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(w, height), if enabled { Sense::click() } else { Sense::hover() });
    let fill = if !enabled {
        Color32::from_rgb(0x2A, 0x4A, 0x3B)
    } else if resp.hovered() {
        ACCENT_HOVER
    } else {
        ACCENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same((height * 0.23) as u8), fill);
    let start = rect.center().x - (icon + 8.0 + galley.size().x) / 2.0;
    glyph(
        ui,
        Rect::from_min_size(egui::pos2(start, rect.center().y - icon / 2.0), Vec2::splat(icon)),
        Glyph::Play,
        ON_ACCENT,
    );
    ui.painter().galley(egui::pos2(start + icon + 8.0, rect.center().y - galley.size().y / 2.0), galley, ON_ACCENT);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn human(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{:.1}K", n as f64 / 1e3),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

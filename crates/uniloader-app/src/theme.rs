//! UniLoader's look, modelled on the Modrinth app: near-black chrome, a
//! slightly lighter content sheet, raised cards, pill navigation, Inter type
//! and one green brand color. Plus the reusable widgets built on it.

use egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Rect, Response, RichText,
    Sense, Stroke, TextureHandle, Ui, Vec2,
};

// Surfaces (darkest to lightest).
pub const CHROME: Color32 = Color32::from_rgb(0x16, 0x18, 0x1C); // nav + top bar
pub const PAGE: Color32 = Color32::from_rgb(0x1D, 0x1F, 0x23); // content sheet
pub const RAISED: Color32 = Color32::from_rgb(0x27, 0x29, 0x2E); // cards
pub const BUTTON: Color32 = Color32::from_rgb(0x34, 0x36, 0x3C);
pub const BUTTON_HOVER: Color32 = Color32::from_rgb(0x42, 0x44, 0x4A);
pub const DIVIDER: Color32 = Color32::from_rgb(0x34, 0x36, 0x3C);

// Text.
pub const HEADING: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const TEXT: Color32 = Color32::from_rgb(0xB0, 0xBA, 0xC5);
pub const SECONDARY: Color32 = Color32::from_rgb(0x96, 0xA2, 0xB0);
pub const FAINT: Color32 = Color32::from_rgb(0x77, 0x7B, 0x8B);

// Brand and status colors.
pub const BRAND: Color32 = Color32::from_rgb(0x1B, 0xD9, 0x6A);
pub const BRAND_HOVER: Color32 = Color32::from_rgb(0x42, 0xE6, 0x86);
pub const BRAND_BG: Color32 = Color32::from_rgb(0x1F, 0x4A, 0x34);
pub const ON_BRAND: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
pub const ORANGE: Color32 = Color32::from_rgb(0xFF, 0xA3, 0x47);
pub const ORANGE_BG: Color32 = Color32::from_rgb(0x45, 0x34, 0x24);
pub const RED: Color32 = Color32::from_rgb(0xFF, 0x49, 0x6E);
pub const RED_BG: Color32 = Color32::from_rgb(0x45, 0x22, 0x2B);
pub const CF_COLOR: Color32 = Color32::from_rgb(0xF1, 0x64, 0x36);
pub const CF_BG: Color32 = Color32::from_rgb(0x45, 0x2A, 0x22);

const BOLD: &str = "bold";
const HEAVY: &str = "heavy";

pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    let mut v = egui::Visuals::dark();
    v.panel_fill = CHROME;
    v.window_fill = RAISED;
    v.extreme_bg_color = CHROME; // text inputs
    v.faint_bg_color = RAISED;
    v.window_stroke = Stroke::new(1.0, DIVIDER);
    v.window_corner_radius = CornerRadius::same(16);
    v.window_shadow = egui::Shadow { offset: [0, 8], blur: 32, spread: 0, color: Color32::from_black_alpha(120) };
    v.popup_shadow = egui::Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(100) };
    v.menu_corner_radius = CornerRadius::same(12);
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = BRAND;
    v.selection.bg_fill = BRAND_BG;
    v.selection.stroke = Stroke::new(1.0, BRAND);
    v.text_cursor.stroke = Stroke::new(2.0, BRAND);
    let r = CornerRadius::same(12);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = r;
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_fill = RAISED;
    v.widgets.noninteractive.weak_bg_fill = RAISED;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, DIVIDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.bg_fill = BUTTON;
    v.widgets.inactive.weak_bg_fill = BUTTON;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.bg_fill = BUTTON_HOVER;
    v.widgets.hovered.weak_bg_fill = BUTTON_HOVER;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, HEADING);
    v.widgets.active.bg_fill = BUTTON_HOVER;
    v.widgets.active.weak_bg_fill = BUTTON_HOVER;
    v.widgets.active.bg_stroke = Stroke::NONE;
    v.widgets.active.fg_stroke = Stroke::new(1.0, HEADING);
    v.widgets.open.weak_bg_fill = BUTTON_HOVER;
    v.slider_trailing_fill = true;
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(14.0, 8.0);
        s.spacing.interact_size.y = 36.0;
        s.spacing.slider_width = 280.0;
        s.spacing.window_margin = egui::Margin::same(20);
        s.spacing.menu_margin = egui::Margin::same(6);
        s.spacing.icon_width = 18.0;
        s.spacing.icon_width_inner = 10.0;
        s.spacing.scroll = egui::style::ScrollStyle::thin();
        use egui::TextStyle;
        s.text_styles.insert(TextStyle::Heading, FontId::new(22.0, FontFamily::Name(HEAVY.into())));
        s.text_styles.insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Button, FontId::new(14.0, FontFamily::Name(BOLD.into())));
        s.text_styles.insert(TextStyle::Small, FontId::new(12.0, FontFamily::Proportional));
    });
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.into(), std::sync::Arc::new(FontData::from_static(bytes)));
    };
    add(&mut fonts, "inter-medium", include_bytes!("../assets/fonts/Inter-Medium.ttf"));
    add(&mut fonts, "inter-bold", include_bytes!("../assets/fonts/Inter-Bold.ttf"));
    add(&mut fonts, "inter-extrabold", include_bytes!("../assets/fonts/Inter-ExtraBold.ttf"));
    // Keep egui's own fonts behind Inter for symbols Inter lacks.
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let family = |first: &str| std::iter::once(first.to_string()).chain(fallback.iter().cloned()).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Proportional, family("inter-medium"));
    fonts.families.insert(FontFamily::Name(BOLD.into()), family("inter-bold"));
    fonts.families.insert(FontFamily::Name(HEAVY.into()), family("inter-extrabold"));
    ctx.set_fonts(fonts);
}

/// Bold white text (titles, names).
pub fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).family(FontFamily::Name(BOLD.into())).size(size).color(HEADING)
}

/// Extra-bold page heading.
pub fn heading(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).family(FontFamily::Name(HEAVY.into())).size(size).color(HEADING)
}

pub fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

/// Green call-to-action button.
pub fn primary(ui: &mut Ui, text: &str, height: f32, enabled: bool) -> Response {
    let b = egui::Button::new(RichText::new(text).color(ON_BRAND).font(bold_font(if height >= 44.0 {
        16.0
    } else {
        14.0
    })))
    .fill(if enabled { BRAND } else { BRAND_BG })
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(12))
    .min_size(Vec2::new(0.0, height));
    let r = ui.add_enabled(enabled, b);
    if enabled {
        r.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        r
    }
}

/// Standard gray button.
pub fn secondary(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    let r = ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).color(HEADING).font(bold_font(14.0)))
            .fill(BUTTON)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(12))
            .min_size(Vec2::new(0.0, 36.0)),
    );
    if enabled {
        r.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        r
    }
}

/// Button tinted with a status color (e.g. "Update all").
pub fn tinted(ui: &mut Ui, text: &str, fg: Color32, bg: Color32, enabled: bool) -> Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).color(fg).font(bold_font(14.0)))
            .fill(bg)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(12))
            .min_size(Vec2::new(0.0, 36.0)),
    )
}

/// Small rounded tag.
pub fn badge(ui: &mut Ui, text: impl Into<String>, fg: Color32, bg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(255))
        .inner_margin(egui::Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text.into()).color(fg).font(bold_font(12.0)));
        });
}

/// Neutral tag (loader, version, category).
pub fn chip(ui: &mut Ui, text: impl Into<String>) {
    badge(ui, text, SECONDARY, BUTTON);
}

/// Raised card.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    card_with(ui, RAISED, add)
}

pub fn card_with<R>(ui: &mut Ui, fill: Color32, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    egui::Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| ui.vertical(add).inner)
}

/// Square icon: the image if loaded, otherwise a neutral tile with a letter.
pub fn tile(ui: &mut Ui, size: f32, name: &str, icon: Option<&TextureHandle>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_tile(ui, rect, name, icon);
    resp
}

pub fn paint_tile(ui: &Ui, rect: Rect, name: &str, icon: Option<&TextureHandle>) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let size = rect.width();
    let radius = CornerRadius::same((size * 0.22).clamp(6.0, 24.0) as u8);
    match icon {
        Some(tex) => {
            ui.painter().rect_filled(rect, radius, BUTTON);
            egui::Image::new(tex).corner_radius(radius).paint_at(ui, rect);
        }
        None => {
            ui.painter().rect_filled(rect, radius, BUTTON);
            let letter = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_ascii_uppercase()).unwrap_or('?');
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, letter, bold_font(size * 0.42), SECONDARY);
        }
    }
}

/// On/off switch.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let size = Vec2::new(44.0, 24.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_responsive(resp.id, *on);
        let bg = lerp(BUTTON_HOVER, BRAND, t);
        ui.painter().rect_filled(rect, CornerRadius::same(12), bg);
        let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
        let knob = lerp(TEXT, Color32::BLACK, t);
        ui.painter().circle_filled(egui::pos2(x, rect.center().y), 8.0, knob);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(if *on { "Enabled" } else { "Disabled" })
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Pill navigation tabs (Modrinth-style): the selected tab is a green pill.
/// Returns true if the value changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    egui::Frame::new().fill(RAISED).corner_radius(CornerRadius::same(255)).inner_margin(egui::Margin::same(4)).show(
        ui,
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.horizontal(|ui| {
                for (v, label) in options {
                    let sel = *value == *v;
                    let text = RichText::new(*label).font(bold_font(14.0)).color(if sel { BRAND } else { TEXT });
                    let b = egui::Button::new(text)
                        .fill(if sel { BRAND_BG } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(255))
                        .min_size(Vec2::new(0.0, 32.0));
                    let r = ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.clicked() && !sel {
                        *value = *v;
                        changed = true;
                    }
                }
            });
        },
    );
    changed
}

/// Same pill navigation, for owned labels (counts etc.).
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, String)]) -> bool {
    let refs: Vec<(T, &str)> = options.iter().map(|(v, s)| (*v, s.as_str())).collect();
    segmented(ui, value, &refs)
}

/// Small filter pill; returns true when clicked.
pub fn pill(ui: &mut Ui, label: &str, selected: bool) -> bool {
    let text = RichText::new(label).font(bold_font(13.0)).color(if selected { BRAND } else { TEXT });
    let b = egui::Button::new(text)
        .fill(if selected { BRAND_BG } else { BUTTON })
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(255))
        .min_size(Vec2::new(0.0, 30.0));
    ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Icons drawn with the painter, so we don't need an icon font.
#[derive(Clone, Copy)]
pub enum Glyph {
    Home,
    Library,
    Compass,
    Plus,
    Search,
    Gear,
    Folder,
    Play,
    Dots,
    Download,
    Update,
    User,
}

pub fn glyph(ui: &Ui, rect: Rect, g: Glyph, color: Color32) {
    let p = ui.painter();
    let u = rect.width() / 24.0;
    let s = Stroke::new((2.0 * u).max(1.4), color);
    let c = rect.center();
    let pt = |x: f32, y: f32| egui::pos2(rect.left() + x * u, rect.top() + y * u);
    let line = |pts: &[(f32, f32)]| egui::Shape::line(pts.iter().map(|&(x, y)| pt(x, y)).collect(), s);
    match g {
        Glyph::Home => {
            p.add(line(&[(3.0, 10.5), (12.0, 3.0), (21.0, 10.5)]));
            p.add(line(&[(5.5, 9.0), (5.5, 21.0), (18.5, 21.0), (18.5, 9.0)]));
            p.add(line(&[(10.0, 21.0), (10.0, 14.5), (14.0, 14.5), (14.0, 21.0)]));
        }
        Glyph::Library => {
            for (x, y) in [(3.0, 3.0), (14.0, 3.0), (3.0, 14.0), (14.0, 14.0)] {
                p.rect_stroke(
                    Rect::from_min_size(pt(x, y), Vec2::splat(7.0 * u)),
                    CornerRadius::same(2),
                    s,
                    egui::StrokeKind::Middle,
                );
            }
        }
        Glyph::Compass => {
            p.circle_stroke(c, 9.5 * u, s);
            p.add(egui::Shape::convex_polygon(
                vec![pt(16.2, 7.8), pt(13.4, 13.4), pt(7.8, 16.2), pt(10.6, 10.6)],
                color,
                Stroke::NONE,
            ));
        }
        Glyph::Plus => {
            p.line_segment([pt(12.0, 4.0), pt(12.0, 20.0)], s);
            p.line_segment([pt(4.0, 12.0), pt(20.0, 12.0)], s);
        }
        Glyph::Search => {
            p.circle_stroke(pt(10.5, 10.5), 6.5 * u, s);
            p.line_segment([pt(15.5, 15.5), pt(20.5, 20.5)], s);
        }
        Glyph::Gear => {
            p.circle_stroke(c, 3.0 * u, s);
            p.circle_stroke(c, 7.0 * u, s);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = Vec2::angled(a);
                p.line_segment([c + d * 7.0 * u, c + d * 9.8 * u], Stroke::new(3.0 * u, color));
            }
        }
        Glyph::Folder => {
            p.add(line(&[(3.0, 6.0), (9.0, 6.0), (11.0, 8.0), (21.0, 8.0), (21.0, 19.0), (3.0, 19.0), (3.0, 6.0)]));
        }
        Glyph::Play => {
            p.add(egui::Shape::convex_polygon(vec![pt(7.0, 4.0), pt(20.0, 12.0), pt(7.0, 20.0)], color, Stroke::NONE));
        }
        Glyph::Dots => {
            for y in [5.0, 12.0, 19.0] {
                p.circle_filled(pt(12.0, y), 1.9 * u, color);
            }
        }
        Glyph::Download => {
            p.line_segment([pt(12.0, 3.0), pt(12.0, 15.0)], s);
            p.add(line(&[(7.0, 10.0), (12.0, 15.0), (17.0, 10.0)]));
            p.add(line(&[(4.0, 17.0), (4.0, 21.0), (20.0, 21.0), (20.0, 17.0)]));
        }
        Glyph::Update => {
            p.line_segment([pt(12.0, 20.0), pt(12.0, 5.0)], s);
            p.add(line(&[(6.0, 11.0), (12.0, 5.0), (18.0, 11.0)]));
        }
        Glyph::User => {
            p.circle_stroke(pt(12.0, 8.0), 4.0 * u, s);
            p.add(line(&[(4.0, 21.0), (5.0, 17.0), (8.0, 14.5), (16.0, 14.5), (19.0, 17.0), (20.0, 21.0)]));
        }
    }
}

/// Round navigation button with a painted glyph.
pub fn nav_button(ui: &mut Ui, g: Glyph, selected: bool, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::click());
    let resp = resp.on_hover_text(tooltip).on_hover_cursor(egui::CursorIcon::PointingHand);
    let bg = if selected {
        BUTTON
    } else if resp.hovered() {
        RAISED
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(255), bg);
    let color = if selected {
        BRAND
    } else if resp.hovered() {
        HEADING
    } else {
        TEXT
    };
    glyph(ui, Rect::from_center_size(rect.center(), Vec2::splat(20.0)), g, color);
    resp
}

/// Filled square icon button (settings, folder, more...).
pub fn icon_button(ui: &mut Ui, g: Glyph, size: f32, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let resp = resp.on_hover_text(tooltip).on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().rect_filled(rect, CornerRadius::same(12), if resp.hovered() { BUTTON_HOVER } else { BUTTON });
    glyph(ui, Rect::from_center_size(rect.center(), Vec2::splat(size * 0.45)), g, HEADING);
    resp
}

/// Green Play button with a triangle.
pub fn play_button(ui: &mut Ui, height: f32, label: &str, enabled: bool) -> Response {
    let font = bold_font(if height >= 44.0 { 16.0 } else { 14.0 });
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, ON_BRAND);
    let icon = height * 0.38;
    let w = galley.size().x + icon + height * 0.8 + 6.0;
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(w, height), if enabled { Sense::click() } else { Sense::hover() });
    let fill = if !enabled {
        BRAND_BG
    } else if resp.hovered() {
        BRAND_HOVER
    } else {
        BRAND
    };
    ui.painter().rect_filled(rect, CornerRadius::same(12), fill);
    let start = rect.center().x - (icon + 6.0 + galley.size().x) / 2.0;
    glyph(
        ui,
        Rect::from_min_size(egui::pos2(start, rect.center().y - icon / 2.0), Vec2::splat(icon)),
        Glyph::Play,
        ON_BRAND,
    );
    ui.painter().galley(egui::pos2(start + icon + 6.0, rect.center().y - galley.size().y / 2.0), galley, ON_BRAND);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Round green play button drawn over an icon (library cards on hover).
pub fn play_overlay(ui: &Ui, center: egui::Pos2, radius: f32, hovered: bool) {
    ui.painter().circle_filled(center, radius, if hovered { BRAND_HOVER } else { BRAND });
    let r = radius * 0.9;
    glyph(ui, Rect::from_center_size(center + Vec2::new(r * 0.08, 0.0), Vec2::splat(r)), Glyph::Play, ON_BRAND);
}

/// Text input with a search glyph inside it.
pub fn search_box(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let r = ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(RichText::new(hint).color(FAINT))
            .desired_width(width)
            .margin(egui::Margin { left: 38, right: 12, top: 10, bottom: 10 })
            .background_color(RAISED),
    );
    let g = Rect::from_min_size(egui::pos2(r.rect.left() + 13.0, r.rect.center().y - 8.0), Vec2::splat(16.0));
    glyph(ui, g, Glyph::Search, SECONDARY);
    r
}

pub fn human(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{:.1}K", n as f64 / 1e3),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

//! UniLoader's look, modelled on the Modrinth app: near-black chrome, a
//! slightly lighter content sheet, raised cards, pill navigation, Inter type
//! and one green brand color. Plus the reusable widgets built on it.

use uniloader_core::instance::Theme;

use egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Rect, Response, RichText,
    Sense, Stroke, TextureHandle, Ui, Vec2,
};

/// One color theme. Values follow the Modrinth app's dark, light and OLED themes.
#[derive(Clone, Copy)]
pub struct Palette {
    pub chrome: Color32,
    pub page: Color32,
    pub raised: Color32,
    pub button: Color32,
    pub button_hover: Color32,
    pub divider: Color32,
    pub heading: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub faint: Color32,
    pub brand: Color32,
    pub brand_hover: Color32,
    pub brand_bg: Color32,
    pub on_brand: Color32,
    pub orange: Color32,
    pub orange_bg: Color32,
    pub red: Color32,
    pub red_bg: Color32,
    pub cf_color: Color32,
    pub cf_bg: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

static PALETTES: [Palette; 3] = [
    Palette {
        chrome: rgb(0x16181C),
        page: rgb(0x1D1F23),
        raised: rgb(0x27292E),
        button: rgb(0x34363C),
        button_hover: rgb(0x42444A),
        divider: rgb(0x34363C),
        heading: rgb(0xFFFFFF),
        text: rgb(0xB0BAC5),
        secondary: rgb(0x96A2B0),
        faint: rgb(0x777B8B),
        brand: rgb(0x1BD96A),
        brand_hover: rgb(0x42E686),
        brand_bg: rgb(0x1F4A34),
        on_brand: rgb(0x000000),
        orange: rgb(0xFFA347),
        orange_bg: rgb(0x453424),
        red: rgb(0xFF496E),
        red_bg: rgb(0x45222B),
        cf_color: rgb(0xF16436),
        cf_bg: rgb(0x452A22),
    },
    Palette {
        chrome: rgb(0xEBEBEB),
        page: rgb(0xF5F5F5),
        raised: rgb(0xFFFFFF),
        button: rgb(0xE6E7E9),
        button_hover: rgb(0xDADBDE),
        divider: rgb(0xDDDDDD),
        heading: rgb(0x1A202C),
        text: rgb(0x2C2E31),
        secondary: rgb(0x484D54),
        faint: rgb(0x6B7280),
        brand: rgb(0x00AF5C),
        brand_hover: rgb(0x04914F),
        brand_bg: rgb(0xC6EEDB),
        on_brand: rgb(0xFFFFFF),
        orange: rgb(0xC25E07),
        orange_bg: rgb(0xFFE9D4),
        red: rgb(0xED1148),
        red_bg: rgb(0xFDE0E6),
        cf_color: rgb(0xD9541E),
        cf_bg: rgb(0xFDE2D6),
    },
    Palette {
        chrome: rgb(0x000000),
        page: rgb(0x09090A),
        raised: rgb(0x101013),
        button: rgb(0x1B1B20),
        button_hover: rgb(0x35363C),
        divider: rgb(0x1B1B20),
        heading: rgb(0xFFFFFF),
        text: rgb(0xB0BAC5),
        secondary: rgb(0x96A2B0),
        faint: rgb(0x777B8B),
        brand: rgb(0x1BD96A),
        brand_hover: rgb(0x42E686),
        brand_bg: rgb(0x12301F),
        on_brand: rgb(0x000000),
        orange: rgb(0xFFA347),
        orange_bg: rgb(0x2E2214),
        red: rgb(0xFF496E),
        red_bg: rgb(0x2E141A),
        cf_color: rgb(0xF16436),
        cf_bg: rgb(0x2E1A14),
    },
];

static CURRENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn palette() -> &'static Palette {
    &PALETTES[CURRENT.load(std::sync::atomic::Ordering::Relaxed)]
}

/// The colors of a theme other than the current one (theme previews).
pub fn palette_for(theme: Theme) -> &'static Palette {
    &PALETTES[match theme {
        Theme::Dark => 0,
        Theme::Light => 1,
        Theme::Oled => 2,
    }]
}

pub fn is_light() -> bool {
    CURRENT.load(std::sync::atomic::Ordering::Relaxed) == 1
}

// Custom colors from Settings → Appearance. 0 means "not set", otherwise 0x01RRGGBB.
static ACCENT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static TINT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
// Second colors: when set, the accent (or tint) is a gradient.
static ACCENT2: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static TINT2: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn load_color(a: &std::sync::atomic::AtomicU32) -> Option<Color32> {
    let v = a.load(std::sync::atomic::Ordering::Relaxed);
    (v != 0).then(|| rgb(v & 0xFF_FFFF))
}

/// The custom accent, or `default` when none is set.
pub fn accent_or(default: Color32) -> Color32 {
    accent().unwrap_or(default)
}

fn accent() -> Option<Color32> {
    load_color(&ACCENT)
}

/// Linear blend from `a` to `b` by `t` (0..1).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Surfaces pick up a little of the custom tint color, if one is set.
fn tinted_surface(c: Color32) -> Color32 {
    match load_color(&TINT) {
        Some(t) => mix(c, t, if is_light() { 0.16 } else { 0.12 }),
        None => c,
    }
}

/// The custom colors from Settings → Appearance. Each `*2` color, when set,
/// turns that color into a gradient (first color → second).
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Colors {
    pub accent: Option<[u8; 3]>,
    pub accent2: Option<[u8; 3]>,
    pub tint: Option<[u8; 3]>,
    pub tint2: Option<[u8; 3]>,
}

/// Set (or clear) the custom colors, then restyle.
pub fn set_colors(ctx: &egui::Context, c: Colors) {
    let enc = |c: Option<[u8; 3]>| c.map_or(0, |[r, g, b]| 0x0100_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32);
    use std::sync::atomic::Ordering::Relaxed;
    ACCENT.store(enc(c.accent), Relaxed);
    // A gradient needs a first color; default to the theme's green.
    ACCENT2.store(enc(c.accent2), Relaxed);
    TINT.store(enc(c.tint), Relaxed);
    TINT2.store(enc(c.tint.and(c.tint2)), Relaxed);
    apply_visuals(ctx);
}

fn accent2() -> Option<Color32> {
    load_color(&ACCENT2)
}

/// Both ends of the background tint gradient, when one is set.
pub fn tint_gradient() -> Option<(Color32, Color32)> {
    Some((load_color(&TINT)?, load_color(&TINT2)?))
}

/// Gradient textures, keyed by their colors and direction, kept in the
/// context (textures belong to one context).
#[derive(Clone, Default)]
struct GradientCache(Vec<((u32, u32, bool), TextureHandle)>);

fn gradient_texture(ctx: &egui::Context, a: Color32, b: Color32, diagonal: bool) -> egui::TextureId {
    let key = (u32::from_be_bytes(a.to_array()), u32::from_be_bytes(b.to_array()), diagonal);
    let id = egui::Id::unique("uniloader-gradients");
    let cached = ctx
        .data(|d| d.get_temp::<GradientCache>(id))
        .and_then(|c| c.0.iter().find(|(k, _)| *k == key).map(|(_, t)| t.id()));
    if let Some(t) = cached {
        return t;
    }
    let n = 64usize;
    let (w, h) = if diagonal { (n, n) } else { (n, 1) };
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let t = if diagonal { (x + y) as f32 / (2 * n - 2) as f32 } else { x as f32 / (n - 1) as f32 };
            px.push(mix(a, b, t));
        }
    }
    let tex = ctx.load_texture(
        format!("gradient-{}-{}-{}", key.0, key.1, diagonal),
        egui::ColorImage::new([w, h], px),
        egui::TextureOptions::LINEAR,
    );
    let tex_id = tex.id();
    ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<GradientCache>(id);
        if cache.0.len() > 16 {
            drop(cache.0.remove(0));
        }
        cache.0.push((key, tex));
    });
    tex_id
}

fn gradient_uv(diagonal: bool) -> Rect {
    let e = 0.5 / 64.0;
    if diagonal {
        Rect::from_min_max(egui::pos2(e, e), egui::pos2(1.0 - e, 1.0 - e))
    } else {
        Rect::from_min_max(egui::pos2(e, 0.5), egui::pos2(1.0 - e, 0.5))
    }
}

/// Fill a shape in the accent: a gradient when one is set, else solid.
pub fn brand_rect(ui: &Ui, rect: Rect, radius: CornerRadius, hovered: bool) {
    ui.painter().add(brand_shape(ui.ctx(), rect, radius, hovered));
}

/// The accent fill as a shape (for painting under a widget).
pub fn brand_shape(ctx: &egui::Context, rect: Rect, radius: CornerRadius, hovered: bool) -> egui::Shape {
    match accent2() {
        Some(b) => {
            let id = gradient_texture(ctx, BRAND(), b, false);
            let tint = if hovered { Color32::from_gray(235) } else { Color32::WHITE };
            egui::Shape::Rect(egui::epaint::RectShape::filled(rect, radius, tint).with_texture(id, gradient_uv(false)))
        }
        None => egui::Shape::rect_filled(rect, radius, if hovered { BRAND_HOVER() } else { BRAND() }),
    }
}

/// A full-window wash of the tint gradient (behind see-through panels).
pub fn paint_tint_wash(painter: &egui::Painter, rect: Rect, opacity: f32) {
    if let Some((a, b)) = tint_gradient() {
        let id = gradient_texture(painter.ctx(), a, b, true);
        painter.image(id, rect, gradient_uv(true), Color32::WHITE.gamma_multiply(opacity));
    }
}

/// Switch theme and restyle egui's own widgets to match.
pub fn set_theme(ctx: &egui::Context, theme: Theme) {
    let i = match theme {
        Theme::Dark => 0,
        Theme::Light => 1,
        Theme::Oled => 2,
    };
    CURRENT.store(i, std::sync::atomic::Ordering::Relaxed);
    apply_visuals(ctx);
}

#[allow(non_snake_case)]
#[inline]
pub fn CHROME() -> Color32 {
    tinted_surface(palette().chrome)
}
#[allow(non_snake_case)]
#[inline]
pub fn PAGE() -> Color32 {
    tinted_surface(palette().page)
}
#[allow(non_snake_case)]
#[inline]
pub fn RAISED() -> Color32 {
    tinted_surface(palette().raised)
}
#[allow(non_snake_case)]
#[inline]
pub fn BUTTON() -> Color32 {
    tinted_surface(palette().button)
}
#[allow(non_snake_case)]
#[inline]
pub fn BUTTON_HOVER() -> Color32 {
    tinted_surface(palette().button_hover)
}
#[allow(non_snake_case)]
#[inline]
pub fn DIVIDER() -> Color32 {
    tinted_surface(palette().divider)
}
#[allow(non_snake_case)]
#[inline]
pub fn HEADING() -> Color32 {
    palette().heading
}
#[allow(non_snake_case)]
#[inline]
pub fn TEXT() -> Color32 {
    palette().text
}
#[allow(non_snake_case)]
#[inline]
pub fn SECONDARY() -> Color32 {
    palette().secondary
}
#[allow(non_snake_case)]
#[inline]
pub fn FAINT() -> Color32 {
    palette().faint
}
#[allow(non_snake_case)]
#[inline]
pub fn BRAND() -> Color32 {
    accent().unwrap_or(palette().brand)
}
#[allow(non_snake_case)]
#[inline]
pub fn BRAND_HOVER() -> Color32 {
    match accent() {
        Some(a) => mix(a, if is_light() { Color32::BLACK } else { Color32::WHITE }, 0.18),
        None => palette().brand_hover,
    }
}
#[allow(non_snake_case)]
#[inline]
pub fn BRAND_BG() -> Color32 {
    match accent() {
        Some(a) => mix(tinted_surface(palette().page), a, if is_light() { 0.24 } else { 0.22 }),
        None => palette().brand_bg,
    }
}
#[allow(non_snake_case)]
#[inline]
pub fn ON_BRAND() -> Color32 {
    match accent() {
        Some(a) => {
            let a = accent2().map_or(a, |b| mix(a, b, 0.5));
            let l = 0.2126 * a.r() as f32 + 0.7152 * a.g() as f32 + 0.0722 * a.b() as f32;
            if l > 140.0 {
                Color32::BLACK
            } else {
                Color32::WHITE
            }
        }
        None => palette().on_brand,
    }
}
#[allow(non_snake_case)]
#[inline]
pub fn ORANGE() -> Color32 {
    palette().orange
}
#[allow(non_snake_case)]
#[inline]
pub fn ORANGE_BG() -> Color32 {
    palette().orange_bg
}
#[allow(non_snake_case)]
#[inline]
pub fn RED() -> Color32 {
    palette().red
}
#[allow(non_snake_case)]
#[inline]
pub fn RED_BG() -> Color32 {
    palette().red_bg
}
#[allow(non_snake_case)]
#[inline]
pub fn CF_COLOR() -> Color32 {
    palette().cf_color
}
#[allow(non_snake_case)]
#[inline]
pub fn CF_BG() -> Color32 {
    palette().cf_bg
}

const BOLD: &str = "bold";
const HEAVY: &str = "heavy";

pub fn apply(ctx: &egui::Context, theme: Theme) {
    install_fonts(ctx);
    set_theme(ctx, theme);
}

fn apply_visuals(ctx: &egui::Context) {
    let mut v = if is_light() { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.panel_fill = CHROME();
    v.window_fill = RAISED();
    v.extreme_bg_color = CHROME(); // text inputs
    v.faint_bg_color = RAISED();
    v.window_stroke = Stroke::new(1.0, DIVIDER());
    v.window_corner_radius = CornerRadius::same(16);
    v.window_shadow = egui::Shadow { offset: [0, 8], blur: 32, spread: 0, color: Color32::from_black_alpha(120) };
    v.popup_shadow = egui::Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(100) };
    v.menu_corner_radius = CornerRadius::same(12);
    v.override_text_color = Some(TEXT());
    v.hyperlink_color = BRAND();
    v.selection.bg_fill = BRAND_BG();
    v.selection.stroke = Stroke::new(1.0, BRAND());
    v.text_cursor.stroke = Stroke::new(2.0, BRAND());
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
    v.widgets.noninteractive.bg_fill = RAISED();
    v.widgets.noninteractive.weak_bg_fill = RAISED();
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, DIVIDER());
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT());
    v.widgets.inactive.bg_fill = BUTTON();
    v.widgets.inactive.weak_bg_fill = BUTTON();
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT());
    v.widgets.hovered.bg_fill = BUTTON_HOVER();
    v.widgets.hovered.weak_bg_fill = BUTTON_HOVER();
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, HEADING());
    v.widgets.active.bg_fill = BUTTON_HOVER();
    v.widgets.active.weak_bg_fill = BUTTON_HOVER();
    v.widgets.active.bg_stroke = Stroke::NONE;
    v.widgets.active.fg_stroke = Stroke::new(1.0, HEADING());
    v.widgets.open.weak_bg_fill = BUTTON_HOVER();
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
    RichText::new(text).family(FontFamily::Name(BOLD.into())).size(size).color(HEADING())
}

/// Extra-bold page heading.
pub fn heading(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).family(FontFamily::Name(HEAVY.into())).size(size).color(HEADING())
}

pub fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

/// Green call-to-action button.
pub fn primary(ui: &mut Ui, text: &str, height: f32, enabled: bool) -> Response {
    let b = egui::Button::new(RichText::new(text).color(ON_BRAND()).font(bold_font(if height >= 44.0 {
        16.0
    } else {
        14.0
    })))
    .fill(if enabled { Color32::TRANSPARENT } else { BRAND_BG() })
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(12))
    .min_size(Vec2::new(0.0, height));
    // Paint the accent (maybe a gradient) under the button.
    let under = ui.painter().add(egui::Shape::Noop);
    let r = ui.add_enabled(enabled, b);
    if enabled {
        ui.painter().set(under, brand_shape(ui.ctx(), r.rect, CornerRadius::same(12), r.hovered()));
    }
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
        egui::Button::new(RichText::new(text).color(HEADING()).font(bold_font(14.0)))
            .fill(BUTTON())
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
    badge(ui, text, SECONDARY(), BUTTON());
}

/// Raised card.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    card_with(ui, RAISED(), add)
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
            ui.painter().rect_filled(rect, radius, BUTTON());
            egui::Image::new(tex).corner_radius(radius).paint_at(ui, rect);
        }
        None => {
            ui.painter().rect_filled(rect, radius, BUTTON());
            let letter = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_ascii_uppercase()).unwrap_or('?');
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, letter, bold_font(size * 0.42), SECONDARY());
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
        if t > 0.99 {
            brand_rect(ui, rect, CornerRadius::same(12), false);
        } else {
            ui.painter().rect_filled(rect, CornerRadius::same(12), lerp(BUTTON_HOVER(), BRAND(), t));
        }
        let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
        let knob = lerp(TEXT(), ON_BRAND(), t);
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
    egui::Frame::new().fill(RAISED()).corner_radius(CornerRadius::same(255)).inner_margin(egui::Margin::same(4)).show(
        ui,
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.horizontal(|ui| {
                for (v, label) in options {
                    let sel = *value == *v;
                    let text = RichText::new(*label).font(bold_font(14.0)).color(if sel { BRAND() } else { TEXT() });
                    let b = egui::Button::new(text)
                        .fill(if sel { BRAND_BG() } else { Color32::TRANSPARENT })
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
    let text = RichText::new(label).font(bold_font(13.0)).color(if selected { BRAND() } else { TEXT() });
    let b = egui::Button::new(text)
        .fill(if selected { BRAND_BG() } else { BUTTON() })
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
    Heart,
    Clock,
    External,
    Check,
    Close,
    ChevronDown,
    ChevronUp,
    ChevronLeft,
    ChevronRight,
    Shield,
    Cup,
    Sliders,
    Gauge,
    Key,
    Brush,
    Gamepad,
    Box,
    Palette,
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
        Glyph::Heart => {
            let pts: Vec<(f32, f32)> = (0..=40)
                .map(|i| {
                    let t = i as f32 / 40.0 * std::f32::consts::TAU;
                    let x = 16.0 * t.sin().powi(3);
                    let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
                    (12.0 + x * 0.58, 12.5 - y * 0.58)
                })
                .collect();
            p.add(line(&pts));
        }
        Glyph::Clock => {
            p.circle_stroke(c, 9.0 * u, s);
            p.add(line(&[(12.0, 7.0), (12.0, 12.0), (15.5, 14.0)]));
        }
        Glyph::External => {
            p.add(line(&[(18.0, 13.0), (18.0, 20.0), (4.0, 20.0), (4.0, 6.0), (11.0, 6.0)]));
            p.add(line(&[(15.0, 3.0), (21.0, 3.0), (21.0, 9.0)]));
            p.line_segment([pt(10.0, 14.0), pt(21.0, 3.0)], s);
        }
        Glyph::Check => {
            p.add(line(&[(4.0, 12.5), (9.5, 18.0), (20.0, 6.5)]));
        }
        Glyph::Close => {
            p.line_segment([pt(6.0, 6.0), pt(18.0, 18.0)], s);
            p.line_segment([pt(18.0, 6.0), pt(6.0, 18.0)], s);
        }
        Glyph::ChevronDown => {
            p.add(line(&[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)]));
        }
        Glyph::ChevronUp => {
            p.add(line(&[(6.0, 15.0), (12.0, 9.0), (18.0, 15.0)]));
        }
        Glyph::ChevronLeft => {
            p.add(line(&[(15.0, 6.0), (9.0, 12.0), (15.0, 18.0)]));
        }
        Glyph::ChevronRight => {
            p.add(line(&[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)]));
        }
        Glyph::Shield => {
            p.add(line(&[
                (12.0, 2.5),
                (20.0, 5.5),
                (20.0, 11.5),
                (18.0, 16.5),
                (12.0, 21.5),
                (6.0, 16.5),
                (4.0, 11.5),
                (4.0, 5.5),
                (12.0, 2.5),
            ]));
        }
        Glyph::Cup => {
            p.add(line(&[(4.0, 9.0), (17.0, 9.0), (17.0, 17.0), (15.0, 20.0), (6.0, 20.0), (4.0, 17.0), (4.0, 9.0)]));
            p.add(line(&[(17.0, 11.0), (20.0, 11.0), (20.0, 15.0), (17.0, 15.0)]));
            p.line_segment([pt(8.0, 3.0), pt(8.0, 6.0)], s);
            p.line_segment([pt(12.0, 3.0), pt(12.0, 6.0)], s);
        }
        Glyph::Sliders => {
            for (y, x) in [(6.0, 15.0), (12.0, 8.0), (18.0, 13.0)] {
                p.line_segment([pt(3.0, y), pt(21.0, y)], s);
                p.circle_filled(pt(x, y), 2.4 * u, color);
            }
        }
        Glyph::Gauge => {
            let pts: Vec<(f32, f32)> = (0..=24)
                .map(|i| {
                    let a = std::f32::consts::PI * (0.8 + 1.4 * i as f32 / 24.0);
                    (12.0 + 9.0 * a.cos(), 14.0 + 9.0 * a.sin())
                })
                .collect();
            p.add(line(&pts));
            p.line_segment([pt(12.0, 14.0), pt(16.5, 9.0)], s);
        }
        Glyph::Key => {
            p.circle_stroke(pt(8.0, 15.0), 4.5 * u, s);
            p.add(line(&[(11.2, 11.8), (20.0, 3.0)]));
            p.add(line(&[(16.0, 7.0), (19.0, 10.0)]));
        }
        Glyph::Palette => {
            p.circle_stroke(c, 9.0 * u, s);
            for (x, y) in [(8.0, 9.0), (12.5, 7.0), (16.5, 10.0)] {
                p.circle_filled(pt(x, y), 1.6 * u, color);
            }
            p.circle_filled(pt(14.5, 15.5), 2.2 * u, color);
        }
        Glyph::Brush => {
            p.add(line(&[(20.0, 3.0), (10.0, 13.0)]));
            p.add(line(&[
                (10.0, 13.0),
                (7.0, 13.5),
                (5.0, 16.0),
                (4.0, 21.0),
                (9.0, 20.0),
                (11.0, 17.5),
                (11.0, 14.0),
            ]));
        }
        Glyph::Gamepad => {
            p.rect_stroke(
                Rect::from_min_max(pt(2.5, 7.0), pt(21.5, 18.0)),
                CornerRadius::same((5.0 * u) as u8),
                s,
                egui::StrokeKind::Middle,
            );
            p.line_segment([pt(7.0, 10.5), pt(7.0, 14.5)], s);
            p.line_segment([pt(5.0, 12.5), pt(9.0, 12.5)], s);
            p.circle_filled(pt(15.5, 11.5), 1.2 * u, color);
            p.circle_filled(pt(17.5, 13.8), 1.2 * u, color);
        }
        Glyph::Box => {
            p.add(line(&[(12.0, 3.0), (20.5, 7.5), (20.5, 16.5), (12.0, 21.0), (3.5, 16.5), (3.5, 7.5), (12.0, 3.0)]));
            p.add(line(&[(3.5, 7.5), (12.0, 12.0), (20.5, 7.5)]));
            p.line_segment([pt(12.0, 12.0), pt(12.0, 21.0)], s);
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
        BUTTON()
    } else if resp.hovered() {
        RAISED()
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(255), bg);
    let color = if selected {
        BRAND()
    } else if resp.hovered() {
        HEADING()
    } else {
        TEXT()
    };
    glyph(ui, Rect::from_center_size(rect.center(), Vec2::splat(20.0)), g, color);
    resp
}

/// Filled square icon button (settings, folder, more...).
pub fn icon_button(ui: &mut Ui, g: Glyph, size: f32, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let resp = resp.on_hover_text(tooltip).on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().rect_filled(rect, CornerRadius::same(12), if resp.hovered() { BUTTON_HOVER() } else { BUTTON() });
    glyph(ui, Rect::from_center_size(rect.center(), Vec2::splat(size * 0.45)), g, HEADING());
    resp
}

/// Green Play button with a triangle.
pub fn play_button(ui: &mut Ui, height: f32, label: &str, enabled: bool) -> Response {
    let font = bold_font(if height >= 44.0 { 16.0 } else { 14.0 });
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, ON_BRAND());
    let icon = height * 0.38;
    let w = galley.size().x + icon + height * 0.8 + 6.0;
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(w, height), if enabled { Sense::click() } else { Sense::hover() });
    if enabled {
        brand_rect(ui, rect, CornerRadius::same(12), resp.hovered());
    } else {
        ui.painter().rect_filled(rect, CornerRadius::same(12), BRAND_BG());
    }
    let start = rect.center().x - (icon + 6.0 + galley.size().x) / 2.0;
    glyph(
        ui,
        Rect::from_min_size(egui::pos2(start, rect.center().y - icon / 2.0), Vec2::splat(icon)),
        Glyph::Play,
        ON_BRAND(),
    );
    ui.painter().galley(egui::pos2(start + icon + 6.0, rect.center().y - galley.size().y / 2.0), galley, ON_BRAND());
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Round green play button drawn over an icon (library cards on hover).
pub fn play_overlay(ui: &Ui, center: egui::Pos2, radius: f32, hovered: bool) {
    brand_rect(
        ui,
        Rect::from_center_size(center, Vec2::splat(radius * 2.0)),
        CornerRadius::same(radius as u8),
        hovered,
    );
    let r = radius * 0.9;
    glyph(ui, Rect::from_center_size(center + Vec2::new(r * 0.08, 0.0), Vec2::splat(r)), Glyph::Play, ON_BRAND());
}

/// Text input with a search glyph inside it.
pub fn search_box(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let r = ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(RichText::new(hint).color(FAINT()))
            .desired_width(width)
            .margin(egui::Margin { left: 38, right: 12, top: 10, bottom: 10 })
            .background_color(RAISED()),
    );
    let g = Rect::from_min_size(egui::pos2(r.rect.left() + 13.0, r.rect.center().y - 8.0), Vec2::splat(16.0));
    glyph(ui, g, Glyph::Search, SECONDARY());
    r
}

pub fn human(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{:.1}K", n as f64 / 1e3),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

/// A glyph sized to sit inline with text.
pub fn inline_glyph(ui: &mut Ui, g: Glyph, size: f32, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    glyph(ui, r, g, color);
}

/// Button with a leading glyph, in the gray style or as a green outline.
pub fn glyph_button(ui: &mut Ui, g: Glyph, text: &str, outline: bool, enabled: bool) -> Response {
    let font = bold_font(14.0);
    let fg = if !enabled {
        FAINT()
    } else if outline {
        BRAND()
    } else {
        HEADING()
    };
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let h = 36.0;
    let w = galley.size().x + 16.0 + 8.0 + 28.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), if enabled { Sense::click() } else { Sense::hover() });
    let hovered = resp.hovered() && enabled;
    if outline {
        let fill = if hovered { BRAND_BG() } else { Color32::TRANSPARENT };
        ui.painter().rect(
            rect,
            CornerRadius::same(12),
            fill,
            Stroke::new(1.5, if enabled { BRAND() } else { DIVIDER() }),
            egui::StrokeKind::Inside,
        );
    } else {
        ui.painter().rect_filled(rect, CornerRadius::same(12), if hovered { BUTTON_HOVER() } else { BUTTON() });
    }
    glyph(ui, Rect::from_min_size(egui::pos2(rect.left() + 14.0, rect.center().y - 8.0), Vec2::splat(16.0)), g, fg);
    ui.painter().galley(egui::pos2(rect.left() + 38.0, rect.center().y - galley.size().y / 2.0), galley, fg);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// "Label: value" dropdown button in Modrinth's style; returns the response to attach a menu to.
pub fn dropdown(ui: &mut Ui, label: &str, value: &str, width: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 38.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().rect_filled(rect, CornerRadius::same(12), if resp.hovered() { BUTTON() } else { RAISED() });
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &format!("{label}: "),
        0.0,
        egui::TextFormat { font_id: bold_font(14.0), color: HEADING(), ..Default::default() },
    );
    job.append(value, 0.0, egui::TextFormat { font_id: bold_font(14.0), color: SECONDARY(), ..Default::default() });
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(egui::pos2(rect.left() + 14.0, rect.center().y - galley.size().y / 2.0), galley, HEADING());
    glyph(
        ui,
        Rect::from_min_size(egui::pos2(rect.right() - 30.0, rect.center().y - 8.0), Vec2::splat(16.0)),
        Glyph::ChevronDown,
        SECONDARY(),
    );
    resp
}

/// Settings row: title and description on the left, a control on the right.
pub fn setting_row(ui: &mut Ui, title: &str, desc: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let w = ui.available_width();
        ui.allocate_ui_with_layout(Vec2::new(w - 220.0, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(bold(title, 16.0));
            if !desc.is_empty() {
                ui.label(RichText::new(desc).color(SECONDARY()));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
    ui.add_space(14.0);
}

/// Hue/saturation wheel with a brightness bar. Returns (changed, released):
/// `changed` while the color moves, `released` when a drag ends, to save then.
pub fn color_wheel(ui: &mut Ui, tex: &mut Option<TextureHandle>, rgb: &mut [u8; 3], size: f32) -> (bool, bool) {
    use egui::ecolor::Hsva;
    let tex = tex.get_or_insert_with(|| {
        let n = 256usize;
        let mut px = Vec::with_capacity(n * n);
        for y in 0..n {
            for x in 0..n {
                let dx = (x as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                let dy = (y as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                let r = (dx * dx + dy * dy).sqrt();
                let h = (dy.atan2(dx) / std::f32::consts::TAU).rem_euclid(1.0);
                let [cr, cg, cb] = Hsva::new(h, r.min(1.0), 1.0, 1.0).to_srgb();
                // Soft edge so the circle isn't jagged.
                let a = ((1.0 - r) * n as f32 / 2.0).clamp(0.0, 1.0);
                px.push(Color32::from_rgba_unmultiplied(cr, cg, cb, (a * 255.0) as u8));
            }
        }
        ui.ctx().load_texture("color-wheel", egui::ColorImage::new([n, n], px), egui::TextureOptions::LINEAR)
    });
    let mut hsv = Hsva::from_srgb(*rgb);
    let mut changed = false;
    let mut released = false;
    ui.horizontal(|ui| {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click_and_drag());
        let c = rect.center();
        let rad = size / 2.0;
        ui.painter().image(
            tex.id(),
            rect,
            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        // Darken the wheel to show the current brightness.
        ui.painter().circle_filled(c, rad, Color32::from_black_alpha(((1.0 - hsv.v) * 255.0) as u8));
        if let Some(p) = resp.interact_pointer_pos() {
            let d = p - c;
            hsv.h = (d.y.atan2(d.x) / std::f32::consts::TAU).rem_euclid(1.0);
            hsv.s = (d.length() / rad).min(1.0);
            if hsv.v < 0.15 {
                hsv.v = 1.0;
            }
            changed = true;
        }
        released |= resp.drag_stopped() || resp.clicked();
        let ang = hsv.h * std::f32::consts::TAU;
        let m = c + Vec2::new(ang.cos(), ang.sin()) * hsv.s * rad;
        let [r, g, b] = hsv.to_srgb();
        ui.painter().circle(m, 8.0, Color32::from_rgb(r, g, b), Stroke::new(2.5, Color32::WHITE));
        ui.add_space(14.0);
        // Brightness bar.
        let (bar, resp) = ui.allocate_exact_size(Vec2::new(22.0, size), Sense::click_and_drag());
        let full = Hsva::new(hsv.h, hsv.s, 1.0, 1.0).to_srgb();
        let steps = 32;
        for i in 0..steps {
            let t0 = i as f32 / steps as f32;
            let t1 = (i + 1) as f32 / steps as f32;
            let v = 1.0 - (t0 + t1) / 2.0;
            let col =
                Color32::from_rgb((full[0] as f32 * v) as u8, (full[1] as f32 * v) as u8, (full[2] as f32 * v) as u8);
            let r = Rect::from_min_max(
                egui::pos2(bar.left(), bar.top() + t0 * bar.height()),
                egui::pos2(bar.right(), bar.top() + t1 * bar.height() + 0.5),
            );
            ui.painter().rect_filled(r, 0.0, col);
        }
        ui.painter().rect_stroke(bar, CornerRadius::same(4), Stroke::new(1.0, DIVIDER()), egui::StrokeKind::Outside);
        if let Some(p) = resp.interact_pointer_pos() {
            hsv.v = (1.0 - (p.y - bar.top()) / bar.height()).clamp(0.0, 1.0);
            changed = true;
        }
        released |= resp.drag_stopped() || resp.clicked();
        let y = bar.top() + (1.0 - hsv.v) * bar.height();
        ui.painter().rect_stroke(
            Rect::from_min_max(egui::pos2(bar.left() - 3.0, y - 3.0), egui::pos2(bar.right() + 3.0, y + 3.0)),
            CornerRadius::same(3),
            Stroke::new(2.0, Color32::WHITE),
            egui::StrokeKind::Middle,
        );
    });
    if changed {
        *rgb = hsv.to_srgb();
    }
    (changed, released)
}

/// Round color swatch button.
pub fn swatch(ui: &mut Ui, color: Color32, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().circle_filled(rect.center(), 12.0, color);
    if selected || resp.hovered() {
        ui.painter().circle_stroke(rect.center(), 14.0, Stroke::new(2.0, if selected { HEADING() } else { DIVIDER() }));
    }
    resp
}

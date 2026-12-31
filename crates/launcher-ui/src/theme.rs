use gpui::{Rgba, px, Pixels};
use launcher_core::{AccentColor, ThemeMode, UiScale};

pub const UI_FONT_FAMILY: &str = "Sora";

pub fn accent_rgb(color: AccentColor) -> Rgba {
    match color {
        AccentColor::Blue => gpui::rgb(0x1a9fff),
        AccentColor::Purple => gpui::rgb(0x8b5cf6),
        AccentColor::Green => gpui::rgb(0x22c55e),
        AccentColor::Gold => gpui::rgb(0xd4a017),
        AccentColor::Rose => gpui::rgb(0xec4899),
        AccentColor::Cyan => gpui::rgb(0x14b8a6),
    }
    .into()
}

fn lighten(color: Rgba, amount: f32) -> Rgba {
    Rgba {
        r: color.r + (1.0 - color.r) * amount,
        g: color.g + (1.0 - color.g) * amount,
        b: color.b + (1.0 - color.b) * amount,
        a: 1.0,
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub bg_base: Rgba,
    pub bg_base_hover: Rgba,
    pub bg_surface: Rgba,
    pub bg_surface_hover: Rgba,
    pub bg_elevated: Rgba,
    pub bg_card: Rgba,
    pub bg_card_hover: Rgba,
    pub bg_overlay: Rgba,
    pub bg_scrim: Rgba,
    pub bg_glass: Rgba,
    pub bg_glass_strong: Rgba,
    pub bg_button: Rgba,
    pub bg_button_hover: Rgba,
    pub accent_blue: Rgba,
    pub accent_blue_soft: Rgba,
    pub accent_green: Rgba,
    pub accent_amber: Rgba,
    pub accent_red: Rgba,
    pub border_subtle: Rgba,
    pub border_focus: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub scale: f32,
    pub is_light: bool,
}

impl Theme {
    pub fn new(ui_scale: UiScale, accent_color: AccentColor, mode: ThemeMode) -> Self {
        let accent = accent_rgb(accent_color);
        let is_light = mode == ThemeMode::Light;
        let (bg_base, bg_base_hover, bg_surface, bg_surface_hover, bg_elevated, bg_card, bg_card_hover, bg_overlay, bg_scrim, bg_glass, bg_glass_strong, border_subtle, border_focus, text_primary, text_secondary, text_muted) =
            match mode {
                ThemeMode::Charcoal => (
                    gpui::rgb(0x0d1117).into(),
                    gpui::rgb(0x101d30).into(),
                    gpui::rgb(0x131a24).into(),
                    gpui::rgb(0x17263a).into(),
                    gpui::rgb(0x1b2432).into(),
                    gpui::rgb(0x18202c).into(),
                    gpui::rgb(0x222d3d).into(),
                    gpui::rgba(0x070a0fe6),
                    gpui::rgba(0x060a12cc),
                    gpui::rgba(0x0b1017cc),
                    gpui::rgba(0x0b1017d9),
                    gpui::rgba(0xffffff1a),
                    lighten(accent, 0.35),
                    gpui::rgb(0xf1f5f9).into(),
                    gpui::rgb(0x94a3b8).into(),
                    gpui::rgb(0x64748b).into(),
                ),
                ThemeMode::Black => (
                    gpui::rgb(0x000000).into(),
                    gpui::rgb(0x000000).into(),
                    gpui::rgb(0x000000).into(),
                    gpui::rgb(0x000000).into(),
                    gpui::rgb(0x000000).into(),
                    gpui::rgb(0x000000).into(),
                    gpui::rgb(0x000000).into(),
                    gpui::rgba(0x000000f0),
                    gpui::rgba(0x000000cc),
                    gpui::rgba(0x000000cc),
                    gpui::rgba(0x000000ee),
                    gpui::rgba(0xffffff1f),
                    lighten(accent, 0.35),
                    gpui::rgb(0xffffff).into(),
                    gpui::rgb(0xa1a1aa).into(),
                    gpui::rgb(0x71717a).into(),
                ),
                ThemeMode::Light => (
                    gpui::rgb(0xeef2f7).into(),
                    gpui::rgb(0xe2e8f0).into(),
                    gpui::rgb(0xffffff).into(),
                    gpui::rgb(0xf1f5f9).into(),
                    gpui::rgb(0xffffff).into(),
                    gpui::rgb(0xf8fafc).into(),
                    gpui::rgb(0xe2e8f0).into(),
                    gpui::rgba(0x0b101780),
                    gpui::rgba(0xf4f7fbeb),
                    gpui::rgba(0xffffffe0),
                    gpui::rgba(0xfffffff2),
                    gpui::rgba(0x0f172a26),
                    accent,
                    gpui::rgb(0x0f172a).into(),
                    gpui::rgb(0x475569).into(),
                    gpui::rgb(0x64748b).into(),
                ),
            };

        Self {
            bg_base,
            bg_base_hover,
            bg_surface,
            bg_surface_hover,
            bg_elevated,
            bg_card,
            bg_card_hover,
            bg_overlay,
            bg_scrim,
            bg_glass,
            bg_glass_strong,
            bg_button: match mode {
                ThemeMode::Charcoal => gpui::rgb(0x1a2330).into(),
                ThemeMode::Black => gpui::rgb(0x000000).into(),
                ThemeMode::Light => gpui::rgb(0xf1f5f9).into(),
            },
            bg_button_hover: match mode {
                ThemeMode::Charcoal => gpui::rgb(0x222d3d).into(),
                ThemeMode::Black => gpui::rgb(0x15171b).into(),
                ThemeMode::Light => gpui::rgb(0xe2e8f0).into(),
            },
            accent_blue: accent,
            accent_blue_soft: accent.opacity(if is_light { 0.16 } else { 0.2 }),
            accent_green: gpui::rgb(if is_light { 0x16a34a } else { 0x22c55e }).into(),
            accent_amber: gpui::rgb(0xf59e0b).into(),
            accent_red: gpui::rgb(0xef4444).into(),
            border_subtle,
            border_focus,
            text_primary,
            text_secondary,
            text_muted,
            scale: ui_scale.factor(),
            is_light,
        }
    }

    pub fn s(&self, base: f32) -> Pixels {
        px(base * self.scale)
    }
}

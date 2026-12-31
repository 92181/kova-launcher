use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub struct EmbeddedAssets;

const FILES: &[&str] = &[
    "kova-logo.svg",
    "fallback-cover.svg",
    "fallback-hero.svg",
    "store-steam.svg",
    "store-gog.svg",
    "store-epic.svg",
    "gamepad.svg",
    "keyboard-mouse.svg",
    "power.svg",
    "glyph-a.svg",
    "glyph-b.svg",
    "glyph-x.svg",
    "glyph-y.svg",
    "icon-library.svg",
    "icon-downloads.svg",
    "icon-settings.svg",
    "icon-search.svg",
    "icon-sort.svg",
    "icon-sync.svg",
    "icon-star.svg",
    "icon-play.svg",
    "icon-heart.svg",
    "icon-trash.svg",
    "icon-close.svg",
    "icon-cloud.svg",
    "icon-drive.svg",
    "icon-sliders.svg",
    "icon-display.svg",
    "icon-palette.svg",
    "icon-pause.svg",
    "icon-check.svg",
    "icon-eye.svg",
    "icon-eye-off.svg",
    "dropdown-arrow.svg",
    "icon-compatibility.svg",
    "icon-exit.svg",
    "icon-moon.svg",
    "icon-restart.svg",
];

macro_rules! asset_bytes {
    ($path:literal) => {
        Some(include_bytes!(concat!("../../../assets/", $path)))
    };
}

impl AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes: Option<&'static [u8]> = match path {
            "kova-logo.svg" => asset_bytes!("kova-logo.svg"),
            "fallback-cover.svg" => asset_bytes!("fallback-cover.svg"),
            "fallback-hero.svg" => asset_bytes!("fallback-hero.svg"),
            "store-steam.svg" => asset_bytes!("store-steam.svg"),
            "store-gog.svg" => asset_bytes!("store-gog.svg"),
            "store-epic.svg" => asset_bytes!("store-epic.svg"),
            "gamepad.svg" => asset_bytes!("gamepad.svg"),
            "keyboard-mouse.svg" => asset_bytes!("keyboard-mouse.svg"),
            "power.svg" => asset_bytes!("power.svg"),
            "glyph-a.svg" => asset_bytes!("glyph-a.svg"),
            "glyph-b.svg" => asset_bytes!("glyph-b.svg"),
            "glyph-x.svg" => asset_bytes!("glyph-x.svg"),
            "glyph-y.svg" => asset_bytes!("glyph-y.svg"),
            "icon-library.svg" => asset_bytes!("icon-library.svg"),
            "icon-downloads.svg" => asset_bytes!("icon-downloads.svg"),
            "icon-settings.svg" => asset_bytes!("icon-settings.svg"),
            "icon-search.svg" => asset_bytes!("icon-search.svg"),
            "icon-sort.svg" => asset_bytes!("icon-sort.svg"),
            "icon-sync.svg" => asset_bytes!("icon-sync.svg"),
            "icon-star.svg" => asset_bytes!("icon-star.svg"),
            "icon-play.svg" => asset_bytes!("icon-play.svg"),
            "icon-heart.svg" => asset_bytes!("icon-heart.svg"),
            "icon-trash.svg" => asset_bytes!("icon-trash.svg"),
            "icon-close.svg" => asset_bytes!("icon-close.svg"),
            "icon-cloud.svg" => asset_bytes!("icon-cloud.svg"),
            "icon-drive.svg" => asset_bytes!("icon-drive.svg"),
            "icon-sliders.svg" => asset_bytes!("icon-sliders.svg"),
            "icon-display.svg" => asset_bytes!("icon-display.svg"),
            "icon-palette.svg" => asset_bytes!("icon-palette.svg"),
            "icon-pause.svg" => asset_bytes!("icon-pause.svg"),
            "icon-check.svg" => asset_bytes!("icon-check.svg"),
            "icon-eye.svg" => asset_bytes!("icon-eye.svg"),
            "icon-eye-off.svg" => asset_bytes!("icon-eye-off.svg"),
            "dropdown-arrow.svg" => asset_bytes!("dropdown-arrow.svg"),
            "icon-compatibility.svg" => asset_bytes!("icon-compatibility.svg"),
            "icon-exit.svg" => asset_bytes!("icon-exit.svg"),
            "icon-moon.svg" => asset_bytes!("icon-moon.svg"),
            "icon-restart.svg" => asset_bytes!("icon-restart.svg"),
            _ => None,
        };
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(FILES.iter().map(|f| SharedString::from(*f)).collect())
    }
}

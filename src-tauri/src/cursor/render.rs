// ---------------- 光标渲染配置 ----------------

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CursorRenderConfig {
    pub enabled: bool,
    pub show_cursor: bool,
    pub size: f64,
    pub sway: f64,
    pub idle_hide: bool,
    pub click_play: bool,
    pub click_effect: u32,
    pub effect_color: String,
    pub effect_size: f64,
    pub effect_opacity: f64,
    pub effect_duration: f64,
    pub click_zoom: bool,
    pub click_zoom_strength: f64,
    pub bounce_speed: f64,
    pub sprite_w: u32,
    pub sprite_h: u32,
    pub hotspot_x: f64,
    pub hotspot_y: f64,
    pub sprite_b64: String,
}

impl Default for CursorRenderConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            show_cursor: true,
            size: 35.0,
            sway: 20.0,
            idle_hide: true,
            click_play: true,
            click_effect: 2,
            effect_color: "#3363b6".into(),
            effect_size: 30.0,
            effect_opacity: 100.0,
            effect_duration: 35.0,
            click_zoom: true,
            click_zoom_strength: 30.0,
            bounce_speed: 35.0,
            sprite_w: 0,
            sprite_h: 0,
            hotspot_x: 0.0,
            hotspot_y: 0.0,
            sprite_b64: String::new(),
        }
    }
}

pub(crate) fn parse_hex_rgb(hex: &str) -> (f32, f32, f32) {
    let h = hex.trim().trim_start_matches('#');
    let full = if h.len() == 3 {
        h.chars().flat_map(|c| [c, c]).collect::<String>()
    } else {
        h.to_owned()
    };
    if full.len() != 6 {
        return (0x33 as f32, 0x63 as f32, 0xb6 as f32);
    }
    let r = u8::from_str_radix(&full[0..2], 16).unwrap_or(0x33) as f32;
    let g = u8::from_str_radix(&full[2..4], 16).unwrap_or(0x63) as f32;
    let b = u8::from_str_radix(&full[4..6], 16).unwrap_or(0xb6) as f32;
    (r, g, b)
}

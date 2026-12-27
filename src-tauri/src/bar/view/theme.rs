use super::super::ffi::argb_a;
use std::sync::atomic::{AtomicU8, Ordering};

/// 与前端 `recordly:theme` 一一对应的三套主题
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThemeKind {
    Light,
    Dark,
    Midnight,
}

static THEME: AtomicU8 = AtomicU8::new(0);

impl ThemeKind {
    pub(crate) fn from_name(name: &str) -> Self {
        match name.trim() {
            "dark" => Self::Dark,
            "midnight" => Self::Midnight,
            _ => Self::Light,
        }
    }

    pub(crate) fn store(self) {
        THEME.store(self as u8, Ordering::Relaxed);
    }

    pub(crate) fn current() -> Self {
        match THEME.load(Ordering::Relaxed) {
            1 => Self::Dark,
            2 => Self::Midnight,
            _ => Self::Light,
        }
    }
}

/// GDI+ 颜色（0xAARRGGBB）调色板
pub(crate) struct Palette {
    pub(crate) bar_bg: u32,
    pub(crate) border: u32,
    pub(crate) text: u32,
    pub(crate) muted: u32,
    pub(crate) danger: u32,
    pub(crate) warning: u32,
    pub(crate) accent: u32,
    pub(crate) hover: u32,
    pub(crate) danger_hover: u32,
    pub(crate) divider: u32,
}

pub(crate) fn palette(theme: ThemeKind) -> Palette {
    match theme {
        ThemeKind::Light => Palette {
            bar_bg: 0xFFFF_FFFF,
            border: 0xFFD8_E0EE,
            text: 0xFF16_233D,
            muted: 0xFF7C_8AA3,
            danger: 0xFFC7_3036,
            warning: 0xFFD9_8324,
            accent: 0xFF33_63B6,
            hover: argb_a(0x12, 0x33, 0x63, 0xB6),
            danger_hover: argb_a(0x16, 0xC7, 0x30, 0x36),
            divider: 0xFFDB_E2EF,
        },
        ThemeKind::Dark => Palette {
            bar_bg: 0xFF1A_2231,
            border: 0xFF2C_3850,
            text: 0xFFEE_F3FF,
            muted: 0xFF84_94B0,
            danger: 0xFFFF_4D55,
            warning: 0xFFF0_A441,
            accent: 0xFF5B_8CE8,
            hover: argb_a(0x1C, 0x5B, 0x8C, 0xE8),
            danger_hover: argb_a(0x26, 0xFF, 0x4D, 0x55),
            divider: 0xFF2C_3850,
        },
        ThemeKind::Midnight => Palette {
            bar_bg: 0xFF13_1C3A,
            border: 0xFF24_325C,
            text: 0xFFEA_F1FF,
            muted: 0xFF73_87B0,
            danger: 0xFFFF_5470,
            warning: 0xFFE6_A94B,
            accent: 0xFF4A_7FD4,
            hover: argb_a(0x20, 0x4A, 0x7F, 0xD4),
            danger_hover: argb_a(0x28, 0xFF, 0x54, 0x70),
            divider: 0xFF24_325C,
        },
    }
}

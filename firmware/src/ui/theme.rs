// Omni Design Tokens, Rounded-Corner Safe Geometry, and Shared Chrome

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, PrimitiveStyle, Rectangle, RoundedRectangle};

use crate::board;

pub const W: i32 = board::LCD_WIDTH as i32;
pub const H: i32 = board::LCD_HEIGHT as i32;
pub const CX: i32 = W / 2;

pub const BG_PURE: Rgb565 = Rgb565::BLACK;
pub const BG_DRAWER: Rgb565 = Rgb565::new(2, 4, 4);
pub const CARD_BG: Rgb565 = Rgb565::new(4, 8, 7);
pub const CARD_PRESSED: Rgb565 = Rgb565::new(7, 16, 12);
pub const ACCENT_CYAN: Rgb565 = Rgb565::new(6, 44, 31);
pub const ACCENT_MINT: Rgb565 = Rgb565::new(4, 38, 16);
pub const ACCENT_BLUE: Rgb565 = Rgb565::new(3, 24, 31);
pub const ACCENT_PURPLE: Rgb565 = Rgb565::new(18, 16, 31);
pub const ACCENT_AMBER: Rgb565 = Rgb565::new(28, 42, 6);
pub const ACCENT_RED: Rgb565 = Rgb565::new(24, 8, 8);
pub const TEXT_DIM: Rgb565 = Rgb565::new(15, 30, 17);
pub const TEXT_SOFT: Rgb565 = Rgb565::new(23, 48, 25);

/// Dynamic horizontal inset so cards curve gracefully inside the rounded AMOLED corners.
pub fn corner_inset(y: i32, h: i32) -> i32 {
    let top_dist = y;
    let bot_dist = H - (y + h);
    let edge = top_dist.min(bot_dist);
    if edge < 0 {
        26
    } else if edge < 52 {
        ((52 - edge) * 26) / 52
    } else {
        0
    }
}

/// Subtle top pull-down handle pill signaling the iOS Control Center.
pub fn draw_top_handle<D: DrawTarget<Color = Rgb565>>(d: &mut D) -> Result<(), D::Error> {
    RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(CX - 26, 12), Size::new(52, 4)),
        Size::new(2, 2),
    )
    .into_styled(PrimitiveStyle::with_fill(Rgb565::new(8, 16, 10)))
    .draw(d)
}

/// 4-dot watchOS page indicator centered in the bottom safe zone.
pub fn draw_page_dots<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    active_idx: usize,
) -> Result<(), D::Error> {
    let y = 484;
    let spacing = 16;
    let start_x = CX - (3 * spacing) / 2;
    for i in 0..4 {
        let x = start_x + i as i32 * spacing;
        let (r, color) = if i == active_idx {
            (4, Rgb565::WHITE)
        } else {
            (3, Rgb565::new(6, 12, 7))
        };
        Circle::new(Point::new(x - r, y - r), (r * 2) as u32)
            .into_styled(PrimitiveStyle::with_fill(color))
            .draw(d)?;
    }
    Ok(())
}

/// Deterministic rich squircle accent color for an app name without a custom icon.
pub fn app_accent_color(name: &str) -> Rgb565 {
    let mut h: u32 = 2166136261;
    for &b in name.as_bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    const PALETTE: [Rgb565; 6] = [
        Rgb565::new(3, 24, 31),  // Ocean Blue
        Rgb565::new(16, 14, 31), // Obsidian Violet
        Rgb565::new(3, 30, 14),  // Emerald
        Rgb565::new(26, 26, 4),  // Solar Amber
        Rgb565::new(24, 10, 16), // Coral Rose
        Rgb565::new(4, 32, 26),  // Teal
    ];
    PALETTE[(h as usize) % PALETTE.len()]
}

pub fn fmt_kb<'a>(buf: &'a mut [u8; 16], bytes: u32) -> &'a str {
    let mut p = 0usize;
    let kb = (bytes / 1024).max(1);
    push_u32(buf, &mut p, kb);
    for &b in b" KB" {
        if p < buf.len() {
            buf[p] = b;
            p += 1;
        }
    }
    core::str::from_utf8(&buf[..p]).unwrap_or("? KB")
}

pub fn push_u32(buf: &mut [u8], p: &mut usize, mut v: u32) {
    if v == 0 {
        if *p < buf.len() {
            buf[*p] = b'0';
            *p += 1;
        }
        return;
    }
    let mut d = [0u8; 10];
    let mut n = 0usize;
    while v > 0 && n < 10 {
        d[n] = b'0' + (v % 10) as u8;
        v /= 10;
        n += 1;
    }
    while n > 0 {
        n -= 1;
        if *p < buf.len() {
            buf[*p] = d[n];
            *p += 1;
        }
    }
}

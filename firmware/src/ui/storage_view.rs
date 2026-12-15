// Omni 32 MB Tiered Flash Slot Visualizer
// Displays Factory (Omni OS) + tiered OTA cache slots (e.g. 14M / 6M / 5M / 5M).
// Tapping any occupied slot boots it directly in ~0.3s (zero flash wear).

use embedded_graphics::mono_font::ascii::{FONT_8X13, FONT_10X20};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle, RoundedRectangle};
use embedded_graphics::text::{Alignment, Text};

use crate::i18n::{tr, Lang, TextKey};
use crate::peripherals::flash_manager::FlashManager;
use crate::ui::theme::{
    self, ACCENT_AMBER, ACCENT_CYAN, ACCENT_MINT, BG_PURE, CARD_BG, CX, H, TEXT_DIM, W,
};

const SLOT_START_Y: i32 = 108;

fn slot_metrics(count: usize) -> (i32, i32) {
    if count <= 4 {
        (68, 12)
    } else {
        (48, 8)
    }
}

/// Hit-test a tap on the Flash Map: returns `Some(slot_idx)` if an occupied slot was tapped.
pub fn tap_slot(x: u16, y: u16, fm: &FlashManager) -> Option<usize> {
    let xi = x as i32;
    let yi = y as i32;
    if xi < 24 || xi > W - 24 {
        return None;
    }
    let count = fm.ota_count();
    let (sh, gap) = slot_metrics(count);
    for i in 0..count {
        let sy = SLOT_START_Y + i as i32 * (sh + gap);
        if yi >= sy && yi < sy + sh && fm.meta.slots[i].occupied {
            return Some(i);
        }
    }
    None
}

pub fn render<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    lang: Lang,
    fm: &FlashManager,
    sd_mb: u64,
) -> Result<(), D::Error> {
    Rectangle::new(Point::zero(), Size::new(W as u32, H as u32))
        .into_styled(PrimitiveStyle::with_fill(BG_PURE))
        .draw(d)?;

    theme::draw_top_handle(d)?;
    Text::with_alignment(
        tr(lang, TextKey::PageFlash),
        Point::new(CX, 42),
        MonoTextStyle::new(&FONT_10X20, ACCENT_AMBER),
        Alignment::Center,
    )
    .draw(d)?;

    let white_sm = MonoTextStyle::new(&FONT_8X13, Rgb565::WHITE);
    let dim_sm = MonoTextStyle::new(&FONT_8X13, TEXT_DIM);

    // Factory Omni OS bar
    RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(28, 58), Size::new(354, 34)),
        Size::new(12, 12),
    )
    .into_styled(PrimitiveStyle::with_fill(Rgb565::new(3, 18, 22)))
    .draw(d)?;
    Text::with_alignment(
        tr(lang, TextKey::FlashOmniCore),
        Point::new(CX, 80),
        MonoTextStyle::new(&FONT_8X13, ACCENT_CYAN),
        Alignment::Center,
    )
    .draw(d)?;

    let count = fm.ota_count();
    let (sh, gap) = slot_metrics(count);

    for i in 0..count {
        let sy = SLOT_START_Y + i as i32 * (sh + gap);
        let inset = theme::corner_inset(sy, sh);
        let sx = 24 + inset;
        let sw = (W - 48 - inset * 2).max(200);
        let slot = &fm.meta.slots[i];
        let cap_bytes = fm.slot_size(i).max(1);
        let cap_mb = cap_bytes / (1024 * 1024);

        RoundedRectangle::with_equal_corners(
            Rectangle::new(Point::new(sx, sy), Size::new(sw as u32, sh as u32)),
            Size::new(16, 16),
        )
        .into_styled(PrimitiveStyle::with_fill(CARD_BG))
        .draw(d)?;

        if slot.occupied {
            let fill_w = (((slot.app_size as u64 * sw as u64) / cap_bytes as u64) as i32)
                .clamp(28, sw);
            RoundedRectangle::with_equal_corners(
                Rectangle::new(Point::new(sx, sy), Size::new(fill_w as u32, sh as u32)),
                Size::new(16, 16),
            )
            .into_styled(PrimitiveStyle::with_fill(Rgb565::new(3, 20, 11)))
            .draw(d)?;
        }

        let mid_y = sy + sh / 2 + 4;

        // Left: "S0 14M"
        let mut lbuf = [0u8; 16];
        let mut lp = 0usize;
        lbuf[lp] = b'S';
        lp += 1;
        lbuf[lp] = b'0' + i as u8;
        lp += 1;
        lbuf[lp] = b' ';
        lp += 1;
        theme::push_u32(&mut lbuf, &mut lp, cap_mb);
        if lp < lbuf.len() {
            lbuf[lp] = b'M';
            lp += 1;
        }
        let lstr = core::str::from_utf8(&lbuf[..lp]).unwrap_or("S0");
        Text::new(
            lstr,
            Point::new(sx + 14, mid_y),
            if slot.occupied {
                MonoTextStyle::new(&FONT_8X13, ACCENT_MINT)
            } else {
                dim_sm
            },
        )
        .draw(d)?;

        if slot.occupied {
            let name = slot.name_str().strip_suffix(".BIN").unwrap_or(slot.name_str());
            Text::new(name, Point::new(sx + 84, mid_y), white_sm).draw(d)?;
            let mut kbuf = [0u8; 16];
            let kstr = theme::fmt_kb(&mut kbuf, slot.app_size);
            Text::with_alignment(kstr, Point::new(sx + sw - 14, mid_y), white_sm, Alignment::Right)
                .draw(d)?;
        } else {
            Text::with_alignment(
                tr(lang, TextKey::StatusEmpty),
                Point::new(sx + sw - 14, mid_y),
                dim_sm,
                Alignment::Right,
            )
            .draw(d)?;
        }
    }

    // Bottom SD capacity summary
    let mut sdbuf = [0u8; 24];
    let mut p = 0usize;
    for &b in b"SD: " {
        sdbuf[p] = b;
        p += 1;
    }
    if sd_mb > 0 {
        theme::push_u32(&mut sdbuf, &mut p, sd_mb as u32);
        for &b in b" MB" {
            if p < sdbuf.len() {
                sdbuf[p] = b;
                p += 1;
            }
        }
    } else {
        for &b in b"NONE" {
            if p < sdbuf.len() {
                sdbuf[p] = b;
                p += 1;
            }
        }
    }
    let sd_str = core::str::from_utf8(&sdbuf[..p]).unwrap_or("SD");
    Text::with_alignment(sd_str, Point::new(CX, H - 40), dim_sm, Alignment::Center).draw(d)?;

    theme::draw_page_dots(d, 3)?;
    Ok(())
}

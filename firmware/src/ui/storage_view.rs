// Omni 32 MB Flash Slot Visualizer
// Displays Factory (Omni OS) + 6x 4 MB OTA cache slots (ota_0..ota_5).
// Tapping any occupied slot boots it directly in ~0.3s (zero flash wear).

use embedded_graphics::mono_font::ascii::{FONT_8X13, FONT_10X20};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle, RoundedRectangle};
use embedded_graphics::text::{Alignment, Text};

use crate::i18n::{tr, Lang, TextKey};
use crate::peripherals::flash_manager::{MAX_APP_BYTES, NUM_SLOTS, OmniMeta};
use crate::ui::theme::{
    self, ACCENT_AMBER, ACCENT_CYAN, ACCENT_MINT, BG_PURE, CARD_BG, CX, H, TEXT_DIM, W,
};

const SLOT_START_Y: i32 = 104;
const SLOT_H: i32 = 48;
const SLOT_GAP: i32 = 8;

/// Hit-test a tap on the Flash Map: returns `Some(slot_idx)` if an occupied slot was tapped.
pub fn tap_slot(x: u16, y: u16, meta: &OmniMeta) -> Option<usize> {
    let xi = x as i32;
    let yi = y as i32;
    if xi < 24 || xi > W - 24 {
        return None;
    }
    for i in 0..NUM_SLOTS {
        let sy = SLOT_START_Y + i as i32 * (SLOT_H + SLOT_GAP);
        if yi >= sy && yi < sy + SLOT_H && meta.slots[i].occupied {
            return Some(i);
        }
    }
    None
}

pub fn render<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    lang: Lang,
    meta: &OmniMeta,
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

    // 6x 4 MB OTA cache slots
    for i in 0..NUM_SLOTS {
        let sy = SLOT_START_Y + i as i32 * (SLOT_H + SLOT_GAP);
        let inset = theme::corner_inset(sy, SLOT_H);
        let sx = 24 + inset;
        let sw = (W - 48 - inset * 2).max(200);
        let slot = &meta.slots[i];

        RoundedRectangle::with_equal_corners(
            Rectangle::new(Point::new(sx, sy), Size::new(sw as u32, SLOT_H as u32)),
            Size::new(14, 14),
        )
        .into_styled(PrimitiveStyle::with_fill(CARD_BG))
        .draw(d)?;

        if slot.occupied {
            // Subtle fill bar showing size fraction of the 4 MB slot
            let fill_w = (((slot.app_size as u64 * sw as u64) / MAX_APP_BYTES as u64) as i32)
                .clamp(24, sw);
            RoundedRectangle::with_equal_corners(
                Rectangle::new(Point::new(sx, sy), Size::new(fill_w as u32, SLOT_H as u32)),
                Size::new(14, 14),
            )
            .into_styled(PrimitiveStyle::with_fill(Rgb565::new(3, 20, 11)))
            .draw(d)?;
        }

        // Left: "SLOT N"
        let mut lbuf = [0u8; 10];
        let mut lp = 0usize;
        for &b in tr(lang, TextKey::FlashSlotLabel).as_bytes() {
            if lp < lbuf.len() {
                lbuf[lp] = b;
                lp += 1;
            }
        }
        if lp + 2 <= lbuf.len() {
            lbuf[lp] = b' ';
            lp += 1;
            lbuf[lp] = b'0' + i as u8;
            lp += 1;
        }
        let lstr = core::str::from_utf8(&lbuf[..lp]).unwrap_or("SLOT");
        Text::new(lstr, Point::new(sx + 14, sy + 28), if slot.occupied { MonoTextStyle::new(&FONT_8X13, ACCENT_MINT) } else { dim_sm })
            .draw(d)?;

        if slot.occupied {
            let name = slot.name_str().strip_suffix(".BIN").unwrap_or(slot.name_str());
            Text::new(name, Point::new(sx + 84, sy + 28), white_sm).draw(d)?;
            let mut kbuf = [0u8; 16];
            let kstr = theme::fmt_kb(&mut kbuf, slot.app_size);
            Text::with_alignment(kstr, Point::new(sx + sw - 14, sy + 28), white_sm, Alignment::Right)
                .draw(d)?;
        } else {
            Text::with_alignment(
                tr(lang, TextKey::StatusEmpty),
                Point::new(sx + sw - 14, sy + 28),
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
    Text::with_alignment(
        core::str::from_utf8(&sdbuf[..p]).unwrap_or("SD"),
        Point::new(CX, 464),
        dim_sm,
        Alignment::Center,
    )
    .draw(d)?;

    theme::draw_page_dots(d, 3)?;
    Ok(())
}

// Sleek Flashing & Boot Progress Overlay

use embedded_graphics::mono_font::ascii::{FONT_8X13, FONT_10X20};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle, RoundedRectangle};
use embedded_graphics::text::{Alignment, Text};

use crate::i18n::{tr, Lang, TextKey};
use crate::peripherals::flash_manager::{FlashError, FlashStage};
use crate::ui::theme::{self, ACCENT_CYAN, ACCENT_MINT, ACCENT_RED, BG_PURE, CX, H, TEXT_DIM, W};

pub fn render_progress<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    lang: Lang,
    app_name: &str,
    stage: FlashStage,
    pct: u8,
) -> Result<(), D::Error> {
    Rectangle::new(Point::zero(), Size::new(W as u32, H as u32))
        .into_styled(PrimitiveStyle::with_fill(BG_PURE))
        .draw(d)?;

    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    let dim = MonoTextStyle::new(&FONT_8X13, TEXT_DIM);

    let stage_txt = match stage {
        FlashStage::Validating => tr(lang, TextKey::FlashValidating),
        FlashStage::Erasing => tr(lang, TextKey::FlashErasing),
        FlashStage::Writing => tr(lang, TextKey::FlashWriting),
        FlashStage::Booting => tr(lang, TextKey::FlashBooting),
    };

    Text::with_alignment(
        app_name,
        Point::new(CX, 178),
        white,
        Alignment::Center,
    )
    .draw(d)?;

    Text::with_alignment(
        stage_txt,
        Point::new(CX, 214),
        MonoTextStyle::new(&FONT_10X20, ACCENT_CYAN),
        Alignment::Center,
    )
    .draw(d)?;

    // Smooth pill progress bar
    let bx = 55i32;
    let bw = 300i32;
    let by = 248i32;
    let bh = 18i32;
    RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(bx, by), Size::new(bw as u32, bh as u32)),
        Size::new(9, 9),
    )
    .into_styled(PrimitiveStyle::with_fill(Rgb565::new(4, 9, 8)))
    .draw(d)?;

    let fw = ((pct.min(100) as i32 * bw) / 100).clamp(0, bw);
    if fw >= 14 {
        let col = if stage == FlashStage::Booting {
            ACCENT_MINT
        } else {
            ACCENT_CYAN
        };
        RoundedRectangle::with_equal_corners(
            Rectangle::new(Point::new(bx, by), Size::new(fw as u32, bh as u32)),
            Size::new(9, 9),
        )
        .into_styled(PrimitiveStyle::with_fill(col))
        .draw(d)?;
    }

    let mut pbuf = [0u8; 8];
    let mut p = 0usize;
    theme::push_u32(&mut pbuf, &mut p, pct as u32);
    pbuf[p] = b'%';
    p += 1;
    let pstr = core::str::from_utf8(&pbuf[..p]).unwrap_or("0%");
    Text::with_alignment(pstr, Point::new(CX, 304), white, Alignment::Center).draw(d)?;

    Text::with_alignment("OMNI OS", Point::new(CX, 440), dim, Alignment::Center).draw(d)?;
    Ok(())
}

pub fn render_error<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    lang: Lang,
    app_name: &str,
    err: FlashError,
) -> Result<(), D::Error> {
    Rectangle::new(Point::zero(), Size::new(W as u32, H as u32))
        .into_styled(PrimitiveStyle::with_fill(BG_PURE))
        .draw(d)?;

    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    let err_txt = match err {
        FlashError::InvalidMagic => tr(lang, TextKey::FlashErrMagic),
        FlashError::TooLarge => tr(lang, TextKey::FlashErrSize),
        FlashError::SdReadError => tr(lang, TextKey::FlashErrRead),
        FlashError::FlashWriteError | FlashError::NoPartitionTable => {
            tr(lang, TextKey::FlashErrWrite)
        }
    };

    RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(40, 175), Size::new(330, 140)),
        Size::new(22, 22),
    )
    .into_styled(PrimitiveStyle::with_fill(Rgb565::new(14, 4, 4)))
    .draw(d)?;

    Text::with_alignment(app_name, Point::new(CX, 222), white, Alignment::Center).draw(d)?;
    Text::with_alignment(
        err_txt,
        Point::new(CX, 266),
        MonoTextStyle::new(&FONT_10X20, ACCENT_RED),
        Alignment::Center,
    )
    .draw(d)?;
    Ok(())
}

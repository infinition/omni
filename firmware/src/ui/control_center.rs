// Omni iOS-style Pull-Down Control Center
// 2x2 quick toggles (CPU, SILENT, FACE, LANG) + live 1:1 VOL & LUX pill sliders
// + WIPE / SLEEP / REBOOT quick actions, all rounded-corner safe.

use embedded_graphics::mono_font::ascii::{FONT_8X13, FONT_10X20};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle, RoundedRectangle};
use embedded_graphics::text::{Alignment, Text};

use crate::i18n::{tr, Lang, TextKey};
use crate::ui::theme::{
    self, ACCENT_AMBER, ACCENT_BLUE, ACCENT_CYAN, ACCENT_MINT, ACCENT_PURPLE, ACCENT_RED,
    BG_DRAWER, CARD_BG, CX, H, TEXT_DIM, W,
};

const TILE_W: i32 = 170;
const TILE_H: i32 = 68;
const TILE_X1: i32 = 28;
const TILE_X2: i32 = 212;
const TILE_Y1: i32 = 58;
const TILE_Y2: i32 = 138;

const SLIDER_X: i32 = 28;
const SLIDER_W: i32 = 354;
const SLIDER_H: i32 = 54;
const VOL_SLIDER_Y: i32 = 224;
const BRI_SLIDER_Y: i32 = 292;

const ACT_Y: i32 = 368;
const ACT_H: i32 = 54;
const ACT_W: i32 = 100;
const ACT_X1: i32 = 42;
const ACT_X2: i32 = 155;
const ACT_X3: i32 = 268;

#[derive(Clone, Copy)]
pub struct ControlState {
    pub lang: Lang,
    pub hours: u8,
    pub minutes: u8,
    pub batt_present: bool,
    pub batt_pct: u8,
    pub charging: bool,
    pub cpu_mhz: u16,
    pub silent: bool,
    pub watchface_idx: u8,
    pub volume_pct: u8,
    pub brightness: u8,
    pub usb_host: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ControlAction {
    None,
    CycleCpu,
    ToggleSilent,
    CycleFace,
    ToggleLang,
    SetVolume(u8),
    SetBrightness(u8),
    WipeCache,
    SleepNow,
    RebootNow,
    Close,
}

pub fn slider_drag_action(x: u16, y: u16) -> Option<ControlAction> {
    let xi = x as i32;
    let yi = y as i32;
    if xi < SLIDER_X - 14 || xi > SLIDER_X + SLIDER_W + 14 {
        return None;
    }
    let rel = (xi - SLIDER_X).clamp(0, SLIDER_W) as u32;
    if yi >= VOL_SLIDER_Y - 8 && yi <= VOL_SLIDER_Y + SLIDER_H + 8 {
        let pct = ((rel * 100 + (SLIDER_W as u32 / 2)) / SLIDER_W as u32).min(100) as u8;
        return Some(ControlAction::SetVolume(pct));
    }
    if yi >= BRI_SLIDER_Y - 8 && yi <= BRI_SLIDER_Y + SLIDER_H + 8 {
        let bri = 0x18 + (rel * (0xFF - 0x18) as u32 / SLIDER_W as u32);
        return Some(ControlAction::SetBrightness(bri.min(255) as u8));
    }
    None
}

pub fn tap_action(x: u16, y: u16) -> ControlAction {
    if let Some(a) = slider_drag_action(x, y) {
        return a;
    }
    let xi = x as i32;
    let yi = y as i32;

    if yi >= TILE_Y1 && yi <= TILE_Y1 + TILE_H {
        if xi >= TILE_X1 && xi <= TILE_X1 + TILE_W {
            return ControlAction::CycleCpu;
        }
        if xi >= TILE_X2 && xi <= TILE_X2 + TILE_W {
            return ControlAction::ToggleSilent;
        }
    }
    if yi >= TILE_Y2 && yi <= TILE_Y2 + TILE_H {
        if xi >= TILE_X1 && xi <= TILE_X1 + TILE_W {
            return ControlAction::CycleFace;
        }
        if xi >= TILE_X2 && xi <= TILE_X2 + TILE_W {
            return ControlAction::ToggleLang;
        }
    }
    if yi >= ACT_Y && yi <= ACT_Y + ACT_H {
        if xi >= ACT_X1 && xi <= ACT_X1 + ACT_W {
            return ControlAction::WipeCache;
        }
        if xi >= ACT_X2 && xi <= ACT_X2 + ACT_W {
            return ControlAction::SleepNow;
        }
        if xi >= ACT_X3 && xi <= ACT_X3 + ACT_W {
            return ControlAction::RebootNow;
        }
    }
    if yi >= 438 {
        return ControlAction::Close;
    }
    ControlAction::None
}

pub fn render<D: DrawTarget<Color = Rgb565>>(d: &mut D, st: &ControlState) -> Result<(), D::Error> {
    Rectangle::new(Point::zero(), Size::new(W as u32, H as u32))
        .into_styled(PrimitiveStyle::with_fill(BG_DRAWER))
        .draw(d)?;

    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    let white_sm = MonoTextStyle::new(&FONT_8X13, Rgb565::WHITE);
    let dim_sm = MonoTextStyle::new(&FONT_8X13, TEXT_DIM);
    let dark_txt = MonoTextStyle::new(&FONT_10X20, BG_DRAWER);

    // Top safe header
    let mut tbuf = [0u8; 5];
    tbuf[0] = b'0' + (st.hours / 10) % 10;
    tbuf[1] = b'0' + st.hours % 10;
    tbuf[2] = b':';
    tbuf[3] = b'0' + (st.minutes / 10) % 10;
    tbuf[4] = b'0' + st.minutes % 10;
    let tstr = core::str::from_utf8(&tbuf).unwrap_or("00:00");
    Text::with_alignment(tstr, Point::new(104, 36), white, Alignment::Center).draw(d)?;

    if st.usb_host {
        Text::with_alignment(
            "STUDIO",
            Point::new(CX, 35),
            MonoTextStyle::new(&FONT_8X13, ACCENT_CYAN),
            Alignment::Center,
        )
        .draw(d)?;
    }

    let mut bbuf = [0u8; 8];
    let (bstr, bcol) = if !st.batt_present {
        ("USB", ACCENT_CYAN)
    } else {
        let mut p = 0usize;
        theme::push_u32(&mut bbuf, &mut p, st.batt_pct as u32);
        bbuf[p] = b'%';
        p += 1;
        if st.charging && p < bbuf.len() {
            bbuf[p] = b'+';
            p += 1;
        }
        let col = if st.charging {
            ACCENT_MINT
        } else if st.batt_pct <= 20 {
            ACCENT_RED
        } else {
            Rgb565::WHITE
        };
        (core::str::from_utf8(&bbuf[..p]).unwrap_or("?%"), col)
    };
    Text::with_alignment(
        bstr,
        Point::new(306, 36),
        MonoTextStyle::new(&FONT_10X20, bcol),
        Alignment::Center,
    )
    .draw(d)?;

    // Tile 1: CPU
    let cpu_bg = match st.cpu_mhz {
        240 => Rgb565::new(22, 16, 2),
        160 => Rgb565::new(2, 20, 18),
        _ => Rgb565::new(3, 18, 9),
    };
    let mut cbuf = [0u8; 8];
    let mut cp = 0usize;
    theme::push_u32(&mut cbuf, &mut cp, st.cpu_mhz as u32);
    for &b in b" MHz" {
        if cp < cbuf.len() {
            cbuf[cp] = b;
            cp += 1;
        }
    }
    let cstr = core::str::from_utf8(&cbuf[..cp]).unwrap_or("80 MHz");
    draw_tile(
        d,
        TILE_X1,
        TILE_Y1,
        cpu_bg,
        tr(st.lang, TextKey::CcCpu),
        cstr,
        white,
        white_sm,
        dim_sm,
        true,
    )?;

    // Tile 2: Silent Mode
    let is_silent = st.silent || st.volume_pct == 0;
    let sil_bg = if is_silent {
        Rgb565::new(20, 5, 5)
    } else {
        CARD_BG
    };
    let sil_sub = if is_silent {
        tr(st.lang, TextKey::CcOn)
    } else {
        tr(st.lang, TextKey::CcOff)
    };
    draw_tile(
        d,
        TILE_X2,
        TILE_Y1,
        sil_bg,
        tr(st.lang, TextKey::CcSilent),
        sil_sub,
        white,
        white_sm,
        dim_sm,
        is_silent,
    )?;

    // Tile 3: Watchface style
    let face_name = match st.watchface_idx {
        1 => tr(st.lang, TextKey::FaceChrono),
        2 => tr(st.lang, TextKey::FaceStudio),
        _ => tr(st.lang, TextKey::FaceSolaris),
    };
    draw_tile(
        d,
        TILE_X1,
        TILE_Y2,
        Rgb565::new(8, 12, 22),
        tr(st.lang, TextKey::CcFace),
        face_name,
        white,
        white_sm,
        dim_sm,
        true,
    )?;

    // Tile 4: Language EN / FR
    let lang_sub = match st.lang {
        Lang::Fr => "FR",
        Lang::En => "EN",
    };
    draw_tile(
        d,
        TILE_X2,
        TILE_Y2,
        Rgb565::new(10, 10, 20),
        tr(st.lang, TextKey::CcLang),
        lang_sub,
        white,
        white_sm,
        dim_sm,
        true,
    )?;

    // Slider 1: Volume
    let mut vbuf = [0u8; 6];
    let vstr = if st.volume_pct == 0 {
        tr(st.lang, TextKey::StatusSilent)
    } else {
        let mut p = 0usize;
        theme::push_u32(&mut vbuf, &mut p, st.volume_pct as u32);
        vbuf[p] = b'%';
        p += 1;
        core::str::from_utf8(&vbuf[..p]).unwrap_or("?%")
    };
    draw_pill_slider(
        d,
        VOL_SLIDER_Y,
        st.volume_pct,
        ACCENT_CYAN,
        tr(st.lang, TextKey::CcVol),
        vstr,
        white,
        dark_txt,
    )?;

    // Slider 2: Brightness
    let bri_pct = (((st.brightness as u32).saturating_sub(0x18) * 100) / (0xFF - 0x18) as u32).min(100) as u8;
    let mut lbuf = [0u8; 6];
    let mut lp = 0usize;
    theme::push_u32(&mut lbuf, &mut lp, bri_pct as u32);
    lbuf[lp] = b'%';
    lp += 1;
    let lstr = core::str::from_utf8(&lbuf[..lp]).unwrap_or("?%");
    draw_pill_slider(
        d,
        BRI_SLIDER_Y,
        bri_pct,
        ACCENT_AMBER,
        tr(st.lang, TextKey::CcLux),
        lstr,
        white,
        dark_txt,
    )?;

    // Action row: WIPE / SLEEP / REBOOT
    draw_action_pill(d, ACT_X1, ACCENT_PURPLE, tr(st.lang, TextKey::CcClearCache), white)?;
    draw_action_pill(d, ACT_X2, ACCENT_BLUE, tr(st.lang, TextKey::CcSleep), white)?;
    draw_action_pill(d, ACT_X3, Rgb565::new(16, 6, 6), tr(st.lang, TextKey::CcReboot), white)?;

    // Bottom handle
    RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(CX - 34, 456), Size::new(68, 6)),
        Size::new(3, 3),
    )
    .into_styled(PrimitiveStyle::with_fill(Rgb565::new(14, 28, 16)))
    .draw(d)?;

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_tile<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    x: i32,
    y: i32,
    bg: Rgb565,
    title: &str,
    sub: &str,
    white: MonoTextStyle<'_, Rgb565>,
    white_sm: MonoTextStyle<'_, Rgb565>,
    dim_sm: MonoTextStyle<'_, Rgb565>,
    active: bool,
) -> Result<(), D::Error> {
    RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(x, y), Size::new(TILE_W as u32, TILE_H as u32)),
        Size::new(18, 18),
    )
    .into_styled(PrimitiveStyle::with_fill(bg))
    .draw(d)?;
    let cx = x + TILE_W / 2;
    Text::with_alignment(title, Point::new(cx, y + 32), white, Alignment::Center).draw(d)?;
    Text::with_alignment(
        sub,
        Point::new(cx, y + 54),
        if active { white_sm } else { dim_sm },
        Alignment::Center,
    )
    .draw(d)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_pill_slider<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    y: i32,
    pct: u8,
    fill_col: Rgb565,
    label: &str,
    val_str: &str,
    light_txt: MonoTextStyle<'_, Rgb565>,
    dark_txt: MonoTextStyle<'_, Rgb565>,
) -> Result<(), D::Error> {
    RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(SLIDER_X, y), Size::new(SLIDER_W as u32, SLIDER_H as u32)),
        Size::new(18, 18),
    )
    .into_styled(PrimitiveStyle::with_fill(CARD_BG))
    .draw(d)?;
    let fill_w = ((pct.min(100) as i32 * SLIDER_W) / 100).clamp(0, SLIDER_W);
    if fill_w >= 20 {
        RoundedRectangle::with_equal_corners(
            Rectangle::new(Point::new(SLIDER_X, y), Size::new(fill_w as u32, SLIDER_H as u32)),
            Size::new(18, 18),
        )
        .into_styled(PrimitiveStyle::with_fill(fill_col))
        .draw(d)?;
    }
    let ty = y + SLIDER_H / 2 + 7;
    let l_style = if fill_w > 78 { dark_txt } else { light_txt };
    let r_style = if fill_w > SLIDER_W - 84 { dark_txt } else { light_txt };
    Text::new(label, Point::new(SLIDER_X + 18, ty), l_style).draw(d)?;
    Text::with_alignment(val_str, Point::new(SLIDER_X + SLIDER_W - 18, ty), r_style, Alignment::Right)
        .draw(d)?;
    Ok(())
}

fn draw_action_pill<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    x: i32,
    bg: Rgb565,
    label: &str,
    style: MonoTextStyle<'_, Rgb565>,
) -> Result<(), D::Error> {
    RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(x, ACT_Y), Size::new(ACT_W as u32, ACT_H as u32)),
        Size::new(16, 16),
    )
    .into_styled(PrimitiveStyle::with_fill(bg))
    .draw(d)?;
    Text::with_alignment(
        label,
        Point::new(x + ACT_W / 2, ACT_Y + ACT_H / 2 + 7),
        style,
        Alignment::Center,
    )
    .draw(d)?;
    Ok(())
}

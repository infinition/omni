// Omni Minimalist AMOLED Watchface with 3 Apple-inspired switchable faces:
// - 0: Solaris (big crisp centered digital + thin battery pill + clean negative space)
// - 1: Chrono  (classic OLED analog dial with crisp hands + date/battery sub-complications)
// - 2: Studio  (clean time + live maker telemetry pills: Cached Slots, SD GB, Battery/USB)

use embedded_graphics::mono_font::ascii::{FONT_8X13, FONT_10X20};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, Line, PrimitiveStyle, Rectangle, RoundedRectangle};
use embedded_graphics::text::{Alignment, Text};

use crate::i18n::{tr, Lang, TextKey};
use crate::ui::segments;
use crate::ui::theme::{
    self, ACCENT_AMBER, ACCENT_CYAN, ACCENT_MINT, ACCENT_RED, BG_PURE, CARD_BG, CX, H, TEXT_DIM,
    TEXT_SOFT, W,
};

// 60-step integer sine table (0..59 -> sin(2*pi*i/60) * 1000) for crisp analog dial hands
const SIN60: [i32; 60] = [
    0, 105, 208, 309, 407, 500, 588, 669, 743, 809,
    866, 914, 951, 978, 995, 1000, 995, 978, 951, 914,
    866, 809, 743, 669, 588, 500, 407, 309, 208, 105,
    0, -105, -208, -309, -407, -500, -588, -669, -743, -809,
    -866, -914, -951, -978, -995, -1000, -995, -978, -951, -914,
    -866, -809, -743, -669, -588, -500, -407, -309, -208, -105,
];

#[inline]
fn dial_pt(cx: i32, cy: i32, step60: usize, radius: i32) -> Point {
    let idx = step60 % 60;
    let cos_idx = (idx + 15) % 60;
    let x = cx + (SIN60[idx] * radius) / 1000;
    let y = cy - (SIN60[cos_idx] * radius) / 1000;
    Point::new(x, y)
}

#[derive(Clone, Copy)]
pub struct WatchFaceState {
    pub lang: Lang,
    pub style_idx: u8, // 0=Solaris, 1=Chrono, 2=Studio
    pub hours: u8,
    pub minutes: u8,
    pub seconds: u8,
    pub day: u8,
    pub month: u8,
    pub year: u8,
    pub batt_present: bool,
    pub batt_pct: u8,
    pub charging: bool,
    pub silent: bool,
    pub usb_host: bool,
    pub cached_slots: usize,
    pub total_slots: usize,
    pub sd_mb: u64,
    pub apps_count: usize,
}

pub fn render_aod<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    st: &WatchFaceState,
) -> Result<(), D::Error> {
    Rectangle::new(Point::zero(), Size::new(W as u32, H as u32))
        .into_styled(PrimitiveStyle::with_fill(BG_PURE))
        .draw(d)?;

    let cy = H / 2 - 44;
    let dim_white = Rgb565::new(18, 36, 18);
    segments::draw_hhmm(d, CX, cy, st.hours, st.minutes, dim_white, BG_PURE)?;

    let mut bbuf = [0u8; 8];
    let s = if st.batt_present {
        let mut p = 0usize;
        theme::push_u32(&mut bbuf, &mut p, st.batt_pct as u32);
        bbuf[p] = b'%';
        p += 1;
        core::str::from_utf8(&bbuf[..p]).unwrap_or("?%")
    } else {
        "USB"
    };
    Text::with_alignment(
        s,
        Point::new(CX, cy + 108),
        MonoTextStyle::new(&FONT_10X20, Rgb565::new(8, 16, 8)),
        Alignment::Center,
    )
    .draw(d)?;
    Ok(())
}

pub fn render<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    st: &WatchFaceState,
) -> Result<(), D::Error> {
    Rectangle::new(Point::zero(), Size::new(W as u32, H as u32))
        .into_styled(PrimitiveStyle::with_fill(BG_PURE))
        .draw(d)?;

    theme::draw_top_handle(d)?;

    // Active-only compact status badges at top center
    if st.silent || st.usb_host {
        let mut bx = CX;
        if st.silent && st.usb_host {
            bx -= 38;
        }
        if st.silent {
            Text::with_alignment(
                tr(st.lang, TextKey::StatusSilent),
                Point::new(bx, 42),
                MonoTextStyle::new(&FONT_8X13, ACCENT_RED),
                Alignment::Center,
            )
            .draw(d)?;
            bx += 76;
        }
        if st.usb_host {
            Text::with_alignment(
                "STUDIO",
                Point::new(bx, 42),
                MonoTextStyle::new(&FONT_8X13, ACCENT_CYAN),
                Alignment::Center,
            )
            .draw(d)?;
        }
    }

    match st.style_idx {
        1 => render_chrono(d, st)?,
        2 => render_studio(d, st)?,
        _ => render_solaris(d, st)?,
    }

    theme::draw_page_dots(d, 0)?;
    Ok(())
}

fn render_solaris<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    st: &WatchFaceState,
) -> Result<(), D::Error> {
    // Hero Time
    segments::draw_time(d, CX, 152, st.hours, st.minutes, st.seconds, Rgb565::WHITE, BG_PURE)?;

    // Clean date
    let mut dbuf = [0u8; 12];
    let ds = fmt_date(&mut dbuf, st.day, st.month, st.year);
    Text::with_alignment(
        ds,
        Point::new(CX, 248),
        MonoTextStyle::new(&FONT_10X20, TEXT_DIM),
        Alignment::Center,
    )
    .draw(d)?;

    // Subtle hairline divider
    Rectangle::new(Point::new(CX - 34, 270), Size::new(68, 2))
        .into_styled(PrimitiveStyle::with_fill(Rgb565::new(4, 14, 12)))
        .draw(d)?;

    // Sleek battery pill
    draw_battery_pill(d, st, 296)?;

    // Bottom quick Apps pill (clear of rounded corners & page dots)
    draw_apps_pill(d, st)?;
    Ok(())
}

fn render_chrono<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    st: &WatchFaceState,
) -> Result<(), D::Error> {
    let cy = 228i32;
    let r = 154i32;

    // Subtle outer dial ring
    Circle::new(Point::new(CX - r, cy - r), (r * 2) as u32)
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::new(4, 9, 8), 2))
        .draw(d)?;

    // 12 hour markers (quarterly ticks highlighted)
    for h in 0..12 {
        let step = h * 5;
        let outer = dial_pt(CX, cy, step, r - 6);
        let inner = dial_pt(CX, cy, step, if h % 3 == 0 { r - 22 } else { r - 14 });
        let col = if h % 3 == 0 { TEXT_SOFT } else { TEXT_DIM };
        let w = if h % 3 == 0 { 3 } else { 2 };
        Line::new(inner, outer)
            .into_styled(PrimitiveStyle::with_stroke(col, w))
            .draw(d)?;
    }

    // Subtle date & battery complications inside dial
    let mut dbuf = [0u8; 8];
    dbuf[0] = b'0' + (st.day / 10) % 10;
    dbuf[1] = b'0' + st.day % 10;
    dbuf[2] = b'/';
    dbuf[3] = b'0' + (st.month / 10) % 10;
    dbuf[4] = b'0' + st.month % 10;
    Text::with_alignment(
        core::str::from_utf8(&dbuf[..5]).unwrap_or("01/01"),
        Point::new(CX, cy - 52),
        MonoTextStyle::new(&FONT_8X13, TEXT_DIM),
        Alignment::Center,
    )
    .draw(d)?;

    let mut bbuf = [0u8; 8];
    let bstr = if st.batt_present {
        let mut p = 0usize;
        theme::push_u32(&mut bbuf, &mut p, st.batt_pct as u32);
        bbuf[p] = b'%';
        p += 1;
        core::str::from_utf8(&bbuf[..p]).unwrap_or("?%")
    } else {
        "USB"
    };
    Text::with_alignment(
        bstr,
        Point::new(CX, cy + 68),
        MonoTextStyle::new(&FONT_8X13, ACCENT_MINT),
        Alignment::Center,
    )
    .draw(d)?;

    // Hour hand (thick white)
    let hr_step = ((st.hours as usize % 12) * 5 + (st.minutes as usize / 12)) % 60;
    Line::new(Point::new(CX, cy), dial_pt(CX, cy, hr_step, 84))
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::WHITE, 6))
        .draw(d)?;

    // Minute hand (medium bright)
    let min_step = st.minutes as usize % 60;
    Line::new(Point::new(CX, cy), dial_pt(CX, cy, min_step, 122))
        .into_styled(PrimitiveStyle::with_stroke(TEXT_SOFT, 4))
        .draw(d)?;

    // Second hand (crisp cyan sweep)
    let sec_step = st.seconds as usize % 60;
    Line::new(
        dial_pt(CX, cy, (sec_step + 30) % 60, 22),
        dial_pt(CX, cy, sec_step, 134),
    )
    .into_styled(PrimitiveStyle::with_stroke(ACCENT_CYAN, 2))
    .draw(d)?;

    // Center cap
    Circle::new(Point::new(CX - 6, cy - 6), 12)
        .into_styled(PrimitiveStyle::with_fill(ACCENT_CYAN))
        .draw(d)?;

    draw_apps_pill(d, st)?;
    Ok(())
}

fn render_studio<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    st: &WatchFaceState,
) -> Result<(), D::Error> {
    // Clean wordmark
    Text::with_alignment(
        "OMNI",
        Point::new(CX, 82),
        MonoTextStyle::new(&FONT_10X20, ACCENT_CYAN),
        Alignment::Center,
    )
    .draw(d)?;

    // Crisp HH:MM:SS
    segments::draw_time(d, CX, 122, st.hours, st.minutes, st.seconds, Rgb565::WHITE, BG_PURE)?;

    // Date
    let mut dbuf = [0u8; 12];
    let ds = fmt_date(&mut dbuf, st.day, st.month, st.year);
    Text::with_alignment(
        ds,
        Point::new(CX, 214),
        MonoTextStyle::new(&FONT_10X20, TEXT_DIM),
        Alignment::Center,
    )
    .draw(d)?;

    // 3 Telemetry Complication Pills (Slots / SD / Battery)
    let py = 252i32;
    let pw = 108i32;
    let ph = 66i32;

    // Pill 1: Cached Flash Slots
    let mut sbuf = [0u8; 8];
    let mut sp = 0usize;
    theme::push_u32(&mut sbuf, &mut sp, st.cached_slots as u32);
    sbuf[sp] = b'/';
    sp += 1;
    theme::push_u32(&mut sbuf, &mut sp, st.total_slots as u32);
    draw_complication(
        d,
        34,
        py,
        pw,
        ph,
        "SLOTS",
        core::str::from_utf8(&sbuf[..sp]).unwrap_or("0/6"),
        ACCENT_CYAN,
    )?;

    // Pill 2: SD Apps
    let mut abuf = [0u8; 8];
    let mut ap = 0usize;
    theme::push_u32(&mut abuf, &mut ap, st.apps_count as u32);
    draw_complication(
        d,
        151,
        py,
        pw,
        ph,
        "BINS",
        core::str::from_utf8(&abuf[..ap]).unwrap_or("0"),
        ACCENT_AMBER,
    )?;

    // Pill 3: Battery
    let mut bbuf = [0u8; 8];
    let bval = if st.batt_present {
        let mut bp = 0usize;
        theme::push_u32(&mut bbuf, &mut bp, st.batt_pct as u32);
        bbuf[bp] = b'%';
        bp += 1;
        core::str::from_utf8(&bbuf[..bp]).unwrap_or("?%")
    } else {
        "USB"
    };
    draw_complication(d, 268, py, pw, ph, "PWR", bval, ACCENT_MINT)?;

    draw_apps_pill(d, st)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_complication<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    title: &str,
    val: &str,
    accent: Rgb565,
) -> Result<(), D::Error> {
    RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(x, y), Size::new(w as u32, h as u32)),
        Size::new(16, 16),
    )
    .into_styled(PrimitiveStyle::with_fill(CARD_BG))
    .draw(d)?;
    let cx = x + w / 2;
    Text::with_alignment(
        title,
        Point::new(cx, y + 24),
        MonoTextStyle::new(&FONT_8X13, TEXT_DIM),
        Alignment::Center,
    )
    .draw(d)?;
    Text::with_alignment(
        val,
        Point::new(cx, y + 52),
        MonoTextStyle::new(&FONT_10X20, accent),
        Alignment::Center,
    )
    .draw(d)?;
    Ok(())
}

fn draw_battery_pill<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    st: &WatchFaceState,
    y: i32,
) -> Result<(), D::Error> {
    let bw = 136i32;
    let bh = 8i32;
    let bx = CX - bw / 2;
    RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(bx, y), Size::new(bw as u32, bh as u32)),
        Size::new(4, 4),
    )
    .into_styled(PrimitiveStyle::with_fill(CARD_BG))
    .draw(d)?;

    if !st.batt_present {
        RoundedRectangle::with_equal_corners(
            Rectangle::new(Point::new(bx, y), Size::new(bw as u32, bh as u32)),
            Size::new(4, 4),
        )
        .into_styled(PrimitiveStyle::with_fill(ACCENT_CYAN))
        .draw(d)?;
        Text::with_alignment(
            tr(st.lang, TextKey::StatusUsbPower),
            Point::new(CX, y + 32),
            MonoTextStyle::new(&FONT_10X20, ACCENT_CYAN),
            Alignment::Center,
        )
        .draw(d)?;
        return Ok(());
    }

    let fw = ((st.batt_pct as i32).min(100) * bw) / 100;
    let col = if st.charging {
        ACCENT_MINT
    } else if st.batt_pct > 50 {
        ACCENT_MINT
    } else if st.batt_pct > 20 {
        ACCENT_AMBER
    } else {
        ACCENT_RED
    };
    if fw >= 8 {
        RoundedRectangle::with_equal_corners(
            Rectangle::new(Point::new(bx, y), Size::new(fw as u32, bh as u32)),
            Size::new(4, 4),
        )
        .into_styled(PrimitiveStyle::with_fill(col))
        .draw(d)?;
    }

    let mut buf = [0u8; 16];
    let mut p = 0usize;
    theme::push_u32(&mut buf, &mut p, st.batt_pct as u32);
    buf[p] = b'%';
    p += 1;
    if st.charging {
        buf[p] = b' ';
        p += 1;
        for &c in tr(st.lang, TextKey::StatusCharging).as_bytes() {
            if p < buf.len() {
                buf[p] = c;
                p += 1;
            }
        }
    }
    Text::with_alignment(
        core::str::from_utf8(&buf[..p]).unwrap_or("?%"),
        Point::new(CX, y + 32),
        MonoTextStyle::new(&FONT_10X20, if st.charging { ACCENT_MINT } else { TEXT_SOFT }),
        Alignment::Center,
    )
    .draw(d)?;
    Ok(())
}

fn draw_apps_pill<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    st: &WatchFaceState,
) -> Result<(), D::Error> {
    RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(133, 418), Size::new(144, 40)),
        Size::new(20, 20),
    )
    .into_styled(PrimitiveStyle::with_fill(CARD_BG))
    .draw(d)?;
    Text::with_alignment(
        tr(st.lang, TextKey::PageApps),
        Point::new(CX, 444),
        MonoTextStyle::new(&FONT_10X20, TEXT_SOFT),
        Alignment::Center,
    )
    .draw(d)?;
    Ok(())
}

pub fn is_apps_pill(x: u16, y: u16) -> bool {
    let xi = x as i32;
    let yi = y as i32;
    (118..=292).contains(&xi) && (404..=470).contains(&yi)
}

fn fmt_date<'a>(buf: &'a mut [u8; 12], d: u8, m: u8, y: u8) -> &'a str {
    buf[0] = b'0' + (d / 10) % 10;
    buf[1] = b'0' + d % 10;
    buf[2] = b'/';
    buf[3] = b'0' + (m / 10) % 10;
    buf[4] = b'0' + m % 10;
    buf[5] = b'/';
    buf[6] = b'2';
    buf[7] = b'0';
    buf[8] = b'0' + (y / 10) % 10;
    buf[9] = b'0' + y % 10;
    core::str::from_utf8(&buf[..10]).unwrap_or("01/01/2026")
}

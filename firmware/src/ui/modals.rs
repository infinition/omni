// Omni OS Interactive Overlays & Modals
// - App launch/flash confirmation + icon picker shortcut
// - Occupied flash slot replacement picker (when all fitting slots are full)
// - Individual flash slot actions (Boot / Clear single slot / Cancel)
// - Scrollable SD icon picker (/ and /APPS) with live 48x48 alpha preview

use alloc::vec::Vec;
use embedded_graphics::mono_font::ascii::{FONT_8X13, FONT_10X20};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle, RoundedRectangle};
use embedded_graphics::text::{Alignment, Text};

use crate::drivers::framebuffer::Framebuffer;
use crate::i18n::{tr, Lang, TextKey};
use crate::peripherals::flash_manager::{FlashManager, OmniMeta};
use crate::peripherals::sdcard::{BinAppEntry, SdIconEntry, ICON_DIM};
use crate::peripherals::touch::TouchPoint;
use crate::ui::theme::{
    self, ACCENT_AMBER, ACCENT_CYAN, ACCENT_MINT, ACCENT_RED, BG_PURE, CARD_BG, CARD_PRESSED, CX, H,
    TEXT_DIM, W,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AppConfirmAction {
    None,
    Confirm,
    PickIcon,
    Cancel,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SlotReplaceAction {
    None,
    Replace(usize),
    Cancel,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SlotActionChoice {
    None,
    Boot,
    Clear,
    Cancel,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IconPickerEvent {
    None,
    Select(usize),
    ClearIcon,
    Cancel,
}

// === 1. App Launch / Flash Confirmation Modal ===

const BTN_X: i32 = 46;
const BTN_W: i32 = 318;
const APP_CONFIRM_Y: i32 = 240;
const APP_CONFIRM_H: i32 = 62;
const APP_ICON_BTN_Y: i32 = 316;
const APP_ICON_BTN_H: i32 = 54;
const APP_CANCEL_Y: i32 = 384;
const APP_CANCEL_H: i32 = 52;

pub fn tap_app_confirm(x: u16, y: u16) -> AppConfirmAction {
    let xi = x as i32;
    let yi = y as i32;
    // Tapping the icon preview at the top also opens the icon picker
    if xi >= CX - 44 && xi <= CX + 44 && yi >= 56 && yi <= 134 {
        return AppConfirmAction::PickIcon;
    }
    if xi < BTN_X || xi > BTN_X + BTN_W {
        return AppConfirmAction::None;
    }
    if yi >= APP_CONFIRM_Y && yi <= APP_CONFIRM_Y + APP_CONFIRM_H {
        return AppConfirmAction::Confirm;
    }
    if yi >= APP_ICON_BTN_Y && yi <= APP_ICON_BTN_Y + APP_ICON_BTN_H {
        return AppConfirmAction::PickIcon;
    }
    if yi >= APP_CANCEL_Y && yi <= APP_CANCEL_Y + APP_CANCEL_H {
        return AppConfirmAction::Cancel;
    }
    AppConfirmAction::None
}

pub fn render_app_confirm(fb: &mut Framebuffer, lang: Lang, app: &BinAppEntry, meta: &OmniMeta) {
    fb.clear_color(BG_PURE);

    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    let dim = MonoTextStyle::new(&FONT_8X13, TEXT_DIM);
    let dark = MonoTextStyle::new(&FONT_10X20, BG_PURE);

    let cached_slot = meta.find_by_name_and_size(&app.display_name, app.size_bytes);

    // Subtle card behind icon so alpha-transparent icons preview accurately
    let _ = RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(CX - 34, 62), Size::new(68, 68)),
        Size::new(20, 20),
    )
    .into_styled(PrimitiveStyle::with_fill(CARD_BG))
    .draw(fb);

    let ix = CX - (ICON_DIM as i32) / 2;
    let iy = 72;
    if let Some(ref raw) = app.icon_rgb565 {
        fb.blit_icon_rounded(ix, iy, ICON_DIM, ICON_DIM, raw);
    } else {
        let accent = theme::app_accent_color(&app.base_name);
        let _ = RoundedRectangle::with_equal_corners(
            Rectangle::new(Point::new(ix, iy), Size::new(48, 48)),
            Size::new(14, 14),
        )
        .into_styled(PrimitiveStyle::with_fill(accent))
        .draw(fb);
        let letter = app.base_name.get(0..1).unwrap_or("A");
        let _ = Text::with_alignment(letter, Point::new(CX, iy + 31), white, Alignment::Center).draw(fb);
    }

    // App name
    let title = if app.base_name.len() > 16 {
        &app.base_name[..16]
    } else {
        app.base_name.as_str()
    };
    let _ = Text::with_alignment(title, Point::new(CX, 160), white, Alignment::Center).draw(fb);

    // Size + FLASH/SD status line
    let mut kbuf = [0u8; 16];
    let kstr = theme::fmt_kb(&mut kbuf, app.size_bytes);
    let mut sbuf = [0u8; 32];
    let mut sp = 0usize;
    for &b in kstr.as_bytes() {
        if sp < sbuf.len() {
            sbuf[sp] = b;
            sp += 1;
        }
    }
    for &b in b" | " {
        if sp < sbuf.len() {
            sbuf[sp] = b;
            sp += 1;
        }
    }
    let badge = if cached_slot.is_some() {
        tr(lang, TextKey::StatusCached)
    } else {
        tr(lang, TextKey::StatusSdOnly)
    };
    for &b in badge.as_bytes() {
        if sp < sbuf.len() {
            sbuf[sp] = b;
            sp += 1;
        }
    }
    if let Some(sl) = cached_slot {
        if sp + 3 <= sbuf.len() {
            sbuf[sp] = b' ';
            sbuf[sp + 1] = b'S';
            sbuf[sp + 2] = b'0' + sl as u8;
            sp += 3;
        }
    }
    let sstr = core::str::from_utf8(&sbuf[..sp]).unwrap_or("");
    let status_col = if cached_slot.is_some() { ACCENT_MINT } else { ACCENT_CYAN };
    let _ = Text::with_alignment(
        sstr,
        Point::new(CX, 188),
        MonoTextStyle::new(&FONT_8X13, status_col),
        Alignment::Center,
    )
    .draw(fb);

    let sub_txt = if cached_slot.is_some() {
        tr(lang, TextKey::ConfirmBootSub)
    } else {
        tr(lang, TextKey::ConfirmFlashSub)
    };
    let _ = Text::with_alignment(sub_txt, Point::new(CX, 212), dim, Alignment::Center).draw(fb);

    // Primary Confirm button (LAUNCH or FLASH)
    let primary_bg = if cached_slot.is_some() { ACCENT_MINT } else { ACCENT_CYAN };
    let primary_txt = if cached_slot.is_some() {
        tr(lang, TextKey::ConfirmLaunch)
    } else {
        tr(lang, TextKey::ConfirmFlash)
    };
    draw_button(fb, BTN_X, APP_CONFIRM_Y, BTN_W, APP_CONFIRM_H, primary_bg, primary_txt, dark);

    // Icon Picker button
    draw_button(
        fb,
        BTN_X,
        APP_ICON_BTN_Y,
        BTN_W,
        APP_ICON_BTN_H,
        Rgb565::new(8, 12, 22),
        tr(lang, TextKey::ConfirmIcon),
        white,
    );

    // Cancel button
    draw_button(
        fb,
        BTN_X,
        APP_CANCEL_Y,
        BTN_W,
        APP_CANCEL_H,
        CARD_BG,
        tr(lang, TextKey::ConfirmCancel),
        MonoTextStyle::new(&FONT_10X20, TEXT_DIM),
    );
}

// === 2. Slot Full Replacement Picker Modal ===

const REP_START_Y: i32 = 112;
const REP_CANCEL_Y: i32 = 426;
const REP_CANCEL_H: i32 = 48;

fn replace_slot_metrics(count: usize) -> (i32, i32) {
    if count <= 4 {
        (66, 10)
    } else {
        (46, 6)
    }
}

pub fn tap_slot_replace(x: u16, y: u16, fm: &FlashManager, app_size: u32) -> SlotReplaceAction {
    let xi = x as i32;
    let yi = y as i32;
    if xi >= 56 && xi <= W - 56 && yi >= REP_CANCEL_Y && yi <= REP_CANCEL_Y + REP_CANCEL_H {
        return SlotReplaceAction::Cancel;
    }
    if xi < 24 || xi > W - 24 {
        return SlotReplaceAction::None;
    }
    let count = fm.ota_count();
    let (sh, gap) = replace_slot_metrics(count);
    for i in 0..count {
        let sy = REP_START_Y + i as i32 * (sh + gap);
        if yi >= sy && yi < sy + sh && fm.slot_size(i) >= app_size {
            return SlotReplaceAction::Replace(i);
        }
    }
    SlotReplaceAction::None
}

pub fn render_slot_replace(
    fb: &mut Framebuffer,
    lang: Lang,
    fm: &FlashManager,
    app_name: &str,
    app_size: u32,
) {
    fb.clear_color(BG_PURE);

    let white_sm = MonoTextStyle::new(&FONT_8X13, Rgb565::WHITE);
    let dim_sm = MonoTextStyle::new(&FONT_8X13, TEXT_DIM);
    let amber_sm = MonoTextStyle::new(&FONT_8X13, ACCENT_AMBER);
    let red_sm = MonoTextStyle::new(&FONT_8X13, ACCENT_RED);

    let _ = Text::with_alignment(
        tr(lang, TextKey::SlotFullTitle),
        Point::new(CX, 40),
        MonoTextStyle::new(&FONT_10X20, ACCENT_AMBER),
        Alignment::Center,
    )
    .draw(fb);

    let _ = Text::with_alignment(
        tr(lang, TextKey::SlotFullSub),
        Point::new(CX, 68),
        white_sm,
        Alignment::Center,
    )
    .draw(fb);

    // Show target app name + required size
    let mut kbuf = [0u8; 16];
    let kstr = theme::fmt_kb(&mut kbuf, app_size);
    let mut info_buf = [0u8; 32];
    let mut ip = 0usize;
    let clean = app_name.strip_suffix(".BIN").unwrap_or(app_name);
    for &b in clean.as_bytes().iter().take(12) {
        info_buf[ip] = b;
        ip += 1;
    }
    for &b in b" (" {
        if ip < info_buf.len() {
            info_buf[ip] = b;
            ip += 1;
        }
    }
    for &b in kstr.as_bytes() {
        if ip < info_buf.len() {
            info_buf[ip] = b;
            ip += 1;
        }
    }
    if ip < info_buf.len() {
        info_buf[ip] = b')';
        ip += 1;
    }
    let info_str = core::str::from_utf8(&info_buf[..ip]).unwrap_or("");
    let _ = Text::with_alignment(info_str, Point::new(CX, 90), dim_sm, Alignment::Center).draw(fb);

    let count = fm.ota_count();
    let (sh, gap) = replace_slot_metrics(count);
    for i in 0..count {
        let sy = REP_START_Y + i as i32 * (sh + gap);
        let inset = theme::corner_inset(sy, sh);
        let sx = 24 + inset;
        let sw = (W - 48 - inset * 2).max(200);
        let cap_bytes = fm.slot_size(i);
        let cap_mb = cap_bytes / (1024 * 1024);
        let fits = cap_bytes >= app_size;
        let slot = &fm.meta.slots[i];

        let card_bg = if fits {
            Rgb565::new(10, 10, 4)
        } else {
            Rgb565::new(2, 4, 4)
        };
        let _ = RoundedRectangle::with_equal_corners(
            Rectangle::new(Point::new(sx, sy), Size::new(sw as u32, sh as u32)),
            Size::new(16, 16),
        )
        .into_styled(PrimitiveStyle::with_fill(card_bg))
        .draw(fb);

        let mid_y = sy + sh / 2 + 4;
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
        let _ = Text::new(lstr, Point::new(sx + 14, mid_y), if fits { amber_sm } else { dim_sm }).draw(fb);

        if fits {
            let sname = if slot.occupied {
                slot.name_str().strip_suffix(".BIN").unwrap_or(slot.name_str())
            } else {
                tr(lang, TextKey::StatusEmpty)
            };
            let _ = Text::new(sname, Point::new(sx + 84, mid_y), white_sm).draw(fb);
            if slot.occupied {
                let mut skbuf = [0u8; 16];
                let skstr = theme::fmt_kb(&mut skbuf, slot.app_size);
                let _ = Text::with_alignment(skstr, Point::new(sx + sw - 14, mid_y), dim_sm, Alignment::Right)
                    .draw(fb);
            }
        } else {
            let _ = Text::with_alignment(
                tr(lang, TextKey::SlotTooSmall),
                Point::new(sx + sw - 14, mid_y),
                red_sm,
                Alignment::Right,
            )
            .draw(fb);
        }
    }

    draw_button(
        fb,
        56,
        REP_CANCEL_Y,
        W - 112,
        REP_CANCEL_H,
        CARD_BG,
        tr(lang, TextKey::ConfirmCancel),
        MonoTextStyle::new(&FONT_10X20, TEXT_DIM),
    );
}

// === 3. Individual Flash Slot Action Modal (Boot or Clear single slot) ===

const SLOT_BOOT_Y: i32 = 224;
const SLOT_BOOT_H: i32 = 62;
const SLOT_CLEAR_Y: i32 = 302;
const SLOT_CLEAR_H: i32 = 56;
const SLOT_CANCEL_Y: i32 = 374;
const SLOT_CANCEL_H: i32 = 52;

pub fn tap_slot_action(x: u16, y: u16) -> SlotActionChoice {
    let xi = x as i32;
    let yi = y as i32;
    if xi < BTN_X || xi > BTN_X + BTN_W {
        return SlotActionChoice::None;
    }
    if yi >= SLOT_BOOT_Y && yi <= SLOT_BOOT_Y + SLOT_BOOT_H {
        return SlotActionChoice::Boot;
    }
    if yi >= SLOT_CLEAR_Y && yi <= SLOT_CLEAR_Y + SLOT_CLEAR_H {
        return SlotActionChoice::Clear;
    }
    if yi >= SLOT_CANCEL_Y && yi <= SLOT_CANCEL_Y + SLOT_CANCEL_H {
        return SlotActionChoice::Cancel;
    }
    SlotActionChoice::None
}

pub fn render_slot_action(fb: &mut Framebuffer, lang: Lang, fm: &FlashManager, slot_idx: usize) {
    fb.clear_color(BG_PURE);

    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    let dim = MonoTextStyle::new(&FONT_8X13, TEXT_DIM);
    let dark = MonoTextStyle::new(&FONT_10X20, BG_PURE);

    let cap_mb = fm.slot_size(slot_idx) / (1024 * 1024);
    let slot = &fm.meta.slots[slot_idx];

    // Slot badge pill
    let _ = RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(CX - 90, 74), Size::new(180, 34)),
        Size::new(14, 14),
    )
    .into_styled(PrimitiveStyle::with_fill(Rgb565::new(3, 20, 11)))
    .draw(fb);

    let mut bbuf = [0u8; 20];
    let mut bp = 0usize;
    for &b in b"SLOT S" {
        bbuf[bp] = b;
        bp += 1;
    }
    bbuf[bp] = b'0' + slot_idx as u8;
    bp += 1;
    for &b in b" | " {
        bbuf[bp] = b;
        bp += 1;
    }
    theme::push_u32(&mut bbuf, &mut bp, cap_mb);
    for &b in b" MB" {
        if bp < bbuf.len() {
            bbuf[bp] = b;
            bp += 1;
        }
    }
    let bstr = core::str::from_utf8(&bbuf[..bp]).unwrap_or("SLOT");
    let _ = Text::with_alignment(
        bstr,
        Point::new(CX, 96),
        MonoTextStyle::new(&FONT_8X13, ACCENT_MINT),
        Alignment::Center,
    )
    .draw(fb);

    let name = slot.name_str().strip_suffix(".BIN").unwrap_or(slot.name_str());
    let _ = Text::with_alignment(name, Point::new(CX, 150), white, Alignment::Center).draw(fb);

    let mut kbuf = [0u8; 16];
    let kstr = theme::fmt_kb(&mut kbuf, slot.app_size);
    let _ = Text::with_alignment(kstr, Point::new(CX, 182), dim, Alignment::Center).draw(fb);

    draw_button(
        fb,
        BTN_X,
        SLOT_BOOT_Y,
        BTN_W,
        SLOT_BOOT_H,
        ACCENT_MINT,
        tr(lang, TextKey::ConfirmLaunch),
        dark,
    );
    draw_button(
        fb,
        BTN_X,
        SLOT_CLEAR_Y,
        BTN_W,
        SLOT_CLEAR_H,
        Rgb565::new(18, 4, 4),
        tr(lang, TextKey::ConfirmClearSlot),
        white,
    );
    draw_button(
        fb,
        BTN_X,
        SLOT_CANCEL_Y,
        BTN_W,
        SLOT_CANCEL_H,
        CARD_BG,
        tr(lang, TextKey::ConfirmCancel),
        MonoTextStyle::new(&FONT_10X20, TEXT_DIM),
    );
}

// === 4. Scrollable SD Icon Picker Modal ===

const ICON_START_Y: i32 = 64;
const ICON_ROW_H: i32 = 72;
const ICON_ROW_GAP: i32 = 10;
const ICON_BAR_Y: i32 = 430;
const ICON_BAR_H: i32 = 46;

pub struct IconPicker {
    pub app_idx: usize,
    pub icons: Vec<SdIconEntry>,
    scroll_y: f32,
    dragging: bool,
    drag_start_y: i32,
    last_y: i32,
    last_x: i32,
    moved_far: bool,
    pressed_idx: Option<usize>,
    dirty: bool,
}

impl IconPicker {
    pub fn new(app_idx: usize, icons: Vec<SdIconEntry>) -> Self {
        Self {
            app_idx,
            icons,
            scroll_y: 0.0,
            dragging: false,
            drag_start_y: 0,
            last_y: 0,
            last_x: 0,
            moved_far: false,
            pressed_idx: None,
            dirty: true,
        }
    }

    pub fn take_dirty(&mut self) -> bool {
        let d = self.dirty;
        self.dirty = false;
        d
    }

    fn max_scroll(&self) -> f32 {
        let total = ICON_START_Y + (self.icons.len() as i32) * (ICON_ROW_H + ICON_ROW_GAP) + 84;
        (total - H).max(0) as f32
    }

    fn hit_row(&self, y: i32) -> Option<usize> {
        if y < 56 || y >= ICON_BAR_Y - 8 {
            return None;
        }
        let cy = y + self.scroll_y as i32;
        for i in 0..self.icons.len() {
            let iy = ICON_START_Y + i as i32 * (ICON_ROW_H + ICON_ROW_GAP);
            if cy >= iy && cy < iy + ICON_ROW_H {
                return Some(i);
            }
        }
        None
    }

    pub fn update(&mut self, live_touch: Option<TouchPoint>) -> IconPickerEvent {
        let max_s = self.max_scroll();
        match live_touch {
            Some(tp) => {
                let x = tp.x as i32;
                let y = tp.y as i32;
                if !self.dragging {
                    self.dragging = true;
                    self.drag_start_y = y;
                    self.last_y = y;
                    self.last_x = x;
                    self.moved_far = false;
                    let hit = self.hit_row(y);
                    if self.pressed_idx != hit {
                        self.pressed_idx = hit;
                        self.dirty = true;
                    }
                } else {
                    let dy = y - self.last_y;
                    if (y - self.drag_start_y).abs() > 14 {
                        if !self.moved_far {
                            self.moved_far = true;
                            if self.pressed_idx.take().is_some() {
                                self.dirty = true;
                            }
                        }
                    }
                    if dy != 0 && max_s > 0.0 {
                        self.scroll_y = (self.scroll_y - dy as f32).clamp(0.0, max_s);
                        self.dirty = true;
                    }
                    self.last_y = y;
                    self.last_x = x;
                }
            }
            None => {
                if self.dragging {
                    self.dragging = false;
                    if self.pressed_idx.take().is_some() {
                        self.dirty = true;
                    }
                    if !self.moved_far {
                        // Check bottom action bar first
                        if self.last_y >= ICON_BAR_Y && self.last_y <= ICON_BAR_Y + ICON_BAR_H {
                            if self.last_x >= 44 && self.last_x <= 200 {
                                return IconPickerEvent::ClearIcon;
                            }
                            if self.last_x >= 210 && self.last_x <= 366 {
                                return IconPickerEvent::Cancel;
                            }
                        }
                        if let Some(idx) = self.hit_row(self.last_y) {
                            return IconPickerEvent::Select(idx);
                        }
                    }
                }
            }
        }
        IconPickerEvent::None
    }

    pub fn render(&self, fb: &mut Framebuffer, lang: Lang) {
        fb.clear_color(BG_PURE);

        let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
        let white_sm = MonoTextStyle::new(&FONT_8X13, Rgb565::WHITE);
        let dim = MonoTextStyle::new(&FONT_8X13, TEXT_DIM);

        if self.icons.is_empty() {
            let _ = Text::with_alignment(
                tr(lang, TextKey::IconPickEmpty),
                Point::new(CX, H / 2 - 10),
                white_sm,
                Alignment::Center,
            )
            .draw(fb);
        } else {
            let scroll = self.scroll_y as i32;
            for (i, ic) in self.icons.iter().enumerate() {
                let y = ICON_START_Y + i as i32 * (ICON_ROW_H + ICON_ROW_GAP) - scroll;
                if y + ICON_ROW_H < 50 || y > ICON_BAR_Y - 4 {
                    continue;
                }
                let inset = theme::corner_inset(y, ICON_ROW_H);
                let x = 22 + inset;
                let w = (W - 44 - inset * 2).max(180);
                let bg = if self.pressed_idx == Some(i) {
                    CARD_PRESSED
                } else {
                    CARD_BG
                };

                let _ = RoundedRectangle::with_equal_corners(
                    Rectangle::new(Point::new(x, y), Size::new(w as u32, ICON_ROW_H as u32)),
                    Size::new(18, 18),
                )
                .into_styled(PrimitiveStyle::with_fill(bg))
                .draw(fb);

                let ix = x + 12;
                let iy = y + (ICON_ROW_H - ICON_DIM as i32) / 2;
                fb.blit_icon_rounded(ix, iy, ICON_DIM, ICON_DIM, &ic.icon_data);

                let tx = ix + 60;
                let title = if ic.display_name.len() > 14 {
                    &ic.display_name[..14]
                } else {
                    ic.display_name.as_str()
                };
                let _ = Text::new(title, Point::new(tx, y + 32), white).draw(fb);

                let loc_label = if ic.in_root { "/" } else { "/APPS" };
                let _ = Text::new(loc_label, Point::new(tx, y + 54), dim).draw(fb);
            }
        }

        // Top opaque header mask
        let _ = Rectangle::new(Point::zero(), Size::new(W as u32, 56))
            .into_styled(PrimitiveStyle::with_fill(BG_PURE))
            .draw(fb);
        let _ = Text::with_alignment(
            tr(lang, TextKey::IconPickTitle),
            Point::new(CX, 40),
            MonoTextStyle::new(&FONT_10X20, ACCENT_CYAN),
            Alignment::Center,
        )
        .draw(fb);

        // Bottom opaque action bar (NO ICON | CANCEL)
        let _ = Rectangle::new(Point::new(0, ICON_BAR_Y - 10), Size::new(W as u32, (H - ICON_BAR_Y + 10) as u32))
            .into_styled(PrimitiveStyle::with_fill(BG_PURE))
            .draw(fb);

        draw_button_sm(
            fb,
            44,
            ICON_BAR_Y,
            156,
            ICON_BAR_H,
            Rgb565::new(14, 5, 5),
            tr(lang, TextKey::IconPickClear),
            white_sm,
        );
        draw_button_sm(
            fb,
            210,
            ICON_BAR_Y,
            156,
            ICON_BAR_H,
            CARD_BG,
            tr(lang, TextKey::ConfirmCancel),
            dim,
        );
    }
}

fn draw_button(
    fb: &mut Framebuffer,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    bg: Rgb565,
    label: &str,
    style: MonoTextStyle<'_, Rgb565>,
) {
    let _ = RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(x, y), Size::new(w as u32, h as u32)),
        Size::new(18, 18),
    )
    .into_styled(PrimitiveStyle::with_fill(bg))
    .draw(fb);
    let _ = Text::with_alignment(
        label,
        Point::new(x + w / 2, y + h / 2 + 7),
        style,
        Alignment::Center,
    )
    .draw(fb);
}

fn draw_button_sm(
    fb: &mut Framebuffer,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    bg: Rgb565,
    label: &str,
    style: MonoTextStyle<'_, Rgb565>,
) {
    let _ = RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(x, y), Size::new(w as u32, h as u32)),
        Size::new(16, 16),
    )
    .into_styled(PrimitiveStyle::with_fill(bg))
    .draw(fb);
    let _ = Text::with_alignment(
        label,
        Point::new(x + w / 2, y + h / 2 + 4),
        style,
        Alignment::Center,
    )
    .draw(fb);
}

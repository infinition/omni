// Omni 60 FPS Kinetic App Deck (.bin Firmware Launcher)
// Displays all .bin apps discovered on microSD (/APPS + /) with custom 48x48 RGB565 icons,
// INSTANT cached slot badges, smooth inertial scrolling, and rounded-corner card insets.

use embedded_graphics::mono_font::ascii::{FONT_8X13, FONT_10X20};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle, RoundedRectangle};
use embedded_graphics::text::{Alignment, Text};

use crate::drivers::framebuffer::Framebuffer;
use crate::i18n::{tr, Lang, TextKey};
use crate::peripherals::flash_manager::OmniMeta;
use crate::peripherals::sdcard::{BinAppEntry, ICON_DIM};
use crate::peripherals::touch::TouchPoint;
use crate::ui::theme::{
    self, ACCENT_CYAN, ACCENT_MINT, BG_PURE, CARD_BG, CARD_PRESSED, CX, H, TEXT_DIM, W,
};

const START_Y: i32 = 62;
const CARD_H: i32 = 76;
const CARD_GAP: i32 = 12;

pub struct AppDeck {
    scroll_y: f32,
    vel_y: f32,
    dragging: bool,
    drag_start_y: i32,
    last_y: i32,
    moved_far: bool,
    pressed_idx: Option<usize>,
    dirty: bool,
}

impl AppDeck {
    pub fn new() -> Self {
        Self {
            scroll_y: 0.0,
            vel_y: 0.0,
            dragging: false,
            drag_start_y: 0,
            last_y: 0,
            moved_far: false,
            pressed_idx: None,
            dirty: true,
        }
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn take_dirty(&mut self) -> bool {
        let d = self.dirty;
        self.dirty = false;
        d
    }

    pub fn stop_scroll(&mut self, count: usize) {
        self.vel_y = 0.0;
        self.dragging = false;
        self.pressed_idx = None;
        self.moved_far = false;
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll(count));
    }

    fn max_scroll(&self, count: usize) -> f32 {
        let total = START_Y + (count as i32) * (CARD_H + CARD_GAP) + 56;
        (total - H).max(0) as f32
    }

    pub fn is_animating(&self, count: usize) -> bool {
        let max_s = self.max_scroll(count);
        self.dragging || self.vel_y.abs() > 0.25 || self.scroll_y < -0.4 || self.scroll_y > max_s + 0.4
    }

    fn hit_test(&self, y: i32, count: usize) -> Option<usize> {
        if y < 52 || y > H - 30 {
            return None;
        }
        let cy = y + self.scroll_y as i32;
        for i in 0..count {
            let iy = START_Y + i as i32 * (CARD_H + CARD_GAP);
            if cy >= iy && cy < iy + CARD_H {
                return Some(i);
            }
        }
        None
    }

    /// Update kinetic scroll and return `Some(app_idx)` when the user taps an app card.
    pub fn update(&mut self, live_touch: Option<TouchPoint>, dt_ms: u32, count: usize) -> Option<usize> {
        let max_s = self.max_scroll(count);
        let dt = (dt_ms as f32 / 16.67).clamp(0.25, 3.0);

        match live_touch {
            Some(tp) => {
                let y = tp.y as i32;
                if !self.dragging {
                    self.dragging = true;
                    self.drag_start_y = y;
                    self.last_y = y;
                    self.moved_far = false;
                    self.vel_y = 0.0;
                    let hit = self.hit_test(y, count);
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
                    if dy != 0 {
                        let factor = if self.scroll_y < 0.0 || self.scroll_y > max_s {
                            0.38
                        } else {
                            1.0
                        };
                        self.scroll_y = (self.scroll_y - dy as f32 * factor).clamp(-90.0, max_s + 90.0);
                        let inst = (-(dy as f32)) / dt;
                        self.vel_y = (self.vel_y * 0.40 + inst * 0.60).clamp(-56.0, 56.0);
                        self.dirty = true;
                    } else {
                        self.vel_y *= 0.55;
                    }
                    self.last_y = y;
                }
            }
            None => {
                if self.dragging {
                    self.dragging = false;
                    if self.pressed_idx.take().is_some() {
                        self.dirty = true;
                    }
                    if !self.moved_far {
                        self.vel_y = 0.0;
                        if let Some(idx) = self.hit_test(self.last_y, count) {
                            return Some(idx);
                        }
                    }
                }

                let prev = self.scroll_y;
                if self.scroll_y < 0.0 {
                    self.vel_y *= 0.60;
                    self.scroll_y *= 0.78;
                    if self.scroll_y > -0.4 {
                        self.scroll_y = 0.0;
                        self.vel_y = 0.0;
                    }
                } else if self.scroll_y > max_s {
                    self.vel_y *= 0.60;
                    let over = self.scroll_y - max_s;
                    self.scroll_y = max_s + over * 0.78;
                    if over < 0.4 {
                        self.scroll_y = max_s;
                        self.vel_y = 0.0;
                    }
                } else if self.vel_y.abs() > 0.25 {
                    self.scroll_y += self.vel_y * dt;
                    self.vel_y *= 0.945;
                    if self.scroll_y < -48.0 {
                        self.scroll_y = -48.0;
                        self.vel_y = 0.0;
                    } else if self.scroll_y > max_s + 48.0 {
                        self.scroll_y = max_s + 48.0;
                        self.vel_y = 0.0;
                    }
                } else {
                    self.vel_y = 0.0;
                }

                if (self.scroll_y - prev).abs() > 0.2 {
                    self.dirty = true;
                }
            }
        }
        None
    }

    pub fn render(&self, fb: &mut Framebuffer, lang: Lang, apps: &[BinAppEntry], meta: &OmniMeta, has_sd: bool) {
        fb.clear_color(BG_PURE);

        let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
        let dim = MonoTextStyle::new(&FONT_8X13, TEXT_DIM);
        let mint_sm = MonoTextStyle::new(&FONT_8X13, ACCENT_MINT);

        if !has_sd || apps.is_empty() {
            let msg = if !has_sd {
                tr(lang, TextKey::StatusNoSd)
            } else {
                tr(lang, TextKey::StatusNoApps)
            };
            let _ = Text::with_alignment(msg, Point::new(CX, H / 2), white, Alignment::Center).draw(fb);
        } else {
            let scroll = self.scroll_y as i32;
            for (i, app) in apps.iter().enumerate() {
                let y = START_Y + i as i32 * (CARD_H + CARD_GAP) - scroll;
                if y + CARD_H < 44 || y > H - 24 {
                    continue;
                }
                let inset = theme::corner_inset(y, CARD_H);
                let x = 22 + inset;
                let w = (W - 44 - inset * 2).max(180);
                let bg = if self.pressed_idx == Some(i) { CARD_PRESSED } else { CARD_BG };

                let _ = RoundedRectangle::with_equal_corners(
                    Rectangle::new(Point::new(x, y), Size::new(w as u32, CARD_H as u32)),
                    Size::new(20, 20),
                )
                .into_styled(PrimitiveStyle::with_fill(bg))
                .draw(fb);

                // Left 48x48 icon (custom SD RGB565 icon OR sleek monogram squircle)
                let ix = x + 14;
                let iy = y + (CARD_H - ICON_DIM as i32) / 2;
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
                    let _ = Text::with_alignment(
                        letter,
                        Point::new(ix + 24, iy + 31),
                        white,
                        Alignment::Center,
                    )
                    .draw(fb);
                }

                // App name (strip .BIN for clean watchOS presentation)
                let tx = ix + 62;
                let title = if app.base_name.len() > 14 {
                    &app.base_name[..14]
                } else {
                    app.base_name.as_str()
                };
                let _ = Text::new(title, Point::new(tx, y + 32), white).draw(fb);

                // Size + INSTANT/SD badge
                let mut kbuf = [0u8; 16];
                let kstr = theme::fmt_kb(&mut kbuf, app.size_bytes);
                let _ = Text::new(kstr, Point::new(tx, y + 56), dim).draw(fb);

                let cached_slot = meta.find_by_name_and_size(&app.display_name, app.size_bytes);
                let badge_txt = if cached_slot.is_some() {
                    tr(lang, TextKey::StatusCached)
                } else {
                    tr(lang, TextKey::StatusSdOnly)
                };
                let badge_style = if cached_slot.is_some() { mint_sm } else { dim };
                let _ = Text::with_alignment(
                    badge_txt,
                    Point::new(x + w - 18, y + 44),
                    badge_style,
                    Alignment::Right,
                )
                .draw(fb);
            }
        }

        // Top opaque header mask so scrolled cards glide cleanly underneath
        let _ = Rectangle::new(Point::zero(), Size::new(W as u32, 54))
            .into_styled(PrimitiveStyle::with_fill(BG_PURE))
            .draw(fb);
        let _ = theme::draw_top_handle(fb);
        let _ = Text::with_alignment(
            tr(lang, TextKey::PageApps),
            Point::new(CX, 42),
            MonoTextStyle::new(&FONT_10X20, ACCENT_CYAN),
            Alignment::Center,
        )
        .draw(fb);

        // Bottom safe mask + page dots
        let _ = Rectangle::new(Point::new(0, H - 28), Size::new(W as u32, 28))
            .into_styled(PrimitiveStyle::with_fill(BG_PURE))
            .draw(fb);
        let _ = theme::draw_page_dots(fb, 1);
    }
}

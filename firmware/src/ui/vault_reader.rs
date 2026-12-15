// Omni Built-in Obsidian Markdown Vault Browser & Reader (/VAULT/*.md)
// - List mode: 60 FPS kinetic list of .md notes with Obsidian purple accents
// - Reader mode: fast zero-AST Markdown renderer (# H1, ## H2, bullets, checkboxes,
//   quotes, [[wikilinks]]) with smooth 60 FPS kinetic scrolling

use alloc::string::String;
use alloc::vec::Vec;
use embedded_graphics::mono_font::ascii::{FONT_8X13, FONT_10X20};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle, RoundedRectangle};
use embedded_graphics::text::{Alignment, Text};

use crate::drivers::framebuffer::Framebuffer;
use crate::i18n::{tr, Lang, TextKey};
use crate::peripherals::sdcard::VaultNoteEntry;
use crate::peripherals::touch::TouchPoint;
use crate::ui::theme::{
    self, ACCENT_CYAN, ACCENT_MINT, ACCENT_PURPLE, BG_PURE, CARD_BG, CARD_PRESSED, CX, H,
    TEXT_DIM, TEXT_SOFT, W,
};

const LIST_START_Y: i32 = 62;
const CARD_H: i32 = 62;
const CARD_GAP: i32 = 10;
const LINE_H: i32 = 22;
const READER_TOP: i32 = 58;

#[derive(Clone, Copy)]
enum MdKind {
    H1,
    H2,
    Body,
    Bullet,
    CheckDone,
    CheckOpen,
    Quote,
    Wiki,
    Blank,
}

struct MdLine {
    kind: MdKind,
    text: String,
}

pub struct VaultReader {
    open_note_idx: Option<usize>,
    open_title: String,
    lines: Vec<MdLine>,
    scroll_y: f32,
    vel_y: f32,
    dragging: bool,
    drag_start_x: i32,
    drag_start_y: i32,
    last_x: i32,
    last_y: i32,
    moved_far: bool,
    pressed_idx: Option<usize>,
    dirty: bool,
}

impl VaultReader {
    pub fn new() -> Self {
        Self {
            open_note_idx: None,
            open_title: String::new(),
            lines: Vec::new(),
            scroll_y: 0.0,
            vel_y: 0.0,
            dragging: false,
            drag_start_x: 0,
            drag_start_y: 0,
            last_x: 0,
            last_y: 0,
            moved_far: false,
            pressed_idx: None,
            dirty: true,
        }
    }

    pub fn is_reading(&self) -> bool {
        self.open_note_idx.is_some()
    }

    pub fn close_note(&mut self) {
        self.open_note_idx = None;
        self.lines.clear();
        self.scroll_y = 0.0;
        self.vel_y = 0.0;
        self.dragging = false;
        self.dirty = true;
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn take_dirty(&mut self) -> bool {
        let d = self.dirty;
        self.dirty = false;
        d
    }

    pub fn stop_scroll(&mut self, note_count: usize) {
        self.vel_y = 0.0;
        self.dragging = false;
        self.pressed_idx = None;
        self.moved_far = false;
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll(note_count));
    }

    pub fn open_markdown(&mut self, idx: usize, title: &str, raw: &[u8]) {
        self.open_note_idx = Some(idx);
        self.open_title.clear();
        self.open_title.push_str(title);
        self.lines.clear();
        self.scroll_y = 0.0;
        self.vel_y = 0.0;
        self.dragging = false;

        let text = core::str::from_utf8(raw).unwrap_or("");
        for raw_line in text.lines() {
            let line = raw_line.trim_end();
            if line.is_empty() {
                self.lines.push(MdLine {
                    kind: MdKind::Blank,
                    text: String::new(),
                });
                continue;
            }
            let (kind, body, max_cols) = if let Some(rest) = line.strip_prefix("# ") {
                (MdKind::H1, rest.trim(), 32usize)
            } else if let Some(rest) = line.strip_prefix("## ") {
                (MdKind::H2, rest.trim(), 34usize)
            } else if let Some(rest) = line.strip_prefix("### ") {
                (MdKind::H2, rest.trim(), 34usize)
            } else if let Some(rest) = line.strip_prefix("- [x] ").or_else(|| line.strip_prefix("- [X] ")) {
                (MdKind::CheckDone, rest.trim(), 38usize)
            } else if let Some(rest) = line.strip_prefix("- [ ] ") {
                (MdKind::CheckOpen, rest.trim(), 38usize)
            } else if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
                (MdKind::Bullet, rest.trim(), 38usize)
            } else if let Some(rest) = line.strip_prefix("> ") {
                (MdKind::Quote, rest.trim(), 38usize)
            } else if line.contains("[[") && line.contains("]]") {
                (MdKind::Wiki, line.trim(), 40usize)
            } else {
                (MdKind::Body, line.trim(), 42usize)
            };

            // Simple clean word-wrap into screen-safe ASCII chunks
            let mut cur = String::new();
            for word in body.split_whitespace() {
                if !cur.is_empty() && cur.len() + 1 + word.len() > max_cols {
                    self.lines.push(MdLine {
                        kind,
                        text: cur,
                    });
                    cur = String::new();
                }
                if !cur.is_empty() {
                    cur.push(' ');
                }
                for ch in word.chars() {
                    cur.push(sanitize_ascii(ch));
                }
            }
            if !cur.is_empty() {
                self.lines.push(MdLine { kind, text: cur });
            }
            if self.lines.len() >= 450 {
                break;
            }
        }
        self.dirty = true;
    }

    fn max_scroll(&self, note_count: usize) -> f32 {
        if self.open_note_idx.is_some() {
            let total = READER_TOP + (self.lines.len() as i32) * LINE_H + 56;
            (total - H).max(0) as f32
        } else {
            let total = LIST_START_Y + (note_count as i32) * (CARD_H + CARD_GAP) + 56;
            (total - H).max(0) as f32
        }
    }

    pub fn is_animating(&self, note_count: usize) -> bool {
        let max_s = self.max_scroll(note_count);
        self.dragging || self.vel_y.abs() > 0.25 || self.scroll_y < -0.4 || self.scroll_y > max_s + 0.4
    }

    fn hit_list(&self, y: i32, count: usize) -> Option<usize> {
        if y < 52 || y > H - 30 {
            return None;
        }
        let cy = y + self.scroll_y as i32;
        for i in 0..count {
            let iy = LIST_START_Y + i as i32 * (CARD_H + CARD_GAP);
            if cy >= iy && cy < iy + CARD_H {
                return Some(i);
            }
        }
        None
    }

    /// Returns `Some(note_idx)` when the user taps a note in list mode to open it.
    pub fn update(&mut self, live_touch: Option<TouchPoint>, dt_ms: u32, note_count: usize) -> Option<usize> {
        let max_s = self.max_scroll(note_count);
        let dt = (dt_ms as f32 / 16.67).clamp(0.25, 3.0);

        match live_touch {
            Some(tp) => {
                let x = tp.x as i32;
                let y = tp.y as i32;
                if !self.dragging {
                    self.dragging = true;
                    self.drag_start_x = x;
                    self.drag_start_y = y;
                    self.last_x = x;
                    self.last_y = y;
                    self.moved_far = false;
                    self.vel_y = 0.0;
                    if self.open_note_idx.is_none() {
                        let hit = self.hit_list(y, note_count);
                        if self.pressed_idx != hit {
                            self.pressed_idx = hit;
                            self.dirty = true;
                        }
                    }
                } else {
                    let dy = y - self.last_y;
                    if (x - self.drag_start_x).abs() > 14 || (y - self.drag_start_y).abs() > 14 {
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
                        self.scroll_y = (self.scroll_y - dy as f32 * factor).clamp(-80.0, max_s + 80.0);
                        let inst = (-(dy as f32)) / dt;
                        self.vel_y = (self.vel_y * 0.40 + inst * 0.60).clamp(-56.0, 56.0);
                        self.dirty = true;
                    } else {
                        self.vel_y *= 0.55;
                    }
                    self.last_x = x;
                    self.last_y = y;
                }
            }
            None => {
                if self.dragging {
                    self.dragging = false;
                    if self.pressed_idx.take().is_some() {
                        self.dirty = true;
                    }
                    let dx = self.last_x - self.drag_start_x;
                    let dy = (self.last_y - self.drag_start_y).abs();
                    if self.open_note_idx.is_some() {
                        // Swipe right or tap top-left < BACK pill closes note cleanly
                        if (dx > 60 && dx > dy) || (!self.moved_far && self.last_y < 54 && self.last_x < 170) {
                            self.close_note();
                            return None;
                        }
                    } else if !self.moved_far {
                        self.vel_y = 0.0;
                        if let Some(idx) = self.hit_list(self.last_y, note_count) {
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

    pub fn render(&self, fb: &mut Framebuffer, lang: Lang, notes: &[VaultNoteEntry], has_sd: bool) {
        fb.clear_color(BG_PURE);

        if self.open_note_idx.is_some() {
            self.render_reader(fb, lang);
            return;
        }

        let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
        let dim = MonoTextStyle::new(&FONT_8X13, TEXT_DIM);

        if !has_sd || notes.is_empty() {
            let msg = if !has_sd {
                tr(lang, TextKey::StatusNoSd)
            } else {
                tr(lang, TextKey::StatusNoNotes)
            };
            let _ = Text::with_alignment(msg, Point::new(CX, H / 2), white, Alignment::Center).draw(fb);
        } else {
            let scroll = self.scroll_y as i32;
            for (i, n) in notes.iter().enumerate() {
                let y = LIST_START_Y + i as i32 * (CARD_H + CARD_GAP) - scroll;
                if y + CARD_H < 44 || y > H - 24 {
                    continue;
                }
                let inset = theme::corner_inset(y, CARD_H);
                let x = 22 + inset;
                let w = (W - 44 - inset * 2).max(180);
                let bg = if self.pressed_idx == Some(i) { CARD_PRESSED } else { CARD_BG };

                let _ = RoundedRectangle::with_equal_corners(
                    Rectangle::new(Point::new(x, y), Size::new(w as u32, CARD_H as u32)),
                    Size::new(18, 18),
                )
                .into_styled(PrimitiveStyle::with_fill(bg))
                .draw(fb);

                // Obsidian violet accent bar on left
                let _ = RoundedRectangle::with_equal_corners(
                    Rectangle::new(Point::new(x + 12, y + 14), Size::new(6, 34)),
                    Size::new(3, 3),
                )
                .into_styled(PrimitiveStyle::with_fill(ACCENT_PURPLE))
                .draw(fb);

                let title = n.display_name.strip_suffix(".MD").unwrap_or(&n.display_name);
                let _ = Text::new(title, Point::new(x + 30, y + 38), white).draw(fb);

                let mut kbuf = [0u8; 16];
                let kstr = theme::fmt_kb(&mut kbuf, n.size_bytes);
                let _ = Text::with_alignment(kstr, Point::new(x + w - 18, y + 36), dim, Alignment::Right)
                    .draw(fb);
            }
        }

        // Top mask + title
        let _ = Rectangle::new(Point::zero(), Size::new(W as u32, 54))
            .into_styled(PrimitiveStyle::with_fill(BG_PURE))
            .draw(fb);
        let _ = theme::draw_top_handle(fb);
        let _ = Text::with_alignment(
            tr(lang, TextKey::PageVault),
            Point::new(CX, 42),
            MonoTextStyle::new(&FONT_10X20, ACCENT_PURPLE),
            Alignment::Center,
        )
        .draw(fb);

        let _ = Rectangle::new(Point::new(0, H - 28), Size::new(W as u32, 28))
            .into_styled(PrimitiveStyle::with_fill(BG_PURE))
            .draw(fb);
        let _ = theme::draw_page_dots(fb, 2);
    }

    fn render_reader(&self, fb: &mut Framebuffer, lang: Lang) {
        let h1 = MonoTextStyle::new(&FONT_10X20, ACCENT_CYAN);
        let h2 = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
        let body = MonoTextStyle::new(&FONT_8X13, TEXT_SOFT);
        let quote = MonoTextStyle::new(&FONT_8X13, TEXT_DIM);
        let wiki = MonoTextStyle::new(&FONT_8X13, ACCENT_PURPLE);
        let done = MonoTextStyle::new(&FONT_8X13, ACCENT_MINT);

        let scroll = self.scroll_y as i32;
        for (i, line) in self.lines.iter().enumerate() {
            let y = READER_TOP + i as i32 * LINE_H - scroll;
            if y < 44 || y > H - 14 {
                continue;
            }
            match line.kind {
                MdKind::Blank => {}
                MdKind::H1 => {
                    let _ = Text::new(&line.text, Point::new(24, y + 16), h1).draw(fb);
                }
                MdKind::H2 => {
                    let _ = Text::new(&line.text, Point::new(24, y + 16), h2).draw(fb);
                }
                MdKind::Bullet => {
                    let _ = Rectangle::new(Point::new(26, y + 8), Size::new(5, 5))
                        .into_styled(PrimitiveStyle::with_fill(ACCENT_CYAN))
                        .draw(fb);
                    let _ = Text::new(&line.text, Point::new(40, y + 15), body).draw(fb);
                }
                MdKind::CheckDone => {
                    let _ = Text::new("[x]", Point::new(24, y + 15), done).draw(fb);
                    let _ = Text::new(&line.text, Point::new(56, y + 15), done).draw(fb);
                }
                MdKind::CheckOpen => {
                    let _ = Text::new("[ ]", Point::new(24, y + 15), quote).draw(fb);
                    let _ = Text::new(&line.text, Point::new(56, y + 15), body).draw(fb);
                }
                MdKind::Quote => {
                    let _ = Rectangle::new(Point::new(24, y + 2), Size::new(3, 16))
                        .into_styled(PrimitiveStyle::with_fill(ACCENT_PURPLE))
                        .draw(fb);
                    let _ = Text::new(&line.text, Point::new(36, y + 15), quote).draw(fb);
                }
                MdKind::Wiki => {
                    let _ = Text::new(&line.text, Point::new(24, y + 15), wiki).draw(fb);
                }
                MdKind::Body => {
                    let _ = Text::new(&line.text, Point::new(24, y + 15), body).draw(fb);
                }
            }
        }

        // Top reader bar (< BACK + note title)
        let _ = Rectangle::new(Point::zero(), Size::new(W as u32, 52))
            .into_styled(PrimitiveStyle::with_fill(BG_PURE))
            .draw(fb);
        let _ = Text::new(
            tr(lang, TextKey::VaultBack),
            Point::new(46, 36),
            MonoTextStyle::new(&FONT_8X13, ACCENT_PURPLE),
        )
        .draw(fb);
        let short_t = if self.open_title.len() > 14 {
            &self.open_title[..14]
        } else {
            self.open_title.as_str()
        };
        let _ = Text::with_alignment(
            short_t,
            Point::new(CX + 38, 36),
            MonoTextStyle::new(&FONT_8X13, Rgb565::WHITE),
            Alignment::Center,
        )
        .draw(fb);
    }
}

fn sanitize_ascii(ch: char) -> char {
    match ch {
        'à' | 'â' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' | 'ö' => 'o',
        'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'À' | 'Â' => 'A',
        'É' | 'È' | 'Ê' => 'E',
        '’' | '‘' => '\'',
        '“' | '”' => '"',
        c if c.is_ascii() => c,
        _ => ' ',
    }
}

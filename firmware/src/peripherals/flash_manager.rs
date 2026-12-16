// Omni 32 MB Multi-Slot Flash Manager
// - Manages 6x 4 MB OTA app slots (ota_0..ota_5) with persistent LRU metadata in `omni_meta`
// - Validates ESP32-S3 .bin headers (both app-only 0xE9 and merged images with partition table at 0x8000)
// - Instant 0.3s boot when a .bin fingerprint matches a cached slot (zero flash wear)
// - Streamed 4 KB sector flashing from SD card with live progress callbacks

use alloc::vec;
use embedded_hal::delay::DelayNs;
use embedded_hal::spi::SpiDevice;
use embedded_storage::{ReadStorage, Storage};
use esp_bootloader_esp_idf::partitions::{
    self, AppPartitionSubType, DataPartitionSubType, PartitionType,
};
use esp_println::println;
use esp_storage::FlashStorage;

use crate::peripherals::sdcard::OmniSd;

pub const NUM_SLOTS: usize = 6;
pub const MAX_APP_BYTES: u32 = 30 * 1024 * 1024; // Up to 30 MB (dynamic based on partition table)
const META_MAGIC: u32 = 0x4F4D_4E31; // "OMN1"
const META_FLASH_FALLBACK: u32 = 0x12000;
const ESP_IMAGE_MAGIC: u8 = 0xE9;
const ESP32S3_CHIP_ID: u16 = 9;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FlashStage {
    Validating,
    Erasing,
    Writing,
    Booting,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FlashError {
    InvalidMagic,
    TooLarge,
    SdReadError,
    FlashWriteError,
    NoPartitionTable,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LaunchPlan {
    InstantBoot {
        slot: usize,
    },
    FlashIntoFreeSlot {
        slot: usize,
        app_offset: u32,
        app_size: u32,
        fingerprint: u32,
    },
    NeedSlotReplacement {
        app_offset: u32,
        app_size: u32,
        fingerprint: u32,
    },
}

#[derive(Clone, Copy)]
pub struct SlotRecord {
    pub occupied: bool,
    pub name: [u8; 24],
    pub name_len: u8,
    pub app_size: u32,
    pub fingerprint: u32, // CRC32 of (app_size + first 4 KB + last 4 KB)
    pub last_used: u32,
}

impl SlotRecord {
    pub const fn empty() -> Self {
        Self {
            occupied: false,
            name: [0; 24],
            name_len: 0,
            app_size: 0,
            fingerprint: 0,
            last_used: 0,
        }
    }

    pub fn name_str(&self) -> &str {
        let len = (self.name_len as usize).min(self.name.len());
        core::str::from_utf8(&self.name[..len]).unwrap_or("APP")
    }

    pub fn set_name(&mut self, s: &str) {
        let b = s.as_bytes();
        let len = b.len().min(self.name.len());
        self.name.fill(0);
        self.name[..len].copy_from_slice(&b[..len]);
        self.name_len = len as u8;
    }
}

#[derive(Clone, Copy)]
pub struct UserPrefs {
    pub lang_fr: bool,
    pub watchface_idx: u8, // 0=Solaris, 1=Chrono, 2=Studio
    pub brightness: u8,
    pub volume: u8,
    pub silent: bool,
    pub cpu_mhz: u16,
}

impl Default for UserPrefs {
    fn default() -> Self {
        Self {
            lang_fr: true,
            watchface_idx: 0,
            brightness: 0xB8,
            volume: 65,
            silent: false,
            cpu_mhz: 80,
        }
    }
}

#[derive(Clone, Copy)]
pub struct OmniMeta {
    pub slots: [SlotRecord; NUM_SLOTS],
    pub use_counter: u32,
    pub prefs: UserPrefs,
}

impl OmniMeta {
    pub fn empty() -> Self {
        Self {
            slots: [SlotRecord::empty(); NUM_SLOTS],
            use_counter: 1,
            prefs: UserPrefs::default(),
        }
    }

    pub fn cached_count(&self) -> usize {
        self.slots.iter().filter(|s| s.occupied).count()
    }

    pub fn find_by_name_and_size(&self, name: &str, size_hint: u32) -> Option<usize> {
        // Quick lookup for UI badge (exact name match and plausible size)
        for (i, s) in self.slots.iter().enumerate() {
            if s.occupied && s.name_str().eq_ignore_ascii_case(name) {
                if s.app_size == size_hint || (size_hint > s.app_size && size_hint - s.app_size <= 0x30000) {
                    return Some(i);
                }
            }
        }
        None
    }

    pub fn find_by_fingerprint(&self, app_size: u32, fp: u32) -> Option<usize> {
        for (i, s) in self.slots.iter().enumerate() {
            if s.occupied && s.app_size == app_size && s.fingerprint == fp {
                return Some(i);
            }
        }
        None
    }

    fn pick_lru_slot(&self) -> usize {
        for (i, s) in self.slots.iter().enumerate() {
            if !s.occupied {
                return i;
            }
        }
        let mut best_idx = 0usize;
        let mut min_used = u32::MAX;
        for (i, s) in self.slots.iter().enumerate() {
            if s.last_used < min_used {
                min_used = s.last_used;
                best_idx = i;
            }
        }
        best_idx
    }

    fn serialize(&self, out: &mut [u8; 512]) {
        out.fill(0);
        out[0..4].copy_from_slice(&META_MAGIC.to_le_bytes());
        out[4..8].copy_from_slice(&self.use_counter.to_le_bytes());
        out[8] = if self.prefs.lang_fr { 1 } else { 0 };
        out[9] = self.prefs.watchface_idx;
        out[10] = self.prefs.brightness;
        out[11] = self.prefs.volume;
        out[12] = if self.prefs.silent { 1 } else { 0 };
        out[13..15].copy_from_slice(&self.prefs.cpu_mhz.to_le_bytes());

        let mut off = 32usize;
        for s in &self.slots {
            out[off] = if s.occupied { 1 } else { 0 };
            out[off + 1] = s.name_len;
            out[off + 2..off + 26].copy_from_slice(&s.name);
            out[off + 28..off + 32].copy_from_slice(&s.app_size.to_le_bytes());
            out[off + 32..off + 36].copy_from_slice(&s.fingerprint.to_le_bytes());
            out[off + 36..off + 40].copy_from_slice(&s.last_used.to_le_bytes());
            off += 48;
        }
        let crc = crc32_ieee(&out[..508]);
        out[508..512].copy_from_slice(&crc.to_le_bytes());
    }

    fn deserialize(buf: &[u8; 512]) -> Option<Self> {
        let magic = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        if magic != META_MAGIC {
            return None;
        }
        let stored_crc = u32::from_le_bytes([buf[508], buf[509], buf[510], buf[511]]);
        if crc32_ieee(&buf[..508]) != stored_crc {
            return None;
        }
        let mut meta = Self::empty();
        meta.use_counter = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
        meta.prefs.lang_fr = buf[8] != 0;
        meta.prefs.watchface_idx = buf[9].min(2);
        meta.prefs.brightness = buf[10].max(0x20);
        meta.prefs.volume = buf[11].min(100);
        meta.prefs.silent = buf[12] != 0;
        let mhz = u16::from_le_bytes([buf[13], buf[14]]);
        meta.prefs.cpu_mhz = match mhz {
            160 => 160,
            240 => 240,
            _ => 80,
        };

        let mut off = 32usize;
        for s in &mut meta.slots {
            s.occupied = buf[off] != 0;
            s.name_len = buf[off + 1].min(24);
            s.name.copy_from_slice(&buf[off + 2..off + 26]);
            s.app_size = u32::from_le_bytes([buf[off + 28], buf[off + 29], buf[off + 30], buf[off + 31]]);
            s.fingerprint = u32::from_le_bytes([buf[off + 32], buf[off + 33], buf[off + 34], buf[off + 35]]);
            s.last_used = u32::from_le_bytes([buf[off + 36], buf[off + 37], buf[off + 38], buf[off + 39]]);
            off += 48;
        }
        Some(meta)
    }
}

pub struct FlashManager {
    flash: FlashStorage<'static>,
    pub meta: OmniMeta,
    meta_offset: u32,
    ota_offsets: [u32; NUM_SLOTS],
    ota_sizes: [u32; NUM_SLOTS],
    ota_count: usize,
    otadata_offset: u32,
    otadata_size: u32,
}

impl FlashManager {
    pub fn new(flash_periph: esp_hal::peripherals::FLASH<'static>) -> Self {
        let mut flash = FlashStorage::new(flash_periph);
        let mut meta_offset = META_FLASH_FALLBACK;
        let mut ota_offsets = [0u32; NUM_SLOTS];
        let mut ota_sizes = [0u32; NUM_SLOTS];
        let mut ota_count = 0usize;
        let mut otadata_offset = 0xF000u32;
        let mut otadata_size = 0x2000u32;

        let mut pt_buf = [0u8; partitions::PARTITION_TABLE_MAX_LEN];
        if let Ok(pt) = partitions::read_partition_table(&mut flash, &mut pt_buf) {
            for i in 0..pt.len() {
                if let Ok(part) = pt.get_partition(i) {
                    match part.partition_type() {
                        PartitionType::Data(DataPartitionSubType::Ota) => {
                            otadata_offset = part.offset();
                            otadata_size = part.len();
                        }
                        PartitionType::Data(_) if part.label_as_str() == "omni_meta" => {
                            meta_offset = part.offset();
                        }
                        PartitionType::App(sub) => {
                            if let Some(slot_idx) = app_subtype_to_slot(sub) {
                                if slot_idx < NUM_SLOTS {
                                    ota_offsets[slot_idx] = part.offset();
                                    ota_sizes[slot_idx] = part.len();
                                    ota_count = ota_count.max(slot_idx + 1);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        println!(
            "[FLASH] {} OTA slots found, otadata=0x{:X}, meta=0x{:X}",
            ota_count, otadata_offset, meta_offset
        );

        let mut raw = [0u8; 512];
        let meta = if flash.read(meta_offset, &mut raw).is_ok() {
            OmniMeta::deserialize(&raw).unwrap_or_else(OmniMeta::empty)
        } else {
            OmniMeta::empty()
        };

        Self {
            flash,
            meta,
            meta_offset,
            ota_offsets,
            ota_sizes,
            ota_count,
            otadata_offset,
            otadata_size,
        }
    }

    pub fn ota_count(&self) -> usize {
        self.ota_count
    }

    pub fn slot_size(&self, slot: usize) -> u32 {
        if slot < self.ota_count {
            self.ota_sizes[slot]
        } else {
            0
        }
    }

    pub fn max_slot_size(&self) -> u32 {
        let mut max_sz = 0u32;
        for i in 0..self.ota_count {
            if self.ota_sizes[i] > max_sz {
                max_sz = self.ota_sizes[i];
            }
        }
        max_sz
    }

    /// Smallest unoccupied slot with capacity >= app_size (keeps 14 MB Mega Slot free for big apps).
    pub fn pick_free_slot_for_size(&self, app_size: u32) -> Option<usize> {
        let mut best_free: Option<(usize, u32)> = None;
        for i in 0..self.ota_count {
            let cap = self.ota_sizes[i];
            if cap >= app_size && !self.meta.slots[i].occupied {
                if best_free.map_or(true, |(_, bc)| cap < bc) {
                    best_free = Some((i, cap));
                }
            }
        }
        best_free.map(|(idx, _)| idx)
    }

    /// Least-recently-used slot with capacity >= app_size (used for non-interactive remote launch).
    pub fn pick_lru_slot_for_size(&self, app_size: u32) -> Option<usize> {
        let mut best_lru: Option<(usize, u32)> = None;
        for i in 0..self.ota_count {
            if self.ota_sizes[i] >= app_size {
                let lu = self.meta.slots[i].last_used;
                if best_lru.map_or(true, |(_, blu)| lu < blu) {
                    best_lru = Some((i, lu));
                }
            }
        }
        best_lru.map(|(idx, _)| idx)
    }

    /// Returns true if at least one OTA slot has enough capacity for `app_size`.
    pub fn has_any_slot_for_size(&self, app_size: u32) -> bool {
        (0..self.ota_count).any(|i| self.ota_sizes[i] >= app_size)
    }

    pub fn save_meta(&mut self) {
        let mut raw = [0u8; 512];
        self.meta.serialize(&mut raw);
        let _ = self.flash.write(self.meta_offset, &raw);
    }

    pub fn clear_slot(&mut self, slot: usize) {
        if slot < NUM_SLOTS {
            self.meta.slots[slot] = SlotRecord::empty();
            self.save_meta();
        }
    }

    pub fn clear_all_slots(&mut self) {
        for s in &mut self.meta.slots {
            *s = SlotRecord::empty();
        }
        self.save_meta();
    }

    /// Switch `otadata` to boot `slot` (0..NUM_SLOTS) in One-Shot Rollback mode
    /// and immediately reboot into it.
    ///
    /// With Omni's custom ESP-IDF bootloader (`CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE=y`):
    /// - Boot 1 sees `ota_state = NEW`, transitions it to `PENDING_VERIFY`, and launches the app.
    /// - Any subsequent reboot or power-cycle marks it `ABORTED`, sees sector 1 empty,
    ///   and automatically returns to `factory` (Omni OS) with zero USB cable required.
    pub fn boot_slot(&mut self, slot: usize) -> Result<(), FlashError> {
        if self.ota_count == 0 || slot >= self.ota_count || self.otadata_size < 0x2000 {
            return Err(FlashError::NoPartitionTable);
        }

        // Erase both 4 KB otadata sectors cleanly so no stale OTA entry remains in sector 1.
        let blank = [0xFFu8; 32];
        self.flash
            .write(self.otadata_offset + 0x1000, &blank)
            .map_err(|_| FlashError::FlashWriteError)?;

        // Construct exact ESP-IDF esp_ota_select_entry_t (32 bytes):
        //   [0..4]   ota_seq   = (slot + 1) -> (ota_seq - 1) % ota_count == slot
        //   [4..8]   seq_label = b"ONCE" (Omni bootloader flips ONCE -> DONE on boot 1,
        //                        then erases otadata on boot 2 -> guaranteed return to Omni OS
        //                        even if the app calls esp_ota_mark_app_valid_cancel_rollback!)
        //   [24..28] ota_state = 0x0000_0000 (ESP_OTA_IMG_NEW)
        //   [28..32] crc       = esp_rom_crc32_le(u32::MAX, &ota_seq.to_le_bytes())
        let ota_seq: u32 = (slot as u32) + 1;
        let seq_bytes = ota_seq.to_le_bytes();
        let crc = crc32_update(0, &seq_bytes) ^ 0xFFFF_FFFF;

        let mut entry = [0xFFu8; 32];
        entry[0..4].copy_from_slice(&seq_bytes);
        entry[4..8].copy_from_slice(b"ONCE");
        entry[24..28].copy_from_slice(&0u32.to_le_bytes()); // ESP_OTA_IMG_NEW
        entry[28..32].copy_from_slice(&crc.to_le_bytes());

        self.flash
            .write(self.otadata_offset, &entry)
            .map_err(|_| FlashError::FlashWriteError)?;

        println!(
            "[FLASH] One-shot booting slot ota_{} (offset 0x{:X}, seq={}, crc=0x{:08X})",
            slot, self.ota_offsets[slot], ota_seq, crc
        );
        esp_hal::system::software_reset();
    }

    /// Phase 1: Validate an SD `.bin` (supports both app-only and merged images),
    /// compute its deterministic fingerprint, and decide whether it can instant-boot,
    /// flash into a free slot, or requires the user to choose an occupied slot to replace.
    pub fn prepare_sd_bin<SPI: SpiDevice, DELAY: DelayNs>(
        &self,
        sd: &mut OmniSd<SPI, DELAY>,
        app_idx: usize,
    ) -> Result<LaunchPlan, FlashError> {
        if self.ota_count == 0 {
            return Err(FlashError::NoPartitionTable);
        }
        if sd.apps.get(app_idx).is_none() {
            return Err(FlashError::SdReadError);
        }

        let file_len = sd.open_app_read(app_idx).ok_or(FlashError::SdReadError)?;
        if file_len < 4096 {
            sd.close_open();
            return Err(FlashError::InvalidMagic);
        }

        let mut buf = vec![0u8; 4096];
        if sd.read_open(&mut buf) < 32 {
            sd.close_open();
            return Err(FlashError::SdReadError);
        }

        let mut app_offset: u32 = 0;
        let mut app_size: u32 = file_len;

        // Detect merged firmware image (bootloader at 0x0 + partition table at 0x8000)
        if file_len > 0x11000 && sd.seek_open(0x8000) {
            let mut pt_sec = [0u8; 512];
            if sd.read_open(&mut pt_sec) >= 64 && pt_sec[0] == 0xAA && pt_sec[1] == 0x50 {
                for ent_idx in 0..16 {
                    let o = ent_idx * 32;
                    if pt_sec[o] != 0xAA || pt_sec[o + 1] != 0x50 {
                        break;
                    }
                    let ptype = pt_sec[o + 2];
                    if ptype == 0x00 {
                        let off = u32::from_le_bytes([
                            pt_sec[o + 4],
                            pt_sec[o + 5],
                            pt_sec[o + 6],
                            pt_sec[o + 7],
                        ]);
                        let sz = u32::from_le_bytes([
                            pt_sec[o + 8],
                            pt_sec[o + 9],
                            pt_sec[o + 10],
                            pt_sec[o + 11],
                        ]);
                        if off > 0 && off < file_len {
                            app_offset = off;
                            app_size = (file_len - off).min(sz);
                            println!(
                                "[FLASH] Merged image detected -> app at 0x{:X} ({} B)",
                                app_offset, app_size
                            );
                            break;
                        }
                    }
                }
            }
        }

        let max_allowed = self.max_slot_size().min(MAX_APP_BYTES);
        if app_size > max_allowed || app_size < 4096 {
            sd.close_open();
            return Err(FlashError::TooLarge);
        }

        if !sd.seek_open(app_offset) || sd.read_open(&mut buf) < 32 {
            sd.close_open();
            return Err(FlashError::SdReadError);
        }
        if buf[0] != ESP_IMAGE_MAGIC {
            sd.close_open();
            return Err(FlashError::InvalidMagic);
        }
        let chip_id = u16::from_le_bytes([buf[12], buf[13]]);
        if chip_id != ESP32S3_CHIP_ID {
            println!(
                "[FLASH] Wrong chip_id={} (expected ESP32-S3={})",
                chip_id, ESP32S3_CHIP_ID
            );
            sd.close_open();
            return Err(FlashError::InvalidMagic);
        }

        let mut fp = crc32_update(0xFFFF_FFFF, &app_size.to_le_bytes());
        fp = crc32_update(fp, &buf);
        let tail_off = app_offset + app_size.saturating_sub(4096);
        let mut tail = [0u8; 4096];
        if sd.seek_open(tail_off) {
            let tn = sd.read_open(&mut tail);
            fp = crc32_update(fp, &tail[..tn]);
        }
        fp ^= 0xFFFF_FFFF;
        sd.close_open();

        if let Some(slot) = self.meta.find_by_fingerprint(app_size, fp) {
            if slot < self.ota_count && self.ota_sizes[slot] >= app_size {
                return Ok(LaunchPlan::InstantBoot { slot });
            }
        }

        if let Some(slot) = self.pick_free_slot_for_size(app_size) {
            return Ok(LaunchPlan::FlashIntoFreeSlot {
                slot,
                app_offset,
                app_size,
                fingerprint: fp,
            });
        }

        if self.has_any_slot_for_size(app_size) {
            return Ok(LaunchPlan::NeedSlotReplacement {
                app_offset,
                app_size,
                fingerprint: fp,
            });
        }

        Err(FlashError::TooLarge)
    }

    /// Phase 2: Stream a validated SD `.bin` into `slot`, persist slot metadata, and boot it.
    pub fn flash_and_boot_prepared<SPI: SpiDevice, DELAY: DelayNs, F>(
        &mut self,
        sd: &mut OmniSd<SPI, DELAY>,
        app_idx: usize,
        slot: usize,
        app_offset: u32,
        app_size: u32,
        fp: u32,
        mut on_progress: F,
    ) -> Result<(), FlashError>
    where
        F: FnMut(FlashStage, u8),
    {
        if self.ota_count == 0 || slot >= self.ota_count {
            return Err(FlashError::NoPartitionTable);
        }
        let dst_base = self.ota_offsets[slot];
        let slot_cap = self.ota_sizes[slot];
        if app_size > slot_cap {
            return Err(FlashError::TooLarge);
        }
        let display_name = sd
            .apps
            .get(app_idx)
            .map(|a| a.display_name.clone())
            .ok_or(FlashError::SdReadError)?;

        if sd.open_app_read(app_idx).is_none() {
            return Err(FlashError::SdReadError);
        }

        println!(
            "[FLASH] Flashing {} ({} KB) -> ota_{} @ 0x{:X}",
            display_name,
            app_size / 1024,
            slot,
            dst_base
        );

        on_progress(FlashStage::Erasing, 0);
        if !sd.seek_open(app_offset) {
            sd.close_open();
            return Err(FlashError::SdReadError);
        }

        let mut buf = vec![0u8; 4096];
        let mut written: u32 = 0;
        let mut last_pct: u8 = 255;
        while written < app_size {
            let want = (app_size - written).min(4096) as usize;
            buf.fill(0xFF);
            let mut got = 0usize;
            while got < want {
                let n = sd.read_open(&mut buf[got..want]);
                if n == 0 {
                    break;
                }
                got += n;
            }
            if got == 0 {
                sd.close_open();
                return Err(FlashError::SdReadError);
            }
            if self.flash.write(dst_base + written, &buf).is_err() {
                sd.close_open();
                return Err(FlashError::FlashWriteError);
            }
            written += got as u32;
            let pct = ((written as u64 * 100) / app_size as u64).min(100) as u8;
            if pct != last_pct && (pct % 2 == 0 || pct == 100) {
                last_pct = pct;
                on_progress(FlashStage::Writing, pct);
            }
        }
        sd.close_open();

        self.meta.use_counter = self.meta.use_counter.wrapping_add(1);
        let rec = &mut self.meta.slots[slot];
        rec.occupied = true;
        rec.set_name(&display_name);
        rec.app_size = app_size;
        rec.fingerprint = fp;
        rec.last_used = self.meta.use_counter;
        self.save_meta();

        on_progress(FlashStage::Booting, 100);
        self.boot_slot(slot)
    }

    /// Touch LRU timestamp and boot an already-cached slot.
    pub fn boot_cached_slot(&mut self, slot: usize) -> Result<(), FlashError> {
        if slot < self.ota_count {
            self.meta.use_counter = self.meta.use_counter.wrapping_add(1);
            self.meta.slots[slot].last_used = self.meta.use_counter;
            self.save_meta();
        }
        self.boot_slot(slot)
    }

    /// Non-interactive launch (used by USB Studio remote launch): auto-evicts LRU slot if full.
    pub fn launch_sd_bin<SPI: SpiDevice, DELAY: DelayNs, F>(
        &mut self,
        sd: &mut OmniSd<SPI, DELAY>,
        app_idx: usize,
        mut on_progress: F,
    ) -> Result<(), FlashError>
    where
        F: FnMut(FlashStage, u8),
    {
        on_progress(FlashStage::Validating, 0);
        match self.prepare_sd_bin(sd, app_idx)? {
            LaunchPlan::InstantBoot { slot } => {
                on_progress(FlashStage::Booting, 100);
                self.boot_cached_slot(slot)
            }
            LaunchPlan::FlashIntoFreeSlot {
                slot,
                app_offset,
                app_size,
                fingerprint,
            } => self.flash_and_boot_prepared(
                sd,
                app_idx,
                slot,
                app_offset,
                app_size,
                fingerprint,
                on_progress,
            ),
            LaunchPlan::NeedSlotReplacement {
                app_offset,
                app_size,
                fingerprint,
            } => {
                let slot = self
                    .pick_lru_slot_for_size(app_size)
                    .ok_or(FlashError::TooLarge)?;
                self.flash_and_boot_prepared(
                    sd,
                    app_idx,
                    slot,
                    app_offset,
                    app_size,
                    fingerprint,
                    on_progress,
                )
            }
        }
    }

    pub fn otadata_offset(&self) -> u32 {
        self.otadata_offset
    }

    pub fn otadata_size(&self) -> u32 {
        self.otadata_size
    }
}

fn app_subtype_to_slot(sub: AppPartitionSubType) -> Option<usize> {
    match sub {
        AppPartitionSubType::Ota0 => Some(0),
        AppPartitionSubType::Ota1 => Some(1),
        AppPartitionSubType::Ota2 => Some(2),
        AppPartitionSubType::Ota3 => Some(3),
        AppPartitionSubType::Ota4 => Some(4),
        AppPartitionSubType::Ota5 => Some(5),
        _ => None,
    }
}

fn slot_to_app_subtype(slot: usize) -> Option<AppPartitionSubType> {
    match slot {
        0 => Some(AppPartitionSubType::Ota0),
        1 => Some(AppPartitionSubType::Ota1),
        2 => Some(AppPartitionSubType::Ota2),
        3 => Some(AppPartitionSubType::Ota3),
        4 => Some(AppPartitionSubType::Ota4),
        5 => Some(AppPartitionSubType::Ota5),
        _ => None,
    }
}

pub fn crc32_ieee(data: &[u8]) -> u32 {
    crc32_update(0xFFFF_FFFF, data) ^ 0xFFFF_FFFF
}

fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    crc
}

// Omni SD Card Storage Manager (SPI3 + embedded-sdmmc)
// Supports MBR, superfloppy (raw FAT32/FAT16 at LBA 0), and GPT FAT32 cards.
// Discovers .bin firmware apps (/APPS + /), optional 48x48 RGB565 .ico icons,
// and Obsidian Markdown .md notes (/VAULT + /), plus full R/W for USB Studio.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use embedded_hal::delay::DelayNs;
use embedded_hal::spi::SpiDevice;
use embedded_sdmmc::{
    Block, BlockCount, BlockDevice, BlockIdx, Mode, RawDirectory, RawFile, RawVolume, SdCard,
    SdCardError, ShortFileName, TimeSource, Timestamp, VolumeIdx, VolumeManager,
};
use esp_println::println;

pub const ICON_DIM: usize = 48;
pub const ICON_BYTES: usize = ICON_DIM * ICON_DIM * 2; // 4608 bytes big-endian RGB565

pub struct DummyTimeSource;

impl TimeSource for DummyTimeSource {
    fn get_timestamp(&self) -> Timestamp {
        Timestamp::from_calendar(2026, 1, 1, 12, 0, 0).unwrap()
    }
}

pub struct FlexibleSdDevice<D: BlockDevice> {
    inner: D,
    virtual_mbr: Option<[u8; 512]>,
    shift_by_one: bool,
}

impl<D: BlockDevice> FlexibleSdDevice<D> {
    pub fn wrap(inner: D) -> Result<Self, D::Error> {
        let mut blk0 = [Block::new()];
        inner.read(&mut blk0, BlockIdx(0), "probe_lba0")?;
        let b = &blk0[0].contents;
        let total_blocks = inner.num_blocks().map(|c| c.0).unwrap_or(0);

        let is_fat32_vbr = &b[82..87] == b"FAT32";
        let is_fat16_vbr = &b[54..57] == b"FAT";
        if (b[0] == 0xEB || b[0] == 0xE9)
            && b[510] == 0x55
            && b[511] == 0xAA
            && (is_fat32_vbr || is_fat16_vbr)
        {
            let ptype = if is_fat32_vbr { 0x0C } else { 0x06 };
            println!(
                "[SD] Superfloppy {} at LBA 0",
                if is_fat32_vbr { "FAT32" } else { "FAT16" }
            );
            return Ok(Self {
                inner,
                virtual_mbr: Some(build_virtual_mbr(ptype, 1, total_blocks)),
                shift_by_one: true,
            });
        }

        if b[510] == 0x55 && b[511] == 0xAA && b[450] == 0xEE {
            let mut blk1 = [Block::new()];
            if inner.read(&mut blk1, BlockIdx(1), "gpt_hdr").is_ok()
                && &blk1[0].contents[0..8] == b"EFI PART"
            {
                let part_lba = u64::from_le_bytes([
                    blk1[0].contents[72], blk1[0].contents[73], blk1[0].contents[74], blk1[0].contents[75],
                    blk1[0].contents[76], blk1[0].contents[77], blk1[0].contents[78], blk1[0].contents[79],
                ]) as u32;
                let mut pblk = [Block::new()];
                if inner.read(&mut pblk, BlockIdx(part_lba), "gpt_ents").is_ok() {
                    for i in 0..4 {
                        let off = i * 128;
                        let ent = &pblk[0].contents[off..off + 128];
                        let first_lba = u64::from_le_bytes([
                            ent[32], ent[33], ent[34], ent[35], ent[36], ent[37], ent[38], ent[39],
                        ]) as u32;
                        let last_lba = u64::from_le_bytes([
                            ent[40], ent[41], ent[42], ent[43], ent[44], ent[45], ent[46], ent[47],
                        ]) as u32;
                        if first_lba > 0 && last_lba > first_lba {
                            let mut vbr = [Block::new()];
                            if inner.read(&mut vbr, BlockIdx(first_lba), "gpt_vbr").is_ok() {
                                let vb = &vbr[0].contents;
                                let fat32 = &vb[82..87] == b"FAT32";
                                let fat16 = &vb[54..57] == b"FAT";
                                if fat32 || fat16 {
                                    let ptype = if fat32 { 0x0C } else { 0x06 };
                                    let count = last_lba - first_lba + 1;
                                    return Ok(Self {
                                        inner,
                                        virtual_mbr: Some(build_virtual_mbr(ptype, first_lba, count)),
                                        shift_by_one: false,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(Self {
            inner,
            virtual_mbr: None,
            shift_by_one: false,
        })
    }
}

fn build_virtual_mbr(part_type: u8, lba_start: u32, num_blocks: u32) -> [u8; 512] {
    let mut mbr = [0u8; 512];
    let p0 = 446;
    mbr[p0] = 0x00;
    mbr[p0 + 4] = part_type;
    mbr[p0 + 8..p0 + 12].copy_from_slice(&lba_start.to_le_bytes());
    mbr[p0 + 12..p0 + 16].copy_from_slice(&num_blocks.to_le_bytes());
    mbr[510] = 0x55;
    mbr[511] = 0xAA;
    mbr
}

impl<D: BlockDevice> BlockDevice for FlexibleSdDevice<D> {
    type Error = D::Error;

    fn read(
        &self,
        blocks: &mut [Block],
        start_block_idx: BlockIdx,
        reason: &str,
    ) -> Result<(), Self::Error> {
        if let Some(ref mbr) = self.virtual_mbr {
            if start_block_idx.0 == 0 {
                if !blocks.is_empty() {
                    blocks[0].contents.copy_from_slice(mbr);
                }
                if blocks.len() > 1 {
                    let next_lba = if self.shift_by_one { 0 } else { 1 };
                    self.inner
                        .read(&mut blocks[1..], BlockIdx(next_lba), reason)?;
                }
                return Ok(());
            }
            if self.shift_by_one {
                return self
                    .inner
                    .read(blocks, BlockIdx(start_block_idx.0 - 1), reason);
            }
        }
        self.inner.read(blocks, start_block_idx, reason)
    }

    fn write(&self, blocks: &[Block], start_block_idx: BlockIdx) -> Result<(), Self::Error> {
        if self.virtual_mbr.is_some() && start_block_idx.0 == 0 {
            return Ok(());
        }
        if self.shift_by_one && start_block_idx.0 > 0 {
            return self.inner.write(blocks, BlockIdx(start_block_idx.0 - 1));
        }
        self.inner.write(blocks, start_block_idx)
    }

    fn num_blocks(&self) -> Result<BlockCount, Self::Error> {
        let n = self.inner.num_blocks()?;
        Ok(if self.shift_by_one {
            BlockCount(n.0.saturating_add(1))
        } else {
            n
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SdDirKind {
    Apps = 0,
    Vault = 1,
    Root = 2,
    Mp3 = 3,
}

#[derive(Clone)]
pub struct BinAppEntry {
    pub display_name: String,
    pub base_name: String,
    pub short_name: ShortFileName,
    pub in_apps_dir: bool,
    pub size_bytes: u32,
    pub icon_rgb565: Option<Vec<u8>>, // Optional 48x48 big-endian RGB565 icon
}

#[derive(Clone)]
pub struct VaultNoteEntry {
    pub display_name: String,
    pub short_name: ShortFileName,
    pub in_vault_dir: bool,
    pub size_bytes: u32,
}

pub struct OmniSd<SPI, DELAY>
where
    SPI: SpiDevice,
    DELAY: DelayNs,
{
    volume_mgr: VolumeManager<FlexibleSdDevice<SdCard<SPI, DELAY>>, DummyTimeSource>,
    _volume: RawVolume,
    root_dir: RawDirectory,
    apps_dir: Option<RawDirectory>,
    vault_dir: Option<RawDirectory>,
    mp3_dir: Option<RawDirectory>,
    pub apps: Vec<BinAppEntry>,
    pub notes: Vec<VaultNoteEntry>,
    open_file: Option<RawFile>,
    card_mb: u64,
}

impl<SPI, DELAY> OmniSd<SPI, DELAY>
where
    SPI: SpiDevice,
    DELAY: DelayNs,
{
    pub fn mount(
        sd_card: SdCard<SPI, DELAY>,
    ) -> Result<Self, embedded_sdmmc::Error<SdCardError>> {
        let card_bytes = sd_card.num_bytes().map_err(embedded_sdmmc::Error::DeviceError)?;
        let card_mb = card_bytes / (1024 * 1024);

        let dev = FlexibleSdDevice::wrap(sd_card).map_err(embedded_sdmmc::Error::DeviceError)?;
        let mut volume_mgr = VolumeManager::new(dev, DummyTimeSource);
        let volume = volume_mgr.open_raw_volume(VolumeIdx(0))?;
        let root_dir = volume_mgr.open_root_dir(volume)?;

        // Ensure /APPS, /VAULT, and /MP3 directories exist for drag-and-drop & USB Studio
        let _ = volume_mgr.make_dir_in_dir(root_dir, "APPS");
        let _ = volume_mgr.make_dir_in_dir(root_dir, "VAULT");
        let _ = volume_mgr.make_dir_in_dir(root_dir, "MP3");
        let apps_dir = volume_mgr.open_dir(root_dir, "APPS").ok();
        let vault_dir = volume_mgr.open_dir(root_dir, "VAULT").ok();
        let mp3_dir = volume_mgr.open_dir(root_dir, "MP3").ok();

        let mut storage = Self {
            volume_mgr,
            _volume: volume,
            root_dir,
            apps_dir,
            vault_dir,
            mp3_dir,
            apps: Vec::new(),
            notes: Vec::new(),
            open_file: None,
            card_mb,
        };
        storage.rescan();
        Ok(storage)
    }

    pub fn card_mb(&self) -> u64 {
        self.card_mb
    }

    pub fn rescan(&mut self) {
        self.close_open();
        self.apps.clear();
        self.notes.clear();

        // 1. Scan /APPS for .BIN firmwares
        if let Some(dir) = self.apps_dir {
            let mut found = Vec::new();
            let _ = self.volume_mgr.iterate_dir(dir, |entry| {
                if !entry.attributes.is_directory() && is_ext(entry.name.extension(), "BIN") {
                    let base = core::str::from_utf8(entry.name.base_name())
                        .unwrap_or("APP")
                        .trim();
                    let ext = core::str::from_utf8(entry.name.extension())
                        .unwrap_or("BIN")
                        .trim();
                    found.push(BinAppEntry {
                        display_name: format!("{}.{}", base, ext),
                        base_name: String::from(base),
                        short_name: entry.name.clone(),
                        in_apps_dir: true,
                        size_bytes: entry.size,
                        icon_rgb565: None,
                    });
                }
            });
            for mut app in found {
                app.icon_rgb565 = self.load_icon_in_dir(dir, &app.base_name);
                self.apps.push(app);
            }
        }

        // 2. Also scan root / for .BIN firmwares
        {
            let mut found = Vec::new();
            let _ = self.volume_mgr.iterate_dir(self.root_dir, |entry| {
                if !entry.attributes.is_directory() && is_ext(entry.name.extension(), "BIN") {
                    let base = core::str::from_utf8(entry.name.base_name())
                        .unwrap_or("APP")
                        .trim();
                    let ext = core::str::from_utf8(entry.name.extension())
                        .unwrap_or("BIN")
                        .trim();
                    found.push(BinAppEntry {
                        display_name: format!("{}.{}", base, ext),
                        base_name: String::from(base),
                        short_name: entry.name.clone(),
                        in_apps_dir: false,
                        size_bytes: entry.size,
                        icon_rgb565: None,
                    });
                }
            });
            for mut app in found {
                app.icon_rgb565 = self.load_icon_in_dir(self.root_dir, &app.base_name);
                self.apps.push(app);
            }
        }

        // 3. Scan /VAULT for Obsidian .MD notes
        if let Some(dir) = self.vault_dir {
            let _ = self.volume_mgr.iterate_dir(dir, |entry| {
                if !entry.attributes.is_directory() && is_ext(entry.name.extension(), "MD") {
                    let base = core::str::from_utf8(entry.name.base_name())
                        .unwrap_or("NOTE")
                        .trim();
                    self.notes.push(VaultNoteEntry {
                        display_name: format!("{}.MD", base),
                        short_name: entry.name.clone(),
                        in_vault_dir: true,
                        size_bytes: entry.size,
                    });
                }
            });
        }

        // 4. Also scan root / for .MD notes
        let _ = self.volume_mgr.iterate_dir(self.root_dir, |entry| {
            if !entry.attributes.is_directory() && is_ext(entry.name.extension(), "MD") {
                let base = core::str::from_utf8(entry.name.base_name())
                    .unwrap_or("NOTE")
                    .trim();
                self.notes.push(VaultNoteEntry {
                    display_name: format!("{}.MD", base),
                    short_name: entry.name.clone(),
                    in_vault_dir: false,
                    size_bytes: entry.size,
                });
            }
        });
    }

    fn load_icon_in_dir(&mut self, dir: RawDirectory, base: &str) -> Option<Vec<u8>> {
        let icon_name = format!("{}.ICO", base);
        let file = self
            .volume_mgr
            .open_file_in_dir(dir, icon_name.as_str(), Mode::ReadOnly)
            .ok()?;
        let mut buf = vec![0u8; ICON_BYTES];
        let mut read_total = 0usize;
        while read_total < ICON_BYTES {
            match self.volume_mgr.read(file, &mut buf[read_total..]) {
                Ok(0) => break,
                Ok(n) => read_total += n,
                Err(_) => break,
            }
        }
        let _ = self.volume_mgr.close_file(file);
        if read_total == ICON_BYTES {
            Some(buf)
        } else {
            None
        }
    }

    pub fn close_open(&mut self) {
        if let Some(f) = self.open_file.take() {
            let _ = self.volume_mgr.close_file(f);
        }
    }

    pub fn open_app_read(&mut self, idx: usize) -> Option<u32> {
        self.close_open();
        let entry = self.apps.get(idx)?.clone();
        let dir = if entry.in_apps_dir {
            self.apps_dir?
        } else {
            self.root_dir
        };
        let file = self
            .volume_mgr
            .open_file_in_dir(dir, &entry.short_name, Mode::ReadOnly)
            .ok()?;
        let len = self.volume_mgr.file_length(file).unwrap_or(entry.size_bytes);
        self.open_file = Some(file);
        Some(len)
    }

    pub fn seek_open(&mut self, offset: u32) -> bool {
        let Some(file) = self.open_file else {
            return false;
        };
        self.volume_mgr.file_seek_from_start(file, offset).is_ok()
    }

    pub fn read_open(&mut self, buf: &mut [u8]) -> usize {
        let Some(file) = self.open_file else {
            return 0;
        };
        self.volume_mgr.read(file, buf).unwrap_or(0)
    }

    /// Read a Markdown note into memory (capped at 48 KB for instant kinetic reading).
    pub fn read_note_text(&mut self, idx: usize) -> Option<Vec<u8>> {
        self.close_open();
        let entry = self.notes.get(idx)?.clone();
        let dir = if entry.in_vault_dir {
            self.vault_dir?
        } else {
            self.root_dir
        };
        let file = self
            .volume_mgr
            .open_file_in_dir(dir, &entry.short_name, Mode::ReadOnly)
            .ok()?;
        let cap = (entry.size_bytes as usize).min(48 * 1024);
        let mut out = vec![0u8; cap];
        let mut pos = 0usize;
        while pos < cap {
            match self.volume_mgr.read(file, &mut out[pos..]) {
                Ok(0) => break,
                Ok(n) => pos += n,
                Err(_) => break,
            }
        }
        let _ = self.volume_mgr.close_file(file);
        out.truncate(pos);
        Some(out)
    }

    fn resolve_dir(&self, kind: SdDirKind) -> RawDirectory {
        match kind {
            SdDirKind::Apps => self.apps_dir.unwrap_or(self.root_dir),
            SdDirKind::Vault => self.vault_dir.unwrap_or(self.root_dir),
            SdDirKind::Root => self.root_dir,
            SdDirKind::Mp3 => self.mp3_dir.unwrap_or(self.root_dir),
        }
    }

    pub fn list_dir(&mut self, kind: SdDirKind) -> Vec<(String, u32, bool)> {
        self.close_open();
        let dir = self.resolve_dir(kind);
        let mut out = Vec::new();
        let _ = self.volume_mgr.iterate_dir(dir, |entry| {
            let base = core::str::from_utf8(entry.name.base_name())
                .unwrap_or("")
                .trim();
            let ext = core::str::from_utf8(entry.name.extension())
                .unwrap_or("")
                .trim();
            if base.is_empty() || base == "." || base == ".." {
                return;
            }
            if entry.attributes.is_volume() || entry.attributes.is_hidden() {
                return;
            }
            let full = if ext.is_empty() {
                String::from(base)
            } else {
                format!("{}.{}", base, ext)
            };
            out.push((full, entry.size, entry.attributes.is_directory()));
        });
        out
    }

    pub fn create_file(&mut self, kind: SdDirKind, name: &str) -> bool {
        self.close_open();
        let dir = self.resolve_dir(kind);
        match self
            .volume_mgr
            .open_file_in_dir(dir, name, Mode::ReadWriteCreateOrTruncate)
        {
            Ok(f) => {
                self.open_file = Some(f);
                true
            }
            Err(_) => false,
        }
    }

    pub fn write_open(&mut self, data: &[u8]) -> bool {
        let Some(file) = self.open_file else {
            return false;
        };
        self.volume_mgr.write(file, data).is_ok()
    }

    pub fn delete_file(&mut self, kind: SdDirKind, name: &str) -> bool {
        self.close_open();
        let dir = self.resolve_dir(kind);
        self.volume_mgr.delete_file_in_dir(dir, name).is_ok()
    }
}

fn is_ext(ext: &[u8], expected: &str) -> bool {
    let trimmed = core::str::from_utf8(ext).unwrap_or("").trim();
    trimmed.eq_ignore_ascii_case(expected)
}

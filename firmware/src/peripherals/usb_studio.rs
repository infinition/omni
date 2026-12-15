// Omni USB Studio Binary Protocol over ESP32-S3 USB-Serial-JTAG
// Non-blocking frame parser so normal UI stays at 60 FPS while Omni Studio (macOS)
// reads telemetry, syncs time, uploads .bin/.ico/.md files at ~140 KB/s, and launches apps.
//
// Frame layout (both directions):
//   [0..4]  Magic: b"OMNI"
//   [4]     Command / Status byte
//   [5..7]  Payload length (u16 LE, max 4096)
//   [7..7+N] Payload bytes

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use embedded_hal::delay::DelayNs;
use embedded_hal::spi::SpiDevice;
use esp_hal::peripherals::USB_DEVICE;
use esp_hal::usb_serial_jtag::UsbSerialJtag;
use esp_hal::Blocking;

use crate::peripherals::flash_manager::FlashManager;
use crate::peripherals::sdcard::{OmniSd, SdDirKind};

const MAGIC: [u8; 4] = *b"OMNI";
const MAX_PAYLOAD: usize = 4200;

pub const CMD_INFO: u8 = 0x01;
pub const CMD_LIST_APPS: u8 = 0x02;
pub const CMD_LIST_VAULT: u8 = 0x03;
pub const CMD_UPLOAD_START: u8 = 0x04;
pub const CMD_UPLOAD_CHUNK: u8 = 0x05;
pub const CMD_UPLOAD_END: u8 = 0x06;
pub const CMD_DELETE_FILE: u8 = 0x07;
pub const CMD_SYNC_TIME: u8 = 0x08;
pub const CMD_LAUNCH_APP: u8 = 0x09;
pub const CMD_CLEAR_SLOT: u8 = 0x0A;
pub const CMD_REBOOT: u8 = 0x0B;
pub const CMD_SCREENSHOT: u8 = 0x0C;
pub const CMD_SET_VIEW: u8 = 0x0D;
pub const CMD_LIST_DIR: u8 = 0x0E;

pub const RSP_OK: u8 = 0x80;
pub const RSP_ERR: u8 = 0xFF;

#[derive(Clone, Copy)]
pub struct TelemetrySnapshot {
    pub batt_present: bool,
    pub batt_pct: u8,
    pub batt_mv: u16,
    pub charging: bool,
    pub cpu_mhz: u16,
    pub sd_mb: u64,
    pub apps_count: usize,
    pub notes_count: usize,
    pub lang_fr: bool,
    pub watchface_idx: u8,
    pub brightness: u8,
    pub volume: u8,
    pub silent: bool,
}

pub enum StudioEvent {
    None,
    FilesChanged,
    SyncTime {
        year: u8,
        month: u8,
        day: u8,
        hours: u8,
        minutes: u8,
        seconds: u8,
    },
    LaunchApp(usize),
    ClearSlot(u8),
    Reboot,
    Screenshot,
    SetView(u8, u8),
}

pub struct UsbStudio {
    usb: UsbSerialJtag<'static, Blocking>,
    hdr: [u8; 7],
    hdr_pos: usize,
    payload: Vec<u8>,
    payload_pos: usize,
    expected_len: usize,
    active_cmd: u8,
    uploading: bool,
    upload_idle_spins: u32,
    pub host_connected: bool,
}

impl UsbStudio {
    pub fn new(usb_dev: USB_DEVICE<'static>) -> Self {
        Self {
            usb: UsbSerialJtag::new(usb_dev),
            hdr: [0; 7],
            hdr_pos: 0,
            payload: vec![0u8; MAX_PAYLOAD],
            payload_pos: 0,
            expected_len: 0,
            active_cmd: 0,
            uploading: false,
            upload_idle_spins: 0,
            host_connected: false,
        }
    }

    pub fn is_uploading(&self) -> bool {
        self.uploading
    }

    fn write_all_raw(&mut self, data: &[u8]) {
        for &b in data {
            let mut spins = 0u32;
            while self.usb.write_byte_nb(b).is_err() {
                spins += 1;
                if spins > 400_000 {
                    return;
                }
            }
        }
        let _ = self.usb.flush_tx_nb();
    }

    fn send_frame(&mut self, status: u8, data: &[u8]) {
        let len = (data.len().min(MAX_PAYLOAD)) as u16;
        let mut h = [0u8; 7];
        h[0..4].copy_from_slice(&MAGIC);
        h[4] = status;
        h[5..7].copy_from_slice(&len.to_le_bytes());
        self.write_all_raw(&h);
        if len > 0 {
            self.write_all_raw(&data[..len as usize]);
        }
    }

    pub fn send_screenshot_rle(&mut self, pixels: &[u16]) {
        // Stream RLE-encoded big-endian RGB565 framebuffer:
        // Header: b"OMNI" + 0x81 + u32_le(rle_byte_len)
        // Triples: [count: u8 (1..=255), px_hi: u8, px_lo: u8]
        // Pass 1: compute exact RLE byte length
        let mut rle_bytes: u32 = 0;
        let mut i = 0;
        while i < pixels.len() {
            let p = pixels[i];
            let mut run = 1usize;
            while i + run < pixels.len() && run < 255 && pixels[i + run] == p {
                run += 1;
            }
            rle_bytes += 3;
            i += run;
        }
        let mut h = [0u8; 9];
        h[0..4].copy_from_slice(&MAGIC);
        h[4] = 0x81;
        h[5..9].copy_from_slice(&rle_bytes.to_le_bytes());
        self.write_all_raw(&h);

        // Pass 2: stream RLE triples in small chunks
        let mut chunk = [0u8; 240];
        let mut cpos = 0usize;
        i = 0;
        while i < pixels.len() {
            let p = pixels[i];
            let mut run = 1usize;
            while i + run < pixels.len() && run < 255 && pixels[i + run] == p {
                run += 1;
            }
            let bytes = p.to_le_bytes(); // framebuffer already stores big-endian RGB565 in u16 memory order
            chunk[cpos] = run as u8;
            chunk[cpos + 1] = bytes[0];
            chunk[cpos + 2] = bytes[1];
            cpos += 3;
            if cpos >= chunk.len() {
                self.write_all_raw(&chunk[..cpos]);
                cpos = 0;
            }
            i += run;
        }
        if cpos > 0 {
            self.write_all_raw(&chunk[..cpos]);
        }
    }

    /// Non-blocking poll of USB-Serial-JTAG RX FIFO. Processes complete OMNI frames immediately.
    pub fn poll<SPI: SpiDevice, DELAY: DelayNs>(
        &mut self,
        sd: &mut Option<OmniSd<SPI, DELAY>>,
        fm: &FlashManager,
        telem: &TelemetrySnapshot,
    ) -> StudioEvent {
        // Drain up to 4300 bytes per poll (handles a full 4 KB upload chunk in one pass)
        let mut got_any = false;
        for _ in 0..4300 {
            let Ok(byte) = self.usb.read_byte() else {
                break;
            };
            got_any = true;
            self.upload_idle_spins = 0;

            if self.hdr_pos < 7 {
                if self.hdr_pos < 4 {
                    if byte == MAGIC[self.hdr_pos] {
                        self.hdr[self.hdr_pos] = byte;
                        self.hdr_pos += 1;
                    } else if byte == MAGIC[0] {
                        self.hdr[0] = byte;
                        self.hdr_pos = 1;
                    } else {
                        self.hdr_pos = 0;
                    }
                } else {
                    self.hdr[self.hdr_pos] = byte;
                    self.hdr_pos += 1;
                    if self.hdr_pos == 7 {
                        self.active_cmd = self.hdr[4];
                        self.expected_len = u16::from_le_bytes([self.hdr[5], self.hdr[6]]) as usize;
                        self.payload_pos = 0;
                        if self.expected_len > MAX_PAYLOAD {
                            self.hdr_pos = 0;
                            self.send_frame(RSP_ERR, b"LEN");
                        } else if self.expected_len == 0 {
                            self.hdr_pos = 0;
                            let evt = self.dispatch(self.active_cmd, 0, sd, fm, telem);
                            if !matches!(evt, StudioEvent::None) {
                                return evt;
                            }
                        }
                    }
                }
            } else {
                self.payload[self.payload_pos] = byte;
                self.payload_pos += 1;
                if self.payload_pos >= self.expected_len {
                    let cmd = self.active_cmd;
                    let len = self.expected_len;
                    self.hdr_pos = 0;
                    self.payload_pos = 0;
                    self.expected_len = 0;
                    let evt = self.dispatch(cmd, len, sd, fm, telem);
                    if !matches!(evt, StudioEvent::None) {
                        return evt;
                    }
                }
            }
        }
        if self.uploading && !got_any {
            self.upload_idle_spins = self.upload_idle_spins.saturating_add(1);
            // ~5 s safety abort if USB host disconnects mid-upload
            if self.upload_idle_spins > 500_000 {
                self.uploading = false;
                self.hdr_pos = 0;
                self.payload_pos = 0;
                self.expected_len = 0;
                if let Some(storage) = sd.as_mut() {
                    storage.close_open();
                    storage.rescan();
                }
            }
        }
        StudioEvent::None
    }

    fn dispatch<SPI: SpiDevice, DELAY: DelayNs>(
        &mut self,
        cmd: u8,
        len: usize,
        sd: &mut Option<OmniSd<SPI, DELAY>>,
        fm: &FlashManager,
        t: &TelemetrySnapshot,
    ) -> StudioEvent {
        self.host_connected = true;
        match cmd {
            CMD_INFO => {
                // Compact JSON telemetry so macOS SwiftUI decodes cleanly with zero schema fragility
                let mut slots_json = String::from("[");
                for i in 0..fm.ota_count() {
                    if i > 0 {
                        slots_json.push(',');
                    }
                    let s = &fm.meta.slots[i];
                    let cap_mb = fm.slot_size(i) / (1024 * 1024);
                    if s.occupied {
                        slots_json.push_str(&format!(
                            "{{\"slot\":{},\"occupied\":true,\"name\":\"{}\",\"size\":{},\"crc\":\"{:08X}\",\"cap_mb\":{}}}",
                            i,
                            s.name_str(),
                            s.app_size,
                            s.fingerprint,
                            cap_mb
                        ));
                    } else {
                        slots_json.push_str(&format!(
                            "{{\"slot\":{},\"occupied\":false,\"name\":\"\",\"size\":0,\"crc\":\"\",\"cap_mb\":{}}}",
                            i, cap_mb
                        ));
                    }
                }
                slots_json.push(']');

                let json = format!(
                    "{{\"version\":\"0.1.0\",\"batt_present\":{},\"batt_pct\":{},\"batt_mv\":{},\"charging\":{},\"cpu_mhz\":{},\"sd_mb\":{},\"apps\":{},\"notes\":{},\"lang\":\"{}\",\"face\":{},\"brightness\":{},\"volume\":{},\"silent\":{},\"slots\":{}}}",
                    t.batt_present,
                    t.batt_pct,
                    t.batt_mv,
                    t.charging,
                    t.cpu_mhz,
                    t.sd_mb,
                    t.apps_count,
                    t.notes_count,
                    if t.lang_fr { "fr" } else { "en" },
                    t.watchface_idx,
                    t.brightness,
                    t.volume,
                    t.silent,
                    slots_json
                );
                self.send_frame(RSP_OK, json.as_bytes());
                StudioEvent::None
            }

            CMD_LIST_APPS => {
                let mut json = String::from("[");
                if let Some(storage) = sd.as_ref() {
                    for (i, a) in storage.apps.iter().enumerate() {
                        if i > 0 {
                            json.push(',');
                        }
                        let slot = fm
                            .meta
                            .find_by_name_and_size(&a.display_name, a.size_bytes)
                            .map(|s| s as i32)
                            .unwrap_or(-1);
                        json.push_str(&format!(
                            "{{\"idx\":{},\"name\":\"{}\",\"size\":{},\"slot\":{},\"icon\":{},\"dir\":\"{}\"}}",
                            i,
                            a.display_name,
                            a.size_bytes,
                            slot,
                            a.icon_rgb565.is_some(),
                            if a.in_apps_dir { "APPS" } else { "ROOT" }
                        ));
                    }
                }
                json.push(']');
                self.send_frame(RSP_OK, json.as_bytes());
                StudioEvent::None
            }

            CMD_LIST_VAULT => {
                let mut json = String::from("[");
                if let Some(storage) = sd.as_ref() {
                    for (i, n) in storage.notes.iter().enumerate() {
                        if i > 0 {
                            json.push(',');
                        }
                        json.push_str(&format!(
                            "{{\"idx\":{},\"name\":\"{}\",\"size\":{},\"dir\":\"{}\"}}",
                            i,
                            n.display_name,
                            n.size_bytes,
                            if n.in_vault_dir { "VAULT" } else { "ROOT" }
                        ));
                    }
                }
                json.push(']');
                self.send_frame(RSP_OK, json.as_bytes());
                StudioEvent::None
            }

            CMD_UPLOAD_START => {
                // Payload: [dir_kind: u8][name utf8...]
                if len < 2 {
                    self.send_frame(RSP_ERR, b"ARG");
                    return StudioEvent::None;
                }
                let kind = match self.payload[0] {
                    0 => SdDirKind::Apps,
                    1 => SdDirKind::Vault,
                    3 => SdDirKind::Mp3,
                    _ => SdDirKind::Root,
                };
                let name = core::str::from_utf8(&self.payload[1..len]).unwrap_or("");
                if let Some(storage) = sd.as_mut() {
                    if storage.create_file(kind, name) {
                        self.uploading = true;
                        self.upload_idle_spins = 0;
                        self.send_frame(RSP_OK, b"OPEN");
                        return StudioEvent::None;
                    }
                }
                self.send_frame(RSP_ERR, b"SD");
                StudioEvent::None
            }

            CMD_UPLOAD_CHUNK => {
                if let Some(storage) = sd.as_mut() {
                    if storage.write_open(&self.payload[..len]) {
                        self.send_frame(RSP_OK, b"K");
                        return StudioEvent::None;
                    }
                }
                self.uploading = false;
                self.send_frame(RSP_ERR, b"WR");
                StudioEvent::None
            }

            CMD_UPLOAD_END => {
                self.uploading = false;
                if let Some(storage) = sd.as_mut() {
                    storage.close_open();
                    storage.rescan();
                    self.send_frame(RSP_OK, b"DONE");
                    return StudioEvent::FilesChanged;
                }
                self.send_frame(RSP_ERR, b"SD");
                StudioEvent::None
            }

            CMD_DELETE_FILE => {
                if len < 2 {
                    self.send_frame(RSP_ERR, b"ARG");
                    return StudioEvent::None;
                }
                let kind = match self.payload[0] {
                    0 => SdDirKind::Apps,
                    1 => SdDirKind::Vault,
                    3 => SdDirKind::Mp3,
                    _ => SdDirKind::Root,
                };
                let name = core::str::from_utf8(&self.payload[1..len]).unwrap_or("");
                if let Some(storage) = sd.as_mut() {
                    if storage.delete_file(kind, name) {
                        storage.rescan();
                        self.send_frame(RSP_OK, b"DEL");
                        return StudioEvent::FilesChanged;
                    }
                }
                self.send_frame(RSP_ERR, b"DELERR");
                StudioEvent::None
            }

            CMD_SYNC_TIME => {
                if len < 6 {
                    self.send_frame(RSP_ERR, b"ARG");
                    return StudioEvent::None;
                }
                let evt = StudioEvent::SyncTime {
                    year: self.payload[0],
                    month: self.payload[1],
                    day: self.payload[2],
                    hours: self.payload[3],
                    minutes: self.payload[4],
                    seconds: self.payload[5],
                };
                self.send_frame(RSP_OK, b"TIME");
                evt
            }

            CMD_LAUNCH_APP => {
                if len < 1 {
                    self.send_frame(RSP_ERR, b"ARG");
                    return StudioEvent::None;
                }
                let idx = self.payload[0] as usize;
                self.send_frame(RSP_OK, b"GO");
                StudioEvent::LaunchApp(idx)
            }

            CMD_CLEAR_SLOT => {
                let slot = if len >= 1 { self.payload[0] } else { 0xFF };
                self.send_frame(RSP_OK, b"CLR");
                StudioEvent::ClearSlot(slot)
            }

            CMD_REBOOT => {
                self.send_frame(RSP_OK, b"RST");
                StudioEvent::Reboot
            }

            CMD_SCREENSHOT => StudioEvent::Screenshot,

            CMD_SET_VIEW => {
                let p = if len >= 1 { self.payload[0] } else { 0 };
                let s = if len >= 2 { self.payload[1] } else { 0 };
                self.send_frame(RSP_OK, b"VIEW");
                StudioEvent::SetView(p, s)
            }

            CMD_LIST_DIR => {
                let code = if len >= 1 { self.payload[0] } else { 2 };
                let kind = match code {
                    0 => SdDirKind::Apps,
                    1 => SdDirKind::Vault,
                    3 => SdDirKind::Mp3,
                    _ => SdDirKind::Root,
                };
                let mut json = String::from("[");
                if let Some(storage) = sd.as_mut() {
                    let entries = storage.list_dir(kind);
                    for (i, (name, size, is_dir)) in entries.iter().enumerate() {
                        let item = format!(
                            "{{\"name\":\"{}\",\"size\":{},\"is_dir\":{}}}",
                            name, size, is_dir
                        );
                        if json.len() + item.len() + 3 >= MAX_PAYLOAD {
                            break;
                        }
                        if i > 0 {
                            json.push(',');
                        }
                        json.push_str(&item);
                    }
                }
                json.push(']');
                self.send_frame(RSP_OK, json.as_bytes());
                StudioEvent::None
            }

            _ => {
                self.send_frame(RSP_ERR, b"CMD");
                StudioEvent::None
            }
        }
    }
}

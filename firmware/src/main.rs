#![no_std]
#![no_main]

extern crate alloc;

mod board;
mod drivers;
mod i18n;
mod peripherals;
mod ui;

use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use embassy_executor::Spawner;
use embassy_futures::select::{select4, Either4};
use embassy_time::{Duration, Instant, Timer};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::RgbColor;
use embedded_hal_bus::i2c::RefCellDevice;
use embedded_hal_bus::spi::ExclusiveDevice;
use esp_alloc as _;
use esp_backtrace as _;
use esp_hal::delay::Delay;
use esp_hal::dma::{DmaRxBuf, DmaTxBuf};
use esp_hal::dma_buffers;
use esp_hal::gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull, WakeEvent};
use esp_hal::i2c::master::{Config as I2cConfig, I2c};
use esp_hal::rtc_cntl::sleep::{GpioWakeupSource, TimerWakeupSource};
use esp_hal::rtc_cntl::Rtc;
use esp_hal::spi::master::{Config as SpiConfig, Spi};
use esp_hal::spi::Mode as SpiMode;
use esp_hal::time::Rate;
use esp_hal::timer::timg::TimerGroup;
use esp_println::println;

esp_bootloader_esp_idf::esp_app_desc!();

use crate::drivers::co5300::Co5300Display;
use crate::drivers::framebuffer::Framebuffer;
use crate::drivers::qspi_bus::QspiBus;
use crate::i18n::Lang;
use crate::peripherals::audio::{Es8311, SoundEffect};
use crate::peripherals::cpu_clock;
use crate::peripherals::flash_manager::{FlashManager, LaunchPlan};
use crate::peripherals::imu::Qmi8658Imu;
use crate::peripherals::power::Axp2101Power;
use crate::peripherals::rtc::{DateTime, Pcf85063aRtc};
use crate::peripherals::sdcard::OmniSd;
use crate::peripherals::sfx_engine::SfxEngine;
use crate::peripherals::touch::{Ft3168Touch, SwipeDirection, TouchPoint};
use crate::peripherals::usb_studio::{StudioEvent, TelemetrySnapshot, UsbStudio};
use crate::ui::app_deck::AppDeck;
use crate::ui::control_center::{self, ControlAction, ControlState};
use crate::ui::flash_progress;
use crate::ui::modals::{
    self, AppConfirmAction, IconPicker, IconPickerEvent, SlotActionChoice, SlotReplaceAction,
};
use crate::ui::storage_view;
use crate::ui::vault_reader::VaultReader;
use crate::ui::watchface::{self, WatchFaceState};

enum OmniModal {
    None,
    AppConfirm {
        app_idx: usize,
    },
    SlotReplace {
        app_idx: usize,
        app_offset: u32,
        app_size: u32,
        fingerprint: u32,
    },
    SlotAction {
        slot_idx: usize,
    },
    IconPicker(IconPicker),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OmniPage {
    Watch = 0,
    Apps = 1,
    Vault = 2,
    Flash = 3,
}

impl OmniPage {
    fn next(self) -> Self {
        match self {
            OmniPage::Watch => OmniPage::Apps,
            OmniPage::Apps => OmniPage::Vault,
            OmniPage::Vault => OmniPage::Flash,
            OmniPage::Flash => OmniPage::Watch,
        }
    }

    fn prev(self) -> Self {
        match self {
            OmniPage::Watch => OmniPage::Flash,
            OmniPage::Apps => OmniPage::Watch,
            OmniPage::Vault => OmniPage::Apps,
            OmniPage::Flash => OmniPage::Vault,
        }
    }
}

#[esp_rtos::main]
async fn main(_spawner: Spawner) {
    let config = esp_hal::Config::default().with_cpu_clock(esp_hal::clock::CpuClock::_80MHz);
    let peripherals = esp_hal::init(config);

    // 8 MB Octal PSRAM + 128 KB internal SRAM heap
    esp_alloc::psram_allocator!(&peripherals.PSRAM, esp_hal::psram);
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 65536);
    esp_alloc::heap_allocator!(size: 131072);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0);

    let delay = Delay::new();
    let mut esp_rtc = Rtc::new(peripherals.LPWR);

    println!("=== Omni OS v0.1 (ESP32-S3 32MB Multi-Slot Launcher) ===");

    // === 32 MB Multi-Slot Flash Manager + Persistent User Prefs ===
    let mut flash_mgr = FlashManager::new(peripherals.FLASH);

    // === Shared I2C Bus (400 kHz) ===
    let i2c = I2c::new(
        peripherals.I2C0,
        I2cConfig::default().with_frequency(Rate::from_khz(400)),
    )
    .expect("I2C init failed")
    .with_sda(peripherals.GPIO15)
    .with_scl(peripherals.GPIO14);
    let i2c_ref = RefCell::new(i2c);

    // === PMIC AXP2101 ===
    let mut power = Axp2101Power::new(RefCellDevice::new(&i2c_ref));
    let _ = power.init();
    let _ = power.trim_adc_channels();

    // === QSPI Display CO5300 (80 MHz, 16 KB DMA + Async TE VSync) ===
    let spi_config = SpiConfig::default()
        .with_frequency(Rate::from_mhz(80))
        .with_mode(SpiMode::_0);
    let (rx_buf, rx_desc, tx_buf, tx_desc) = dma_buffers!(64, 16384);
    let dma_rx = DmaRxBuf::new(rx_desc, rx_buf).unwrap();
    let dma_tx = DmaTxBuf::new(tx_desc, tx_buf).unwrap();
    let spi = Spi::new(peripherals.SPI2, spi_config)
        .expect("SPI2 init failed")
        .with_sck(peripherals.GPIO11)
        .with_sio0(peripherals.GPIO4)
        .with_sio1(peripherals.GPIO5)
        .with_sio2(peripherals.GPIO6)
        .with_sio3(peripherals.GPIO7)
        .with_dma(peripherals.DMA_CH0)
        .with_buffers(dma_rx, dma_tx);
    let cs = Output::new(peripherals.GPIO12, Level::High, OutputConfig::default());
    let reset = Output::new(peripherals.GPIO8, Level::High, OutputConfig::default());
    let mut display = Co5300Display::new(QspiBus::new(spi, cs), reset);
    display.init();
    display.set_brightness(flash_mgr.meta.prefs.brightness);
    display.bus_mut().write_c8d8(0x35, 0x00); // Enable CO5300 TE VBlank output
    let mut te_pin = Input::new(peripherals.GPIO13, InputConfig::default());

    let mut fb = Framebuffer::new();
    fb.clear_color(Rgb565::BLACK);
    fb.flush(&mut display);

    // === Capacitive Touch FT3168 ===
    let mut touch_rst = Output::new(peripherals.GPIO9, Level::High, OutputConfig::default());
    let mut touch_int = Input::new(
        peripherals.GPIO38,
        InputConfig::default().with_pull(Pull::Up),
    );
    touch_rst.set_low();
    delay.delay_millis(10);
    touch_rst.set_high();
    delay.delay_millis(50);
    let mut touch = Ft3168Touch::new(RefCellDevice::new(&i2c_ref));
    let _ = touch.init();

    // === Hardware RTC PCF85063A & Powered-Down IMU ===
    let mut rtc = Pcf85063aRtc::new(RefCellDevice::new(&i2c_ref));
    let _ = rtc.init();
    let mut imu = Qmi8658Imu::new(RefCellDevice::new(&i2c_ref));
    let _ = imu.init(); // Stays powered down (0 mA)

    // === microSD Card (SPI3: 400 kHz init -> 4 MHz data) ===
    let sd_spi_init_cfg = SpiConfig::default()
        .with_frequency(Rate::from_khz(400))
        .with_mode(SpiMode::_0);
    let sd_spi = Spi::new(peripherals.SPI3, sd_spi_init_cfg)
        .expect("SPI3 init failed")
        .with_sck(peripherals.GPIO2)
        .with_mosi(peripherals.GPIO1)
        .with_miso(peripherals.GPIO3);
    let sd_cs = Output::new(peripherals.GPIO17, Level::High, OutputConfig::default());
    let sd_spi_dev = ExclusiveDevice::new_no_delay(sd_spi, sd_cs).unwrap();
    let sd_card = embedded_sdmmc::SdCard::new(sd_spi_dev, delay);
    let mut sd_storage = match sd_card.num_bytes() {
        Ok(bytes) => {
            println!("[SD] {} MB detected", bytes / 1024 / 1024);
            sd_card.spi(|dev| {
                let fast = SpiConfig::default()
                    .with_frequency(Rate::from_mhz(16))
                    .with_mode(SpiMode::_0);
                let _ = dev.bus_mut().apply_config(&fast);
            });
            OmniSd::mount(sd_card).ok()
        }
        Err(_) => None,
    };
    if let Some(ref sd) = sd_storage {
        println!(
            "[SD] Mounted {} MB: {} .bin app(s), {} .md note(s)",
            sd.card_mb(),
            sd.apps.len(),
            sd.notes.len()
        );
    }

    // === Audio SFX Engine (0 mA MCLK & ES8311 at idle) ===
    let pa_en = Output::new(peripherals.GPIO46, Level::Low, OutputConfig::default());
    let mut audio_codec = Es8311::new(RefCellDevice::new(&i2c_ref));
    let _ = audio_codec.init();
    let _ = audio_codec.shutdown();
    let mut sfx = SfxEngine::new(
        peripherals.I2S0,
        peripherals.DMA_CH1,
        peripherals.GPIO16,
        peripherals.GPIO41,
        peripherals.GPIO45,
        peripherals.GPIO40,
        pa_en,
    );
    sfx.sfx_enabled = !flash_mgr.meta.prefs.silent;
    sfx.set_volume(&mut audio_codec, flash_mgr.meta.prefs.volume);

    // === Hardware Buttons (BOOT active-low, PWR active-high) ===
    let mut boot_button = Input::new(
        peripherals.GPIO0,
        InputConfig::default().with_pull(Pull::Up),
    );
    let mut pwr_button = Input::new(
        peripherals.GPIO10,
        InputConfig::default().with_pull(Pull::Down),
    );

    // === USB Studio Live Binary Protocol ===
    let mut usb_studio = UsbStudio::new(peripherals.USB_DEVICE);

    // === Runtime State ===
    let mut user_cpu_mhz = flash_mgr.meta.prefs.cpu_mhz;
    let mut active_cpu_mhz = cpu_clock::set_cpu_mhz(user_cpu_mhz);
    let mut lang = if flash_mgr.meta.prefs.lang_fr { Lang::Fr } else { Lang::En };
    let mut watchface_idx = flash_mgr.meta.prefs.watchface_idx;
    let mut brightness = flash_mgr.meta.prefs.brightness;

    let mut page = OmniPage::Watch;
    let mut page_dirty = true;
    let mut active_modal = OmniModal::None;
    let mut app_deck = AppDeck::new();
    let mut vault_reader = VaultReader::new();

    // PSRAM snapshots for 60 FPS RAM-composed swipes & Control Center drawer
    let pixel_count = board::LCD_WIDTH as usize * board::LCD_HEIGHT as usize;
    let mut snap_current: Vec<u16> = vec![0u16; pixel_count];
    let mut snap_target: Vec<u16> = vec![0u16; pixel_count];

    let mut swiping = false;
    let mut swipe_dir: i32 = 0;
    let mut swipe_last_offset: usize = 0;
    let mut touch_start_x: i32 = 0;
    let mut touch_start_y: i32 = 0;
    let mut last_touch_x: u16 = 0;
    let mut last_touch_y: u16 = 0;
    let mut was_touching = false;
    let mut was_pwr_pressed = false;

    let mut cc_open = false;
    let mut cc_dragging = false;
    let mut cc_dirty = false;
    let mut cc_last_reveal: usize = 0;
    let mut cc_vol_touched = false;

    let mut screen_state: u8 = 3; // 3=bright, 2=dim, 1=AOD, 0=off
    let mut aod_last_minute: u8 = 99;
    let mut last_interaction = Instant::now();

    let mut hours: u8 = 12;
    let mut minutes: u8 = 0;
    let mut seconds: u8 = 0;
    let mut day: u8 = 1;
    let mut month: u8 = 1;
    let mut year: u8 = 26;
    let mut batt_present = false;
    let mut batt_pct: u8 = 100;
    let mut batt_mv: u16 = 4100;
    let mut charging = false;
    let mut vbus_present = true;

    if let Ok(b) = power.read_battery() {
        batt_present = b.present;
        batt_pct = b.percent;
        batt_mv = b.voltage_mv;
        charging = b.charging;
        vbus_present = b.vbus_present;
    }
    if let Ok(dt) = rtc.get_time() {
        hours = dt.hours;
        minutes = dt.minutes;
        seconds = dt.seconds;
        day = dt.day;
        month = dt.month;
        year = dt.year;
    }

    let mut next_rtc = Instant::now();
    let mut next_battery = Instant::now() + Duration::from_secs(30);
    let mut last_frame = Instant::now();

    loop {
        let sd_mb = sd_storage.as_ref().map_or(0, |s| s.card_mb());
        let apps_count = sd_storage.as_ref().map_or(0, |s| s.apps.len());
        let notes_count = sd_storage.as_ref().map_or(0, |s| s.notes.len());

        // === 1. Poll USB Studio Protocol (non-blocking, fast during uploads) ===
        let telem = TelemetrySnapshot {
            batt_present,
            batt_pct,
            batt_mv,
            charging,
            cpu_mhz: user_cpu_mhz,
            sd_mb,
            apps_count,
            notes_count,
            lang_fr: lang == Lang::Fr,
            watchface_idx,
            brightness,
            volume: sfx.master_volume,
            silent: !sfx.sfx_enabled,
        };
        let mut remote_launch_app_req: Option<usize> = None;
        let mut interactive_launch_req: Option<usize> = None;
        let mut flash_prepared_req: Option<(usize, usize, u32, u32, u32)> = None;
        let mut boot_slot_req: Option<usize> = None;

        match usb_studio.poll(&mut sd_storage, &flash_mgr, &telem) {
            StudioEvent::None => {}
            StudioEvent::FilesChanged => {
                let new_apps = sd_storage.as_ref().map_or(0, |s| s.apps.len());
                let new_notes = sd_storage.as_ref().map_or(0, |s| s.notes.len());
                app_deck.stop_scroll(new_apps);
                vault_reader.stop_scroll(new_notes);
                app_deck.mark_dirty();
                vault_reader.mark_dirty();
                active_modal = OmniModal::None;
                if screen_state < 3 {
                    if screen_state == 0 {
                        display.display_on();
                        Timer::after(Duration::from_millis(20)).await;
                    }
                    display.set_brightness(brightness);
                    screen_state = 3;
                }
                last_interaction = Instant::now();
                page_dirty = true;
                sfx.play(&mut audio_codec, SoundEffect::ToggleOn, Instant::now());
            }
            StudioEvent::SyncTime {
                year: y,
                month: mo,
                day: d,
                hours: h,
                minutes: mi,
                seconds: s,
            } => {
                let dt = DateTime::new(y, mo, d, h, mi, s);
                let _ = rtc.set_time(&dt);
                year = y;
                month = mo;
                day = d;
                hours = h;
                minutes = mi;
                seconds = s;
                page_dirty = true;
                if cc_open {
                    cc_dirty = true;
                }
                sfx.play(&mut audio_codec, SoundEffect::ToggleOn, Instant::now());
            }
            StudioEvent::LaunchApp(idx) => {
                active_modal = OmniModal::None;
                remote_launch_app_req = Some(idx);
            }
            StudioEvent::ClearSlot(s) => {
                if s == 0xFF {
                    flash_mgr.clear_all_slots();
                } else {
                    flash_mgr.clear_slot(s as usize);
                }
                if matches!(active_modal, OmniModal::SlotAction { .. } | OmniModal::SlotReplace { .. }) {
                    active_modal = OmniModal::None;
                }
                page_dirty = true;
                app_deck.mark_dirty();
            }
            StudioEvent::Reboot => {
                esp_hal::system::software_reset();
            }
            StudioEvent::Screenshot => {
                usb_studio.send_screenshot_rle(fb.buffer());
            }
            StudioEvent::SetView(p, s) => {
                if screen_state < 3 {
                    if screen_state == 0 {
                        display.display_on();
                        Timer::after(Duration::from_millis(20)).await;
                    }
                    display.set_brightness(brightness);
                    screen_state = 3;
                }
                last_interaction = Instant::now();
                cc_open = false;
                cc_dragging = false;
                active_modal = OmniModal::None;
                match p {
                    0 => {
                        page = OmniPage::Watch;
                        watchface_idx = s % 3;
                        page_dirty = true;
                    }
                    1 => {
                        page = OmniPage::Apps;
                        app_deck.mark_dirty();
                        page_dirty = true;
                    }
                    2 => {
                        page = OmniPage::Vault;
                        if s == 0 {
                            vault_reader.close_note();
                        } else if let Some(storage) = sd_storage.as_mut() {
                            let idx = (s - 1) as usize;
                            if let Some(raw) = storage.read_note_text(idx) {
                                let title = storage
                                    .notes
                                    .get(idx)
                                    .map(|n| n.display_name.clone())
                                    .unwrap_or_default();
                                vault_reader.open_markdown(idx, &title, &raw);
                            }
                        }
                        vault_reader.mark_dirty();
                        page_dirty = true;
                    }
                    3 => {
                        page = OmniPage::Flash;
                        page_dirty = true;
                    }
                    4 => {
                        cc_open = true;
                        cc_dirty = true;
                    }
                    5 => {
                        page = OmniPage::Apps;
                        active_modal = OmniModal::AppConfirm { app_idx: s as usize };
                        page_dirty = true;
                    }
                    6 => {
                        page = OmniPage::Flash;
                        let sl = (s as usize).min(flash_mgr.ota_count().saturating_sub(1));
                        active_modal = OmniModal::SlotAction { slot_idx: sl };
                        page_dirty = true;
                    }
                    7 => {
                        page = OmniPage::Apps;
                        let icons = sd_storage
                            .as_mut()
                            .map(|sd| sd.list_available_icons())
                            .unwrap_or_default();
                        active_modal = OmniModal::IconPicker(IconPicker::new(s as usize, icons));
                        page_dirty = true;
                    }
                    8 => {
                        page = OmniPage::Apps;
                        let sz = sd_storage
                            .as_ref()
                            .and_then(|sd| sd.apps.get(s as usize))
                            .map(|a| a.size_bytes)
                            .unwrap_or(1_200_000);
                        active_modal = OmniModal::SlotReplace {
                            app_idx: s as usize,
                            app_offset: 0,
                            app_size: sz,
                            fingerprint: 0,
                        };
                        page_dirty = true;
                    }
                    _ => {}
                }
            }
        }

        // === 2. Automatic DVFS (240 MHz for animations/uploads/flashing, user freq idle) ===
        if usb_studio.is_uploading() {
            if active_cpu_mhz != 240 {
                active_cpu_mhz = cpu_clock::set_cpu_mhz(240);
            }
            last_interaction = Instant::now();
            // Dedicated tight USB RX + SD write loop: zero display/sleep stalls, ~4-5x throughput!
            continue;
        }
        let animating_list = !cc_open
            && ((matches!(active_modal, OmniModal::IconPicker(_)) && was_touching)
                || (matches!(active_modal, OmniModal::None)
                    && ((page == OmniPage::Apps && (app_deck.is_animating(apps_count) || was_touching))
                        || (page == OmniPage::Vault && (vault_reader.is_animating(notes_count) || was_touching)))));
        let need_boost = swiping || cc_dragging || animating_list || usb_studio.is_uploading();
        let target_mhz = if need_boost { 240 } else { user_cpu_mhz };
        if active_cpu_mhz != target_mhz {
            active_cpu_mhz = cpu_clock::set_cpu_mhz(target_mhz);
        }

        // Auto-clean SFX DMA ring & shut down I2S/ES8311 after 1.2s of silence
        sfx.tick_idle(&mut audio_codec, Instant::now());

        // === 3. Wait / Light Sleep Strategy ===
        let touch_held = touch_int.is_low();
        let boot_held = boot_button.is_low();
        let pwr_held = pwr_button.is_high();

        if screen_state == 0
            && !vbus_present
            && !usb_studio.is_uploading()
            && !touch_held
            && !boot_held
            && !pwr_held
        {
            // Verify VBUS hasn't just been plugged in before cutting USB PHY in Light Sleep
            if let Ok(v) = power.is_vbus_in() {
                vbus_present = v;
            }
        }

        if screen_state == 0
            && !vbus_present
            && !usb_studio.is_uploading()
            && !touch_held
            && !boot_held
            && !pwr_held
        {
            sfx.shutdown(&mut audio_codec);
            let _ = touch_int.wakeup_enable(true, WakeEvent::LowLevel);
            let _ = boot_button.wakeup_enable(true, WakeEvent::LowLevel);
            let _ = pwr_button.wakeup_enable(true, WakeEvent::HighLevel);
            let gpio_wake = GpioWakeupSource::new();
            // 2 s cadence keeps Light Sleep ~0.8 mA while detecting USB hot-plug within 2 s
            let timer_wake = TimerWakeupSource::new(core::time::Duration::from_secs(2));
            esp_rtc.sleep_light(&[&gpio_wake, &timer_wake]);
            let _ = touch_int.wakeup_enable(false, WakeEvent::LowLevel);
            let _ = boot_button.wakeup_enable(false, WakeEvent::LowLevel);
            let _ = pwr_button.wakeup_enable(false, WakeEvent::HighLevel);
            active_cpu_mhz = cpu_clock::set_cpu_mhz(user_cpu_mhz);
            if let Ok(v) = power.is_vbus_in() {
                vbus_present = v;
                if vbus_present {
                    next_battery = Instant::now();
                }
            }
        } else if swiping || cc_dragging || animating_list {
            // Locked 60 FPS TE VSync pacing
        } else if usb_studio.is_uploading() {
            // Ultra-fast USB upload throughput (~140 KB/s)
            Timer::after(Duration::from_millis(1)).await;
        } else {
            let mut tick = if touch_held || was_touching || boot_held || pwr_held {
                Duration::from_millis(10)
            } else if screen_state <= 1 {
                Duration::from_millis(250)
            } else if vbus_present {
                // Keep USB Studio telemetry responsive when plugged into Mac/PC
                Duration::from_millis(60)
            } else {
                Duration::from_secs(1)
            };
            if sfx.has_dirty() && tick > Duration::from_millis(20) {
                tick = Duration::from_millis(20);
            } else if sfx.is_warm() && tick > Duration::from_millis(250) {
                tick = Duration::from_millis(250);
            }

            let _ = select4(
                Timer::after(tick),
                touch_int.wait_for_falling_edge(),
                boot_button.wait_for_falling_edge(),
                pwr_button.wait_for_rising_edge(),
            )
            .await;
        }

        let now = Instant::now();
        let dt_ms = (now - last_frame).as_millis() as u32;
        last_frame = now;

        // === 4. Physical PWR Button (GPIO10 active-high): instant sleep/wake ===
        let pwr_now = pwr_button.is_high();
        if pwr_now && !was_pwr_pressed {
            was_pwr_pressed = true;
            if screen_state >= 2 {
                cc_open = false;
                cc_dragging = false;
                active_modal = OmniModal::None;
                sfx.shutdown(&mut audio_codec);
                display.set_brightness(0x00);
                display.display_off();
                screen_state = 0;
                touch.reset_tracking();
                was_touching = false;
                Timer::after(Duration::from_millis(180)).await;
                continue;
            } else {
                if screen_state == 0 {
                    display.display_on();
                    Timer::after(Duration::from_millis(20)).await;
                }
                display.set_brightness(brightness);
                screen_state = 3;
                last_interaction = now;
                page_dirty = true;
                Timer::after(Duration::from_millis(180)).await;
            }
        } else if !pwr_now {
            was_pwr_pressed = false;
        }

        // === 5. RTC & Battery Updates (strictly gated) ===
        if screen_state >= 2 && !swiping && (page == OmniPage::Watch || cc_open) && now >= next_rtc {
            if let Ok(dt) = rtc.get_time() {
                if dt.seconds != seconds || dt.minutes != minutes || dt.hours != hours {
                    let min_changed = dt.minutes != minutes;
                    hours = dt.hours;
                    minutes = dt.minutes;
                    seconds = dt.seconds;
                    day = dt.day;
                    month = dt.month;
                    year = dt.year;
                    if page == OmniPage::Watch && !cc_open {
                        page_dirty = true;
                    }
                    if cc_open && min_changed {
                        cc_dirty = true;
                    }
                }
            }
            if let Ok(v) = power.is_vbus_in() {
                if v != vbus_present {
                    vbus_present = v;
                    next_battery = now;
                }
            }
            next_rtc = now + Duration::from_secs(1);
        }

        if now >= next_battery {
            if let Ok(b) = power.read_battery() {
                batt_present = b.present;
                batt_pct = b.percent;
                batt_mv = b.voltage_mv;
                charging = b.charging;
                vbus_present = b.vbus_present;
                if page == OmniPage::Watch && !cc_open {
                    page_dirty = true;
                }
                if cc_open {
                    cc_dirty = true;
                }
            }
            next_battery = now + Duration::from_secs(30);
        }

        // === 6. Continuous FT3168 Touch Handling ===
        let mut live_touch: Option<TouchPoint> = None;
        let mut swipe_event: Option<SwipeDirection> = None;
        let mut tap_event = false;
        let int_low = touch_int.is_low();
        let touch_active = screen_state >= 2 && (int_low || was_touching);

        if touch_active {
            if let Ok((point, event)) = touch.poll() {
                live_touch = point;
                was_touching = point.is_some();

                if let Some(tp) = point {
                    last_touch_x = tp.x;
                    last_touch_y = tp.y;

                    if cc_open {
                        if !cc_dragging {
                            if let Some(act) = control_center::slider_drag_action(tp.x, tp.y) {
                                match act {
                                    ControlAction::SetVolume(pct) => {
                                        if pct != sfx.master_volume {
                                            sfx.set_volume(&mut audio_codec, pct);
                                            flash_mgr.meta.prefs.volume = pct;
                                            cc_vol_touched = true;
                                            cc_dirty = true;
                                        }
                                    }
                                    ControlAction::SetBrightness(bri) => {
                                        if bri != brightness {
                                            brightness = bri;
                                            flash_mgr.meta.prefs.brightness = bri;
                                            display.set_brightness(bri);
                                            cc_dirty = true;
                                        }
                                    }
                                    _ => {}
                                }
                            } else if touch_start_y == 0 {
                                touch_start_x = tp.x as i32;
                                touch_start_y = tp.y as i32;
                            } else if tp.y as i32 - touch_start_y < -24 {
                                cc_dragging = true;
                                cc_last_reveal = board::LCD_HEIGHT as usize;
                                if active_cpu_mhz != 240 {
                                    active_cpu_mhz = cpu_clock::set_cpu_mhz(240);
                                }
                                snap_target.copy_from_slice(fb.buffer());
                            }
                        }
                        if cc_dragging {
                            let h = board::LCD_HEIGHT as i32;
                            let dy = (tp.y as i32 - touch_start_y).min(0);
                            let rev = (h + dy).clamp(0, h) as usize;
                            cc_last_reveal = rev;
                            fb.compose_vertical_drawer(&snap_current, &snap_target, rev);
                            fb.flush_vsync_async(&mut display, &mut te_pin).await;
                        }
                    } else if matches!(active_modal, OmniModal::None)
                        && !(page == OmniPage::Vault && vault_reader.is_reading())
                    {
                        // Control Center pull-down OR horizontal page swipe
                        if !swiping && !cc_dragging {
                            if touch_start_x == 0 && touch_start_y == 0 {
                                touch_start_x = tp.x as i32;
                                touch_start_y = tp.y as i32;
                            } else {
                                let dx = tp.x as i32 - touch_start_x;
                                let dy = tp.y as i32 - touch_start_y;
                                if touch_start_y < 100 && dy > 22 && dy > dx.abs() {
                                    cc_dragging = true;
                                    cc_last_reveal = 0;
                                    app_deck.stop_scroll(apps_count);
                                    vault_reader.stop_scroll(notes_count);
                                    if active_cpu_mhz != 240 {
                                        active_cpu_mhz = cpu_clock::set_cpu_mhz(240);
                                    }
                                    snap_current.copy_from_slice(fb.buffer());
                                    let cc_st = ControlState {
                                        lang,
                                        hours,
                                        minutes,
                                        batt_present,
                                        batt_pct,
                                        charging,
                                        cpu_mhz: user_cpu_mhz,
                                        silent: !sfx.sfx_enabled,
                                        watchface_idx,
                                        volume_pct: sfx.master_volume,
                                        brightness,
                                        usb_host: usb_studio.host_connected,
                                    };
                                    let _ = control_center::render(&mut fb, &cc_st);
                                    snap_target.copy_from_slice(fb.buffer());
                                } else if dx.unsigned_abs() > 26 && dx.abs() > dy.abs() * 3 / 2 {
                                    swiping = true;
                                    swipe_dir = if dx < 0 { -1 } else { 1 };
                                    swipe_last_offset = 0;
                                    app_deck.stop_scroll(apps_count);
                                    vault_reader.stop_scroll(notes_count);
                                    if active_cpu_mhz != 240 {
                                        active_cpu_mhz = cpu_clock::set_cpu_mhz(240);
                                    }
                                    snap_current.copy_from_slice(fb.buffer());
                                    let target = if swipe_dir < 0 { page.next() } else { page.prev() };
                                    render_page(
                                        target,
                                        &mut fb,
                                        lang,
                                        watchface_idx,
                                        hours,
                                        minutes,
                                        seconds,
                                        day,
                                        month,
                                        year,
                                        batt_present,
                                        batt_pct,
                                        charging,
                                        !sfx.sfx_enabled,
                                        usb_studio.host_connected,
                                        &app_deck,
                                        &vault_reader,
                                        &sd_storage,
                                        &flash_mgr,
                                    );
                                    snap_target.copy_from_slice(fb.buffer());
                                }
                            }
                        }

                        if cc_dragging {
                            let h = board::LCD_HEIGHT as usize;
                            let rev = ((tp.y as i32 - touch_start_y + 36).clamp(0, h as i32)) as usize;
                            cc_last_reveal = rev;
                            fb.compose_vertical_drawer(&snap_current, &snap_target, rev);
                            fb.flush_vsync_async(&mut display, &mut te_pin).await;
                        } else if swiping {
                            let delta = (tp.x as i32 - touch_start_x)
                                .clamp(-(board::LCD_WIDTH as i32), board::LCD_WIDTH as i32);
                            let offset =
                                ((delta * swipe_dir).clamp(0, board::LCD_WIDTH as i32) as usize) & !1;
                            swipe_last_offset = offset;
                            fb.compose_horizontal_swipe(&snap_current, &snap_target, swipe_dir, offset);
                            fb.flush_vsync_async(&mut display, &mut te_pin).await;
                        }
                    }
                }

                if let Some(swipe) = event {
                    touch_start_x = 0;
                    touch_start_y = 0;

                    if cc_dragging {
                        cc_dragging = false;
                        let h = board::LCD_HEIGHT as usize;
                        let open_now = if cc_open {
                            cc_last_reveal > (h * 3) / 4 && swipe.direction != SwipeDirection::Up
                        } else {
                            cc_last_reveal >= h / 4 || swipe.direction == SwipeDirection::Down
                        };
                        let goal = if open_now { h } else { 0 };
                        let mut anim = cc_last_reveal;
                        while anim != goal {
                            let rem = anim.abs_diff(goal);
                            let step = (rem / 3).max(22).min(rem);
                            anim = if open_now { anim + step } else { anim - step };
                            fb.compose_vertical_drawer(&snap_current, &snap_target, anim);
                            fb.flush_vsync_async(&mut display, &mut te_pin).await;
                        }
                        if open_now != cc_open {
                            cc_open = open_now;
                            sfx.play(&mut audio_codec, SoundEffect::PageSwipe, now);
                        }
                        if !cc_open {
                            page_dirty = true;
                        } else {
                            cc_dirty = false;
                        }
                    } else if swiping {
                        swiping = false;
                        let w = board::LCD_WIDTH as usize;
                        let flick_ok = matches!(
                            (&swipe.direction, swipe_dir),
                            (SwipeDirection::Left, -1) | (SwipeDirection::Right, 1)
                        );
                        let commit = swipe_last_offset >= w / 4 || flick_ok;
                        let mut anim = swipe_last_offset;
                        let goal = if commit { w } else { 0 };
                        while anim != goal {
                            let rem = anim.abs_diff(goal);
                            let step = (rem / 3).max(18).min(rem);
                            anim = if commit { anim + step } else { anim - step };
                            fb.compose_horizontal_swipe(&snap_current, &snap_target, swipe_dir, anim);
                            fb.flush_vsync_async(&mut display, &mut te_pin).await;
                        }
                        if commit {
                            page = if swipe_dir < 0 { page.next() } else { page.prev() };
                            page_dirty = false;
                            sfx.play(&mut audio_codec, SoundEffect::PageSwipe, now);
                        }
                    } else if cc_vol_touched {
                        cc_vol_touched = false;
                        flash_mgr.save_meta();
                        sfx.play_volume_preview(&mut audio_codec, now);
                    } else {
                        swipe_event = Some(swipe.direction);
                        tap_event = swipe.direction == SwipeDirection::Tap;
                    }
                }
            } else {
                was_touching = int_low;
            }
        }

        // === 7. Screen Sleep / Wake ===
        if int_low || was_touching || swipe_event.is_some() || tap_event || boot_button.is_low() {
            last_interaction = now;
            if screen_state < 3 {
                if screen_state == 0 {
                    display.display_on();
                    Timer::after(Duration::from_millis(20)).await;
                }
                display.set_brightness(brightness);
                screen_state = 3;
                touch.reset_tracking();
                page_dirty = true;
                if cc_open {
                    cc_dirty = true;
                }
            }
        }

        let idle_secs = (now - last_interaction).as_secs();
        if !usb_studio.is_uploading() {
            if idle_secs >= 180 && screen_state > 0 {
                cc_open = false;
                active_modal = OmniModal::None;
                sfx.shutdown(&mut audio_codec);
                display.set_brightness(0x00);
                display.display_off();
                screen_state = 0;
            } else if idle_secs >= 20 && screen_state > 1 {
                cc_open = false;
                active_modal = OmniModal::None;
                sfx.shutdown(&mut audio_codec);
                if page == OmniPage::Watch {
                    display.set_brightness(0x18);
                    screen_state = 1;
                    aod_last_minute = 99;
                } else {
                    display.set_brightness(0x00);
                    display.display_off();
                    screen_state = 0;
                }
            } else if idle_secs >= 10 && screen_state > 2 {
                display.set_brightness(0x40);
                screen_state = 2;
            }
        }

        if screen_state == 1 {
            if let Ok(dt) = rtc.get_time() {
                if dt.minutes != aod_last_minute {
                    aod_last_minute = dt.minutes;
                    hours = dt.hours;
                    minutes = dt.minutes;
                    let wf = WatchFaceState {
                        lang,
                        style_idx: watchface_idx,
                        hours,
                        minutes,
                        seconds,
                        day,
                        month,
                        year,
                        batt_present,
                        batt_pct,
                        charging,
                        silent: !sfx.sfx_enabled,
                        usb_host: usb_studio.host_connected,
                        cached_slots: flash_mgr.meta.cached_count(),
                        total_slots: flash_mgr.ota_count(),
                        sd_mb,
                        apps_count,
                    };
                    let _ = watchface::render_aod(&mut fb, &wf);
                    fb.flush(&mut display);
                }
            }
            continue;
        }
        if screen_state == 0 {
            continue;
        }

        // === 8. Control Center Interaction OR Active Page Interaction ===
        if cc_open {
            let mut close_cc = matches!(swipe_event, Some(SwipeDirection::Up));
            if tap_event {
                match control_center::tap_action(last_touch_x, last_touch_y) {
                    ControlAction::CycleCpu => {
                        user_cpu_mhz = match user_cpu_mhz {
                            80 => 160,
                            160 => 240,
                            _ => 80,
                        };
                        active_cpu_mhz = cpu_clock::set_cpu_mhz(user_cpu_mhz);
                        flash_mgr.meta.prefs.cpu_mhz = user_cpu_mhz;
                        flash_mgr.save_meta();
                        sfx.play(&mut audio_codec, SoundEffect::UiTick, now);
                        cc_dirty = true;
                    }
                    ControlAction::ToggleSilent => {
                        if sfx.sfx_enabled && sfx.master_volume > 0 {
                            sfx.sfx_enabled = false;
                            sfx.shutdown(&mut audio_codec);
                            flash_mgr.meta.prefs.silent = true;
                        } else {
                            sfx.sfx_enabled = true;
                            if sfx.master_volume == 0 {
                                sfx.set_volume(&mut audio_codec, 60);
                                flash_mgr.meta.prefs.volume = 60;
                            }
                            flash_mgr.meta.prefs.silent = false;
                            sfx.play(&mut audio_codec, SoundEffect::ToggleOn, now);
                        }
                        flash_mgr.save_meta();
                        cc_dirty = true;
                    }
                    ControlAction::CycleFace => {
                        watchface_idx = (watchface_idx + 1) % 3;
                        flash_mgr.meta.prefs.watchface_idx = watchface_idx;
                        flash_mgr.save_meta();
                        sfx.play(&mut audio_codec, SoundEffect::UiTick, now);
                        cc_dirty = true;
                    }
                    ControlAction::ToggleLang => {
                        lang = if lang == Lang::Fr { Lang::En } else { Lang::Fr };
                        flash_mgr.meta.prefs.lang_fr = lang == Lang::Fr;
                        flash_mgr.save_meta();
                        sfx.play(&mut audio_codec, SoundEffect::UiTick, now);
                        cc_dirty = true;
                    }
                    ControlAction::SetVolume(pct) => {
                        sfx.set_volume(&mut audio_codec, pct);
                        flash_mgr.meta.prefs.volume = pct;
                        flash_mgr.save_meta();
                        sfx.play_volume_preview(&mut audio_codec, now);
                        cc_dirty = true;
                    }
                    ControlAction::SetBrightness(bri) => {
                        brightness = bri;
                        flash_mgr.meta.prefs.brightness = bri;
                        flash_mgr.save_meta();
                        display.set_brightness(bri);
                        cc_dirty = true;
                    }
                    ControlAction::WipeCache => {
                        flash_mgr.clear_all_slots();
                        sfx.play(&mut audio_codec, SoundEffect::ToggleOff, now);
                        cc_dirty = true;
                    }
                    ControlAction::SleepNow => {
                        cc_open = false;
                        sfx.shutdown(&mut audio_codec);
                        display.set_brightness(0x00);
                        display.display_off();
                        screen_state = 0;
                        continue;
                    }
                    ControlAction::RebootNow => {
                        esp_hal::system::software_reset();
                    }
                    ControlAction::Close => {
                        close_cc = true;
                    }
                    ControlAction::None => {}
                }
            }
            if boot_button.is_low() {
                close_cc = true;
                Timer::after(Duration::from_millis(160)).await;
            }
            if close_cc {
                if active_cpu_mhz != 240 {
                    active_cpu_mhz = cpu_clock::set_cpu_mhz(240);
                }
                snap_target.copy_from_slice(fb.buffer());
                let mut anim = board::LCD_HEIGHT as usize;
                while anim > 0 {
                    let step = (anim / 3).max(26).min(anim);
                    anim -= step;
                    fb.compose_vertical_drawer(&snap_current, &snap_target, anim);
                    fb.flush_vsync_async(&mut display, &mut te_pin).await;
                }
                cc_open = false;
                page_dirty = true;
                sfx.play(&mut audio_codec, SoundEffect::PageSwipe, now);
            } else if cc_dirty && !cc_dragging {
                let cc_st = ControlState {
                    lang,
                    hours,
                    minutes,
                    batt_present,
                    batt_pct,
                    charging,
                    cpu_mhz: user_cpu_mhz,
                    silent: !sfx.sfx_enabled,
                    watchface_idx,
                    volume_pct: sfx.master_volume,
                    brightness,
                    usb_host: usb_studio.host_connected,
                };
                let _ = control_center::render(&mut fb, &cc_st);
                fb.flush_vsync_async(&mut display, &mut te_pin).await;
                cc_dirty = false;
            }
        } else if !swiping && !cc_dragging {
            if !matches!(active_modal, OmniModal::None) {
                let mut next_modal: Option<OmniModal> = None;
                match &mut active_modal {
                    OmniModal::AppConfirm { app_idx } => {
                        let idx = *app_idx;
                        if tap_event {
                            match modals::tap_app_confirm(last_touch_x, last_touch_y) {
                                AppConfirmAction::Confirm => {
                                    sfx.play(&mut audio_codec, SoundEffect::ToggleOn, now);
                                    interactive_launch_req = Some(idx);
                                    next_modal = Some(OmniModal::None);
                                }
                                AppConfirmAction::PickIcon => {
                                    sfx.play(&mut audio_codec, SoundEffect::UiTick, now);
                                    let icons = sd_storage
                                        .as_mut()
                                        .map(|sd| sd.list_available_icons())
                                        .unwrap_or_default();
                                    next_modal = Some(OmniModal::IconPicker(IconPicker::new(idx, icons)));
                                    page_dirty = true;
                                }
                                AppConfirmAction::Cancel => {
                                    sfx.play(&mut audio_codec, SoundEffect::UiTick, now);
                                    next_modal = Some(OmniModal::None);
                                    page_dirty = true;
                                }
                                AppConfirmAction::None => {}
                            }
                        }
                    }
                    OmniModal::SlotReplace {
                        app_idx,
                        app_offset,
                        app_size,
                        fingerprint,
                    } => {
                        let (a_idx, a_off, a_sz, fp) = (*app_idx, *app_offset, *app_size, *fingerprint);
                        if tap_event {
                            match modals::tap_slot_replace(last_touch_x, last_touch_y, &flash_mgr, a_sz) {
                                SlotReplaceAction::Replace(chosen_slot) => {
                                    sfx.play(&mut audio_codec, SoundEffect::ToggleOn, now);
                                    flash_prepared_req = Some((a_idx, chosen_slot, a_off, a_sz, fp));
                                    next_modal = Some(OmniModal::None);
                                }
                                SlotReplaceAction::Cancel => {
                                    sfx.play(&mut audio_codec, SoundEffect::UiTick, now);
                                    next_modal = Some(OmniModal::None);
                                    page_dirty = true;
                                }
                                SlotReplaceAction::None => {}
                            }
                        }
                    }
                    OmniModal::SlotAction { slot_idx } => {
                        let s_idx = *slot_idx;
                        if tap_event {
                            match modals::tap_slot_action(last_touch_x, last_touch_y) {
                                SlotActionChoice::Boot => {
                                    sfx.play(&mut audio_codec, SoundEffect::ToggleOn, now);
                                    boot_slot_req = Some(s_idx);
                                    next_modal = Some(OmniModal::None);
                                }
                                SlotActionChoice::Clear => {
                                    flash_mgr.clear_slot(s_idx);
                                    sfx.play(&mut audio_codec, SoundEffect::ToggleOff, now);
                                    app_deck.mark_dirty();
                                    next_modal = Some(OmniModal::None);
                                    page_dirty = true;
                                }
                                SlotActionChoice::Cancel => {
                                    sfx.play(&mut audio_codec, SoundEffect::UiTick, now);
                                    next_modal = Some(OmniModal::None);
                                    page_dirty = true;
                                }
                                SlotActionChoice::None => {}
                            }
                        }
                    }
                    OmniModal::IconPicker(picker) => {
                        let a_idx = picker.app_idx;
                        match picker.update(live_touch) {
                            IconPickerEvent::Select(ic_idx) => {
                                if let (Some(sd), Some(icon)) =
                                    (sd_storage.as_mut(), picker.icons.get(ic_idx).cloned())
                                {
                                    let _ = sd.assign_icon_to_app(a_idx, &icon);
                                }
                                sfx.play(&mut audio_codec, SoundEffect::ToggleOn, now);
                                app_deck.mark_dirty();
                                next_modal = Some(OmniModal::AppConfirm { app_idx: a_idx });
                                page_dirty = true;
                            }
                            IconPickerEvent::ClearIcon => {
                                if let Some(sd) = sd_storage.as_mut() {
                                    let _ = sd.remove_app_icon(a_idx);
                                }
                                sfx.play(&mut audio_codec, SoundEffect::ToggleOff, now);
                                app_deck.mark_dirty();
                                next_modal = Some(OmniModal::AppConfirm { app_idx: a_idx });
                                page_dirty = true;
                            }
                            IconPickerEvent::Cancel => {
                                sfx.play(&mut audio_codec, SoundEffect::UiTick, now);
                                next_modal = Some(OmniModal::AppConfirm { app_idx: a_idx });
                                page_dirty = true;
                            }
                            IconPickerEvent::None => {
                                if picker.take_dirty() {
                                    page_dirty = true;
                                } else if was_touching {
                                    Timer::after(Duration::from_millis(8)).await;
                                }
                            }
                        }
                    }
                    OmniModal::None => {}
                }
                if let Some(m) = next_modal {
                    active_modal = m;
                }

                if boot_button.is_low() {
                    sfx.play(&mut audio_codec, SoundEffect::PageSwipe, now);
                    active_modal = match active_modal {
                        OmniModal::IconPicker(ref p) => OmniModal::AppConfirm { app_idx: p.app_idx },
                        _ => OmniModal::None,
                    };
                    page_dirty = true;
                    Timer::after(Duration::from_millis(180)).await;
                }
            } else {
                match page {
                    OmniPage::Watch => {
                        if tap_event && watchface::is_apps_pill(last_touch_x, last_touch_y) {
                            sfx.play(&mut audio_codec, SoundEffect::UiTick, now);
                            page = OmniPage::Apps;
                            page_dirty = true;
                        } else if matches!(swipe_event, Some(SwipeDirection::Up)) {
                            sfx.play(&mut audio_codec, SoundEffect::UiTick, now);
                            page = OmniPage::Apps;
                            page_dirty = true;
                        }
                    }
                    OmniPage::Apps => {
                        if let Some(app_idx) = app_deck.update(live_touch, dt_ms.max(1), apps_count) {
                            sfx.play(&mut audio_codec, SoundEffect::UiTick, now);
                            active_modal = OmniModal::AppConfirm { app_idx };
                            page_dirty = true;
                        }
                        if app_deck.take_dirty() {
                            page_dirty = true;
                        } else if app_deck.is_animating(apps_count) || was_touching {
                            Timer::after(Duration::from_millis(8)).await;
                        }
                    }
                    OmniPage::Vault => {
                        if let Some(note_idx) = vault_reader.update(live_touch, dt_ms.max(1), notes_count) {
                            if let Some(sd) = sd_storage.as_mut() {
                                if let Some(raw) = sd.read_note_text(note_idx) {
                                    let title = sd
                                        .notes
                                        .get(note_idx)
                                        .map(|n| n.display_name.clone())
                                        .unwrap_or_default();
                                    vault_reader.open_markdown(note_idx, &title, &raw);
                                    sfx.play(&mut audio_codec, SoundEffect::UiTick, now);
                                    page_dirty = true;
                                }
                            }
                        }
                        if vault_reader.take_dirty() {
                            page_dirty = true;
                        } else if vault_reader.is_animating(notes_count) || was_touching {
                            Timer::after(Duration::from_millis(8)).await;
                        }
                    }
                    OmniPage::Flash => {
                        if tap_event {
                            if let Some(slot) = storage_view::tap_slot(last_touch_x, last_touch_y, &flash_mgr) {
                                sfx.play(&mut audio_codec, SoundEffect::UiTick, now);
                                active_modal = OmniModal::SlotAction { slot_idx: slot };
                                page_dirty = true;
                            }
                        }
                    }
                }

                if boot_button.is_low() {
                    sfx.play(&mut audio_codec, SoundEffect::PageSwipe, now);
                    if page == OmniPage::Vault && vault_reader.is_reading() {
                        vault_reader.close_note();
                    } else {
                        page = OmniPage::Watch;
                    }
                    page_dirty = true;
                    Timer::after(Duration::from_millis(180)).await;
                }
            }

            if page_dirty {
                match &active_modal {
                    OmniModal::None => {
                        render_page(
                            page,
                            &mut fb,
                            lang,
                            watchface_idx,
                            hours,
                            minutes,
                            seconds,
                            day,
                            month,
                            year,
                            batt_present,
                            batt_pct,
                            charging,
                            !sfx.sfx_enabled,
                            usb_studio.host_connected,
                            &app_deck,
                            &vault_reader,
                            &sd_storage,
                            &flash_mgr,
                        );
                    }
                    OmniModal::AppConfirm { app_idx } => {
                        if let Some(app) = sd_storage.as_ref().and_then(|s| s.apps.get(*app_idx)) {
                            modals::render_app_confirm(&mut fb, lang, app, &flash_mgr.meta);
                        } else {
                            active_modal = OmniModal::None;
                        }
                    }
                    OmniModal::SlotReplace {
                        app_idx,
                        app_size,
                        ..
                    } => {
                        let app_name = sd_storage
                            .as_ref()
                            .and_then(|s| s.apps.get(*app_idx))
                            .map(|a| a.display_name.as_str())
                            .unwrap_or("APP");
                        modals::render_slot_replace(&mut fb, lang, &flash_mgr, app_name, *app_size);
                    }
                    OmniModal::SlotAction { slot_idx } => {
                        modals::render_slot_action(&mut fb, lang, &flash_mgr, *slot_idx);
                    }
                    OmniModal::IconPicker(picker) => {
                        picker.render(&mut fb, lang);
                    }
                }
                fb.flush_vsync_async(&mut display, &mut te_pin).await;
                page_dirty = false;
            }
        }

        // === 9. Execute Firmware Launch Requests (Instant Slot OR SD -> Flash) ===
        if let Some(slot) = boot_slot_req {
            sfx.shutdown(&mut audio_codec);
            let name = flash_mgr.meta.slots[slot].name_str();
            let _ = flash_progress::render_progress(
                &mut fb,
                lang,
                name,
                peripherals::flash_manager::FlashStage::Booting,
                100,
            );
            fb.flush(&mut display);
            let _ = flash_mgr.boot_cached_slot(slot);
        }

        if let Some(app_idx) = interactive_launch_req {
            sfx.shutdown(&mut audio_codec);
            if active_cpu_mhz != 240 {
                active_cpu_mhz = cpu_clock::set_cpu_mhz(240);
            }
            if let Some(sd) = sd_storage.as_mut() {
                let app_name = sd
                    .apps
                    .get(app_idx)
                    .map(|a| a.display_name.clone())
                    .unwrap_or_default();
                let _ = flash_progress::render_progress(
                    &mut fb,
                    lang,
                    &app_name,
                    peripherals::flash_manager::FlashStage::Validating,
                    0,
                );
                fb.flush(&mut display);

                match flash_mgr.prepare_sd_bin(sd, app_idx) {
                    Ok(LaunchPlan::InstantBoot { slot }) => {
                        let _ = flash_progress::render_progress(
                            &mut fb,
                            lang,
                            &app_name,
                            peripherals::flash_manager::FlashStage::Booting,
                            100,
                        );
                        fb.flush(&mut display);
                        if let Err(e) = flash_mgr.boot_cached_slot(slot) {
                            let _ = flash_progress::render_error(&mut fb, lang, &app_name, e);
                            fb.flush(&mut display);
                            Timer::after(Duration::from_millis(1600)).await;
                            page_dirty = true;
                        }
                    }
                    Ok(LaunchPlan::FlashIntoFreeSlot {
                        slot,
                        app_offset,
                        app_size,
                        fingerprint,
                    }) => {
                        let res = flash_mgr.flash_and_boot_prepared(
                            sd,
                            app_idx,
                            slot,
                            app_offset,
                            app_size,
                            fingerprint,
                            |stage, pct| {
                                let _ = flash_progress::render_progress(&mut fb, lang, &app_name, stage, pct);
                                fb.flush(&mut display);
                            },
                        );
                        if let Err(e) = res {
                            let _ = flash_progress::render_error(&mut fb, lang, &app_name, e);
                            fb.flush(&mut display);
                            Timer::after(Duration::from_millis(1600)).await;
                            page_dirty = true;
                        }
                    }
                    Ok(LaunchPlan::NeedSlotReplacement {
                        app_offset,
                        app_size,
                        fingerprint,
                    }) => {
                        active_modal = OmniModal::SlotReplace {
                            app_idx,
                            app_offset,
                            app_size,
                            fingerprint,
                        };
                        page_dirty = true;
                    }
                    Err(e) => {
                        let _ = flash_progress::render_error(&mut fb, lang, &app_name, e);
                        fb.flush(&mut display);
                        Timer::after(Duration::from_millis(1600)).await;
                        page_dirty = true;
                    }
                }
            }
        }

        if let Some((app_idx, chosen_slot, app_offset, app_size, fingerprint)) = flash_prepared_req {
            sfx.shutdown(&mut audio_codec);
            if active_cpu_mhz != 240 {
                active_cpu_mhz = cpu_clock::set_cpu_mhz(240);
            }
            if let Some(sd) = sd_storage.as_mut() {
                let app_name = sd
                    .apps
                    .get(app_idx)
                    .map(|a| a.display_name.clone())
                    .unwrap_or_default();
                let res = flash_mgr.flash_and_boot_prepared(
                    sd,
                    app_idx,
                    chosen_slot,
                    app_offset,
                    app_size,
                    fingerprint,
                    |stage, pct| {
                        let _ = flash_progress::render_progress(&mut fb, lang, &app_name, stage, pct);
                        fb.flush(&mut display);
                    },
                );
                if let Err(e) = res {
                    let _ = flash_progress::render_error(&mut fb, lang, &app_name, e);
                    fb.flush(&mut display);
                    Timer::after(Duration::from_millis(1600)).await;
                    page_dirty = true;
                }
            }
        }

        if let Some(app_idx) = remote_launch_app_req {
            sfx.shutdown(&mut audio_codec);
            if active_cpu_mhz != 240 {
                active_cpu_mhz = cpu_clock::set_cpu_mhz(240);
            }
            if let Some(sd) = sd_storage.as_mut() {
                let app_name = sd
                    .apps
                    .get(app_idx)
                    .map(|a| a.display_name.clone())
                    .unwrap_or_default();
                let res = flash_mgr.launch_sd_bin(sd, app_idx, |stage, pct| {
                    let _ = flash_progress::render_progress(&mut fb, lang, &app_name, stage, pct);
                    fb.flush(&mut display);
                });
                if let Err(e) = res {
                    let _ = flash_progress::render_error(&mut fb, lang, &app_name, e);
                    fb.flush(&mut display);
                    Timer::after(Duration::from_millis(1600)).await;
                    page_dirty = true;
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_page<SPI: embedded_hal::spi::SpiDevice, DELAY: embedded_hal::delay::DelayNs>(
    page: OmniPage,
    fb: &mut Framebuffer,
    lang: Lang,
    watchface_idx: u8,
    hours: u8,
    minutes: u8,
    seconds: u8,
    day: u8,
    month: u8,
    year: u8,
    batt_present: bool,
    batt_pct: u8,
    charging: bool,
    silent: bool,
    usb_host: bool,
    app_deck: &AppDeck,
    vault_reader: &VaultReader,
    sd_storage: &Option<OmniSd<SPI, DELAY>>,
    flash_mgr: &FlashManager,
) {
    let sd_mb = sd_storage.as_ref().map_or(0, |s| s.card_mb());
    let apps_count = sd_storage.as_ref().map_or(0, |s| s.apps.len());
    match page {
        OmniPage::Watch => {
            let wf = WatchFaceState {
                lang,
                style_idx: watchface_idx,
                hours,
                minutes,
                seconds,
                day,
                month,
                year,
                batt_present,
                batt_pct,
                charging,
                silent,
                usb_host,
                cached_slots: flash_mgr.meta.cached_count(),
                total_slots: flash_mgr.ota_count(),
                sd_mb,
                apps_count,
            };
            let _ = watchface::render(fb, &wf);
        }
        OmniPage::Apps => {
            let apps = sd_storage.as_ref().map(|s| s.apps.as_slice()).unwrap_or(&[]);
            app_deck.render(fb, lang, apps, &flash_mgr.meta, sd_storage.is_some());
        }
        OmniPage::Vault => {
            let notes = sd_storage.as_ref().map(|s| s.notes.as_slice()).unwrap_or(&[]);
            vault_reader.render(fb, lang, notes, sd_storage.is_some());
        }
        OmniPage::Flash => {
            let _ = storage_view::render(fb, lang, flash_mgr, sd_mb);
        }
    }
}

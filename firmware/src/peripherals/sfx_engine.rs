// Lightweight Direct-GDMA I2S0 Sound Effects Engine for Omni OS
// - Zero MCLK/codec/amp power at idle (1.2s auto-shutdown)
// - <0.2 ms non-blocking click playback when warm
// - Direct GDMA CH1 circular ring avoids esp-hal 1.0 circular descriptor deadlock

use core::cell::UnsafeCell;
use embassy_time::{Duration, Instant};
use embedded_hal::i2c::I2c;
use esp_hal::delay::Delay;
use esp_hal::dma::DmaDescriptor;
use esp_hal::gpio::Output;
use esp_hal::i2s::master::{Channels as I2sChannels, Config as I2sConfig, DataFormat, I2s, I2sTx};
use esp_hal::peripherals::{DMA, DMA_CH1, GPIO16, GPIO40, GPIO41, GPIO45, I2S0};
use esp_hal::time::Rate;
use esp_hal::Blocking;

use crate::peripherals::audio::{synthesize_sfx, volume_pct_to_codec_reg, Es8311, SoundEffect};

const CHUNK_BYTES: usize = 2048;
const RING_CHUNKS: usize = 4;
const RING_BYTES: usize = CHUNK_BYTES * RING_CHUNKS;
const QUEUE_CAP: usize = RING_CHUNKS - 1;
const DMA_PERIPH_I2S0: u8 = 3;

struct SyncDescriptors(UnsafeCell<[DmaDescriptor; RING_CHUNKS]>);
unsafe impl Sync for SyncDescriptors {}
static I2S_TX_DESC: SyncDescriptors =
    SyncDescriptors(UnsafeCell::new([DmaDescriptor::EMPTY; RING_CHUNKS]));

#[repr(C, align(4))]
struct SyncDmaBuf(UnsafeCell<[u8; RING_BYTES]>);
unsafe impl Sync for SyncDmaBuf {}
static I2S_DMA_BUF: SyncDmaBuf = SyncDmaBuf(UnsafeCell::new([0u8; RING_BYTES]));

#[derive(Clone, Copy)]
struct RingGeom {
    desc_base: u32,
    buf_base: u32,
}

impl RingGeom {
    fn buf_ptr(&self, idx: usize) -> *mut u8 {
        (self.buf_base as usize + idx * CHUNK_BYTES) as *mut u8
    }

    fn index_of(&self, desc_addr: u32) -> Option<usize> {
        let off = desc_addr.wrapping_sub(self.desc_base) as usize;
        let stride = core::mem::size_of::<DmaDescriptor>();
        if off % stride != 0 {
            return None;
        }
        let idx = off / stride;
        (idx < RING_CHUNKS).then_some(idx)
    }
}

#[derive(Clone, Copy)]
struct DescQueue {
    items: [u8; QUEUE_CAP],
    len: usize,
}

impl DescQueue {
    const fn new() -> Self {
        Self {
            items: [0; QUEUE_CAP],
            len: 0,
        }
    }

    fn push(&mut self, v: u8) {
        if self.len == QUEUE_CAP {
            for i in 1..self.len {
                self.items[i - 1] = self.items[i];
            }
            self.len -= 1;
        }
        self.items[self.len] = v;
        self.len += 1;
    }

    fn pop(&mut self) -> Option<u8> {
        if self.len == 0 {
            return None;
        }
        let v = self.items[0];
        for i in 1..self.len {
            self.items[i - 1] = self.items[i];
        }
        self.len -= 1;
        Some(v)
    }
}

fn advance_eof(queue: &mut DescQueue, last_eof: &mut Option<u8>, idx: u8) {
    let n = RING_CHUNKS as u8;
    let (mut cur, delta) = match *last_eof {
        None => (idx, 1u8),
        Some(last) => {
            let d = (idx + n - last) % n;
            ((last + 1) % n, if d == 0 { n } else { d })
        }
    };
    for _ in 0..delta {
        queue.push(cur);
        cur = (cur + 1) % n;
    }
    *last_eof = Some(idx);
}

struct DirectTxRing {
    geom: RingGeom,
    queue: DescQueue,
    last_eof: Option<u8>,
    dirty_mask: u8,
}

impl DirectTxRing {
    fn prepare(descs: &mut [DmaDescriptor], buf: &mut [u8]) -> Self {
        let desc_ptr = descs.as_mut_ptr();
        let buf_ptr = buf.as_mut_ptr();
        let desc_base = desc_ptr as u32;
        let buf_base = buf_ptr as u32;
        buf.fill(0);
        for i in 0..RING_CHUNKS {
            unsafe {
                let d = &mut *desc_ptr.add(i);
                *d = DmaDescriptor::EMPTY;
                d.reset_for_tx(true);
                d.set_suc_eof(true);
                d.set_size(CHUNK_BYTES);
                d.set_length(CHUNK_BYTES);
                d.buffer = buf_ptr.add(i * CHUNK_BYTES);
                d.next = desc_ptr.add((i + 1) % RING_CHUNKS);
            }
        }
        Self {
            geom: RingGeom {
                desc_base,
                buf_base,
            },
            queue: DescQueue::new(),
            last_eof: None,
            dirty_mask: 0,
        }
    }

    fn start_hardware(&self) {
        let i2s = I2S0::regs();
        let ch = DMA::regs().ch(1);

        i2s.tx_conf().modify(|_, w| w.tx_stop_en().clear_bit());
        i2s.tx_conf().modify(|_, w| w.tx_start().clear_bit());
        i2s.tx_conf().modify(|_, w| {
            w.tx_reset().set_bit();
            w.tx_fifo_reset().set_bit()
        });
        i2s.tx_conf().modify(|_, w| {
            w.tx_reset().clear_bit();
            w.tx_fifo_reset().clear_bit()
        });

        ch.out_conf0().modify(|_, w| w.out_rst().set_bit());
        ch.out_conf0().modify(|_, w| w.out_rst().clear_bit());
        ch.out_conf0().modify(|_, w| {
            w.out_auto_wrback()
                .clear_bit()
                .out_eof_mode()
                .clear_bit()
                .out_data_burst_en()
                .clear_bit()
                .outdscr_burst_en()
                .set_bit()
        });
        ch.out_conf1().modify(|_, w| w.out_check_owner().clear_bit());
        ch.out_pri().write(|w| unsafe { w.tx_pri().bits(0) });
        ch.out_int().clr().write(|w| unsafe { w.bits(0xff) });
        ch.out_peri_sel()
            .modify(|_, w| unsafe { w.peri_out_sel().bits(DMA_PERIPH_I2S0) });
        ch.out_link().modify(|_, w| unsafe {
            w.outlink_addr().bits(self.geom.desc_base & 0x000f_ffff)
        });
        ch.out_link().modify(|_, w| w.outlink_start().set_bit());

        i2s.tx_conf().modify(|_, w| w.tx_update().clear_bit());
        i2s.tx_conf().modify(|_, w| w.tx_update().set_bit());
        for _ in 0..100_000 {
            if !i2s.tx_conf().read().tx_update().bit_is_set() {
                break;
            }
        }
        i2s.tx_conf().modify(|_, w| w.tx_start().set_bit());
    }

    fn stop_hardware(&self) {
        let i2s = I2S0::regs();
        let ch = DMA::regs().ch(1);
        i2s.tx_conf().modify(|_, w| w.tx_start().clear_bit());
        ch.out_link().modify(|_, w| w.outlink_stop().set_bit());
        ch.out_conf0().modify(|_, w| w.out_rst().set_bit());
        ch.out_conf0().modify(|_, w| w.out_rst().clear_bit());
        ch.out_int().clr().write(|w| unsafe { w.bits(0xff) });
    }

    fn poll_and_clean(&mut self) {
        let ch = DMA::regs().ch(1);
        let raw = ch.out_int().raw().read();
        if raw.out_eof().bit_is_set() {
            let addr = ch.out_eof_des_addr().read().out_eof_des_addr().bits();
            ch.out_int().clr().write(|w| w.out_eof().clear_bit_by_one());
            if let Some(idx) = self.geom.index_of(addr) {
                advance_eof(&mut self.queue, &mut self.last_eof, idx as u8);
            }
        }
        while let Some(idx) = self.queue.pop() {
            if (self.dirty_mask & (1 << idx)) != 0 {
                unsafe {
                    let base = self.geom.buf_ptr(idx as usize);
                    core::slice::from_raw_parts_mut(base, CHUNK_BYTES).fill(0);
                }
                self.dirty_mask &= !(1 << idx);
            }
        }
    }

    fn enqueue_sfx_async(&mut self, data: &[u8]) {
        self.poll_and_clean();
        let last = self.last_eof.unwrap_or(0) as usize;
        let start = (last + 2) % RING_CHUNKS;
        let max_chunks = RING_CHUNKS - 1;
        let mut off = 0usize;
        for c in 0..max_chunks {
            if off >= data.len() {
                break;
            }
            let idx = (start + c) % RING_CHUNKS;
            let n = (data.len() - off).min(CHUNK_BYTES);
            unsafe {
                let base = self.geom.buf_ptr(idx);
                core::ptr::copy_nonoverlapping(data.as_ptr().add(off), base, n);
                if n < CHUNK_BYTES {
                    core::slice::from_raw_parts_mut(base.add(n), CHUNK_BYTES - n).fill(0);
                }
            }
            self.dirty_mask |= 1 << idx;
            off += n;
        }
    }
}

struct WarmSfxSession {
    _tx: I2sTx<'static, Blocking>,
    ring: DirectTxRing,
    last_sfx: Instant,
}

pub struct SfxEngine {
    i2s0: I2S0<'static>,
    dma_ch1: DMA_CH1<'static>,
    mclk: GPIO16<'static>,
    bclk: GPIO41<'static>,
    ws: GPIO45<'static>,
    dout: GPIO40<'static>,
    pa_en: Output<'static>,
    pub sfx_enabled: bool,
    pub master_volume: u8,
    warm: Option<WarmSfxSession>,
}

impl SfxEngine {
    pub fn new(
        i2s0: I2S0<'static>,
        dma_ch1: DMA_CH1<'static>,
        mclk: GPIO16<'static>,
        bclk: GPIO41<'static>,
        ws: GPIO45<'static>,
        dout: GPIO40<'static>,
        pa_en: Output<'static>,
    ) -> Self {
        Self {
            i2s0,
            dma_ch1,
            mclk,
            bclk,
            ws,
            dout,
            pa_en,
            sfx_enabled: true,
            master_volume: 65,
            warm: None,
        }
    }

    pub fn is_warm(&self) -> bool {
        self.warm.is_some()
    }

    pub fn has_dirty(&self) -> bool {
        self.warm.as_ref().map_or(false, |s| s.ring.dirty_mask != 0)
    }

    pub fn set_volume<I: I2c>(&mut self, codec: &mut Es8311<I>, pct: u8) {
        self.master_volume = pct.min(100);
        let _ = codec.set_volume(volume_pct_to_codec_reg(self.master_volume));
    }

    pub fn shutdown<I: I2c>(&mut self, codec: &mut Es8311<I>) {
        if let Some(session) = self.warm.take() {
            self.pa_en.set_low();
            session.ring.stop_hardware();
            drop(session);
            let _ = codec.shutdown();
        }
    }

    pub fn tick_idle<I: I2c>(&mut self, codec: &mut Es8311<I>, now: Instant) {
        let should_close = if let Some(s) = self.warm.as_mut() {
            s.ring.poll_and_clean();
            s.ring.dirty_mask == 0 && (now - s.last_sfx) >= Duration::from_millis(1200)
        } else {
            false
        };
        if should_close {
            self.shutdown(codec);
        }
    }

    fn ensure_warm<I: I2c>(&mut self, codec: &mut Es8311<I>, now: Instant) {
        if self.warm.is_some() {
            return;
        }
        let delay = Delay::new();
        let desc = unsafe {
            let ptr = I2S_TX_DESC.0.get();
            (*ptr).fill(DmaDescriptor::EMPTY);
            &mut *ptr
        };
        let buf = unsafe { &mut *I2S_DMA_BUF.0.get() };
        let mut ring = DirectTxRing::prepare(desc, buf);

        let cfg = I2sConfig::new_tdm_philips()
            .with_sample_rate(Rate::from_hz(16000))
            .with_data_format(DataFormat::Data16Channel16)
            .with_channels(I2sChannels::STEREO);
        let i2s = unsafe {
            I2s::new(
                self.i2s0.clone_unchecked(),
                self.dma_ch1.clone_unchecked(),
                cfg,
            )
            .expect("I2S init failed")
            .with_mclk(self.mclk.clone_unchecked())
        };
        let tx = unsafe {
            i2s.i2s_tx
                .with_bclk(self.bclk.clone_unchecked())
                .with_ws(self.ws.clone_unchecked())
                .with_dout(self.dout.clone_unchecked())
                .build(desc)
        };
        ring.start_hardware();
        delay.delay_millis(10);
        let _ = codec.set_volume(volume_pct_to_codec_reg(self.master_volume));
        let _ = codec.wake_for_playback(16000);
        self.pa_en.set_high();
        delay.delay_millis(65);
        ring.poll_and_clean();

        self.warm = Some(WarmSfxSession {
            _tx: tx,
            ring,
            last_sfx: now,
        });
    }

    pub fn play<I: I2c>(&mut self, codec: &mut Es8311<I>, sfx: SoundEffect, now: Instant) {
        if !self.sfx_enabled || self.master_volume == 0 {
            return;
        }
        self.ensure_warm(codec, now);
        let mut pcm = [0u8; 6144];
        let len = synthesize_sfx(&mut pcm, sfx);
        if len == 0 {
            return;
        }
        if let Some(s) = self.warm.as_mut() {
            s.last_sfx = now;
            s.ring.enqueue_sfx_async(&pcm[..len.min(CHUNK_BYTES * (RING_CHUNKS - 1))]);
        }
    }

    pub fn play_volume_preview<I: I2c>(&mut self, codec: &mut Es8311<I>, now: Instant) {
        if self.master_volume == 0 {
            return;
        }
        let prev = self.sfx_enabled;
        self.sfx_enabled = true;
        self.play(codec, SoundEffect::UiTick, now);
        self.sfx_enabled = prev;
    }
}

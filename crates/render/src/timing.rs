//! Non-blocking GPU timing with D3D11 timestamp queries.

use crate::gpu::Gpu;
use windows::core::{Interface, Result};
use windows::Win32::Graphics::Direct3D11::*;

struct Slot {
    disjoint: ID3D11Query,
    start: ID3D11Query,
    end: ID3D11Query,
    pending: bool,
}

pub struct GpuTimer {
    slots: Vec<Slot>,
    next: usize,
    /// Exponential moving average in milliseconds.
    pub avg_ms: f64,
    pub last_ms: f64,
}

fn query(gpu: &Gpu, q: D3D11_QUERY) -> Result<ID3D11Query> {
    let mut out = None;
    let desc = D3D11_QUERY_DESC {
        Query: q,
        MiscFlags: 0,
    };
    unsafe { gpu.device.CreateQuery(&desc, Some(&mut out))? };
    Ok(out.unwrap())
}

/// `GetData` returning true only for S_OK (the wrapper maps S_FALSE = "not
/// ready" to Ok, so call through the vtable to see the raw HRESULT).
unsafe fn get_data(
    gpu: &Gpu,
    q: &ID3D11Query,
    data: *mut core::ffi::c_void,
    size: u32,
    flags: u32,
) -> bool {
    let ctx = &gpu.context;
    let hr =
        (Interface::vtable(ctx).GetData)(Interface::as_raw(ctx), q.as_raw(), data, size, flags);
    hr.0 == 0
}

impl GpuTimer {
    pub fn new(gpu: &Gpu) -> Result<Self> {
        let mut slots = Vec::new();
        for _ in 0..4 {
            slots.push(Slot {
                disjoint: query(gpu, D3D11_QUERY_TIMESTAMP_DISJOINT)?,
                start: query(gpu, D3D11_QUERY_TIMESTAMP)?,
                end: query(gpu, D3D11_QUERY_TIMESTAMP)?,
                pending: false,
            });
        }
        Ok(Self {
            slots,
            next: 0,
            avg_ms: 0.0,
            last_ms: 0.0,
        })
    }

    /// Collect finished results without stalling.
    pub fn poll(&mut self, gpu: &Gpu) {
        for s in self.slots.iter_mut().filter(|s| s.pending) {
            unsafe {
                let mut dj = D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default();
                let (mut t0, mut t1) = (0u64, 0u64);
                let flag = D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32;
                let dj_size = std::mem::size_of_val(&dj) as u32;
                if !get_data(gpu, &s.disjoint, &mut dj as *mut _ as *mut _, dj_size, flag)
                    || !get_data(gpu, &s.start, &mut t0 as *mut _ as *mut _, 8, flag)
                    || !get_data(gpu, &s.end, &mut t1 as *mut _ as *mut _, 8, flag)
                {
                    continue;
                }
                s.pending = false;
                if dj.Disjoint.as_bool() || dj.Frequency == 0 || t1 < t0 {
                    continue;
                }
                let ms = (t1 - t0) as f64 * 1000.0 / dj.Frequency as f64;
                self.last_ms = ms;
                self.avg_ms = if self.avg_ms == 0.0 {
                    ms
                } else {
                    self.avg_ms * 0.95 + ms * 0.05
                };
            }
        }
    }

    /// Time `f`. If all slots are busy the measurement is skipped.
    pub fn measure<T>(&mut self, gpu: &Gpu, f: impl FnOnce() -> T) -> T {
        let i = self.next;
        if self.slots[i].pending {
            return f();
        }
        self.next = (i + 1) % self.slots.len();
        let s = &mut self.slots[i];
        unsafe {
            gpu.context.Begin(&s.disjoint);
            gpu.context.End(&s.start);
        }
        let r = f();
        unsafe {
            gpu.context.End(&s.end);
            gpu.context.End(&s.disjoint);
        }
        s.pending = true;
        r
    }

    /// Block (spinning, with flushes) until the oldest pending measurement is
    /// available; returns it in ms. For benchmarks only.
    pub fn wait_last(&mut self, gpu: &Gpu) -> f64 {
        self.last_ms = 0.0;
        unsafe { gpu.context.Flush() };
        let t = std::time::Instant::now();
        while self.slots.iter().any(|s| s.pending) && t.elapsed().as_secs() < 10 {
            self.poll(gpu);
            std::thread::yield_now();
        }
        self.last_ms
    }
}

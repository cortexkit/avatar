//! GPU times of frames shown on a surface or read back, measured without
//! ever waiting for the GPU.
//!
//! Each such frame, when the device has timestamp queries, writes a
//! timestamp at its scene pass's start and end into one of a few slots.
//! Later frames move each slot on as the GPU gets to it: once the GPU has
//! finished the frame, a later frame's own command buffer resolves its
//! timestamps and copies them into a buffer that is then mapped
//! asynchronously; once that buffer is mapped, the time is read and the
//! slot is free again. Nothing blocks and nothing is submitted or polled
//! for the times alone: wgpu reports the GPU's progress to the callbacks
//! below whenever a frame is submitted. A slot whose step has not come yet
//! waits for a later frame, and a frame drawn while every slot is busy is
//! not timed.
//!
//! The timestamps are resolved only after the GPU has finished the frame,
//! as [`super::Submitted::wait`] does: on Metal, a resolve recorded after
//! the pass in the frame's own submission read the end timestamp before
//! the GPU had written it.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

/// How many frames can be in the slots at once. A slot takes a few frames
/// to come back (the GPU finishing the frame, then the copy, then the
/// mapping), so at 60 frames a second nearly every frame is timed.
const SLOTS: usize = 6;

/// The timestamp queries the slots take: two each, the scene pass's start
/// and end.
pub(super) const QUERIES: u32 = 2 * SLOTS as u32;

/// The most times kept for [`FrameTimes::take`]; when nobody takes them,
/// the oldest go first.
const KEPT: usize = 240;

/// The bytes of a slot's two resolved timestamps.
const TIMESTAMP_BYTES: u64 = 2 * wgpu::QUERY_SIZE as u64;

/// What wgpu's callback last reported for a slot's current step.
const PENDING: u8 = 0;
const DONE: u8 = 1;
const FAILED: u8 = 2;

/// Where a slot is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Ready to time a frame.
    Free,
    /// Holds the timestamps of a submitted frame the GPU may still be
    /// drawing.
    Drawn,
    /// Its resolved timestamps are being mapped for reading.
    Mapping,
}

/// One frame's timestamps on their way back.
struct Slot {
    /// The first of the slot's two queries, the scene pass's start; the
    /// end follows it.
    first: u32,
    /// Where the queries resolve to, on the GPU.
    resolve: wgpu::Buffer,
    /// The resolved timestamps copied where the CPU can map them.
    readback: wgpu::Buffer,
    state: State,
    /// Set by wgpu's callback when the step `state` waits for is done: the
    /// GPU finishing the frame ([`State::Drawn`]) or the buffer mapped
    /// ([`State::Mapping`]).
    signal: Arc<AtomicU8>,
}

/// The slots of a device with timestamp queries, and the times read back
/// from them that nobody has taken yet.
pub(super) struct FrameTimes {
    /// The query set the slots' queries are in, shared with the renderer's
    /// other timestamps: on Metal each query set takes a counter sample
    /// buffer, and a process can hold at most 32.
    queries: wgpu::QuerySet,
    slots: Vec<Slot>,
    /// Nanoseconds per timestamp tick.
    period: f64,
    times: VecDeque<f64>,
}

impl FrameTimes {
    /// Slots on `device`, which must have [`wgpu::Features::TIMESTAMP_QUERY`],
    /// taking the [`QUERIES`] queries of `queries` from `first` on.
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        queries: &wgpu::QuerySet,
        first: u32,
    ) -> Self {
        let slots = (0..SLOTS as u32)
            .map(|i| Slot {
                first: first + 2 * i,
                resolve: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("frame times resolve"),
                    size: TIMESTAMP_BYTES,
                    usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                }),
                readback: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("frame times readback"),
                    size: TIMESTAMP_BYTES,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                state: State::Free,
                signal: Arc::new(AtomicU8::new(PENDING)),
            })
            .collect();
        Self {
            queries: queries.clone(),
            slots,
            period: f64::from(queue.get_timestamp_period()),
            times: VecDeque::new(),
        }
    }

    /// Reads the times whose buffers are mapped, freeing their slots.
    pub(super) fn read(&mut self) {
        for slot in &mut self.slots {
            if slot.state != State::Mapping {
                continue;
            }
            match slot.signal.load(Ordering::Acquire) {
                PENDING => continue,
                DONE => {
                    if let Some(seconds) = read(&slot.readback, self.period) {
                        if self.times.len() == KEPT {
                            self.times.pop_front();
                        }
                        self.times.push_back(seconds);
                    }
                    slot.readback.unmap();
                }
                // The mapping failed, as on a lost device: the time is
                // dropped.
                _ => {}
            }
            slot.state = State::Free;
        }
    }

    /// Records into `encoder`, the command buffer of the frame about to be
    /// submitted, the resolve and copy of every slot whose frame the GPU
    /// has finished; returns those slots, for [`FrameTimes::submitted`].
    pub(super) fn resolve(&mut self, encoder: &mut wgpu::CommandEncoder) -> Vec<usize> {
        let finished: Vec<usize> = (0..self.slots.len())
            .filter(|&i| {
                let slot = &self.slots[i];
                slot.state == State::Drawn && slot.signal.load(Ordering::Acquire) == DONE
            })
            .collect();
        for &i in &finished {
            let slot = &self.slots[i];
            encoder.resolve_query_set(&self.queries, slot.first..slot.first + 2, &slot.resolve, 0);
            encoder.copy_buffer_to_buffer(&slot.resolve, 0, &slot.readback, 0, TIMESTAMP_BYTES);
        }
        finished
    }

    /// Records that the frame whose command buffer [`FrameTimes::resolve`]
    /// recorded into has been submitted: the `resolved` slots' buffers are
    /// mapped once it is done, and the frame's own slot `drawn`, if it took
    /// one, waits for the GPU to finish it.
    pub(super) fn submitted(
        &mut self,
        resolved: Vec<usize>,
        drawn: Option<usize>,
        queue: &wgpu::Queue,
    ) {
        for i in resolved {
            let slot = &mut self.slots[i];
            let signal = Arc::new(AtomicU8::new(PENDING));
            let flag = Arc::clone(&signal);
            slot.readback
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |mapped| {
                    flag.store(
                        if mapped.is_ok() { DONE } else { FAILED },
                        Ordering::Release,
                    );
                });
            slot.signal = signal;
            slot.state = State::Mapping;
        }
        if let Some(index) = drawn {
            self.drawn(index, queue);
        }
    }

    /// A free slot for the frame about to be drawn: its index, and the
    /// first of the two queries in the renderer's query set that the
    /// frame's scene pass writes its timestamps to. `None` when every slot
    /// is busy, and the frame is not timed.
    pub(super) fn start(&self) -> Option<(usize, u32)> {
        self.slots
            .iter()
            .position(|slot| slot.state == State::Free)
            .map(|i| (i, self.slots[i].first))
    }

    /// Records that the frame given slot `index` has been submitted, so
    /// its timestamps are resolved once the GPU has finished it.
    fn drawn(&mut self, index: usize, queue: &wgpu::Queue) {
        let signal = Arc::new(AtomicU8::new(PENDING));
        let flag = Arc::clone(&signal);
        // wgpu runs this once everything submitted so far, the frame
        // included, has finished on the GPU.
        queue.on_submitted_work_done(move || flag.store(DONE, Ordering::Release));
        let slot = &mut self.slots[index];
        slot.signal = signal;
        slot.state = State::Drawn;
    }

    /// The times read back since the last call, oldest first.
    pub(super) fn take(&mut self) -> Vec<f64> {
        self.times.drain(..).collect()
    }
}

/// The time between a mapped slot's two timestamps, in seconds; `None`
/// when it cannot be read or reads as no time at all.
fn read(readback: &wgpu::Buffer, period: f64) -> Option<f64> {
    let data = readback.slice(..).get_mapped_range().ok()?;
    let stamp = |i: usize| {
        let mut bytes = [0; 8];
        bytes.copy_from_slice(&data[8 * i..8 * i + 8]);
        u64::from_le_bytes(bytes)
    };
    let ticks = stamp(1).checked_sub(stamp(0))?;
    (ticks > 0).then_some(ticks as f64 * period * 1e-9)
}

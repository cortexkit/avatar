//! The memory a stage holds, now and at its peaks: what the GPU holds for
//! it, as its renderer counts it, and the texture pixels it holds on the
//! CPU. Kept in atomics, so the frame thread and the build workers update
//! it and [`crate::Stage::memory_report`] reads it without a lock.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::renderer::GpuMemory;

/// One figure, in bytes: now, and the highest it has been since the stage
/// was made or [`crate::Stage::reset_memory_peaks`] was last called.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gauge {
    /// The figure now.
    pub current: u64,
    /// The highest it has been.
    pub peak: u64,
}

/// What [`crate::Stage::memory_report`] returns. The GPU figures are the
/// renderer's own count ([`crate::Renderer::memory`]), sampled each time a
/// render call or a pause changes what the renderer holds: after robots
/// are uploaded, their layers change, robots are given back, the frame is
/// submitted, and everything is released. A peak is the highest of those
/// samples.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct MemoryReport {
    /// Robot layer storage on the GPU: every robot's array texture with
    /// its mip levels, from allocation until it is freed, so the old and
    /// the new texture both count while a robot's layers are packed anew
    /// ([`GpuMemory::layers`]).
    pub layers: Gauge,
    /// The resident layers alone ([`GpuMemory::resident_layers`]).
    pub resident_layers: Gauge,
    /// The frame targets, and on a stage that renders images the read-back
    /// targets ([`GpuMemory::targets`]); a stage presenting to a surface
    /// or drawing into a host's texture has no read-back targets, and the
    /// host's texture is not counted. Targets held only in the GPU's tile
    /// memory, as the multisampled colour and depth are on an adapter where
    /// transient attachments save memory, count as nothing.
    pub targets: Gauge,
    /// The robots' vertex, index and per-frame buffers
    /// ([`GpuMemory::meshes`]).
    pub meshes: Gauge,
    /// Every texture pixel held on the CPU: the sum of the three below.
    pub cpu_pixels: Gauge,
    /// Pixels the robots the stage holds keep in their textures. The stage
    /// uploads by taking them, so this stays 0 unless a renderer leaves
    /// them.
    pub cpu_robot_pixels: Gauge,
    /// Pixels the stage holds for face sets and new edges that landed and
    /// wait for the start of the next drawn frame to be uploaded.
    pub cpu_stage_pixels: Gauge,
    /// Pixels in the results of finished builds and texture work that the
    /// frame thread has not taken yet.
    pub cpu_worker_pixels: Gauge,
}

impl MemoryReport {
    /// What the GPU holds: layers, targets and meshes.
    pub fn gpu_total(&self) -> u64 {
        self.layers.current + self.targets.current + self.meshes.current
    }
}

/// One figure's atomics.
#[derive(Default)]
struct Cell {
    current: AtomicU64,
    peak: AtomicU64,
}

impl Cell {
    fn set(&self, bytes: u64) {
        self.current.store(bytes, Ordering::SeqCst);
        self.peak.fetch_max(bytes, Ordering::SeqCst);
    }

    fn add(&self, bytes: u64) {
        let now = self.current.fetch_add(bytes, Ordering::SeqCst) + bytes;
        self.peak.fetch_max(now, Ordering::SeqCst);
    }

    fn sub(&self, bytes: u64) {
        self.current.fetch_sub(bytes, Ordering::SeqCst);
    }

    fn load(&self) -> u64 {
        self.current.load(Ordering::SeqCst)
    }

    fn gauge(&self) -> Gauge {
        Gauge {
            current: self.current.load(Ordering::SeqCst),
            peak: self.peak.load(Ordering::SeqCst),
        }
    }

    fn reset_peak(&self) {
        self.peak
            .store(self.current.load(Ordering::SeqCst), Ordering::SeqCst);
    }
}

/// The stage's memory figures, shared by the frame thread, the build
/// workers and readers.
#[derive(Default)]
pub(crate) struct Memory {
    layers: Cell,
    resident_layers: Cell,
    targets: Cell,
    meshes: Cell,
    cpu_pixels: Cell,
    cpu_robot_pixels: Cell,
    cpu_stage_pixels: Cell,
    cpu_worker_pixels: Cell,
}

impl Memory {
    /// Records what the renderer holds now, and the pixels the stage's
    /// robots and face sets hold.
    pub fn sample(&self, gpu: GpuMemory, robot_pixels: u64, stage_pixels: u64) {
        self.sample_gpu(gpu);
        self.cpu_robot_pixels.set(robot_pixels);
        self.cpu_stage_pixels.set(stage_pixels);
        self.sum_cpu();
    }

    /// Records what the renderer holds now.
    pub fn sample_gpu(&self, gpu: GpuMemory) {
        self.layers.set(gpu.layers);
        self.resident_layers.set(gpu.resident_layers);
        self.targets.set(gpu.targets);
        self.meshes.set(gpu.meshes);
    }

    /// Counts `bytes` of pixels a worker has just handed to the frame
    /// thread.
    pub fn worker_sent(&self, bytes: u64) {
        if bytes > 0 {
            self.cpu_worker_pixels.add(bytes);
            self.sum_cpu();
        }
    }

    /// Stops counting `bytes` of worker pixels the frame thread has taken.
    pub fn worker_taken(&self, bytes: u64) {
        if bytes > 0 {
            self.cpu_worker_pixels.sub(bytes);
            self.sum_cpu();
        }
    }

    fn sum_cpu(&self) {
        self.cpu_pixels.set(
            self.cpu_robot_pixels.load()
                + self.cpu_stage_pixels.load()
                + self.cpu_worker_pixels.load(),
        );
    }

    pub fn report(&self) -> MemoryReport {
        let robot = self.cpu_robot_pixels.gauge();
        let stage = self.cpu_stage_pixels.gauge();
        let worker = self.cpu_worker_pixels.gauge();
        // The sum is taken here from the three figures now, as workers and
        // the frame thread change them apart.
        let cpu = robot.current + stage.current + worker.current;
        MemoryReport {
            layers: self.layers.gauge(),
            resident_layers: self.resident_layers.gauge(),
            targets: self.targets.gauge(),
            meshes: self.meshes.gauge(),
            cpu_pixels: Gauge {
                current: cpu,
                peak: self.cpu_pixels.gauge().peak.max(cpu),
            },
            cpu_robot_pixels: robot,
            cpu_stage_pixels: stage,
            cpu_worker_pixels: worker,
        }
    }

    /// Sets every peak to its figure now.
    pub fn reset_peaks(&self) {
        for cell in [
            &self.layers,
            &self.resident_layers,
            &self.targets,
            &self.meshes,
            &self.cpu_robot_pixels,
            &self.cpu_stage_pixels,
            &self.cpu_worker_pixels,
        ] {
            cell.reset_peak();
        }
        self.cpu_pixels.peak.store(
            self.cpu_robot_pixels.load()
                + self.cpu_stage_pixels.load()
                + self.cpu_worker_pixels.load(),
            Ordering::SeqCst,
        );
    }
}

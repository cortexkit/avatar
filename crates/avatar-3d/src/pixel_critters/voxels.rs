//! The voxel space a Pixel critter is built in, and the depth spans its
//! parts are placed as.
//!
//! Voxel (x, y, z) fills the cube from (x, y, z) to (x + 1, y + 1, z + 1)
//! in grid units: x and y are the cell's column and row in the neutral
//! fitted frame (y down, as the grid lists its rows), and z runs toward
//! the viewer, from −[`ZR`] to [`ZR`] − 1.

/// Cells across and down the grid.
pub(super) const N: i32 = 24;

/// Cells in the grid.
pub(super) const AREA: usize = (N * N) as usize;

/// Voxel z runs from −ZR to ZR − 1.
pub(super) const ZR: i32 = 40;

/// The lo of an empty span cell, and the most forward limit of a cell that
/// has none.
pub(super) const EMPTY: i32 = 32_767;

/// The four neighbours of a cell, as steps in x and y.
pub(super) const NB4: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// The eight neighbours of a cell, as steps in x and y.
pub(super) const NB8: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

/// The place of cell (x, y) in a row-by-row list.
pub(super) fn cell(x: i32, y: i32) -> usize {
    (y * N + x) as usize
}

/// The column and row of the cell at place `c` of a row-by-row list.
pub(super) fn xy(c: usize) -> (i32, i32) {
    (c as i32 % N, c as i32 / N)
}

/// Whether (x, y) lies on the grid.
pub(super) fn in_grid(x: i32, y: i32) -> bool {
    (0..N).contains(&x) && (0..N).contains(&y)
}

/// A part's depth: for each cell, the lowest and highest voxel z it fills
/// (none where lo > hi), how far along the part the cell lies from its
/// root (−1 where it has no root), and the most forward its front may come
/// ([`EMPTY`] where nothing holds it back).
#[derive(Clone, Debug)]
pub(super) struct Span {
    pub lo: Vec<i32>,
    pub hi: Vec<i32>,
    pub dist: Vec<f64>,
    pub cap: Vec<i32>,
}

impl Span {
    pub fn new() -> Self {
        Self {
            lo: vec![EMPTY; AREA],
            hi: vec![-EMPTY; AREA],
            dist: vec![-1.0; AREA],
            cap: vec![EMPTY; AREA],
        }
    }

    pub fn has(&self, c: usize) -> bool {
        self.lo[c] <= self.hi[c]
    }

    pub fn set(&mut self, c: usize, lo: i32, hi: i32) {
        self.lo[c] = lo;
        self.hi[c] = hi;
    }

    /// The cells the span fills, in grid order.
    pub fn cells(&self) -> Vec<usize> {
        (0..AREA).filter(|&c| self.has(c)).collect()
    }

    /// Holds cell `c` at most at `z`, and cuts it back there now when
    /// `now`.
    pub fn limit(&mut self, c: usize, z: i32, now: bool) {
        self.cap[c] = self.cap[c].min(z);
        if now {
            self.hi[c] = z;
            if self.lo[c] > self.hi[c] {
                self.lo[c] = self.hi[c];
            }
        }
    }
}

/// Which part fills each voxel of the space, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Occupancy {
    owner: Vec<u16>,
}

/// Voxels in the space.
const VOLUME: usize = (N * N * 2 * ZR) as usize;

impl Occupancy {
    pub fn new() -> Self {
        Self {
            owner: vec![0; VOLUME],
        }
    }

    /// The place of voxel `v` in the space, or `None` outside it.
    pub fn index(v: [i32; 3]) -> Option<usize> {
        let [x, y, z] = v;
        (in_grid(x, y) && (-ZR..ZR).contains(&z)).then(|| (((z + ZR) * N + y) * N + x) as usize)
    }

    /// The voxel at place `i` of the space.
    pub fn voxel(i: usize) -> [i32; 3] {
        let i = i as i32;
        [i % N, (i / N) % N, i / (N * N) - ZR]
    }

    /// The part filling voxel `v`, if any.
    pub fn get(&self, v: [i32; 3]) -> Option<usize> {
        let i = Self::index(v)?;
        let k = self.owner[i];
        (k > 0).then(|| usize::from(k) - 1)
    }

    /// Fills voxel `v`, which must lie in the space, with `part`.
    pub fn set(&mut self, v: [i32; 3], part: Option<usize>) {
        let i = Self::index(v).expect("a voxel inside the space");
        self.owner[i] = part.map_or(0, |p| u16::try_from(p + 1).expect("few parts"));
    }

    /// Every filled voxel with its part, in the order of the space (z, then
    /// y, then x).
    pub fn filled(&self) -> impl Iterator<Item = ([i32; 3], usize)> + '_ {
        self.owner
            .iter()
            .enumerate()
            .filter(|(_, k)| **k > 0)
            .map(|(i, k)| (Self::voxel(i), usize::from(*k) - 1))
    }

    /// The highest filled z of column (x, y), if any.
    pub fn front(&self, x: i32, y: i32) -> Option<i32> {
        (-ZR..ZR).rev().find(|&z| self.get([x, y, z]).is_some())
    }
}

/// The voxel one step from `v` along `d`.
pub(super) fn step(v: [i32; 3], d: [i32; 3]) -> [i32; 3] {
    [v[0] + d[0], v[1] + d[1], v[2] + d[2]]
}

/// The six face steps.
pub(super) const NB6: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

/// The 26 steps to the voxels sharing a face, an edge or a corner.
pub(super) fn nb26() -> Vec<[i32; 3]> {
    let mut out = Vec::with_capacity(26);
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                if (dx, dy, dz) != (0, 0, 0) {
                    out.push([dx, dy, dz]);
                }
            }
        }
    }
    out
}

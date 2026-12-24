//! Quart-resolution biome storage and section-atomic noise-biome filling.
use crate::heightmap::{Heightmap, HeightmapError, HeightmapType};
use horizon_core::{
    biome::BiomeZoom,
    position::{BlockPos, ChunkPos},
};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

const FIDDLE_A: i64 = 6364136223846793005;
const FIDDLE_B: i64 = 1442695040888963407;


#[derive(Clone, Debug)]
pub struct BiomeChunk<T> {
    position: ChunkPos,
    min_y: i32,
    height: i32,
    sections: Vec<[T; 64]>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum BiomeFillError<E> {
    InvalidBounds,
    Resolve(E),
}
impl<E: std::fmt::Display> std::fmt::Display for BiomeFillError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidBounds => f.write_str("biome generation bounds are outside the chunk"),
            Self::Resolve(error) => error.fmt(f),
        }
    }
}
impl<E: std::error::Error + 'static> std::error::Error for BiomeFillError<E> {}
impl<T: Clone> BiomeChunk<T> {
    /// The heap bytes of its quart cells.
    pub fn heap_bytes(&self) -> usize {
        self.sections.capacity() * std::mem::size_of::<[T; 64]>()
    }
    /// A chunk's biome values use the same supported vertical bounds as terrain.
    /// Each section stores a dense 4×4×4 array; palette/network codecs are separate.
    pub fn new(
        position: ChunkPos,
        min_y: i32,
        height: i32,
        default: T,
    ) -> Result<Self, HeightmapError> {
        Heightmap::new(HeightmapType::WorldSurfaceWg, min_y, height)?;
        Ok(Self {
            position,
            min_y,
            height,
            sections: (0..height / 16)
                .map(|_| std::array::from_fn(|_| default.clone()))
                .collect(),
        })
    }
    pub fn section(&self, index: usize) -> Option<&[T; 64]> {
        self.sections.get(index)
    }
    /// Vanilla clamps quart Y to the chunk and wraps X/Z to the local 4×4 grid.
    /// The caller is responsible for selecting the chunk containing X/Z.
    pub fn noise_biome(&self, quart: [i32; 3]) -> &T {
        let bottom = self.min_y >> 2;
        let y = quart[1].clamp(bottom, bottom + (self.height >> 2) - 1);
        let section = ((y - bottom) >> 2) as usize;
        &self.sections[section][index(quart[0], y, quart[2])]
    }
    /// The quart Ys `noise_biome` clamps to: the lowest and the highest.
    pub fn quart_range(&self) -> (i32, i32) {
        let bottom = self.min_y >> 2;
        (bottom, bottom + (self.height >> 2) - 1)
    }
    /// Fill the sections intersecting inclusive generation bounds. Sections are
    /// visited bottom to top; each resolver sees X/Y/Z loop order. A failed
    /// section retains its previous values while earlier sections stay committed.
    /// This does not decorate the resolver with blending or below-zero retrogen.
    pub fn fill<E>(
        &mut self,
        min_y: i32,
        max_y: i32,
        mut resolve: impl FnMut([i32; 3]) -> Result<T, E>,
    ) -> Result<(), BiomeFillError<E>> {
        self.fill_using_chunk(min_y, max_y, |quart, _| resolve(quart))
    }
    /// Decorate candidate sampling with the pinned below-zero biome policy.
    /// `upgrading` is captured once for this fill, as at native resolver creation.
    /// Keys describe holder identity; unkeyed/direct values must return `None`.
    pub fn fill_with_retrogen<E>(
        &mut self,
        min_y: i32,
        max_y: i32,
        upgrading: bool,
        resolve: impl FnMut([i32; 3]) -> Result<T, E>,
        biome_key: impl Fn(&T) -> Option<&str>,
    ) -> Result<(), BiomeFillError<E>> {
        let mut resolver = crate::retrogen::RetrogenBiomeResolver::new(upgrading, resolve);
        self.fill_using_chunk(min_y, max_y, |quart, chunk| {
            resolver.sample(quart, &biome_key, |old| Ok(chunk.noise_biome(old).clone()))
        })
    }
    fn fill_using_chunk<E>(
        &mut self,
        min_y: i32,
        max_y: i32,
        mut resolve: impl FnMut([i32; 3], &Self) -> Result<T, E>,
    ) -> Result<(), BiomeFillError<E>> {
        if min_y < self.min_y || max_y >= self.min_y + self.height || min_y > max_y {
            return Err(BiomeFillError::InvalidBounds);
        }
        let x = self.position.x.wrapping_shl(4) >> 2;
        let z = self.position.z.wrapping_shl(4) >> 2;
        for section_y in (min_y >> 4)..=(max_y >> 4) {
            let section = (section_y - (self.min_y >> 4)) as usize;
            let mut values = self.sections[section].clone();
            for dx in 0..4 {
                for dy in 0..4 {
                    for dz in 0..4 {
                        let quart = [
                            x.wrapping_add(dx),
                            section_y.wrapping_shl(2).wrapping_add(dy),
                            z.wrapping_add(dz),
                        ];
                        values[index(dx, dy, dz)] =
                            resolve(quart, self).map_err(BiomeFillError::Resolve)?;
                    }
                }
            }
            self.sections[section] = values;
        }
        Ok(())
    }
}
fn index(x: i32, y: i32, z: i32) -> usize {
    (((y & 3) << 4) | ((z & 3) << 2) | (x & 3)) as usize
}

pub struct BlockBiomeChunk<T> {
    position: ChunkPos,
    min_y: i32,
    height: i32,
    sections: Vec<BlockBiomeSection<T>>,
}

/// One baked section. Most sections hold a single biome and a few hold a
/// handful, so only a section with more than 256 distinct biomes keeps one
/// value per block.
#[derive(Clone, Debug)]
enum BlockBiomeSection<T> {
    Uniform(T),
    /// Distinct biomes and one index into them per block, 1, 2, 4 or 8 bits
    /// wide ([`pack_indices`]): the width is told by the length.
    Paletted(Vec<T>, Box<[u8]>),
    Dense(Box<[T; 4096]>),
}

impl<T: Clone + PartialEq> BlockBiomeSection<T> {
    /// Compact a section as baked: one value per block.
    fn from_dense(values: Box<[T; 4096]>) -> Self {
        let mut palette: Vec<T> = Vec::new();
        let mut indices = [0u8; 4096];
        for (slot, value) in indices.iter_mut().zip(values.iter()) {
            let id = match palette.iter().position(|known| known == value) {
                Some(id) => id,
                None if palette.len() < 256 => {
                    palette.push(value.clone());
                    palette.len() - 1
                }
                None => return Self::Dense(values),
            };
            *slot = id as u8;
        }
        Self::from_indices(palette, &indices)
    }
    /// A section from its distinct biomes, each held by some block, and the
    /// index of each block's biome.
    fn from_indices(mut palette: Vec<T>, indices: &[u8; 4096]) -> Self {
        if palette.len() == 1 {
            return Self::Uniform(palette.swap_remove(0));
        }
        palette.shrink_to_fit();
        let indices = match palette.len() {
            2 => pack_indices::<1>(indices),
            3..=4 => pack_indices::<2>(indices),
            5..=16 => pack_indices::<4>(indices),
            _ => Box::from(indices.as_slice()),
        };
        Self::Paletted(palette, indices)
    }
    fn get(&self, index: usize) -> &T {
        match self {
            Self::Uniform(value) => value,
            Self::Paletted(palette, indices) => {
                // 512, 1024, 2048 or 4096 bytes: 1, 2, 4 or 8 bits a block.
                let width = indices.len().trailing_zeros() - 9;
                let byte = indices[index >> (3 - width)];
                let shift = (index & (7 >> width)) << width;
                let mask = u8::MAX >> (8 - (1 << width));
                &palette[usize::from(byte >> shift & mask)]
            }
            Self::Dense(values) => &values[index],
        }
    }
    fn heap_bytes(&self) -> usize {
        match self {
            Self::Uniform(_) => 0,
            Self::Paletted(palette, indices) => {
                palette.capacity() * std::mem::size_of::<T>() + indices.len()
            }
            Self::Dense(_) => std::mem::size_of::<[T; 4096]>(),
        }
    }
}
/// `indices` at `BITS` bits each, the first in the lowest bits of a byte.
fn pack_indices<const BITS: usize>(indices: &[u8; 4096]) -> Box<[u8]> {
    indices
        .chunks_exact(8 / BITS)
        .map(|run| {
            run.iter()
                .rev()
                .fold(0, |byte, &index| byte << BITS | index)
        })
        .collect()
}
#[derive(Debug, PartialEq, Eq)]
pub enum BiomeFillError<E> {
    InvalidBounds,
    Resolve(E),
}
impl<E: std::fmt::Display> std::fmt::Display for BiomeFillError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidBounds => f.write_str("biome generation bounds are outside the chunk"),
            Self::Resolve(error) => error.fmt(f),
        }
    }
}
impl<E: std::error::Error + 'static> std::error::Error for BiomeFillError<E> {}
impl<T: Clone> BiomeChunk<T> {
    /// Move this chunk `[dx, dz]` chunks (a chunk standing in for an alias of itself).
    pub(crate) fn shift_chunks(&mut self, [dx, dz]: [i32; 2]) {
        self.position = ChunkPos::new(self.position.x + dx, self.position.z + dz);
    }
    /// The heap bytes of its quart cells.
    pub fn heap_bytes(&self) -> usize {
        self.values.capacity() * std::mem::size_of::<[T; 64]>() + self.slots.capacity()
    }
    /// A chunk's biome values use the same supported vertical bounds as terrain.
    /// Each section stores a dense 4×4×4 array; palette/network codecs are separate.
    pub fn new(
        position: ChunkPos,
        min_y: i32,
        height: i32,
        default: T,
    ) -> Result<Self, HeightmapError> {
        Heightmap::new(HeightmapType::WorldSurfaceWg, min_y, height)?;
        let quart_bottom = min_y >> 2;
        let section: [T; 64] = std::array::from_fn(|_| default.clone());
        Ok(Self {
            position,
            min_y,
            height,
            quart_bottom,
            quart_top: quart_bottom + (height >> 2) - 1,
            values: vec![section],
            slots: vec![0; (height / 16) as usize],
        })
    }
    /// The chunk coordinates of this biome chunk.
    #[inline]
    pub fn position(&self) -> ChunkPos {
        self.position
    }
    /// The lowest block Y stored by this biome chunk.
    #[inline]
    pub(crate) fn min_y(&self) -> i32 {
        self.min_y
    }
    /// The vertical block span stored by this biome chunk.
    #[inline]
    pub(crate) fn height(&self) -> i32 {
        self.height
    }
    pub fn section(&self, index: usize) -> Option<&[T; 64]> {
        Some(&self.values[usize::from(*self.slots.get(index)?)])
    }
    pub fn set_section(&mut self, index: usize, values: [T; 64]) -> bool
    where
        T: PartialEq,
    {
        if index >= self.slots.len() {
            return false;
        }
        self.store(index, values);
        true
    }
    /// Points section `index` at `values`, shared with any equal section.
    /// `values` keeps only what some section points at.
    fn store(&mut self, index: usize, values: [T; 64])
    where
        T: PartialEq,
    {
        let old = self.slots[index];
        let shared = self.slots.iter().filter(|&&slot| slot == old).count() > 1;
        if let Some(slot) = self.values.iter().position(|held| *held == values) {
            self.slots[index] = slot as u8;
            if !shared && slot != usize::from(old) {
                // Nothing points at `old` now: the last entry takes its place.
                self.values.swap_remove(usize::from(old));
                let moved = self.values.len() as u8;
                for slot in &mut self.slots {
                    if *slot == moved {
                        *slot = old;
                    }
                }
            }
        } else if shared {
            self.slots[index] = self.values.len() as u8;
            self.values.reserve_exact(1);
            self.values.push(values);
        } else {
            self.values[usize::from(old)] = values;
        }
    }
    /// Vanilla clamps quart Y to the chunk and wraps X/Z to the local 4×4 grid.
    /// The caller is responsible for selecting the chunk containing X/Z.
    #[inline]
    pub fn noise_biome(&self, quart: [i32; 3]) -> &T {
        let y = quart[1]
            .wrapping_sub(self.quart_bottom)
            .clamp(0, self.quart_top - self.quart_bottom);
        let slot = usize::from(self.slots[(y >> 2) as usize]);
        &self.values[slot][index(quart[0], y, quart[2])]
    }
    /// The quart Ys `noise_biome` clamps to: the lowest and the highest.
    pub fn quart_range(&self) -> (i32, i32) {
        (self.quart_bottom, self.quart_top)
    }
    /// Fill noise biomes within the generation accessor. Sections are
    /// visited bottom to top; each resolver sees X/Y/Z loop order. A failed
    /// section retains its previous values while earlier sections stay committed.
    /// This does not decorate the resolver with blending or below-zero retrogen.
    pub fn fill<E>(
        &mut self,
        min_y: i32,
        max_y: i32,
        mut resolve: impl FnMut([i32; 3]) -> Result<T, E>,
    ) -> Result<(), BiomeFillError<E>>
    where
        T: PartialEq,
    {
        self.fill_using_chunk(min_y, max_y, |quart, _| resolve(quart))
    }
    /// Decorate candidate sampling with the pinned below-zero biome policy.
    /// `upgrading` is captured once for this fill, as at native resolver creation.
    /// Keys describe holder identity; unkeyed/direct values must return `None`.
    pub fn fill_with_retrogen<E>(
        &mut self,
        min_y: i32,
        max_y: i32,
        upgrading: bool,
        resolve: impl FnMut([i32; 3]) -> Result<T, E>,
        biome_key: impl Fn(&T) -> Option<&str>,
    ) -> Result<(), BiomeFillError<E>>
    where
        T: PartialEq,
    {
        let mut resolver = crate::retrogen::RetrogenBiomeResolver::new(upgrading, resolve);
        self.fill_using_chunk(min_y, max_y, |quart, chunk| {
            resolver.sample(quart, &biome_key, |old| Ok(chunk.noise_biome(old).clone()))
        })
    }
    fn fill_using_chunk<E>(
        &mut self,
        min_y: i32,
        max_y: i32,
        mut resolve: impl FnMut([i32; 3], &Self) -> Result<T, E>,
    ) -> Result<(), BiomeFillError<E>>
    where
        T: PartialEq,
    {
        if min_y < self.min_y || max_y >= self.min_y + self.height || min_y > max_y {
            return Err(BiomeFillError::InvalidBounds);
        }
        // NoiseBiomeChunk.fillSections uses the accessor's section count as
        // the exclusive index, even when its first section is above ours.
        let start = ((min_y >> 4) - (self.min_y >> 4)) as usize;
        let count = ((max_y >> 4) - (min_y >> 4) + 1) as usize;
        for section in start..count {
            let section_y = (self.min_y >> 4) + section as i32;
            let mut values = self.values[usize::from(self.slots[section])].clone();
            fill_section_at(
                self.position.x.wrapping_shl(2),
                self.position.z.wrapping_shl(2),
                section_y,
                &mut values,
                |quart| resolve(quart, self),
            )
            .map_err(BiomeFillError::Resolve)?;
            self.store(section, values);
        }
        // A section added and merged away again leaves room behind.
        self.values.shrink_to_fit();
        Ok(())
    }
}

impl<T: Clone + PartialEq> BlockBiomeChunk<T> {
    pub fn heap_bytes(&self) -> usize {
        self.sections.capacity() * std::mem::size_of::<BlockBiomeSection<T>>()
            + self
                .sections
                .iter()
                .map(BlockBiomeSection::heap_bytes)
                .sum::<usize>()
    }
    pub fn new(
        position: ChunkPos,
        min_y: i32,
        height: i32,
        default: T,
    ) -> Result<Self, HeightmapError> {
        Heightmap::new(HeightmapType::WorldSurfaceWg, min_y, height)?;
        let section_count = (height / 16) as usize;
        Ok(Self {
            position,
            min_y,
            height,
            sections: (0..section_count)
                .map(|_| BlockBiomeSection::Uniform(default.clone()))
                .collect(),
        })
    }
    pub fn position(&self) -> ChunkPos {
        self.position
    }
    /// The biome of every block of section `index`, in x, then z, then y order of the
    /// section's 16×16×16 array (`y << 8 | z << 4 | x`).
    pub fn section(&self, index: usize) -> Option<impl Iterator<Item = &T>> {
        let section = self.sections.get(index)?;
        Some((0..4096).map(move |i| section.get(i)))
    }
    /// Returns the single biome of `index` when every block in that section shares it.
    pub fn uniform_section(&self, index: usize) -> Option<&T> {
        match self.sections.get(index)? {
            BlockBiomeSection::Uniform(value) => Some(value),
            _ => None,
        }
    }
    /// The distinct biomes of section `index` and the index of each block's biome, in
    /// [`Self::section`]'s order and 1, 2, 4 or 8 bits wide, the first in the lowest bits of a
    /// byte. None for a section of one biome or of more than 256.
    pub fn packed_section(&self, index: usize) -> Option<(&[T], &[u8])> {
        match self.sections.get(index)? {
            BlockBiomeSection::Paletted(palette, indices) => Some((palette, indices)),
            _ => None,
        }
    }
    pub fn biome(&self, block: [i32; 3]) -> &T {
        let y = block[1].clamp(self.min_y, self.min_y + self.height - 1);
        let section = ((y - self.min_y) >> 4) as usize;
        self.sections[section].get(index_block(block[0], y, block[2]))
    }
    /// Rebuilds the whole section: not for per-block loops.
    pub fn set(&mut self, block: [i32; 3], value: T) {
        let y = block[1].clamp(self.min_y, self.min_y + self.height - 1);
        let section = ((y - self.min_y) >> 4) as usize;
        let index = index_block(block[0], y, block[2]);
        let slot = &mut self.sections[section];
        let mut values: Box<[T; 4096]> = Box::new(std::array::from_fn(|i| slot.get(i).clone()));
        values[index] = value;
        *slot = BlockBiomeSection::from_dense(values);
    }
}

/// The ids of the corners nearest to the four quarter steps along x of one
/// cell row, from each corner's squared offsets; the first of equally near
/// corners. The steps are compared side by side and without a branch: which
/// corner is nearest is as good as random.
#[inline(always)]
fn nearest_corners(xs: &[[f64; 4]; 8], y: &[f64; 8], z: &[f64; 8], ids: &[u64; 8]) -> [u64; 4] {
    let mut best = [f64::INFINITY; 4];
    let mut nearest = [ids[0]; 4];
    for corner in 0..8 {
        let zy = z[corner] + y[corner];
        for step in 0..4 {
            let distance = zy + xs[corner][step];
            let nearer = best[step] > distance;
            best[step] = if nearer { distance } else { best[step] };
            nearest[step] = if nearer { ids[corner] } else { nearest[step] };
        }
    }
    nearest
}

/// Bake the 26.4 `CachedChunkBiomeResolver` result for one chunk. The source
/// closure receives absolute quart coordinates, including the one-cell margin
/// around the target chunk.
pub fn bake_block_biomes<T: Clone + PartialEq>(
    position: ChunkPos,
    min_y: i32,
    height: i32,
    seed: i64,
    mut noise_biome: impl FnMut([i32; 3]) -> T,
) -> Result<BlockBiomeChunk<T>, HeightmapError> {
    Heightmap::new(HeightmapType::WorldSurfaceWg, min_y, height)?;
    let min_quart = [
        position.x.wrapping_mul(4).wrapping_sub(1),
        (min_y >> 2).wrapping_sub(1),
        position.z.wrapping_mul(4).wrapping_sub(1),
    ];
    let y_size = (height / 4 + 2) as usize;
    let total_cells = 6 * 6 * y_size;
    let mut noise = Vec::with_capacity(total_cells);
    for x in 0..6 {
        for z in 0..6 {
            for y in 0..y_size {
                let quart = [
                    min_quart[0].wrapping_add(x),
                    min_quart[1].wrapping_add(y as i32),
                    min_quart[2].wrapping_add(z),
                ];
                noise.push(noise_biome(quart));
            }
        }
    }
    let idx = |x: usize, y: usize, z: usize| -> usize { (x * 6 + z) * y_size + y };
    // A section reads six layers of corners and shares two with the next, so a
    // ring of six layers, each corner tagged with its y, mixes each one once.
    let mut fiddles = [(usize::MAX, [0.0f64; 3]); 6 * 6 * 6];
    let mut fiddle_at = |x: usize, y: usize, z: usize| -> [f64; 3] {
        let slot = (x * 6 + z) * 6 + y % 6;
        let (cached_y, cached) = fiddles[slot];
        if cached_y == y {
            return cached;
        }
        let quart = [
            min_quart[0].wrapping_add(x as i32),
            min_quart[1].wrapping_add(y as i32),
            min_quart[2].wrapping_add(z as i32),
        ];
        let mut mixed = prepare_fiddle_seed(seed, quart);
        let xf = fiddle_value(mixed);
        mixed = next_fiddle_seed(seed, mixed);
        let yf = fiddle_value(mixed);
        mixed = next_fiddle_seed(seed, mixed);
        let zf = fiddle_value(mixed);
        let computed = [xf, yf, zf];
        fiddles[slot] = (y, computed);
        computed
    };

    const CELL_SPAN: [(usize, usize); 5] = [(0, 2), (2, 6), (6, 10), (10, 14), (14, 16)];
    let section_count = (height / 16) as usize;
    let mut sections = Vec::with_capacity(section_count);

    for sec_idx in 0..section_count {
        let qy_base = sec_idx * 4;
        let first = &noise[idx(0, qy_base, 0)];
        let section_uniform = (0..6).all(|qx| {
            (0..6).all(|qz| (qy_base..qy_base + 6).all(|qy| &noise[idx(qx, qy, qz)] == first))
        });
        if section_uniform {
            sections.push(BlockBiomeSection::Uniform(first.clone()));
            continue;
        }

        // The section's 6x6x6 corners as indices into their distinct biomes.
        let mut palette: Vec<T> = Vec::new();
        let mut corner_ids = [0u8; 6 * 6 * 6];
        for (column, ids) in corner_ids.as_chunks_mut::<6>().0.iter_mut().enumerate() {
            let start = column * y_size + qy_base;
            for (id, value) in ids.iter_mut().zip(&noise[start..start + 6]) {
                let known = palette.iter().position(|known| known == value);
                *id = known.unwrap_or_else(|| {
                    palette.push(value.clone());
                    palette.len() - 1
                }) as u8;
            }
        }
        let corner_id = |x: usize, y: usize, z: usize| corner_ids[(x * 6 + z) * 6 + y];

        let mut blocks = [0u8; 4096];
        // Which corner biomes some block got: a corner can lose every block.
        let mut held = [false; 256];
        for (cy_cell, &(ly0, ly1)) in CELL_SPAN.iter().enumerate() {
            let cy = qy_base + cy_cell;
            for (cz_cell, &(lz0, lz1)) in CELL_SPAN.iter().enumerate() {
                // Every row of these cells as if none were mixed.
                let row_ids: [u8; 16] =
                    std::array::from_fn(|lx| corner_id((lx + 2) / 4, cy_cell, cz_cell));
                for ly in ly0..ly1 {
                    for lz in lz0..lz1 {
                        let row = (ly << 8) | (lz << 4);
                        blocks[row..row + 16].copy_from_slice(&row_ids);
                    }
                }
                for (cx_cell, &(lx0, lx1)) in CELL_SPAN.iter().enumerate() {
                    let corners: [u8; 8] = std::array::from_fn(|corner| {
                        let ox = (corner >> 2) & 1;
                        let oy = (corner >> 1) & 1;
                        let oz = corner & 1;
                        corner_id(cx_cell + ox, cy_cell + oy, cz_cell + oz)
                    });
                    if corners == [corners[0]; 8] {
                        held[usize::from(corners[0])] = true;
                        continue;
                    }
                    let corner_fiddles: [[f64; 3]; 8] = std::array::from_fn(|corner| {
                        let ox = (corner >> 2) & 1;
                        let oy = (corner >> 1) & 1;
                        let oz = corner & 1;
                        fiddle_at(cx_cell + ox, cy + oy, cz_cell + oz)
                    });
                    // A block's offset in a cell is a quarter step on each axis, so
                    // each corner's squared term takes four values per axis.
                    let squares = |axis: usize| -> [[f64; 8]; 4] {
                        std::array::from_fn(|step| {
                            let f = step as f64 / 4.0;
                            std::array::from_fn(|corner| {
                                let offset = ((corner >> (2 - axis)) & 1) as u8;
                                let d = (f - f64::from(offset)) + corner_fiddles[corner][axis];
                                d * d
                            })
                        })
                    };
                    let (xs, ys, zs) = (squares(0), squares(1), squares(2));
                    let xs: [[f64; 4]; 8] =
                        std::array::from_fn(|corner| std::array::from_fn(|step| xs[step][corner]));
                    let ids = corners.map(u64::from);
                    let step = |local: usize| (local + 2) & 3;
                    for ly in ly0..ly1 {
                        for lz in lz0..lz1 {
                            let (y, z) = (&ys[step(ly)], &zs[step(lz)]);
                            let nearest = nearest_corners(&xs, y, z, &ids);
                            let row = (ly << 8) | (lz << 4);
                            for lx in lx0..lx1 {
                                let id = nearest[step(lx)] as u8;
                                blocks[row | lx] = id;
                                held[usize::from(id)] = true;
                            }
                        }
                    }
                }
            }
        }
        if held[..palette.len()].contains(&false) {
            // Drop the biomes no block got and close the gaps they leave.
            let mut moved = [0u8; 256];
            let mut kept = Vec::with_capacity(palette.len());
            for (id, value) in palette.into_iter().enumerate() {
                if held[id] {
                    moved[id] = kept.len() as u8;
                    kept.push(value);
                }
            }
            palette = kept;
            for block in &mut blocks {
                *block = moved[usize::from(*block)];
            }
        }
        sections.push(BlockBiomeSection::from_indices(palette, &blocks));
    }

    Ok(BlockBiomeChunk {
        position,
        min_y,
        height,
        sections,
    })
}

fn prepare_fiddle_seed(seed: i64, [x, y, z]: [i32; 3]) -> i64 {
    // BiomeManager.prepareFiddleSeed mixes the three coordinates twice.
    [x, y, z, x, y, z]
        .into_iter()
        .fold(seed, |mixed, coordinate| {
            next_fiddle_seed(i64::from(coordinate), mixed)
        })
}

fn next_fiddle_seed(seed: i64, mixed: i64) -> i64 {
    mixed
        .wrapping_mul(mixed.wrapping_mul(FIDDLE_A).wrapping_add(FIDDLE_B))
        .wrapping_add(seed)
}

fn fiddle_value(seed: i64) -> f64 {
    (((seed >> 24) & 1023) as f64 / 1024.0 - 0.5) * 0.9
}

fn index_block(x: i32, y: i32, z: i32) -> usize {
    (((y & 15) << 8) | ((z & 15) << 4) | (x & 15)) as usize
}

/// `LevelChunkSection.fillBiomesFromNoise`: resolve a section in x, y, z order.
pub fn fill_section<T, E>(
    position: ChunkPos,
    section_y: i32,
    values: &mut [T; 64],
    resolve: impl FnMut([i32; 3]) -> Result<T, E>,
) -> Result<(), E> {
    let x = position.x.wrapping_shl(4) >> 2;
    let z = position.z.wrapping_shl(4) >> 2;
    fill_section_at(x, z, section_y, values, resolve)
}
/// [`fill_section`] from the section's first quart X and Z.
fn fill_section_at<T, E>(
    x: i32,
    z: i32,
    section_y: i32,
    values: &mut [T; 64],
    mut resolve: impl FnMut([i32; 3]) -> Result<T, E>,
) -> Result<(), E> {
    for dx in 0..4 {
        for dy in 0..4 {
            for dz in 0..4 {
                let quart = [
                    x.wrapping_add(dx),
                    section_y.wrapping_shl(2).wrapping_add(dy),
                    z.wrapping_add(dz),
                ];
                values[index(dx, dy, dz)] = resolve(quart)?;
            }
        }
    }
    Ok(())
}
fn index(x: i32, y: i32, z: i32) -> usize {
    (((y & 3) << 4) | ((z & 3) << 2) | (x & 3)) as usize
}

/// Resident biome sections shared by decoration selection and block biome zoom.
/// The seed is already obfuscated, as for `BiomeZoom` and the client protocol.

/// Resident biome sections shared by decoration selection and block biome zoom.
/// The seed is already obfuscated, as for `BiomeZoom` and the client protocol.
pub struct BiomeRegion<T> {
    chunks: BTreeMap<(i32, i32), BiomeChunk<T>>,
    zoom: BiomeZoom,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BiomeRegionError {
    InvalidChunks,
    MissingChunk(ChunkPos),
}
impl std::fmt::Display for BiomeRegionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for BiomeRegionError {}
impl<T: Clone> BiomeRegion<T> {
    pub fn new(chunks: Vec<BiomeChunk<T>>, obfuscated_seed: i64) -> Result<Self, BiomeRegionError> {
        if chunks.is_empty() || chunks.len() > 4096 {
            return Err(BiomeRegionError::InvalidChunks);
        }
        let min = chunks[0].min_y;
        let height = chunks[0].height;
        let mut stored = BTreeMap::new();
        for chunk in chunks {
            if chunk.min_y != min || chunk.height != height {
                return Err(BiomeRegionError::InvalidChunks);
            }
            if stored
                .insert((chunk.position.x, chunk.position.z), chunk)
                .is_some()
            {
                return Err(BiomeRegionError::InvalidChunks);
            }
        }
        Ok(Self {
            chunks: stored,
            zoom: BiomeZoom::new(obfuscated_seed),
        })
    }
    pub fn chunk(&self, p: ChunkPos) -> Result<&BiomeChunk<T>, BiomeRegionError> {
        self.chunks
            .get(&(p.x, p.z))
            .ok_or(BiomeRegionError::MissingChunk(p))
    }
    pub fn chunk_mut(&mut self, p: ChunkPos) -> Result<&mut BiomeChunk<T>, BiomeRegionError> {
        self.chunks
            .get_mut(&(p.x, p.z))
            .ok_or(BiomeRegionError::MissingChunk(p))
    }
    pub fn noise_biome(&self, quart: [i32; 3]) -> Result<&T, BiomeRegionError> {
        Ok(self
            .chunk(ChunkPos::new(quart[0] >> 2, quart[2] >> 2))?
            .noise_biome(quart))
    }
    pub fn biome(&self, block: BlockPos) -> Result<&T, BiomeRegionError> {
        self.noise_biome(self.zoom.quart_at_block(block))
    }
    pub fn quart_at_block(&self, block: BlockPos) -> [i32; 3] {
        self.zoom.quart_at_block(block)
    }
    pub fn zoom(&self) -> BiomeZoom {
        self.zoom
    }
    /// Distinct values currently stored anywhere in the chunk. The result is
    /// sorted by biome identity; callers must not use this order as registry order.
    pub fn present_in_chunk(&self, p: ChunkPos) -> Result<Vec<T>, BiomeRegionError>
    where
        T: Ord,
    {
        Ok(self
            .chunk(p)?
            .sections
            .iter()
            .flatten()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect())
    }
}


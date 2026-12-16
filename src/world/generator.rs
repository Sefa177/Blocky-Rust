use noise::{NoiseFn, Perlin};

use super::block::BlockType;
use super::chunk::{Chunk, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z};

pub const WATER_LEVEL: usize = 22;

/// Deterministic procedural terrain generator using multi-octave Perlin noise.
pub struct TerrainGenerator {
    continent: Perlin,
    detail: Perlin,
    tree_noise: Perlin,
}

impl TerrainGenerator {
    pub fn new(seed: u32) -> Self {
        Self {
            continent: Perlin::new(seed),
            detail: Perlin::new(seed.wrapping_add(101)),
            tree_noise: Perlin::new(seed.wrapping_add(202)),
        }
    }

    /// Computes terrain surface height at world `(wx, wz)`.
    pub fn height_at(&self, wx: i32, wz: i32) -> usize {
        let x = wx as f64;
        let z = wz as f64;

        let base = self.continent.get([x * 0.012, z * 0.012]) * 14.0;
        let hills = self.detail.get([x * 0.045, z * 0.045]) * 5.0;
        let fine = self.detail.get([x * 0.11, z * 0.11]) * 1.5;

        let raw = 26.0 + base + hills + fine;
        raw.clamp(4.0, (CHUNK_SIZE_Y - 10) as f64) as usize
    }

    /// Generates blocks for the given chunk.
    pub fn generate_chunk(&self, cx: i32, cz: i32) -> Chunk {
        let mut chunk = Chunk::new(cx, cz);
        let base_x = cx * CHUNK_SIZE_X as i32;
        let base_z = cz * CHUNK_SIZE_Z as i32;

        let mut heights = [[0usize; CHUNK_SIZE_Z]; CHUNK_SIZE_X];

        for (x, col) in heights.iter_mut().enumerate() {
            for (z, h_slot) in col.iter_mut().enumerate() {
                let wx = base_x + x as i32;
                let wz = base_z + z as i32;
                let h = self.height_at(wx, wz);
                *h_slot = h;

                chunk.set(x, 0, z, BlockType::Bedrock);

                for y in 1..=h {
                    let block = if y == h {
                        if h <= WATER_LEVEL + 1 {
                            BlockType::Sand
                        } else {
                            BlockType::Grass
                        }
                    } else if y >= h.saturating_sub(3) {
                        if h <= WATER_LEVEL + 1 {
                            BlockType::Sand
                        } else {
                            BlockType::Dirt
                        }
                    } else {
                        BlockType::Stone
                    };
                    chunk.set(x, y, z, block);
                }

                if h < WATER_LEVEL {
                    for y in (h + 1)..=WATER_LEVEL {
                        chunk.set(x, y, z, BlockType::Water);
                    }
                }
            }
        }

        // Place procedural oak trees away from chunk borders to avoid clipping
        for (x, col) in heights.iter().enumerate().take(CHUNK_SIZE_X - 2).skip(2) {
            for (z, &h) in col.iter().enumerate().take(CHUNK_SIZE_Z - 2).skip(2) {
                if h <= WATER_LEVEL + 2 || h + 7 >= CHUNK_SIZE_Y {
                    continue;
                }
                let wx = (base_x + x as i32) as f64;
                let wz = (base_z + z as i32) as f64;
                let n = self.tree_noise.get([wx * 0.85, wz * 0.85]);
                // Sparse deterministic tree placement
                if n > 0.62 && (wx as i32 + wz as i32).rem_euclid(5) == 0 {
                    place_tree(&mut chunk, x, h + 1, z);
                }
            }
        }

        chunk.dirty = true;
        chunk
    }
}

fn place_tree(chunk: &mut Chunk, x: usize, base_y: usize, z: usize) {
    let trunk_height = 4;
    for dy in 0..trunk_height {
        chunk.set(x, base_y + dy, z, BlockType::Wood);
    }

    let canopy_base = base_y + trunk_height - 1;
    for dy in 0..=2usize {
        let radius: isize = if dy == 2 { 1 } else { 2 };
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                if dy < 2 && dx.abs() == 2 && dz.abs() == 2 {
                    continue;
                }
                let lx = (x as isize + dx) as usize;
                let lz = (z as isize + dz) as usize;
                let ly = canopy_base + dy;
                if ly < CHUNK_SIZE_Y && chunk.get(lx, ly, lz) == BlockType::Air {
                    chunk.set(lx, ly, lz, BlockType::Leaves);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generator_is_deterministic() {
        let gen = TerrainGenerator::new(42);
        let h1 = gen.height_at(10, -25);
        let h2 = gen.height_at(10, -25);
        assert_eq!(h1, h2);
        assert!((4..CHUNK_SIZE_Y).contains(&h1));
    }

    #[test]
    fn generated_chunk_has_bedrock_at_y0() {
        let gen = TerrainGenerator::new(1337);
        let chunk = gen.generate_chunk(0, 0);
        for x in 0..CHUNK_SIZE_X {
            for z in 0..CHUNK_SIZE_Z {
                assert_eq!(chunk.get(x, 0, z), BlockType::Bedrock);
            }
        }
    }
}

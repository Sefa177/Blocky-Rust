pub mod block;
pub mod chunk;
pub mod generator;

use std::collections::HashMap;

use glam::{IVec3, Vec3};

use block::BlockType;
use chunk::{Chunk, ChunkMeshData, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z};
use generator::TerrainGenerator;

pub type ChunkCoord = (i32, i32);

/// Result of updating loaded chunks around the player.
pub struct ChunkDelta {
    pub loaded: Vec<ChunkCoord>,
    pub unloaded: Vec<ChunkCoord>,
}

/// Result of a DDA voxel raycast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaycastHit {
    pub block_pos: IVec3,
    pub place_pos: IVec3,
    pub normal: IVec3,
    pub block: BlockType,
}

/// Manages loaded chunks, world edits, and voxel queries.
pub struct World {
    pub chunks: HashMap<(i32, i32), Chunk>,
    pub generator: TerrainGenerator,
    pub render_distance: i32,
}

impl World {
    pub fn new(seed: u32, render_distance: i32) -> Self {
        Self {
            chunks: HashMap::new(),
            generator: TerrainGenerator::new(seed),
            render_distance,
        }
    }

    /// Converts world `(wx, wz)` to chunk coordinates `(cx, cz)` and local `(lx, lz)`.
    #[inline]
    pub fn world_to_chunk(wx: i32, wz: i32) -> ((i32, i32), (usize, usize)) {
        let cx = wx.div_euclid(CHUNK_SIZE_X as i32);
        let cz = wz.div_euclid(CHUNK_SIZE_Z as i32);
        let lx = wx.rem_euclid(CHUNK_SIZE_X as i32) as usize;
        let lz = wz.rem_euclid(CHUNK_SIZE_Z as i32) as usize;
        ((cx, cz), (lx, lz))
    }

    pub fn get_block(&self, wx: i32, wy: i32, wz: i32) -> BlockType {
        if wy < 0 || wy >= CHUNK_SIZE_Y as i32 {
            return BlockType::Air;
        }
        let ((cx, cz), (lx, lz)) = Self::world_to_chunk(wx, wz);
        self.chunks
            .get(&(cx, cz))
            .map_or(BlockType::Air, |c| c.get(lx, wy as usize, lz))
    }

    pub fn set_block(&mut self, wx: i32, wy: i32, wz: i32, block: BlockType) -> bool {
        if wy < 0 || wy >= CHUNK_SIZE_Y as i32 {
            return false;
        }
        let ((cx, cz), (lx, lz)) = Self::world_to_chunk(wx, wz);
        let Some(chunk) = self.chunks.get_mut(&(cx, cz)) else {
            return false;
        };
        chunk.set(lx, wy as usize, lz, block);

        // Mark adjacent chunks dirty if editing on a chunk boundary
        if lx == 0 {
            if let Some(n) = self.chunks.get_mut(&(cx - 1, cz)) {
                n.dirty = true;
            }
        } else if lx == CHUNK_SIZE_X - 1 {
            if let Some(n) = self.chunks.get_mut(&(cx + 1, cz)) {
                n.dirty = true;
            }
        }
        if lz == 0 {
            if let Some(n) = self.chunks.get_mut(&(cx, cz - 1)) {
                n.dirty = true;
            }
        } else if lz == CHUNK_SIZE_Z - 1 {
            if let Some(n) = self.chunks.get_mut(&(cx, cz + 1)) {
                n.dirty = true;
            }
        }
        true
    }

    /// Loads chunks within `render_distance` of `player_pos` and unloads distant ones.
    /// Returns keys of chunks that were newly loaded or unloaded.
    pub fn update_loaded_chunks(&mut self, player_pos: Vec3) -> ChunkDelta {
        let ((pcx, pcz), _) =
            Self::world_to_chunk(player_pos.x.floor() as i32, player_pos.z.floor() as i32);
        let r = self.render_distance;

        let mut loaded = Vec::new();
        for cx in (pcx - r)..=(pcx + r) {
            for cz in (pcz - r)..=(pcz + r) {
                if !self.chunks.contains_key(&(cx, cz)) {
                    let chunk = self.generator.generate_chunk(cx, cz);
                    self.chunks.insert((cx, cz), chunk);
                    loaded.push((cx, cz));
                }
            }
        }

        // Mark neighbors of newly loaded chunks dirty so boundary faces update cleanly
        for &(cx, cz) in &loaded {
            for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                if let Some(n) = self.chunks.get_mut(&(cx + dx, cz + dz)) {
                    n.dirty = true;
                }
            }
        }

        let unload_r = r + 2;
        let to_unload: Vec<(i32, i32)> = self
            .chunks
            .keys()
            .copied()
            .filter(|&(cx, cz)| (cx - pcx).abs() > unload_r || (cz - pcz).abs() > unload_r)
            .collect();

        for key in &to_unload {
            self.chunks.remove(key);
        }

        ChunkDelta {
            loaded,
            unloaded: to_unload,
        }
    }

    /// Builds mesh data for a dirty chunk and clears its dirty flag.
    pub fn build_chunk_mesh(&mut self, key: (i32, i32)) -> Option<ChunkMeshData> {
        let chunk = self.chunks.get(&key)?;
        let mesh = chunk.build_mesh(|wx, wy, wz| self.get_block(wx, wy, wz));
        if let Some(c) = self.chunks.get_mut(&key) {
            c.dirty = false;
        }
        Some(mesh)
    }

    /// Returns a safe spawn height above ground/water at `(wx, wz)`.
    pub fn spawn_height(&self, wx: i32, wz: i32) -> f32 {
        let h = self.generator.height_at(wx, wz).max(generator::WATER_LEVEL);
        (h + 3) as f32
    }

    /// Fast DDA voxel raycast from `origin` along `direction` up to `max_distance`.
    pub fn raycast(&self, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<RaycastHit> {
        let dir = direction.normalize_or_zero();
        if dir.length_squared() == 0.0 {
            return None;
        }

        let mut voxel = IVec3::new(
            origin.x.floor() as i32,
            origin.y.floor() as i32,
            origin.z.floor() as i32,
        );

        let step = IVec3::new(
            if dir.x >= 0.0 { 1 } else { -1 },
            if dir.y >= 0.0 { 1 } else { -1 },
            if dir.z >= 0.0 { 1 } else { -1 },
        );

        let t_delta = Vec3::new(
            if dir.x.abs() > 1e-6 {
                1.0 / dir.x.abs()
            } else {
                f32::MAX
            },
            if dir.y.abs() > 1e-6 {
                1.0 / dir.y.abs()
            } else {
                f32::MAX
            },
            if dir.z.abs() > 1e-6 {
                1.0 / dir.z.abs()
            } else {
                f32::MAX
            },
        );

        let next_boundary = Vec3::new(
            if step.x > 0 {
                (voxel.x + 1) as f32 - origin.x
            } else {
                origin.x - voxel.x as f32
            },
            if step.y > 0 {
                (voxel.y + 1) as f32 - origin.y
            } else {
                origin.y - voxel.y as f32
            },
            if step.z > 0 {
                (voxel.z + 1) as f32 - origin.z
            } else {
                origin.z - voxel.z as f32
            },
        );

        let mut t_max = Vec3::new(
            if t_delta.x == f32::MAX {
                f32::MAX
            } else {
                next_boundary.x * t_delta.x
            },
            if t_delta.y == f32::MAX {
                f32::MAX
            } else {
                next_boundary.y * t_delta.y
            },
            if t_delta.z == f32::MAX {
                f32::MAX
            } else {
                next_boundary.z * t_delta.z
            },
        );

        let mut normal = IVec3::ZERO;
        let mut dist = 0.0;

        while dist <= max_distance {
            let block = self.get_block(voxel.x, voxel.y, voxel.z);
            if block.is_solid() {
                return Some(RaycastHit {
                    block_pos: voxel,
                    place_pos: voxel + normal,
                    normal,
                    block,
                });
            }

            if t_max.x < t_max.y && t_max.x < t_max.z {
                dist = t_max.x;
                t_max.x += t_delta.x;
                voxel.x += step.x;
                normal = IVec3::new(-step.x, 0, 0);
            } else if t_max.y < t_max.z {
                dist = t_max.y;
                t_max.y += t_delta.y;
                voxel.y += step.y;
                normal = IVec3::new(0, -step.y, 0);
            } else {
                dist = t_max.z;
                t_max.z += t_delta.z;
                voxel.z += step.z;
                normal = IVec3::new(0, 0, -step.z);
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_world_coords_map_correctly() {
        assert_eq!(World::world_to_chunk(-1, -1), ((-1, -1), (15, 15)));
        assert_eq!(World::world_to_chunk(-16, 0), ((-1, 0), (0, 0)));
    }

    #[test]
    fn raycast_hits_placed_block() {
        let mut world = World::new(1, 1);
        world.chunks.insert((0, 0), Chunk::new(0, 0));
        world.set_block(5, 10, 5, BlockType::Stone);

        let hit = world
            .raycast(Vec3::new(2.5, 10.5, 5.5), Vec3::X, 8.0)
            .expect("should hit stone block");
        assert_eq!(hit.block_pos, IVec3::new(5, 10, 5));
        assert_eq!(hit.place_pos, IVec3::new(4, 10, 5));
        assert_eq!(hit.normal, IVec3::new(-1, 0, 0));
        assert_eq!(hit.block, BlockType::Stone);
    }
}

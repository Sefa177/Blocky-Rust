use bytemuck::{Pod, Zeroable};

use super::block::{BlockType, Face};

pub const CHUNK_SIZE_X: usize = 16;
pub const CHUNK_SIZE_Y: usize = 64;
pub const CHUNK_SIZE_Z: usize = 16;
pub const CHUNK_VOLUME: usize = CHUNK_SIZE_X * CHUNK_SIZE_Y * CHUNK_SIZE_Z;

/// Atlas grid dimension (4x4 = 16 tiles).
pub const ATLAS_GRID: f32 = 4.0;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct ChunkVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub light: f32,
}

impl ChunkVertex {
    pub const ATTRIBS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x2,
        2 => Float32,
    ];

    pub fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ChunkVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBS,
        }
    }
}

/// Result of meshing a single chunk, separated into opaque and translucent geometry.
#[derive(Default)]
pub struct ChunkMeshData {
    pub opaque_vertices: Vec<ChunkVertex>,
    pub opaque_indices: Vec<u32>,
    pub water_vertices: Vec<ChunkVertex>,
    pub water_indices: Vec<u32>,
}

/// 16 x 64 x 16 voxel chunk.
#[derive(Clone)]
pub struct Chunk {
    pub cx: i32,
    pub cz: i32,
    blocks: Vec<BlockType>,
    pub dirty: bool,
}

impl Chunk {
    pub fn new(cx: i32, cz: i32) -> Self {
        Self {
            cx,
            cz,
            blocks: vec![BlockType::Air; CHUNK_VOLUME],
            dirty: true,
        }
    }

    #[inline]
    pub const fn index(x: usize, y: usize, z: usize) -> usize {
        (y * CHUNK_SIZE_Z + z) * CHUNK_SIZE_X + x
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> BlockType {
        if x < CHUNK_SIZE_X && y < CHUNK_SIZE_Y && z < CHUNK_SIZE_Z {
            self.blocks[Self::index(x, y, z)]
        } else {
            BlockType::Air
        }
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, z: usize, block: BlockType) {
        if x < CHUNK_SIZE_X && y < CHUNK_SIZE_Y && z < CHUNK_SIZE_Z {
            self.blocks[Self::index(x, y, z)] = block;
            self.dirty = true;
        }
    }

    /// Builds a face-culled mesh with directional lighting and per-vertex ambient occlusion.
    /// `get_world_block` queries blocks across chunk boundaries at `(wx, wy, wz)`.
    pub fn build_mesh<F>(&self, get_world_block: F) -> ChunkMeshData
    where
        F: Fn(i32, i32, i32) -> BlockType,
    {
        let mut mesh = ChunkMeshData::default();
        let base_x = self.cx * CHUNK_SIZE_X as i32;
        let base_z = self.cz * CHUNK_SIZE_Z as i32;

        for y in 0..CHUNK_SIZE_Y {
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let block = self.get(x, y, z);
                    if block == BlockType::Air {
                        continue;
                    }

                    let wx = base_x + x as i32;
                    let wy = y as i32;
                    let wz = base_z + z as i32;

                    for face in Face::ALL {
                        let [nx, ny, nz] = face.normal();
                        let neighbor = get_world_block(wx + nx, wy + ny, wz + nz);

                        let should_emit = if block == BlockType::Water {
                            neighbor == BlockType::Air
                        } else if block.is_transparent() {
                            neighbor != block && neighbor.is_transparent()
                        } else {
                            neighbor.is_transparent()
                        };

                        if !should_emit {
                            continue;
                        }

                        let tile = block.texture_tile(face);
                        let (vertices, indices) = if block == BlockType::Water {
                            (&mut mesh.water_vertices, &mut mesh.water_indices)
                        } else {
                            (&mut mesh.opaque_vertices, &mut mesh.opaque_indices)
                        };

                        emit_face(
                            vertices,
                            indices,
                            wx as f32,
                            wy as f32,
                            wz as f32,
                            face,
                            tile,
                            &get_world_block,
                            wx,
                            wy,
                            wz,
                        );
                    }
                }
            }
        }

        mesh
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_face<F>(
    vertices: &mut Vec<ChunkVertex>,
    indices: &mut Vec<u32>,
    x: f32,
    y: f32,
    z: f32,
    face: Face,
    tile: u32,
    get_world_block: &F,
    wx: i32,
    wy: i32,
    wz: i32,
) where
    F: Fn(i32, i32, i32) -> BlockType,
{
    let col = (tile % 4) as f32;
    let row = (tile / 4) as f32;
    let pad = 0.001;
    let u0 = col / ATLAS_GRID + pad;
    let u1 = (col + 1.0) / ATLAS_GRID - pad;
    let v0 = row / ATLAS_GRID + pad;
    let v1 = (row + 1.0) / ATLAS_GRID - pad;

    // 4 corners in CCW order when viewed from outside the cube
    let positions: [[f32; 3]; 4] = match face {
        Face::Top => [
            [x, y + 1.0, z + 1.0],
            [x + 1.0, y + 1.0, z + 1.0],
            [x + 1.0, y + 1.0, z],
            [x, y + 1.0, z],
        ],
        Face::Bottom => [
            [x, y, z],
            [x + 1.0, y, z],
            [x + 1.0, y, z + 1.0],
            [x, y, z + 1.0],
        ],
        Face::North => [
            [x + 1.0, y, z],
            [x, y, z],
            [x, y + 1.0, z],
            [x + 1.0, y + 1.0, z],
        ],
        Face::South => [
            [x, y, z + 1.0],
            [x + 1.0, y, z + 1.0],
            [x + 1.0, y + 1.0, z + 1.0],
            [x, y + 1.0, z + 1.0],
        ],
        Face::East => [
            [x + 1.0, y, z + 1.0],
            [x + 1.0, y, z],
            [x + 1.0, y + 1.0, z],
            [x + 1.0, y + 1.0, z + 1.0],
        ],
        Face::West => [
            [x, y, z],
            [x, y, z + 1.0],
            [x, y + 1.0, z + 1.0],
            [x, y + 1.0, z],
        ],
    };

    let uvs = [[u0, v1], [u1, v1], [u1, v0], [u0, v0]];
    let shade = face.shade();

    let aos = compute_face_ao(face, wx, wy, wz, get_world_block);
    let base_index = vertices.len() as u32;

    for i in 0..4 {
        vertices.push(ChunkVertex {
            position: positions[i],
            uv: uvs[i],
            light: shade * aos[i],
        });
    }

    // Flip quad diagonal when needed to avoid AO anisotropy artifacts
    if aos[0] + aos[2] > aos[1] + aos[3] {
        indices.extend_from_slice(&[
            base_index,
            base_index + 1,
            base_index + 2,
            base_index,
            base_index + 2,
            base_index + 3,
        ]);
    } else {
        indices.extend_from_slice(&[
            base_index + 1,
            base_index + 2,
            base_index + 3,
            base_index + 1,
            base_index + 3,
            base_index,
        ]);
    }
}

fn is_occluding<F: Fn(i32, i32, i32) -> BlockType>(get: &F, x: i32, y: i32, z: i32) -> u8 {
    let b = get(x, y, z);
    u8::from(b.is_solid() && !b.is_transparent())
}

fn ao_factor(side1: u8, side2: u8, corner: u8) -> f32 {
    let occ = if side1 == 1 && side2 == 1 {
        3
    } else {
        side1 + side2 + corner
    };
    match occ {
        0 => 1.0,
        1 => 0.84,
        2 => 0.68,
        _ => 0.52,
    }
}

fn compute_face_ao<F: Fn(i32, i32, i32) -> BlockType>(
    face: Face,
    wx: i32,
    wy: i32,
    wz: i32,
    get: &F,
) -> [f32; 4] {
    let [nx, ny, nz] = face.normal();
    let (ox, oy, oz) = (wx + nx, wy + ny, wz + nz);

    let corners: [[i32; 3]; 4] = match face {
        Face::Top => [[-1, 0, 1], [1, 0, 1], [1, 0, -1], [-1, 0, -1]],
        Face::Bottom => [[-1, 0, -1], [1, 0, -1], [1, 0, 1], [-1, 0, 1]],
        Face::North => [[1, -1, 0], [-1, -1, 0], [-1, 1, 0], [1, 1, 0]],
        Face::South => [[-1, -1, 0], [1, -1, 0], [1, 1, 0], [-1, 1, 0]],
        Face::East => [[0, -1, 1], [0, -1, -1], [0, 1, -1], [0, 1, 1]],
        Face::West => [[0, -1, -1], [0, -1, 1], [0, 1, 1], [0, 1, -1]],
    };

    let mut out = [1.0f32; 4];
    for (i, [dx, dy, dz]) in corners.iter().enumerate() {
        let (s1, s2) = match face {
            Face::Top | Face::Bottom => (
                is_occluding(get, ox + dx, oy, oz),
                is_occluding(get, ox, oy, oz + dz),
            ),
            Face::North | Face::South => (
                is_occluding(get, ox + dx, oy, oz),
                is_occluding(get, ox, oy + dy, oz),
            ),
            Face::East | Face::West => (
                is_occluding(get, ox, oy + dy, oz),
                is_occluding(get, ox, oy, oz + dz),
            ),
        };
        let c = is_occluding(get, ox + dx, oy + dy, oz + dz);
        out[i] = ao_factor(s1, s2, c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_get_set_roundtrip() {
        let mut chunk = Chunk::new(0, 0);
        assert_eq!(chunk.get(3, 10, 5), BlockType::Air);
        chunk.set(3, 10, 5, BlockType::Stone);
        assert_eq!(chunk.get(3, 10, 5), BlockType::Stone);
        assert!(chunk.dirty);
    }

    #[test]
    fn single_block_emits_six_faces() {
        let mut chunk = Chunk::new(0, 0);
        chunk.set(8, 20, 8, BlockType::Dirt);
        let mesh = chunk.build_mesh(|wx, wy, wz| {
            if (0..16).contains(&wx) && (0..64).contains(&wy) && (0..16).contains(&wz) {
                chunk.get(wx as usize, wy as usize, wz as usize)
            } else {
                BlockType::Air
            }
        });
        // 6 faces * 4 vertices = 24 vertices, 6 faces * 6 indices = 36 indices
        assert_eq!(mesh.opaque_vertices.len(), 24);
        assert_eq!(mesh.opaque_indices.len(), 36);
    }

    #[test]
    fn adjacent_solid_blocks_cull_shared_face() {
        let mut chunk = Chunk::new(0, 0);
        chunk.set(8, 20, 8, BlockType::Stone);
        chunk.set(9, 20, 8, BlockType::Stone);
        let mesh = chunk.build_mesh(|wx, wy, wz| {
            if (0..16).contains(&wx) && (0..64).contains(&wy) && (0..16).contains(&wz) {
                chunk.get(wx as usize, wy as usize, wz as usize)
            } else {
                BlockType::Air
            }
        });
        // 2 cubes = 12 faces total, minus 2 culled shared faces = 10 faces
        assert_eq!(mesh.opaque_vertices.len(), 40);
        assert_eq!(mesh.opaque_indices.len(), 60);
    }
}

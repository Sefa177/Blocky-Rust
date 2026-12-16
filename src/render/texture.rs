use crate::world::block::tile;

pub const TILE_SIZE: usize = 16;
pub const ATLAS_TILES_PER_ROW: usize = 4;
pub const ATLAS_SIZE: usize = TILE_SIZE * ATLAS_TILES_PER_ROW; // 64x64 RGBA

/// Generates a deterministic 64x64 RGBA8 procedural pixel-art texture atlas (4x4 grid of 16x16 tiles).
pub fn generate_texture_atlas() -> Vec<u8> {
    let mut data = vec![0u8; ATLAS_SIZE * ATLAS_SIZE * 4];

    for tile_idx in 0..16u32 {
        let tx = (tile_idx as usize % ATLAS_TILES_PER_ROW) * TILE_SIZE;
        let ty = (tile_idx as usize / ATLAS_TILES_PER_ROW) * TILE_SIZE;

        for py in 0..TILE_SIZE {
            for px in 0..TILE_SIZE {
                let rgba = sample_tile_pixel(tile_idx, px, py);
                let ax = tx + px;
                let ay = ty + py;
                let offset = (ay * ATLAS_SIZE + ax) * 4;
                data[offset..offset + 4].copy_from_slice(&rgba);
            }
        }
    }

    data
}

#[inline]
fn hash_px(tile: u32, x: usize, y: usize) -> i32 {
    let mut n = tile
        .wrapping_mul(374_761_393)
        .wrapping_add((x as u32).wrapping_mul(668_265_263))
        .wrapping_add((y as u32).wrapping_mul(2_147_483_647));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0x1F) as i32 - 16 // -16..15
}

#[inline]
fn shade_rgb(base: [u8; 3], delta: i32, alpha: u8) -> [u8; 4] {
    [
        (base[0] as i32 + delta).clamp(0, 255) as u8,
        (base[1] as i32 + delta).clamp(0, 255) as u8,
        (base[2] as i32 + delta).clamp(0, 255) as u8,
        alpha,
    ]
}

fn sample_tile_pixel(tile_idx: u32, x: usize, y: usize) -> [u8; 4] {
    let n = hash_px(tile_idx, x, y);
    match tile_idx {
        tile::GRASS_TOP => shade_rgb([86, 152, 54], n, 255),
        tile::GRASS_SIDE => {
            let grass_lip = 3 + ((hash_px(1, x, 0) + 16) % 3) as usize;
            if y < grass_lip {
                shade_rgb([86, 152, 54], n, 255)
            } else {
                shade_rgb([134, 96, 67], n, 255)
            }
        }
        tile::DIRT => shade_rgb([134, 96, 67], n, 255),
        tile::STONE => shade_rgb([125, 125, 128], n, 255),
        tile::COBBLESTONE => {
            let border = x.is_multiple_of(5) || y.is_multiple_of(5);
            let base = if border {
                [88, 88, 92]
            } else {
                [130, 130, 134]
            };
            shade_rgb(base, n / 2, 255)
        }
        tile::WOOD_SIDE => {
            let stripe = if x.is_multiple_of(3) { -14 } else { 6 };
            shade_rgb([102, 74, 44], stripe + n / 3, 255)
        }
        tile::WOOD_TOP => {
            let dx = x as isize - 7;
            let dy = y as isize - 7;
            let dist = ((dx * dx + dy * dy) as f32).sqrt() as usize;
            if x == 0 || x == 15 || y == 0 || y == 15 {
                shade_rgb([92, 66, 38], n / 3, 255)
            } else if dist.is_multiple_of(2) {
                shade_rgb([178, 144, 94], n / 3, 255)
            } else {
                shade_rgb([150, 118, 72], n / 3, 255)
            }
        }
        tile::PLANKS => {
            let seam = y.is_multiple_of(4)
                || (x == 0 && (y / 4).is_multiple_of(2))
                || (x == 8 && (y / 4) % 2 == 1);
            let base = if seam { [122, 92, 54] } else { [172, 134, 82] };
            shade_rgb(base, n / 3, 255)
        }
        tile::LEAVES => {
            if (x + y * 3).is_multiple_of(7) {
                shade_rgb([46, 98, 36], n / 2, 255)
            } else {
                shade_rgb([64, 128, 46], n, 255)
            }
        }
        tile::SAND => shade_rgb([219, 206, 152], n / 2, 255),
        tile::WATER => shade_rgb([46, 108, 212], n / 3, 185),
        tile::BEDROCK => shade_rgb([52, 52, 56], n * 2, 255),
        tile::GLASS => {
            let border = x == 0 || x == 15 || y == 0 || y == 15;
            if border {
                [190, 225, 240, 235]
            } else if (x == 3 && y == 3) || (x == 4 && y == 4) || (x == 11 && y == 10) {
                [235, 250, 255, 160]
            } else {
                [160, 215, 235, 70]
            }
        }
        _ => [255, 0, 255, 255],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_has_expected_byte_length() {
        let atlas = generate_texture_atlas();
        assert_eq!(atlas.len(), ATLAS_SIZE * ATLAS_SIZE * 4);
    }
}

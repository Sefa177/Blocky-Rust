/// Represents all voxel block types in the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BlockType {
    Air = 0,
    Grass = 1,
    Dirt = 2,
    Stone = 3,
    Cobblestone = 4,
    Wood = 5,
    Planks = 6,
    Leaves = 7,
    Sand = 8,
    Water = 9,
    Bedrock = 10,
    Glass = 11,
}

/// Cardinal directions for the 6 faces of a voxel cube.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Top = 0,    // +Y
    Bottom = 1, // -Y
    North = 2,  // -Z
    South = 3,  // +Z
    East = 4,   // +X
    West = 5,   // -X
}

impl Face {
    pub const ALL: [Face; 6] = [
        Face::Top,
        Face::Bottom,
        Face::North,
        Face::South,
        Face::East,
        Face::West,
    ];

    /// Unit normal vector for this face.
    pub const fn normal(self) -> [i32; 3] {
        match self {
            Face::Top => [0, 1, 0],
            Face::Bottom => [0, -1, 0],
            Face::North => [0, 0, -1],
            Face::South => [0, 0, 1],
            Face::East => [1, 0, 0],
            Face::West => [-1, 0, 0],
        }
    }

    /// Directional shading multiplier for classic voxel depth perception.
    pub const fn shade(self) -> f32 {
        match self {
            Face::Top => 1.0,
            Face::North | Face::South => 0.82,
            Face::East | Face::West => 0.72,
            Face::Bottom => 0.55,
        }
    }
}

/// Texture atlas tile indices (4x4 atlas = 16 tiles, 0..15).
pub mod tile {
    pub const GRASS_TOP: u32 = 0;
    pub const GRASS_SIDE: u32 = 1;
    pub const DIRT: u32 = 2;
    pub const STONE: u32 = 3;
    pub const COBBLESTONE: u32 = 4;
    pub const WOOD_SIDE: u32 = 5;
    pub const WOOD_TOP: u32 = 6;
    pub const PLANKS: u32 = 7;
    pub const LEAVES: u32 = 8;
    pub const SAND: u32 = 9;
    pub const WATER: u32 = 10;
    pub const BEDROCK: u32 = 11;
    pub const GLASS: u32 = 12;
}

impl BlockType {
    /// Hotbar-selectable blocks (keys 1..9).
    pub const HOTBAR: [BlockType; 9] = [
        BlockType::Grass,
        BlockType::Dirt,
        BlockType::Stone,
        BlockType::Cobblestone,
        BlockType::Wood,
        BlockType::Planks,
        BlockType::Leaves,
        BlockType::Sand,
        BlockType::Glass,
    ];

    /// Display name for HUD / window title.
    pub const fn name(self) -> &'static str {
        match self {
            BlockType::Air => "Air",
            BlockType::Grass => "Grass",
            BlockType::Dirt => "Dirt",
            BlockType::Stone => "Stone",
            BlockType::Cobblestone => "Cobblestone",
            BlockType::Wood => "Wood",
            BlockType::Planks => "Planks",
            BlockType::Leaves => "Leaves",
            BlockType::Sand => "Sand",
            BlockType::Water => "Water",
            BlockType::Bedrock => "Bedrock",
            BlockType::Glass => "Glass",
        }
    }

    /// Whether entities collide with this block.
    pub const fn is_solid(self) -> bool {
        !matches!(self, BlockType::Air | BlockType::Water)
    }

    /// Whether light/visibility passes through this block (used for face culling).
    pub const fn is_transparent(self) -> bool {
        matches!(
            self,
            BlockType::Air | BlockType::Water | BlockType::Leaves | BlockType::Glass
        )
    }

    /// Whether this block can be broken by the player.
    pub const fn is_breakable(self) -> bool {
        !matches!(self, BlockType::Air | BlockType::Bedrock | BlockType::Water)
    }

    /// Returns the texture atlas tile index for a given face.
    pub const fn texture_tile(self, face: Face) -> u32 {
        match self {
            BlockType::Grass => match face {
                Face::Top => tile::GRASS_TOP,
                Face::Bottom => tile::DIRT,
                _ => tile::GRASS_SIDE,
            },
            BlockType::Dirt => tile::DIRT,
            BlockType::Stone => tile::STONE,
            BlockType::Cobblestone => tile::COBBLESTONE,
            BlockType::Wood => match face {
                Face::Top | Face::Bottom => tile::WOOD_TOP,
                _ => tile::WOOD_SIDE,
            },
            BlockType::Planks => tile::PLANKS,
            BlockType::Leaves => tile::LEAVES,
            BlockType::Sand => tile::SAND,
            BlockType::Water => tile::WATER,
            BlockType::Bedrock => tile::BEDROCK,
            BlockType::Glass => tile::GLASS,
            BlockType::Air => 0,
        }
    }
}

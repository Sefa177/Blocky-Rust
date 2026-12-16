use glam::{IVec3, Mat4, Vec3};

use crate::world::block::BlockType;
use crate::world::World;

pub const PLAYER_HALF_WIDTH: f32 = 0.3;
pub const PLAYER_HEIGHT: f32 = 1.8;
pub const EYE_HEIGHT: f32 = 1.62;
const GRAVITY: f32 = 24.0;
const JUMP_SPEED: f32 = 8.4;
const WALK_SPEED: f32 = 5.2;
const SPRINT_SPEED: f32 = 8.0;
const FLY_SPEED: f32 = 14.0;

/// Tracks input state for the current frame.
#[derive(Default, Clone)]
pub struct InputState {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub sprint: bool,
    pub sneak: bool,
}

/// First-person player controller with AABB voxel collision.
pub struct Player {
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub fly_mode: bool,
    pub selected_slot: usize,
}

impl Player {
    pub fn new(spawn_pos: Vec3) -> Self {
        Self {
            position: spawn_pos,
            velocity: Vec3::ZERO,
            yaw: -std::f32::consts::FRAC_PI_2,
            pitch: 0.0,
            on_ground: false,
            fly_mode: false,
            selected_slot: 0,
        }
    }

    pub fn eye_position(&self) -> Vec3 {
        self.position + Vec3::new(0.0, EYE_HEIGHT, 0.0)
    }

    pub fn forward_dir(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(cy * cp, sp, sy * cp).normalize()
    }

    pub fn view_matrix(&self) -> Mat4 {
        let eye = self.eye_position();
        Mat4::look_to_rh(eye, self.forward_dir(), Vec3::Y)
    }

    pub fn selected_block(&self) -> BlockType {
        BlockType::HOTBAR[self.selected_slot % BlockType::HOTBAR.len()]
    }

    pub fn rotate(&mut self, dx: f32, dy: f32, sensitivity: f32) {
        self.yaw += dx * sensitivity;
        self.pitch = (self.pitch - dy * sensitivity).clamp(-1.55, 1.55);
    }

    pub fn update(&mut self, dt: f32, input: &InputState, world: &World) {
        let dt = dt.min(0.05);
        let (sy, cy) = self.yaw.sin_cos();
        let flat_forward = Vec3::new(cy, 0.0, sy).normalize();
        let flat_right = Vec3::new(-sy, 0.0, cy).normalize();

        let mut wish = Vec3::ZERO;
        if input.forward {
            wish += flat_forward;
        }
        if input.backward {
            wish -= flat_forward;
        }
        if input.right {
            wish += flat_right;
        }
        if input.left {
            wish -= flat_right;
        }
        if wish.length_squared() > 0.0 {
            wish = wish.normalize();
        }

        if self.fly_mode {
            let speed = if input.sprint {
                FLY_SPEED * 1.6
            } else {
                FLY_SPEED
            };
            let mut move_vec = wish * speed;
            if input.jump {
                move_vec.y += speed;
            }
            if input.sneak {
                move_vec.y -= speed;
            }
            self.position += move_vec * dt;
            self.velocity = Vec3::ZERO;
            self.on_ground = false;
            return;
        }

        let speed = if input.sprint {
            SPRINT_SPEED
        } else {
            WALK_SPEED
        };
        self.velocity.x = wish.x * speed;
        self.velocity.z = wish.z * speed;

        if input.jump && self.on_ground {
            self.velocity.y = JUMP_SPEED;
            self.on_ground = false;
        }

        self.velocity.y -= GRAVITY * dt;

        // Axis-separated AABB collision resolution
        self.position.x += self.velocity.x * dt;
        if self.collides(world) {
            self.position.x -= self.velocity.x * dt;
            self.velocity.x = 0.0;
        }

        self.position.z += self.velocity.z * dt;
        if self.collides(world) {
            self.position.z -= self.velocity.z * dt;
            self.velocity.z = 0.0;
        }

        let prev_y = self.position.y;
        self.position.y += self.velocity.y * dt;
        if self.collides(world) {
            if self.velocity.y < 0.0 {
                self.on_ground = true;
            }
            self.position.y = prev_y;
            self.velocity.y = 0.0;
        } else {
            self.on_ground = false;
        }
    }

    pub fn collides(&self, world: &World) -> bool {
        self.overlaps_block_aabb(
            self.position.x - PLAYER_HALF_WIDTH,
            self.position.y,
            self.position.z - PLAYER_HALF_WIDTH,
            self.position.x + PLAYER_HALF_WIDTH,
            self.position.y + PLAYER_HEIGHT,
            self.position.z + PLAYER_HALF_WIDTH,
            world,
        )
    }

    /// Checks whether placing a block at `pos` would intersect the player's bounding box.
    pub fn intersects_block(&self, pos: IVec3) -> bool {
        let p_min = Vec3::new(
            self.position.x - PLAYER_HALF_WIDTH,
            self.position.y,
            self.position.z - PLAYER_HALF_WIDTH,
        );
        let p_max = Vec3::new(
            self.position.x + PLAYER_HALF_WIDTH,
            self.position.y + PLAYER_HEIGHT,
            self.position.z + PLAYER_HALF_WIDTH,
        );
        let b_min = pos.as_vec3();
        let b_max = b_min + Vec3::ONE;

        p_min.x < b_max.x
            && p_max.x > b_min.x
            && p_min.y < b_max.y
            && p_max.y > b_min.y
            && p_min.z < b_max.z
            && p_max.z > b_min.z
    }

    #[allow(clippy::too_many_arguments)]
    fn overlaps_block_aabb(
        &self,
        min_x: f32,
        min_y: f32,
        min_z: f32,
        max_x: f32,
        max_y: f32,
        max_z: f32,
        world: &World,
    ) -> bool {
        let x0 = min_x.floor() as i32;
        let y0 = min_y.floor() as i32;
        let z0 = min_z.floor() as i32;
        let x1 = (max_x - 1e-4).floor() as i32;
        let y1 = (max_y - 1e-4).floor() as i32;
        let z1 = (max_z - 1e-4).floor() as i32;

        for y in y0..=y1 {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    if world.get_block(x, y, z).is_solid() {
                        return true;
                    }
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::chunk::Chunk;

    #[test]
    fn player_collides_with_solid_floor() {
        let mut world = World::new(1, 1);
        let mut chunk = Chunk::new(0, 0);
        chunk.set(4, 10, 4, BlockType::Stone);
        world.chunks.insert((0, 0), chunk);

        let mut player = Player::new(Vec3::new(4.5, 11.1, 4.5));
        assert!(!player.collides(&world));

        player.position.y = 10.5;
        assert!(player.collides(&world));
    }

    #[test]
    fn player_block_intersection_prevents_self_trapping() {
        let player = Player::new(Vec3::new(2.5, 10.0, 2.5));
        assert!(player.intersects_block(IVec3::new(2, 10, 2)));
        assert!(player.intersects_block(IVec3::new(2, 11, 2)));
        assert!(!player.intersects_block(IVec3::new(5, 10, 5)));
    }
}

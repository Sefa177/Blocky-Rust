use std::sync::Arc;
use std::time::Instant;

use glam::Vec3;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{
    DeviceEvent, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use blocky_rust::player::{InputState, Player};
use blocky_rust::render::Renderer;
use blocky_rust::world::block::BlockType;
use blocky_rust::world::World;

const RENDER_DISTANCE: i32 = 4;
const WORLD_SEED: u32 = 42_1337;
const REACH_DISTANCE: f32 = 6.0;

struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    world: World,
    player: Player,
    input: InputState,
    cursor_grabbed: bool,
    last_frame: Instant,
    fps_timer: Instant,
    frame_count: u32,
}

impl App {
    fn new() -> Self {
        let mut world = World::new(WORLD_SEED, RENDER_DISTANCE);
        let spawn_y = world.spawn_height(8, 8);
        let player = Player::new(Vec3::new(8.5, spawn_y, 8.5));
        world.update_loaded_chunks(player.position);

        let now = Instant::now();
        Self {
            window: None,
            renderer: None,
            world,
            player,
            input: InputState::default(),
            cursor_grabbed: false,
            last_frame: now,
            fps_timer: now,
            frame_count: 0,
        }
    }

    fn set_cursor_grab(&mut self, grabbed: bool) {
        if let Some(window) = &self.window {
            let result = if grabbed {
                window
                    .set_cursor_grab(CursorGrabMode::Locked)
                    .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
            } else {
                window.set_cursor_grab(CursorGrabMode::None)
            };
            if result.is_ok() {
                window.set_cursor_visible(!grabbed);
                self.cursor_grabbed = grabbed;
            }
        }
    }

    fn sync_dirty_chunks(&mut self) {
        let Some(renderer) = &mut self.renderer else {
            return;
        };

        let delta = self.world.update_loaded_chunks(self.player.position);
        for key in delta.unloaded {
            renderer.remove_chunk_mesh(key);
        }

        let dirty_keys: Vec<(i32, i32)> = self
            .world
            .chunks
            .iter()
            .filter(|(_, c)| c.dirty)
            .map(|(&k, _)| k)
            .collect();

        for key in dirty_keys {
            if let Some(mesh) = self.world.build_chunk_mesh(key) {
                renderer.upload_chunk_mesh(key, &mesh);
            }
        }
    }

    fn handle_block_action(&mut self, button: MouseButton) {
        if !self.cursor_grabbed {
            if button == MouseButton::Left {
                self.set_cursor_grab(true);
            }
            return;
        }

        let Some(hit) = self.world.raycast(
            self.player.eye_position(),
            self.player.forward_dir(),
            REACH_DISTANCE,
        ) else {
            return;
        };

        match button {
            MouseButton::Left => {
                if hit.block.is_breakable() {
                    self.world.set_block(
                        hit.block_pos.x,
                        hit.block_pos.y,
                        hit.block_pos.z,
                        BlockType::Air,
                    );
                }
            }
            MouseButton::Right => {
                let p = hit.place_pos;
                if !self.player.intersects_block(p) {
                    let block = self.player.selected_block();
                    self.world.set_block(p.x, p.y, p.z, block);
                }
            }
            _ => {}
        }
    }

    fn handle_key(&mut self, key: KeyCode, pressed: bool) {
        match key {
            KeyCode::KeyW => self.input.forward = pressed,
            KeyCode::KeyS => self.input.backward = pressed,
            KeyCode::KeyA => self.input.left = pressed,
            KeyCode::KeyD => self.input.right = pressed,
            KeyCode::Space => self.input.jump = pressed,
            KeyCode::ShiftLeft | KeyCode::ShiftRight => self.input.sprint = pressed,
            KeyCode::ControlLeft => self.input.sneak = pressed,
            KeyCode::KeyF if pressed => {
                self.player.fly_mode = !self.player.fly_mode;
            }
            KeyCode::Escape if pressed => {
                self.set_cursor_grab(!self.cursor_grabbed);
            }
            KeyCode::Digit1 if pressed => self.player.selected_slot = 0,
            KeyCode::Digit2 if pressed => self.player.selected_slot = 1,
            KeyCode::Digit3 if pressed => self.player.selected_slot = 2,
            KeyCode::Digit4 if pressed => self.player.selected_slot = 3,
            KeyCode::Digit5 if pressed => self.player.selected_slot = 4,
            KeyCode::Digit6 if pressed => self.player.selected_slot = 5,
            KeyCode::Digit7 if pressed => self.player.selected_slot = 6,
            KeyCode::Digit8 if pressed => self.player.selected_slot = 7,
            KeyCode::Digit9 if pressed => self.player.selected_slot = 8,
            _ => {}
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Blocky-Rust")
            .with_inner_size(LogicalSize::new(1280, 720));

        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("Failed to create window"),
        );

        let renderer = pollster::block_on(Renderer::new(window.clone()))
            .expect("Failed to initialize wgpu renderer");

        self.window = Some(window);
        self.renderer = Some(renderer);
        self.sync_dirty_chunks();
        self.set_cursor_grab(true);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(size);
                }
            }
            WindowEvent::Focused(false) => {
                self.set_cursor_grab(false);
                self.input = InputState::default();
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        repeat: false,
                        ..
                    },
                ..
            } => {
                self.handle_key(code, state == ElementState::Pressed);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => {
                self.handle_block_action(button);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let scroll = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 32.0,
                };
                let len = BlockType::HOTBAR.len() as isize;
                if scroll > 0.0 {
                    self.player.selected_slot =
                        (self.player.selected_slot as isize - 1).rem_euclid(len) as usize;
                } else if scroll < 0.0 {
                    self.player.selected_slot = (self.player.selected_slot + 1) % len as usize;
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last_frame).as_secs_f32();
                self.last_frame = now;

                self.player.update(dt, &self.input, &self.world);
                self.sync_dirty_chunks();

                let target = self
                    .world
                    .raycast(
                        self.player.eye_position(),
                        self.player.forward_dir(),
                        REACH_DISTANCE,
                    )
                    .map(|h| h.block_pos);

                if let Some(renderer) = &mut self.renderer {
                    match renderer.render(
                        self.player.view_matrix(),
                        self.player.eye_position(),
                        RENDER_DISTANCE,
                        target,
                        self.player.selected_slot,
                    ) {
                        Ok(()) => {}
                        Err(wgpu::SurfaceError::Lost) => {
                            if let Some(w) = &self.window {
                                renderer.resize(w.inner_size());
                            }
                        }
                        Err(wgpu::SurfaceError::OutOfMemory) => event_loop.exit(),
                        Err(e) => log::warn!("Render error: {e:?}"),
                    }
                }

                self.frame_count += 1;
                let elapsed = self.fps_timer.elapsed().as_secs_f32();
                if elapsed >= 0.5 {
                    let fps = (self.frame_count as f32 / elapsed).round() as u32;
                    let fly_tag = if self.player.fly_mode { " [FLY]" } else { "" };
                    let p = self.player.position;
                    if let Some(w) = &self.window {
                        w.set_title(&format!(
                            "Blocky-Rust | FPS: {fps} | XYZ: {:.1}, {:.1}, {:.1} | Block: {}{}",
                            p.x,
                            p.y,
                            p.z,
                            self.player.selected_block().name(),
                            fly_tag
                        ));
                    }
                    self.frame_count = 0;
                    self.fps_timer = Instant::now();
                }

                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: winit::event::DeviceId,
        event: DeviceEvent,
    ) {
        if self.cursor_grabbed {
            if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
                self.player.rotate(dx as f32, dy as f32, 0.0022);
            }
        }
    }
}

fn main() {
    env_logger::init();
    let event_loop = EventLoop::new().expect("Failed to create event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new();
    event_loop.run_app(&mut app).expect("Event loop error");
}

struct CameraUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    fog_color: vec4<f32>,
    fog_params: vec4<f32>, // x = start, y = end
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

@group(1) @binding(0)
var atlas_tex: texture_2d<f32>;
@group(1) @binding(1)
var atlas_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) light: f32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) light: f32,
    @location(2) dist: f32,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = camera.view_proj * vec4<f32>(in.position, 1.0);
    out.uv = in.uv;
    out.light = in.light;
    out.dist = distance(in.position, camera.camera_pos.xyz);
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex_color = textureSample(atlas_tex, atlas_sampler, in.uv);
    if tex_color.a < 0.05 {
        discard;
    }

    let lit = tex_color.rgb * in.light;
    let fog_factor = clamp(
        (in.dist - camera.fog_params.x) / (camera.fog_params.y - camera.fog_params.x),
        0.0,
        1.0
    );
    let final_rgb = mix(lit, camera.fog_color.rgb, fog_factor);
    return vec4<f32>(final_rgb, tex_color.a);
}

// --- 3D Wireframe Block Highlight ---

struct LineInput {
    @location(0) position: vec3<f32>,
};

@vertex
fn vs_line(in: LineInput) -> @builtin(position) vec4<f32> {
    return camera.view_proj * vec4<f32>(in.position, 1.0);
}

@fragment
fn fs_line() -> @location(0) vec4<f32> {
    return vec4<f32>(0.08, 0.08, 0.08, 0.9);
}

// --- 2D HUD Overlay (Crosshair + Hotbar) ---

struct HudInput {
    @location(0) pos: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv: vec2<f32>, // uv.x < 0.0 means solid color, >= 0.0 samples atlas
};

struct HudOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
};

@vertex
fn vs_hud(in: HudInput) -> HudOutput {
    var out: HudOutput;
    out.clip_position = vec4<f32>(in.pos, 0.0, 1.0);
    out.color = in.color;
    out.uv = in.uv;
    return out;
}

@fragment
fn fs_hud(in: HudOutput) -> @location(0) vec4<f32> {
    if in.uv.x >= 0.0 {
        return textureSample(atlas_tex, atlas_sampler, in.uv) * in.color;
    }
    return in.color;
}

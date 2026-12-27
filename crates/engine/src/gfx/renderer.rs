//! Turns a [`Scene`] into pixels.
//!
//! 1. one depth map per spot light
//! 2. the lit scene, multisampled and in HDR
//! 3. light scattered in the air and ambient occlusion, at half resolution
//! 4. bloom
//! 5. composition and tone mapping into the window

use std::{mem::size_of, sync::Arc};

use anyhow::{anyhow, Result};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3, Vec4};
use glow::{HasContext, PixelPackData};

use super::{
    mesh::{MeshData, MeshId, Vertex},
    scene::{Camera, Instance, Layer, Primitives, Scene, SpotLight, MAX_GLOWS, MAX_SPOTS},
    shader::Program,
    target::{ShadowMaps, Target, Targets},
};

/// Trades looks for speed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    /// For integrated graphics.
    Low,
    High,
}

impl Quality {
    fn shadow_resolution(self) -> u32 {
        match self {
            Quality::Low => 1024,
            Quality::High => 2048,
        }
    }

    fn multisampling(self) -> i32 {
        match self {
            Quality::Low => 2,
            Quality::High => 4,
        }
    }

    /// Constants for the shaders.
    fn defines(self) -> String {
        let (blocker_samples, filter_samples, air_steps) = match self {
            Quality::Low => (6, 8, 10),
            Quality::High => (12, 16, 20),
        };
        let resolution = self.shadow_resolution();
        format!(
            "#define SHADOW_RESOLUTION {resolution}\n\
             #define BLOCKER_SAMPLES {blocker_samples}\n\
             #define FILTER_SAMPLES {filter_samples}\n\
             #define AIR_STEPS {air_steps}\n"
        )
    }
}

const LIGHTS_BINDING: u32 = 0;
/// Texture units; the shadow maps are read both with and without depth comparison.
const SHADOW_COMPARE_UNIT: u32 = 0;
const SHADOW_DEPTH_UNIT: u32 = 1;
const FIRST_FREE_UNIT: u32 = 2;

const LIGHTS_GLSL: &str = include_str!("shaders/lights.glsl");
const FULLSCREEN_VERT: &str = include_str!("shaders/fullscreen.vert");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuSpot {
    view_projection: Mat4,
    position_range: Vec4,
    direction_outer: Vec4,
    color_inner: Vec4,
    /// Source radius, haze, tangent of half the shadow map's field of view, unused.
    parameters: Vec4,
}

/// Mirrors the `Lights` block in `lights.glsl` (std140).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuLights {
    spots: [GpuSpot; MAX_SPOTS],
    glow_position_range: [Vec4; MAX_GLOWS],
    glow_color: [Vec4; MAX_GLOWS],
    ambient_sky: Vec4,
    ambient_ground: Vec4,
    camera_position: Vec4,
    counts: [i32; 4],
}

struct GpuMesh {
    vertex_array: glow::VertexArray,
    index_count: i32,
}

/// A run of instances of one mesh inside the instance buffer.
struct DrawCall {
    layer: Layer,
    mesh: MeshId,
    first: usize,
    count: usize,
}

struct Programs {
    shadow: Program,
    scene: Program,
    atmosphere: Program,
    bloom_down: Program,
    bloom_up: Program,
    composite: Program,
}

pub struct Renderer {
    quality: Quality,
    gl: Arc<glow::Context>,
    programs: Programs,
    targets: Targets,
    shadow_maps: ShadowMaps,
    compare_sampler: glow::Sampler,
    lights_buffer: glow::Buffer,
    instance_buffer: glow::Buffer,
    empty_vertex_array: glow::VertexArray,
    meshes: Vec<GpuMesh>,
    primitives: Primitives,
}

impl Renderer {
    pub(crate) fn new(gl: Arc<glow::Context>, size: [u32; 2], quality: Quality) -> Result<Self> {
        let programs = Programs::new(&gl, quality)?;
        let targets = Targets::new(&gl, size.map(|n| n.max(1)), quality.multisampling())?;
        let shadow_maps = ShadowMaps::new(&gl, quality.shadow_resolution(), MAX_SPOTS)?;
        let mut meshes = Vec::new();
        // SAFETY: plain object creation on the current context.
        unsafe {
            let error = |e: String| anyhow!(e);
            let instance_buffer = gl.create_buffer().map_err(error)?;
            let lights_buffer = gl.create_buffer().map_err(error)?;
            let empty_vertex_array = gl.create_vertex_array().map_err(error)?;
            let compare_sampler = gl.create_sampler().map_err(error)?;
            for (parameter, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_COMPARE_MODE, glow::COMPARE_REF_TO_TEXTURE),
                (glow::TEXTURE_COMPARE_FUNC, glow::LEQUAL),
            ] {
                gl.sampler_parameter_i32(compare_sampler, parameter, value as i32);
            }
            let mut add = |mesh: MeshData| -> Result<MeshId> {
                meshes.push(GpuMesh::new(&gl, &mesh, instance_buffer)?);
                Ok(MeshId(meshes.len() - 1))
            };
            let primitives = Primitives {
                cube: add(MeshData::cube())?,
                sphere: add(MeshData::sphere(20, 32))?,
                cylinder: add(MeshData::frustum(1.0, 1.0, 1.0, 28))?,
                cone: add(MeshData::frustum(1.0, 0.0, 1.0, 28))?,
                ring: add(MeshData::torus(0.045, 10, 56))?,
            };
            Ok(Self {
                quality,
                programs,
                targets,
                shadow_maps,
                compare_sampler,
                lights_buffer,
                instance_buffer,
                empty_vertex_array,
                meshes,
                primitives,
                gl,
            })
        }
    }

    /// Stores a mesh for the lifetime of the renderer.
    ///
    /// # Panics
    /// If the driver cannot allocate the buffers.
    pub fn upload(&mut self, mesh: &MeshData) -> MeshId {
        let mesh = GpuMesh::new(&self.gl, mesh, self.instance_buffer).expect("out of GPU objects");
        self.meshes.push(mesh);
        MeshId(self.meshes.len() - 1)
    }

    pub(crate) fn primitives(&self) -> Primitives {
        self.primitives
    }

    pub(crate) fn resize(&mut self, size: [u32; 2]) -> Result<()> {
        if self.targets.size != size {
            self.targets = Targets::new(&self.gl, size, self.quality.multisampling())?;
        }
        Ok(())
    }

    /// `output` is the framebuffer that receives the final image; `None` is the window.
    pub(crate) fn render(&self, scene: &Scene, time: f32, output: Option<glow::Framebuffer>) {
        let [w, h] = self.targets.size;
        let view_projection = scene.camera.view_projection(w as f32 / h as f32);
        let spots = &scene.spots[..scene.spots.len().min(MAX_SPOTS)];
        let calls = self.upload_instances(scene);
        self.upload_lights(scene, spots);

        // SAFETY: every object used below was created on this context and is still alive.
        unsafe {
            let gl = &self.gl;
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::BLEND);
            gl.color_mask(true, true, true, true);
            gl.bind_buffer_base(glow::UNIFORM_BUFFER, LIGHTS_BINDING, Some(self.lights_buffer));

            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);
            self.draw_shadow_maps(spots, &calls);
            self.bind_shadow_maps();
            self.draw_scene(&view_projection, time, &calls);

            gl.disable(glow::DEPTH_TEST);
            gl.bind_vertex_array(Some(self.empty_vertex_array));
            self.draw_atmosphere(&view_projection);
            self.draw_bloom();
            self.draw_composite(time, output);

            // The HUD renderer expects the default sampler state.
            gl.bind_sampler(SHADOW_COMPARE_UNIT, None);
        }
    }

    fn upload_instances(&self, scene: &Scene) -> Vec<DrawCall> {
        let mut instances: Vec<Instance> = Vec::new();
        let mut calls = Vec::new();
        for (&(layer, mesh), batch) in &scene.batches {
            calls.push(DrawCall { layer, mesh, first: instances.len(), count: batch.len() });
            instances.extend_from_slice(batch);
        }
        self.upload_buffer(glow::ARRAY_BUFFER, self.instance_buffer, bytemuck::cast_slice(&instances));
        calls
    }

    fn upload_lights(&self, scene: &Scene, spots: &[SpotLight]) {
        let mut lights = GpuLights::zeroed();
        for (gpu, spot) in lights.spots.iter_mut().zip(spots) {
            let half_fov = (spot.outer_degrees + 0.5).to_radians();
            *gpu = GpuSpot {
                view_projection: spot.view_projection(),
                position_range: spot.position.extend(spot.range),
                direction_outer: spot
                    .direction
                    .normalize_or(Vec3::NEG_Y)
                    .extend(spot.outer_degrees.to_radians().cos()),
                color_inner: spot.color.extend(spot.inner_degrees.to_radians().cos()),
                parameters: Vec4::new(spot.radius, spot.haze, half_fov.tan(), 0.0),
            };
        }
        for (i, glow) in scene.glows.iter().take(MAX_GLOWS).enumerate() {
            lights.glow_position_range[i] = glow.position.extend(glow.range);
            lights.glow_color[i] = glow.color.extend(0.0);
        }
        lights.ambient_sky = scene.ambient_sky.extend(0.0);
        lights.ambient_ground = scene.ambient_ground.extend(0.0);
        lights.camera_position = scene.camera.position.extend(0.0);
        lights.counts = [spots.len() as i32, scene.glows.len().min(MAX_GLOWS) as i32, 0, 0];
        self.upload_buffer(glow::UNIFORM_BUFFER, self.lights_buffer, bytemuck::bytes_of(&lights));
    }

    fn upload_buffer(&self, kind: u32, buffer: glow::Buffer, bytes: &[u8]) {
        unsafe {
            self.gl.bind_buffer(kind, Some(buffer));
            self.gl.buffer_data_u8_slice(kind, bytes, glow::STREAM_DRAW);
        }
    }

    unsafe fn draw_shadow_maps(&self, spots: &[SpotLight], calls: &[DrawCall]) {
        let gl = &self.gl;
        let resolution = self.quality.shadow_resolution() as i32;
        gl.viewport(0, 0, resolution, resolution);
        gl.enable(glow::POLYGON_OFFSET_FILL);
        gl.polygon_offset(1.5, 2.0);
        self.programs.shadow.bind();
        for (spot, &framebuffer) in spots.iter().zip(&self.shadow_maps.framebuffers) {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            self.programs.shadow.set_mat4("u_view_projection", &spot.view_projection());
            self.draw_layer(Layer::Solid, calls);
        }
        gl.disable(glow::POLYGON_OFFSET_FILL);
    }

    unsafe fn bind_shadow_maps(&self) {
        let gl = &self.gl;
        for unit in [SHADOW_COMPARE_UNIT, SHADOW_DEPTH_UNIT] {
            gl.active_texture(glow::TEXTURE0 + unit);
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(self.shadow_maps.texture));
        }
        gl.bind_sampler(SHADOW_COMPARE_UNIT, Some(self.compare_sampler));
    }

    unsafe fn draw_scene(&self, view_projection: &Mat4, time: f32, calls: &[DrawCall]) {
        let gl = &self.gl;
        let [w, h] = self.targets.size.map(|n| n as i32);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.targets.multisampled));
        gl.viewport(0, 0, w, h);
        gl.clear_color(0.0, 0.0, 0.0, 1.0);
        gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

        // Lay down depth first, so that the expensive shader runs once per visible pixel.
        gl.color_mask(false, false, false, false);
        self.programs.shadow.bind().set_mat4("u_view_projection", view_projection);
        self.draw_layer(Layer::Solid, calls);
        gl.color_mask(true, true, true, true);

        let program = self.programs.scene.bind();
        program.set_mat4("u_view_projection", view_projection).set_f32("u_time", time);

        program.set_i32("u_additive", 0);
        self.draw_layer(Layer::Solid, calls);
        self.draw_layer(Layer::Unshadowed, calls);

        program.set_i32("u_additive", 1);
        gl.enable(glow::BLEND);
        gl.blend_func(glow::ONE, glow::ONE);
        gl.depth_mask(false);
        self.draw_layer(Layer::Additive, calls);
        gl.depth_mask(true);
        gl.disable(glow::BLEND);

        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.targets.multisampled));
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(self.targets.resolved.framebuffer));
        let planes = glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT;
        gl.blit_framebuffer(0, 0, w, h, 0, 0, w, h, planes, glow::NEAREST);
    }

    unsafe fn draw_layer(&self, layer: Layer, calls: &[DrawCall]) {
        let gl = &self.gl;
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.instance_buffer));
        for call in calls.iter().filter(|call| call.layer == layer) {
            let mesh = &self.meshes[call.mesh.0];
            gl.bind_vertex_array(Some(mesh.vertex_array));
            // OpenGL 3.3 has no base instance, so the attributes are re-pointed instead.
            point_instance_attributes(gl, call.first * size_of::<Instance>());
            gl.draw_elements_instanced(
                glow::TRIANGLES,
                mesh.index_count,
                glow::UNSIGNED_INT,
                0,
                call.count as i32,
            );
        }
    }

    unsafe fn draw_atmosphere(&self, view_projection: &Mat4) {
        self.bind_texture(0, self.targets.depth);
        self.programs
            .atmosphere
            .bind()
            .set_mat4("u_view_projection", view_projection)
            .set_mat4("u_inverse_view_projection", &view_projection.inverse());
        self.draw_fullscreen(&self.targets.atmosphere);
    }

    unsafe fn draw_bloom(&self) {
        let gl = &self.gl;
        let levels = &self.targets.bloom;
        let down = self.programs.bloom_down.bind();
        let mut source = &self.targets.resolved;
        for (i, level) in levels.iter().enumerate() {
            self.bind_texture(0, source.texture);
            down.set_vec2("u_texel", texel(source)).set_i32("u_first", (i == 0) as i32);
            self.draw_fullscreen(level);
            source = level;
        }
        let up = self.programs.bloom_up.bind();
        gl.enable(glow::BLEND);
        gl.blend_func(glow::ONE, glow::ONE);
        for pair in levels.windows(2).rev() {
            self.bind_texture(0, pair[1].texture);
            up.set_vec2("u_texel", texel(&pair[1]));
            self.draw_fullscreen(&pair[0]);
        }
        gl.disable(glow::BLEND);
    }

    unsafe fn draw_composite(&self, time: f32, output: Option<glow::Framebuffer>) {
        let targets = &self.targets;
        self.bind_texture(0, targets.resolved.texture);
        self.bind_texture(1, targets.depth);
        self.bind_texture(2, targets.atmosphere.texture);
        self.bind_texture(3, targets.bloom[0].texture);
        self.programs
            .composite
            .bind()
            .set_vec2("u_atmosphere_texel", texel(&targets.atmosphere))
            .set_vec2("u_clip", Vec2::new(Camera::NEAR, Camera::FAR))
            .set_f32("u_time", time);
        self.gl.bind_framebuffer(glow::FRAMEBUFFER, output);
        self.gl.viewport(0, 0, targets.size[0] as i32, targets.size[1] as i32);
        self.gl.draw_arrays(glow::TRIANGLES, 0, 3);
    }

    unsafe fn bind_texture(&self, slot: u32, texture: glow::Texture) {
        self.gl.active_texture(glow::TEXTURE0 + FIRST_FREE_UNIT + slot);
        self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
    }

    unsafe fn draw_fullscreen(&self, target: &Target) {
        let [w, h] = target.size.map(|n| n as i32);
        self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.framebuffer));
        self.gl.viewport(0, 0, w, h);
        self.gl.draw_arrays(glow::TRIANGLES, 0, 3);
    }

    pub(crate) fn create_capture_target(&self, size: [u32; 2]) -> Result<glow::Framebuffer> {
        Ok(Target::new(&self.gl, size, glow::RGBA8)?.framebuffer)
    }

    /// RGB rows from top to bottom.
    pub(crate) fn read_pixels(&self, source: glow::Framebuffer, size: [u32; 2]) -> Vec<u8> {
        let [w, h] = size.map(|n| n as usize);
        let mut pixels = vec![0; w * h * 3];
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(source));
            self.gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            self.gl.read_pixels(
                0,
                0,
                w as i32,
                h as i32,
                glow::RGB,
                glow::UNSIGNED_BYTE,
                PixelPackData::Slice(Some(&mut pixels)),
            );
        }
        pixels.chunks(w * 3).rev().flatten().copied().collect()
    }
}

impl Programs {
    fn new(gl: &Arc<glow::Context>, quality: Quality) -> Result<Self> {
        let defines = quality.defines();
        let post = |fragment: &[&str]| Program::new(gl, &[FULLSCREEN_VERT], fragment);
        let programs = Self {
            shadow: Program::new(
                gl,
                &[include_str!("shaders/shadow.vert")],
                &[include_str!("shaders/shadow.frag")],
            )?,
            scene: Program::new(
                gl,
                &[include_str!("shaders/scene.vert")],
                &[
                    &defines,
                    LIGHTS_GLSL,
                    include_str!("shaders/surfaces.glsl"),
                    include_str!("shaders/scene.frag"),
                ],
            )?,
            atmosphere: post(&[&defines, LIGHTS_GLSL, include_str!("shaders/atmosphere.frag")])?,
            bloom_down: post(&[include_str!("shaders/bloom_down.frag")])?,
            bloom_up: post(&[include_str!("shaders/bloom_up.frag")])?,
            composite: post(&[include_str!("shaders/composite.frag")])?,
        };
        for program in [&programs.scene, &programs.atmosphere] {
            program.bind_block("Lights", LIGHTS_BINDING);
            program
                .bind()
                .set_i32("u_shadow_compare", SHADOW_COMPARE_UNIT as i32)
                .set_i32("u_shadow_depth", SHADOW_DEPTH_UNIT as i32);
        }
        let slot = |n: u32| (FIRST_FREE_UNIT + n) as i32;
        programs.atmosphere.bind().set_i32("u_depth", slot(0));
        programs.bloom_down.bind().set_i32("u_source", slot(0));
        programs.bloom_up.bind().set_i32("u_source", slot(0));
        programs
            .composite
            .bind()
            .set_i32("u_color", slot(0))
            .set_i32("u_depth", slot(1))
            .set_i32("u_atmosphere", slot(2))
            .set_i32("u_bloom", slot(3));
        Ok(programs)
    }
}

impl GpuMesh {
    fn new(gl: &glow::Context, mesh: &MeshData, instances: glow::Buffer) -> Result<Self> {
        unsafe {
            let error = |e: String| anyhow!(e);
            let vertex_array = gl.create_vertex_array().map_err(error)?;
            gl.bind_vertex_array(Some(vertex_array));

            let vertices = gl.create_buffer().map_err(error)?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vertices));
            let bytes = bytemuck::cast_slice(&mesh.vertices);
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
            for attribute in 0..3 {
                let offset = attribute as i32 * size_of::<Vec3>() as i32;
                gl.enable_vertex_attrib_array(attribute);
                let stride = size_of::<Vertex>() as i32;
                gl.vertex_attrib_pointer_f32(attribute, 3, glow::FLOAT, false, stride, offset);
            }

            let indices = gl.create_buffer().map_err(error)?;
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(indices));
            let bytes = bytemuck::cast_slice(&mesh.indices);
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes, glow::STATIC_DRAW);

            gl.bind_buffer(glow::ARRAY_BUFFER, Some(instances));
            for attribute in INSTANCE_ATTRIBUTES {
                gl.enable_vertex_attrib_array(attribute);
                gl.vertex_attrib_divisor(attribute, 1);
            }
            point_instance_attributes(gl, 0);
            gl.bind_vertex_array(None);
            Ok(Self { vertex_array, index_count: mesh.indices.len() as i32 })
        }
    }
}

/// An [`Instance`] is six consecutive `vec4`s.
const INSTANCE_ATTRIBUTES: std::ops::Range<u32> = 3..9;

unsafe fn point_instance_attributes(gl: &glow::Context, start: usize) {
    for (i, attribute) in INSTANCE_ATTRIBUTES.enumerate() {
        let offset = (start + i * size_of::<Vec4>()) as i32;
        let stride = size_of::<Instance>() as i32;
        gl.vertex_attrib_pointer_f32(attribute, 4, glow::FLOAT, false, stride, offset);
    }
}

fn texel(target: &Target) -> Vec2 {
    Vec2::new(1.0 / target.size[0] as f32, 1.0 / target.size[1] as f32)
}

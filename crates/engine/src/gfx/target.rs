//! Off-screen images and the framebuffers that render into them.

use std::sync::Arc;

use anyhow::{anyhow, ensure, Result};
use glow::{HasContext, PixelUnpackData};

const BLOOM_LEVELS: u32 = 6;

/// A texture with a framebuffer around it.
pub struct Target {
    pub framebuffer: glow::Framebuffer,
    pub texture: glow::Texture,
    pub size: [u32; 2],
}

/// Everything whose size follows the window.
pub struct Targets {
    gl: Arc<glow::Context>,
    pub size: [u32; 2],
    /// Multisampled colour and depth: the scene is drawn here.
    pub multisampled: glow::Framebuffer,
    renderbuffers: [glow::Renderbuffer; 2],
    /// The same, resolved to one sample per pixel.
    pub resolved: Target,
    pub depth: glow::Texture,
    /// Half resolution: light scattered in the air (rgb) and ambient occlusion (a).
    pub atmosphere: Target,
    /// Successively halved copies of the bright parts.
    pub bloom: Vec<Target>,
}

impl Targets {
    pub fn new(gl: &Arc<glow::Context>, size: [u32; 2], samples: i32) -> Result<Self> {
        let [w, h] = size.map(|n| n as i32);
        // SAFETY: plain object creation on the current context.
        unsafe {
            let multisampled = gl.create_framebuffer().map_err(|e| anyhow!(e))?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(multisampled));
            let renderbuffer = |format, attachment| -> Result<glow::Renderbuffer> {
                let buffer = gl.create_renderbuffer().map_err(|e| anyhow!(e))?;
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(buffer));
                gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, samples, format, w, h);
                gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, attachment, glow::RENDERBUFFER, Some(buffer));
                Ok(buffer)
            };
            let renderbuffers = [
                renderbuffer(glow::RGBA16F, glow::COLOR_ATTACHMENT0)?,
                renderbuffer(glow::DEPTH_COMPONENT24, glow::DEPTH_ATTACHMENT)?,
            ];
            check_complete(gl)?;

            let resolved = Target::new(gl, size, glow::RGBA16F)?;
            let depth = texture(gl, size, glow::DEPTH_COMPONENT24, glow::NEAREST)?;
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::DEPTH_ATTACHMENT,
                glow::TEXTURE_2D,
                Some(depth),
                0,
            );
            check_complete(gl)?;

            let halved = |level: u32| size.map(|n| (n >> level).max(1));
            Ok(Self {
                gl: gl.clone(),
                size,
                multisampled,
                renderbuffers,
                resolved,
                depth,
                atmosphere: Target::new(gl, halved(1), glow::RGBA16F)?,
                bloom: (1..=BLOOM_LEVELS)
                    .map(|level| Target::new(gl, halved(level), glow::RGBA16F))
                    .collect::<Result<_>>()?,
            })
        }
    }
}

impl Drop for Targets {
    fn drop(&mut self) {
        let gl = &self.gl;
        unsafe {
            gl.delete_framebuffer(self.multisampled);
            for buffer in self.renderbuffers {
                gl.delete_renderbuffer(buffer);
            }
            gl.delete_texture(self.depth);
            for target in self.bloom.iter().chain([&self.resolved, &self.atmosphere]) {
                gl.delete_framebuffer(target.framebuffer);
                gl.delete_texture(target.texture);
            }
        }
    }
}

impl Target {
    /// Leaves the new framebuffer bound.
    pub fn new(gl: &glow::Context, size: [u32; 2], format: u32) -> Result<Self> {
        let texture = texture(gl, size, format, glow::LINEAR)?;
        unsafe {
            let framebuffer = gl.create_framebuffer().map_err(|e| anyhow!(e))?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            check_complete(gl)?;
            Ok(Self { framebuffer, texture, size })
        }
    }
}

/// One depth image per spot light.
pub struct ShadowMaps {
    pub texture: glow::Texture,
    pub framebuffers: Vec<glow::Framebuffer>,
}

impl ShadowMaps {
    pub fn new(gl: &glow::Context, resolution: u32, layers: usize) -> Result<Self> {
        const KIND: u32 = glow::TEXTURE_2D_ARRAY;
        unsafe {
            let texture = gl.create_texture().map_err(|e| anyhow!(e))?;
            gl.bind_texture(KIND, Some(texture));
            gl.tex_image_3d(
                KIND,
                0,
                glow::DEPTH_COMPONENT24 as i32,
                resolution as i32,
                resolution as i32,
                layers as i32,
                0,
                glow::DEPTH_COMPONENT,
                glow::UNSIGNED_INT,
                PixelUnpackData::Slice(None),
            );
            set_filter(gl, KIND, glow::NEAREST);
            let framebuffers = (0..layers)
                .map(|layer| {
                    let framebuffer = gl.create_framebuffer().map_err(|e| anyhow!(e))?;
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
                    gl.framebuffer_texture_layer(
                        glow::FRAMEBUFFER,
                        glow::DEPTH_ATTACHMENT,
                        Some(texture),
                        0,
                        layer as i32,
                    );
                    gl.draw_buffer(glow::NONE);
                    gl.read_buffer(glow::NONE);
                    check_complete(gl)?;
                    Ok(framebuffer)
                })
                .collect::<Result<_>>()?;
            Ok(Self { texture, framebuffers })
        }
    }
}

fn texture(gl: &glow::Context, size: [u32; 2], format: u32, filter: u32) -> Result<glow::Texture> {
    let (layout, kind) = match format {
        glow::DEPTH_COMPONENT24 => (glow::DEPTH_COMPONENT, glow::UNSIGNED_INT),
        _ => (glow::RGBA, glow::FLOAT),
    };
    unsafe {
        let texture = gl.create_texture().map_err(|e| anyhow!(e))?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            format as i32,
            size[0] as i32,
            size[1] as i32,
            0,
            layout,
            kind,
            PixelUnpackData::Slice(None),
        );
        set_filter(gl, glow::TEXTURE_2D, filter);
        Ok(texture)
    }
}

unsafe fn set_filter(gl: &glow::Context, kind: u32, filter: u32) {
    for (parameter, value) in [
        (glow::TEXTURE_MIN_FILTER, filter),
        (glow::TEXTURE_MAG_FILTER, filter),
        (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
        (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
    ] {
        gl.tex_parameter_i32(kind, parameter, value as i32);
    }
}

unsafe fn check_complete(gl: &glow::Context) -> Result<()> {
    let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
    ensure!(status == glow::FRAMEBUFFER_COMPLETE, "incomplete framebuffer: {status:#x}");
    Ok(())
}

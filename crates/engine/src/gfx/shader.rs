//! Shader compilation and uniform access.

use std::sync::Arc;

use anyhow::{anyhow, bail, Result};
use glam::{Mat4, Vec2};
use glow::HasContext;

const HEADER: &str = "#version 330 core\n";

pub struct Program {
    gl: Arc<glow::Context>,
    handle: glow::Program,
}

impl Program {
    /// Each stage is the concatenation of several sources, so that they can share code.
    pub fn new(gl: &Arc<glow::Context>, vertex: &[&str], fragment: &[&str]) -> Result<Self> {
        // SAFETY: plain object creation on the current context.
        unsafe {
            let handle = gl.create_program().map_err(|e| anyhow!(e))?;
            for (kind, sources) in [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)] {
                let shader = gl.create_shader(kind).map_err(|e| anyhow!(e))?;
                gl.shader_source(shader, &(HEADER.to_owned() + &sources.concat()));
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    bail!("shader does not compile:\n{}", gl.get_shader_info_log(shader));
                }
                gl.attach_shader(handle, shader);
                gl.delete_shader(shader);
            }
            gl.link_program(handle);
            if !gl.get_program_link_status(handle) {
                bail!("program does not link:\n{}", gl.get_program_info_log(handle));
            }
            Ok(Self { gl: gl.clone(), handle })
        }
    }

    pub fn bind(&self) -> &Self {
        unsafe { self.gl.use_program(Some(self.handle)) };
        self
    }

    pub fn bind_block(&self, name: &str, binding: u32) {
        unsafe {
            if let Some(index) = self.gl.get_uniform_block_index(self.handle, name) {
                self.gl.uniform_block_binding(self.handle, index, binding);
            }
        }
    }

    fn location(&self, name: &str) -> Option<glow::UniformLocation> {
        unsafe { self.gl.get_uniform_location(self.handle, name) }
    }

    pub fn set_i32(&self, name: &str, value: i32) -> &Self {
        unsafe { self.gl.uniform_1_i32(self.location(name).as_ref(), value) };
        self
    }

    pub fn set_f32(&self, name: &str, value: f32) -> &Self {
        unsafe { self.gl.uniform_1_f32(self.location(name).as_ref(), value) };
        self
    }

    pub fn set_vec2(&self, name: &str, v: Vec2) -> &Self {
        unsafe { self.gl.uniform_2_f32(self.location(name).as_ref(), v.x, v.y) };
        self
    }

    pub fn set_mat4(&self, name: &str, m: &Mat4) -> &Self {
        let columns = m.to_cols_array();
        unsafe { self.gl.uniform_matrix_4_f32_slice(self.location(name).as_ref(), false, &columns) };
        self
    }
}

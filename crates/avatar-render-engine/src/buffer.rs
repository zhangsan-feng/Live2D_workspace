//! Reusable dynamic vertex/index buffers and typed uniform buffers.

use std::marker::PhantomData;

use bytemuck::Pod;

use crate::{context::EngineContext, wgpu};

/// Growable GPU buffer for per-frame deformed vertex/index uploads.
pub struct DynamicBuffer {
    label: String,
    usage: wgpu::BufferUsages,
    buffer: wgpu::Buffer,
    capacity_bytes: u64,
}

impl DynamicBuffer {
    pub fn new(
        ctx: &EngineContext<'_>,
        label: impl Into<String>,
        usage: wgpu::BufferUsages,
        initial_capacity_bytes: u64,
    ) -> Self {
        let label = label.into();
        let cap = initial_capacity_bytes.max(64);
        let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(&label),
            size: cap,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            label,
            usage,
            buffer,
            capacity_bytes: cap,
        }
    }

    /// Writes `data` into the GPU buffer, reallocating geometrically if needed.
    pub fn write<T: Pod>(&mut self, ctx: &EngineContext<'_>, data: &[T]) {
        let bytes = bytemuck::cast_slice(data);
        let needed = bytes.len() as u64;
        if needed == 0 {
            return;
        }
        if needed > self.capacity_bytes {
            let new_cap = needed.next_power_of_two().max(self.capacity_bytes * 2);
            self.buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&self.label),
                size: new_cap,
                usage: self.usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.capacity_bytes = new_cap;
        }
        ctx.queue.write_buffer(&self.buffer, 0, bytes);
    }

    pub fn raw(&self) -> &wgpu::Buffer {
        &self.buffer
    }
}

/// Typed `wgpu::Buffer` wrapper for uniform structs implementing [`bytemuck::Pod`].
pub struct UniformBuffer<T: Pod> {
    buffer: wgpu::Buffer,
    _marker: PhantomData<T>,
}

impl<T: Pod> UniformBuffer<T> {
    pub fn new(ctx: &EngineContext<'_>, label: &str, initial: &T) -> Self {
        let size = std::mem::size_of::<T>() as u64;
        let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: size.max(16),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        ctx.queue
            .write_buffer(&buffer, 0, bytemuck::bytes_of(initial));
        Self {
            buffer,
            _marker: PhantomData,
        }
    }

    pub fn write(&self, ctx: &EngineContext<'_>, value: &T) {
        ctx.queue
            .write_buffer(&self.buffer, 0, bytemuck::bytes_of(value));
    }

    pub fn raw(&self) -> &wgpu::Buffer {
        &self.buffer
    }

    pub fn as_entire_binding(&self) -> wgpu::BindingResource<'_> {
        self.buffer.as_entire_binding()
    }
}

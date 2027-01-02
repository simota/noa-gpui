use noa_gpui_scene::ImageId;

/// Part of an image in its own pixels: what [`crate::Renderer::update_image`] replaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ImageRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl ImageRect {
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// # Panics
    ///
    /// Unless the rectangle lies inside an image of `width` by `height` and `rgba` holds
    /// exactly its pixels.
    pub(crate) fn check(self, (width, height): (u32, u32), rgba: &[u8]) {
        let inside = |start: u32, len: u32, end: u32| {
            start.checked_add(len).is_some_and(|reach| reach <= end)
        };
        assert!(
            inside(self.x, self.width, width) && inside(self.y, self.height, height),
            "{self:?} is not inside an image of {width}x{height}"
        );
        check_pixels(self.width, self.height, rgba);
    }
}

pub(crate) fn check_pixels(width: u32, height: u32, rgba: &[u8]) {
    assert_eq!(
        rgba.len(),
        width as usize * height as usize * 4,
        "image data must be tightly packed RGBA8"
    );
}

pub(crate) struct GpuImage {
    texture: wgpu::Texture,
    pub bind_group: wgpu::BindGroup,
    pub width: u32,
    pub height: u32,
}

pub(crate) struct ImageStore {
    images: Vec<GpuImage>,
    sampler: wgpu::Sampler,
    /// Texture format: sRGB when the target is sRGB, so sampled values are linear.
    format: wgpu::TextureFormat,
}

impl ImageStore {
    pub fn new(device: &wgpu::Device, srgb_output: bool) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("image sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            images: Vec::new(),
            sampler,
            format: if srgb_output {
                wgpu::TextureFormat::Rgba8UnormSrgb
            } else {
                wgpu::TextureFormat::Rgba8Unorm
            },
        }
    }

    pub fn create(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> ImageId {
        check_size(device, width, height, rgba);
        let image = self.upload(device, queue, layout, width, height, rgba);
        self.images.push(image);
        ImageId(self.images.len() as u32 - 1)
    }

    /// Give image `id` other pixels, of any size. A new size needs a new texture.
    pub fn replace(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        layout: &wgpu::BindGroupLayout,
        id: ImageId,
        (width, height): (u32, u32),
        rgba: &[u8],
    ) {
        let image = self.get(id);
        if (image.width, image.height) == (width, height) {
            return self.update(queue, id, ImageRect::new(0, 0, width, height), rgba);
        }
        check_size(device, width, height, rgba);
        self.images[id.0 as usize] = self.upload(device, queue, layout, width, height, rgba);
    }

    pub fn update(&self, queue: &wgpu::Queue, id: ImageId, rect: ImageRect, rgba: &[u8]) {
        let image = self.get(id);
        rect.check((image.width, image.height), rgba);
        if rgba.is_empty() {
            return;
        }
        write(queue, &image.texture, rect, rgba);
    }

    /// An image that is not kept here.
    pub fn upload(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> GpuImage {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("image"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        write(queue, &texture, ImageRect::new(0, 0, width, height), rgba);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("image bind group"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });

        GpuImage {
            texture,
            bind_group,
            width,
            height,
        }
    }

    /// # Panics
    /// If `id` was not created by this store.
    pub fn get(&self, id: ImageId) -> &GpuImage {
        &self.images[id.0 as usize]
    }
}

fn check_size(device: &wgpu::Device, width: u32, height: u32, rgba: &[u8]) {
    check_pixels(width, height, rgba);
    let max = device.limits().max_texture_dimension_2d;
    assert!(
        width <= max && height <= max,
        "image {width}x{height} exceeds the device limit of {max}"
    );
}

fn write(queue: &wgpu::Queue, texture: &wgpu::Texture, rect: ImageRect, rgba: &[u8]) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: rect.x,
                y: rect.y,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(rect.width * 4),
            rows_per_image: Some(rect.height),
        },
        wgpu::Extent3d {
            width: rect.width,
            height: rect.height,
            depth_or_array_layers: 1,
        },
    );
}

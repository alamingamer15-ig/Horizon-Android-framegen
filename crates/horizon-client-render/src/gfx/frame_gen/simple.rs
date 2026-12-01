//! Small two-frame interpolation prototype.
//!
//! This is deliberately separate from the FSR 3.1 path. It estimates one motion
//! vector per output pixel with a 7x7 search, then writes a halfway frame.
//! The GLES renderer captures consecutive world-colour frames and composites the
//! midpoint into the current presentation. A separate display scheduler is still
//! required to present both real and generated frames at 2x cadence.

pub struct SimpleFrameGen {
    size: [u32; 2],
    input_format: wgpu::TextureFormat,
    previous_texture: wgpu::Texture,
    previous_view: wgpu::TextureView,
    has_previous: bool,
    _motion: wgpu::Texture,
    motion_view: wgpu::TextureView,
    _output: wgpu::Texture,
    output_view: wgpu::TextureView,
    motion_pipeline: wgpu::ComputePipeline,
    interpolation_pipeline: wgpu::ComputePipeline,
}

fn make_texture(
    device: &wgpu::Device,
    label: &str,
    size: [u32; 2],
    format: wgpu::TextureFormat,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size[0].max(1),
            height: size[1].max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    (texture, view)
}

fn make_history_texture(
    device: &wgpu::Device,
    size: [u32; 2],
    format: wgpu::TextureFormat,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Simple frame generation previous world"),
        size: wgpu::Extent3d {
            width: size[0].max(1),
            height: size[1].max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    (texture, view)
}

fn compute_pipeline(
    device: &wgpu::Device,
    label: &'static str,
    source: &'static str,
    entry: &'static str,
) -> wgpu::ComputePipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: None,
        module: &module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

impl SimpleFrameGen {
    /// Creates output and motion textures for a fixed display size.
    ///
    /// Motion vectors use RGBA16Float; the reconstructed colour uses RGBA8Unorm.
    /// The caller must check storage support for both formats before construction.
    pub fn new(
        device: &wgpu::Device,
        size: [u32; 2],
        input_format: wgpu::TextureFormat,
    ) -> Self {
        let (previous_texture, previous_view) = make_history_texture(device, size, input_format);
        let (motion, motion_view) = make_texture(
            device,
            "Simple frame generation motion vectors",
            size,
            wgpu::TextureFormat::Rgba16Float,
        );
        let (output, output_view) = make_texture(
            device,
            "Simple interpolated frame",
            size,
            wgpu::TextureFormat::Rgba8Unorm,
        );
        Self {
            size,
            input_format,
            previous_texture,
            previous_view,
            has_previous: false,
            _motion: motion,
            motion_view,
            _output: output,
            output_view,
            motion_pipeline: compute_pipeline(
                device,
                "Simple motion estimation",
                include_str!("frame_gen/simple_motion.wgsl"),
                "estimate_motion",
            ),
            interpolation_pipeline: compute_pipeline(
                device,
                "Simple frame interpolation",
                include_str!("frame_gen/simple_interpolation.wgsl"),
                "interpolate_frame",
            ),
        }
    }

    /// Captures the first frame, then generates a midpoint for each subsequent
    /// frame. The source texture must have COPY_SRC usage and match the configured
    /// size and input format. The returned midpoint is composited in place of the
    /// current world image; this prototype does not yet schedule an extra present.
    pub fn process(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        current_texture: &wgpu::Texture,
        current_view: &wgpu::TextureView,
    ) -> Option<&wgpu::TextureView> {
        let ready = self.has_previous;
        if ready {
            self.dispatch(device, encoder, &self.previous_view, current_view);
        }
        encoder.copy_texture_to_texture(
            current_texture.as_image_copy(),
            self.previous_texture.as_image_copy(),
            wgpu::Extent3d {
                width: self.size[0],
                height: self.size[1],
                depth_or_array_layers: 1,
            },
        );
        self.has_previous = true;
        if ready { Some(&self.output_view) } else { None }
    }

    /// Encodes motion estimation followed by halfway-frame interpolation.
    ///
    /// The inputs must be same-sized, single-sampled colour texture views matching
    /// the configured display size.
    pub fn dispatch(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        previous: &wgpu::TextureView,
        current: &wgpu::TextureView,
    ) {
        let motion_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Simple motion estimation bindings"),
            layout: &self.motion_pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(previous),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(current),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&self.motion_view),
                },
            ],
        });

        let interpolation_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Simple interpolation bindings"),
            layout: &self.interpolation_pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(previous),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(current),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&self.motion_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&self.output_view),
                },
            ],
        });

        let groups = (self.size[0].div_ceil(16), self.size[1].div_ceil(16));
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Simple motion estimation"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.motion_pipeline);
            pass.set_bind_group(0, &motion_group, &[]);
            pass.dispatch_workgroups(groups.0, groups.1, 1);
        }
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Simple frame interpolation"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.interpolation_pipeline);
            pass.set_bind_group(0, &interpolation_group, &[]);
            pass.dispatch_workgroups(groups.0, groups.1, 1);
        }
    }

    /// Discards temporal history after a scene change or unsupported render path.
    pub fn reset(&mut self) {
        self.has_previous = false;
    }

    /// Whether the cached textures match a new world target.
    pub fn matches(&self, size: [u32; 2], input_format: wgpu::TextureFormat) -> bool {
        self.size == size && self.input_format == input_format
    }

    /// The generated halfway frame, in RGBA8Unorm.
    pub fn output(&self) -> &wgpu::TextureView {
        &self.output_view
    }

    /// The per-pixel motion vectors, in RGBA16Float. XY are pixel offsets
    /// from the current frame to the matching location in the previous frame.
    pub fn motion_vectors(&self) -> &wgpu::TextureView {
        &self.motion_view
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn motion_shader_validates() {
        let module = naga::front::wgsl::parse_str(include_str!("frame_gen/simple_motion.wgsl"))
            .expect("motion WGSL should parse");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("motion WGSL should validate");
    }

    #[test]
    fn interpolation_shader_validates() {
        let module =
            naga::front::wgsl::parse_str(include_str!("frame_gen/simple_interpolation.wgsl"))
                .expect("interpolation WGSL should parse");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("interpolation WGSL should validate");
    }
}

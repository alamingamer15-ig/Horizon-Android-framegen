//! Small two-frame interpolation prototype.
//!
//! This is deliberately separate from the FSR 3.1 path. It estimates one motion
//! vector per output pixel with a 7x7 search, then writes a halfway frame.
//! It is not wired into presentation yet: the renderer must supply two consecutive
//! world-colour frames and schedule the generated output between real presents.

pub struct SimpleFrameGen {
    size: [u32; 2],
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
    /// Both internal textures use RGBA16Float so the prototype does not depend
    /// on RG-only storage-image support. The caller must check that the selected
    /// adapter supports RGBA16Float storage textures before constructing this.
    pub fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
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
            wgpu::TextureFormat::Rgba16Float,
        );
        Self {
            size,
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

    /// Encodes motion estimation followed by halfway-frame interpolation.
    ///
    /// The inputs must be same-sized, single-sampled colour textures matching
    /// the configured display size.
    pub fn dispatch(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        previous: &wgpu::TextureView,
        current: &wgpu::TextureView,
    ) {
        let previous_size = previous.texture().size();
        let current_size = current.texture().size();
        assert_eq!(
            [previous_size.width, previous_size.height],
            self.size,
            "previous frame size does not match frame generator"
        );
        assert_eq!(
            [current_size.width, current_size.height],
            self.size,
            "current frame size does not match frame generator"
        );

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

    /// The generated halfway frame, in RGBA16Float.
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

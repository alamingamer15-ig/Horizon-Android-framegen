// Per-pixel block matching. The vector points from the current pixel to
// the matching pixel in the previous frame, in display-pixel units.

@group(0) @binding(0)
var previous_frame: texture_2d<f32>;

@group(0) @binding(1)
var current_frame: texture_2d<f32>;

@group(0) @binding(2)
var motion_output: texture_storage_2d<rgba16float, write>;

fn clamp_pixel(pixel: vec2<i32>, size: vec2<i32>) -> vec2<i32> {
    return clamp(pixel, vec2<i32>(0), size - vec2<i32>(1));
}

fn luma(color: vec3<f32>) -> f32 {
    return dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@compute @workgroup_size(16, 16, 1)
fn estimate_motion(@builtin(global_invocation_id) id: vec3<u32>) {
    let size_u = textureDimensions(current_frame);
    if (id.x >= size_u.x || id.y >= size_u.y) {
        return;
    }

    let size = vec2<i32>(size_u);
    let pixel = vec2<i32>(id.xy);
    let current_luma = luma(textureLoad(current_frame, pixel, 0).rgb);

    var best_offset = vec2<i32>(0);
    var best_difference = 1.0e20;

    // Search a 7x7 neighbourhood. A pyramid search is needed for larger motion
    // and lower GPU cost.
    for (var y = -3; y <= 3; y += 1) {
        for (var x = -3; x <= 3; x += 1) {
            let offset = vec2<i32>(x, y);
            let sample_pixel = clamp_pixel(pixel + offset, size);
            let previous_luma = luma(textureLoad(previous_frame, sample_pixel, 0).rgb);
            // Prefer the smallest displacement when a flat region produces ties.
            let displacement_penalty = f32(x * x + y * y) * 0.00001;
            let difference = abs(current_luma - previous_luma) + displacement_penalty;
            if (difference < best_difference) {
                best_difference = difference;
                best_offset = offset;
            }
        }
    }

    textureStore(
        motion_output,
        pixel,
        vec4<f32>(vec2<f32>(best_offset), 0.0, 1.0)
    );
}

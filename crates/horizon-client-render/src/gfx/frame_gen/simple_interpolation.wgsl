// Reconstructs the halfway image from the current-to-previous motion field.

@group(0) @binding(0)
var previous_frame: texture_2d<f32>;

@group(0) @binding(1)
var current_frame: texture_2d<f32>;

@group(0) @binding(2)
var motion_vectors: texture_2d<f32>;

@group(0) @binding(3)
var interpolated_output: texture_storage_2d<rgba16float, write>;

fn clamp_position(position: vec2<f32>, size: vec2<i32>) -> vec2<i32> {
    let maximum = vec2<f32>(size - vec2<i32>(1));
    let bounded = clamp(position, vec2<f32>(0.0), maximum);
    return vec2<i32>(floor(bounded + vec2<f32>(0.5)));
}

@compute @workgroup_size(16, 16, 1)
fn interpolate_frame(@builtin(global_invocation_id) id: vec3<u32>) {
    let size_u = textureDimensions(current_frame);
    if (id.x >= size_u.x || id.y >= size_u.y) {
        return;
    }

    let size = vec2<i32>(size_u);
    let pixel = vec2<i32>(id.xy);
    let flow = textureLoad(motion_vectors, pixel, 0).xy;

    // flow maps a current-frame pixel to its previous-frame location.
    let previous_position = vec2<f32>(pixel) + flow * 0.5;
    let current_position = vec2<f32>(pixel) - flow * 0.5;
    let previous_pixel = clamp_position(previous_position, size);
    let current_pixel = clamp_position(current_position, size);

    let color_previous = textureLoad(previous_frame, previous_pixel, 0);
    let color_current = textureLoad(current_frame, current_pixel, 0);

    // If the warped samples disagree, prefer the current frame to limit
    // obvious double images around disocclusions.
    let disagreement = length(color_previous.rgb - color_current.rgb);
    let confidence = 1.0 - clamp(disagreement * 2.0, 0.0, 1.0);
    let blended = mix(
        color_current,
        mix(color_previous, color_current, 0.5),
        confidence
    );

    textureStore(interpolated_output, pixel, blended);
}

// Procedural 2D canvas grid. Draws minor/major lines with spacing that adapts
// to zoom, plus highlighted world axes. Computed per pixel from a full-screen
// triangle, so it costs no geometry at any zoom level.

struct Grid {
    // World point at the view centre (metres).
    center: vec2<f32>,
    // View size in physical pixels.
    view_size: vec2<f32>,
    pixels_per_metre: f32,
    // Minor line spacing in metres (major = 10 × minor).
    minor: f32,
    _pad: vec2<f32>,
    background: vec4<f32>,
    minor_color: vec4<f32>,
    major_color: vec4<f32>,
};

@group(0) @binding(0) var<uniform> grid: Grid;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 1.0, 1.0);
}

// Coverage of a 1-pixel line for grid spacing `s` at world coordinate `w`.
fn line_cov(w: vec2<f32>, s: f32) -> f32 {
    let px = 1.0 / grid.pixels_per_metre;
    let d = abs(w - s * round(w / s)) / px; // distance to nearest line in pixels
    let c = clamp(1.0 - d, vec2<f32>(0.0), vec2<f32>(1.0));
    return max(c.x, c.y);
}

@fragment
fn fs_main(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let d = frag.xy - grid.view_size * 0.5;
    let w = grid.center + vec2<f32>(d.x, -d.y) / grid.pixels_per_metre;

    var color = grid.background;
    color = mix(color, grid.minor_color, line_cov(w, grid.minor) * grid.minor_color.a);
    color = mix(color, grid.major_color, line_cov(w, grid.minor * 10.0) * grid.major_color.a);

    // World axes: X red, Y green.
    let px = 1.0 / grid.pixels_per_metre;
    let ax = clamp(1.5 - abs(w.y) / px, 0.0, 1.0);
    let ay = clamp(1.5 - abs(w.x) / px, 0.0, 1.0);
    color = mix(color, vec4<f32>(0.75, 0.25, 0.25, 1.0), ax * 0.8);
    color = mix(color, vec4<f32>(0.25, 0.65, 0.30, 1.0), ay * 0.8);
    return vec4<f32>(color.rgb, 1.0);
}

// Lit mesh shader for the 3D viewport.
// Key light (Lambert + Blinn-Phong), hemispheric ambient, two-sided shading
// so that open garments look right from inside.

struct Globals {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    // xyz: unit direction from the surface towards the light.
    light_dir: vec4<f32>,
};

struct Model {
    model: mat4x4<f32>,
    // Linear RGB + alpha.
    color: vec4<f32>,
    back: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var<uniform> model: Model;

struct VsIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    let world = model.model * vec4<f32>(in.position, 1.0);
    var out: VsOut;
    out.clip = globals.view_proj * world;
    out.world_pos = world.xyz;
    // Uniform scale + rotation only, so the model matrix transforms normals.
    out.normal = (model.model * vec4<f32>(in.normal, 0.0)).xyz;
    return out;
}

@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var n = normalize(in.normal);
    if (!front) {
        n = -n;
    }
    let v = normalize(globals.eye.xyz - in.world_pos);
    let l = globals.light_dir.xyz;
    let h = normalize(l + v);
    let base = select(model.back.rgb, model.color.rgb, front);

    let diffuse = max(dot(n, l), 0.0);
    let spec = pow(max(dot(n, h), 0.0), 48.0) * 0.12;
    let sky = vec3<f32>(0.32, 0.35, 0.40);
    let ground = vec3<f32>(0.12, 0.11, 0.10);
    let ambient = mix(ground, sky, n.y * 0.5 + 0.5);
    let rim = pow(1.0 - max(dot(n, v), 0.0), 3.0) * 0.08;

    let color = base * (ambient + diffuse * vec3<f32>(0.95, 0.92, 0.88)) + vec3<f32>(spec + rim);
    return vec4<f32>(color, model.color.a);
}

// Zero alpha leaves the existing colour untouched under source-over blending.
@fragment
fn fs_depth() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}

@fragment
fn fs_wire() -> @location(0) vec4<f32> {
    return vec4<f32>(0.025, 0.035, 0.05, 0.78);
}

@vertex
fn vs_wire(in: VsIn) -> @builtin(position) vec4<f32> {
    var p = globals.view_proj * (model.model * vec4<f32>(in.position, 1.0));
    // A small clip-space offset keeps coplanar edges visible on line lists.
    p.z -= 0.000002 * p.w;
    return p;
}

//! Headless GPU tests: render real frames offscreen and inspect pixels.
//!
//! They need a wgpu adapter. A software one (Mesa lavapipe, SwiftShader,
//! WARP) is enough. Without any adapter the tests print a notice and pass, so
//! machines without GPU drivers can still run `cargo test`. Set
//! `OXY_REQUIRE_GPU=1` to make a missing adapter a failure (used in CI).

use std::sync::{Mutex, MutexGuard, PoisonError};

use oxy_math::{DVec2, Vec3};
use oxy_mesh::primitives;
use oxy_render::{Camera2d, Canvas2d, OrbitCamera, Shape2d, ViewTarget, Viewport3d, wgpu};

/// Tests take turns. Each one starts and stops a Vulkan driver, and doing
/// that on several threads at once has crashed Mesa's software driver in CI.
/// The editor only ever uses one device.
static TURN: Mutex<()> = Mutex::new(());

/// A device, held until the returned guard is dropped (bind it first, so it
/// goes last).
fn device() -> Option<(MutexGuard<'static, ()>, wgpu::Device, wgpu::Queue)> {
    // A failed test must not fail the ones after it.
    let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        ..Default::default()
    }));
    let adapter = match adapter {
        Ok(a) => a,
        Err(e) => {
            assert!(
                std::env::var_os("OXY_REQUIRE_GPU").is_none(),
                "no wgpu adapter: {e}"
            );
            eprintln!("skipping GPU test: no wgpu adapter ({e})");
            return None;
        }
    };
    eprintln!("adapter: {:?}", adapter.get_info().name);
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .expect("request device");
    Some((turn, device, queue))
}

fn pixel(px: &[[u8; 4]], w: u32, x: u32, y: u32) -> [u8; 4] {
    px[(y * w + x) as usize]
}

fn differs(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).any(|(x, y)| x.abs_diff(y) > 8)
}

#[test]
fn viewport_renders_mesh_in_centre_and_background_in_corner() {
    let Some((_turn, device, queue)) = device() else {
        return;
    };
    let (w, h) = (128, 96);
    let target = ViewTarget::new(&device, w, h);
    let mut viewport = Viewport3d::new(&device);
    viewport.show_grid = false;
    viewport.add_mesh(
        &device,
        &primitives::uv_sphere(0.5, 32, 16),
        [0.8, 0.3, 0.2, 1.0],
    );
    let mut camera = OrbitCamera::default();
    camera.frame(viewport.bounds());

    let mut encoder = device.create_command_encoder(&Default::default());
    viewport.render(&queue, &mut encoder, &target, &camera);
    queue.submit([encoder.finish()]);
    let px = target.read_pixels(&device, &queue);

    let corner = pixel(&px, w, 1, 1);
    let centre = pixel(&px, w, w / 2, h / 2);
    assert!(
        differs(corner, centre),
        "corner {corner:?} centre {centre:?}"
    );
    // The sphere is reddish.
    assert!(centre[0] > centre[1] && centre[0] > centre[2], "{centre:?}");
}

#[test]
fn canvas_renders_filled_shape() {
    let Some((_turn, device, queue)) = device() else {
        return;
    };
    let (w, h) = (100, 100);
    let target = ViewTarget::new(&device, w, h);
    let mut canvas = Canvas2d::new(&device);
    canvas.set_shapes(vec![Shape2d {
        outline: vec![
            DVec2::new(-0.2, -0.2),
            DVec2::new(0.2, -0.2),
            DVec2::new(0.2, 0.2),
            DVec2::new(-0.2, 0.2),
        ],
        fill: [0.1, 0.6, 0.9, 1.0],
        stroke: [1.0, 1.0, 1.0, 1.0],
        stroke_px: 2.0,
    }]);
    // 1 m spans 100 px, so the 0.4 m square covers the central 40 px.
    let camera = Camera2d {
        center: DVec2::ZERO,
        pixels_per_metre: 100.0,
    };

    let mut encoder = device.create_command_encoder(&Default::default());
    canvas.render(&device, &queue, &mut encoder, &target, &camera);
    queue.submit([encoder.finish()]);
    let px = target.read_pixels(&device, &queue);

    let inside = pixel(&px, w, 55, 45);
    let outside = pixel(&px, w, 5, 5);
    assert!(inside[2] > 150 && inside[0] < 120, "inside {inside:?}");
    assert!(differs(inside, outside));
}

#[test]
fn resize_reports_change() {
    let Some((_turn, device, _queue)) = device() else {
        return;
    };
    let mut target = ViewTarget::new(&device, 10, 10);
    assert!(!target.resize(&device, 10, 10));
    assert!(target.resize(&device, 20, 10));
    assert_eq!(target.size(), (20, 10));
    let _ = Vec3::ZERO;
}

#[test]
fn updated_vertices_move_the_mesh() {
    let Some((_turn, device, queue)) = device() else {
        return;
    };
    let (w, h) = (96, 72);
    let target = ViewTarget::new(&device, w, h);
    let mut viewport = Viewport3d::new(&device);
    viewport.show_grid = false;
    let mesh = primitives::uv_sphere(0.5, 24, 12);
    let handle = viewport.add_mesh(&device, &mesh, [0.8, 0.3, 0.2, 1.0]);
    let mut camera = OrbitCamera::default();
    camera.frame(viewport.bounds());
    let draw = |viewport: &Viewport3d| {
        let mut encoder = device.create_command_encoder(&Default::default());
        viewport.render(&queue, &mut encoder, &target, &camera);
        queue.submit([encoder.finish()]);
        target.read_pixels(&device, &queue)
    };
    let before = draw(&viewport);
    let bg = pixel(&before, w, 1, 1);
    assert!(differs(pixel(&before, w, w / 2, h / 2), bg));
    // Move every vertex far away: the centre shows the background.
    let moved: Vec<Vec3> = mesh.positions.iter().map(|p| *p + Vec3::X * 50.0).collect();
    assert!(viewport.update_vertices(&queue, handle, &moved, &mesh.normals));
    assert!(!viewport.update_vertices(&queue, handle, &moved[1..], &mesh.normals[1..]));
    let after = draw(&viewport);
    assert!(!differs(pixel(&after, w, w / 2, h / 2), bg));
}

#[test]
fn cloth_inspection_and_translucent_body() {
    let Some((_turn, device, queue)) = device() else {
        return;
    };
    let target = ViewTarget::new(&device, 128, 128);
    let mut v = Viewport3d::new(&device);
    v.show_grid = false;
    let mut mesh = oxy_mesh::TriMesh {
        positions: vec![Vec3::new(-1., -1., 0.), Vec3::new(1., -1., 0.), Vec3::Y],
        normals: vec![Vec3::Z; 3],
        triangles: vec![[0, 1, 2]],
    };
    let red = [0.9, 0.05, 0.05, 1.];
    let green = [0.05, 0.9, 0.05, 1.];
    for p in &mut mesh.positions {
        p.z = 0.1;
    }
    let body = v.add_mesh(&device, &mesh, [0.05, 0.05, 0.9, 0.5]);
    v.set_visible(body, false);
    for p in &mut mesh.positions {
        p.z = 0.;
    }
    let cloth = v.add_cloth(&device, &mesh, red);
    v.set_face_colors(cloth, red, Some(green));
    let draw = |v: &Viewport3d, yaw| {
        let cam = OrbitCamera {
            orthographic: true,
            target: Vec3::ZERO,
            yaw,
            pitch: 0.,
            ..OrbitCamera::default()
        };
        let mut enc = device.create_command_encoder(&Default::default());
        v.render(&queue, &mut enc, &target, &cam);
        queue.submit([enc.finish()]);
        target.read_pixels(&device, &queue)
    };
    let front = draw(&v, 0.);
    let a = pixel(&front, 128, 64, 64);
    let b = pixel(&draw(&v, std::f32::consts::PI), 128, 64, 64);
    assert!(a[0] > a[1] && b[1] > b[0]);
    v.wireframe = true;
    assert!(
        draw(&v, 0.)
            .iter()
            .zip(&front)
            .filter(|(x, y)| differs(**x, **y))
            .count()
            > 20
    );
    v.set_visible(body, true);
    let mixed = pixel(&draw(&v, 0.), 128, 64, 64);
    assert!(mixed[2] > a[2] && mixed[0] > mixed[1]);
}

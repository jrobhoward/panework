// Ten by ten by ten cubes. Their corners are made here, so no vertices are needed.

struct View {
    angles: vec2f,
    aspect: f32,
}

@group(0) @binding(0) var<uniform> view: View;

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) color: vec3f,
}

const SQUARE = array<vec2f, 6>(
    vec2f(-1, -1), vec2f(1, -1), vec2f(1, 1), vec2f(-1, -1), vec2f(1, 1), vec2f(-1, 1),
);
const DISTANCE: f32 = 22.0;
const NEAR: f32 = 1.0;
const FAR: f32 = 50.0;

@vertex
fn vertex(@builtin(vertex_index) index: u32, @builtin(instance_index) cube: u32) -> Corner {
    var square = SQUARE;
    let side = index / 6u;
    let flat = square[index % 6u];
    var corner = vec3f(flat, select(-1.0, 1.0, side % 2u == 1u));
    if (side / 2u == 1u) { corner = corner.zxy; }
    if (side / 2u == 2u) { corner = corner.yzx; }

    let place = vec3f(f32(cube % 10u), f32(cube / 10u % 10u), f32(cube / 100u)) - 4.5;
    let p = corner * 0.3 + place;
    let turn = view.angles.x + 0.7;
    let tilt = view.angles.y + 0.5;
    let x = p.x * cos(turn) - p.z * sin(turn);
    let away = p.x * sin(turn) + p.z * cos(turn);
    let y = p.y * cos(tilt) - away * sin(tilt);
    let z = p.y * sin(tilt) + away * cos(tilt) + DISTANCE;

    // The whole block fits, whether the panel is wide or high.
    let zoom = 2.2 * vec2f(min(1.0, 1.0 / view.aspect), min(1.0, view.aspect));
    var result: Corner;
    result.position = vec4f(x * zoom.x, y * zoom.y, (z - NEAR) * FAR / (FAR - NEAR), z);
    result.color = (place + 4.5) / 9.0 * (0.6 + 0.2 * f32(side / 2u)) + 0.1;
    return result;
}

@fragment
fn fragment(corner: Corner) -> @location(0) vec4f {
    return vec4f(corner.color, 1.0);
}

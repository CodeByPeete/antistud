struct Frame {
    // Where right, up and away point, with the middle of the picture in w. Scaled to the picture.
    right: vec4f,
    up: vec4f,
    away: vec4f,
    // Half the size of the picture in pixels.
    half_size: vec2f,
    mode: u32,
    lit: u32,
    front: vec4f,
    back: vec4f,
    unknown: vec4f,
    held: vec4f,
}

struct Style {
    colour: vec4f,
    width: f32,
    lift: f32,
    // Zero for strokes that don't fade.
    fade: f32,
    // Bit 0: use `colour`. Bit 1: the controls decide.
    flags: u32,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> style: Style;

const EDGE_INK = 1u;
const MAIN_INK = 2u;
const KNOWN = 4u;
const CLIPPED = 8u;
const MARKED = 16u;
const INVERTED = 32u;
const FAR_END = 64u;
const OTHER_SIDE = 128u;
const CONDITIONAL = 256u;
const PREVIEW = 512u;

const SIDES = 1u;
const MARKED_BACK = 2u;
const FRONT_ONLY = 3u;

struct Instance {
    @location(8) x: vec4f,
    @location(9) y: vec4f,
    @location(10) z: vec4f,
    @location(11) main: vec4f,
    @location(12) edge: vec4f,
    @location(13) flags: u32,
}

fn placed(instance: Instance, point: vec3f) -> vec3f {
    let p = vec4f(point, 1.0);
    return vec3f(dot(instance.x, p), dot(instance.y, p), dot(instance.z, p));
}

fn projected(point: vec3f) -> vec4f {
    let p = vec4f(point, 1.0);
    return vec4f(dot(frame.right, p), dot(frame.up, p), dot(frame.away, p), 1.0);
}

fn ink(flags: u32, own: vec4f, instance: Instance) -> vec4f {
    if (flags & MAIN_INK) != 0u { return instance.main; }
    if (flags & EDGE_INK) != 0u { return instance.edge; }
    return own;
}

struct FacePoint {
    @builtin(position) position: vec4f,
    @location(0) normal: vec3f,
    @location(1) @interpolate(flat) colour: vec4f,
    @location(2) @interpolate(flat) flags: u32,
}

@vertex
fn face_vertex(
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) colour: vec4f,
    @location(3) flags: u32,
    instance: Instance,
) -> FacePoint {
    // The cofactors keep a normal at right angles to its surface, however the matrix shears, and
    // follow the direction in which its corners go around it.
    var out: FacePoint;
    let x = instance.x.xyz;
    let y = instance.y.xyz;
    let z = instance.z.xyz;
    var world = vec3f(dot(cross(y, z), normal), dot(cross(z, x), normal), dot(cross(x, y), normal));
    if (instance.flags & INVERTED) != 0u { world = -world; }
    out.position = projected(placed(instance, position));
    out.normal = vec3f(
        dot(normalize(frame.right.xyz), world),
        dot(normalize(frame.up.xyz), world),
        dot(normalize(frame.away.xyz), world),
    );
    out.colour = ink(flags, colour, instance);
    let clipped = flags & instance.flags & CLIPPED;
    out.flags = (flags & KNOWN) | clipped | ((flags | instance.flags) & (MARKED | PREVIEW)) | (flags & MAIN_INK);
    return out;
}

fn face_colour(in: FacePoint) -> vec4f {
    var normal = normalize(in.normal);
    let is_front = normal.z < 0.0;
    if !is_front { normal = -normal; }
    let known = (in.flags & KNOWN) != 0u;
    if frame.mode == FRONT_ONLY && !is_front && (in.flags & CLIPPED) != 0u && in.colour.a == 1.0 { discard; }

    var colour = in.colour.rgb;
    if frame.mode == SIDES {
        if !known { colour = frame.unknown.rgb; }
        else if is_front { colour = frame.front.rgb; }
        else { colour = frame.back.rgb; }
    }
    if frame.mode == MARKED_BACK {
        if !known { colour = frame.unknown.rgb; }
        else if !is_front { colour = frame.back.rgb; }
    }
    var light = 1.0;
    var shine = 0.0;
    var diffuse = 1.0;
    if frame.lit != 0u {
        let sun = normalize(vec3f(-0.42, 0.62, -0.66));
        diffuse = max(dot(normal, sun), 0.0);
        light = 0.62 + 0.46 * diffuse + 0.22 * max(dot(normal, normalize(vec3f(0.7, 0.1, -0.5))), 0.0);
        shine = 0.18 * pow(max(dot(normal, normalize(sun + vec3f(0.0, 0.0, -1.0))), 0.0), 36.0);
        colour = mix(colour, vec3f(1.0), 0.05);
    }
    if (in.flags & MARKED) != 0u {
        // Before it exists, what has a colour of its own shows a little of it, such as letters on their background.
        let has_own = (in.flags & PREVIEW) != 0u && (in.flags & MAIN_INK) == 0u;
        let marked = mix(frame.held.rgb, in.colour.rgb, select(0.0, 0.4, has_own));
        return vec4f(marked * (0.82 + 0.2 * diffuse), max(in.colour.a, 0.8));
    }
    return vec4f(colour * light + shine, in.colour.a);
}

@fragment
fn solid_face(in: FacePoint) -> @location(0) vec4f {
    let colour = face_colour(in);
    if colour.a < 1.0 { discard; }
    return colour;
}

@fragment
fn clear_face(in: FacePoint) -> @location(0) vec4f {
    let colour = face_colour(in);
    if colour.a >= 1.0 { discard; }
    return vec4f(min(colour.rgb, vec3f(1.0)) * colour.a, colour.a);
}

struct StrokePoint {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) colour: vec4f,
    // Pixels along the stroke from its near end, and across from its middle.
    @location(1) at: vec2f,
    @location(2) @interpolate(flat) length: f32,
    @location(3) strength: f32,
}

@vertex
fn stroke_vertex(
    @location(0) start: vec3f,
    @location(1) end: vec3f,
    @location(2) control_a: vec3f,
    @location(3) control_b: vec3f,
    @location(4) colour: vec4f,
    @location(5) flags: u32,
    instance: Instance,
) -> StrokePoint {
    let start_placed = placed(instance, start);
    let end_placed = placed(instance, end);
    let a = projected(start_placed);
    let b = projected(end_placed);
    let way = (b.xy - a.xy) * frame.half_size;
    let length = length(way);
    var along = vec2f(1.0, 0.0);
    if length > 1e-4 { along = way / length; }
    let across = vec2f(-along.y, along.x);

    var out: StrokePoint;
    if (style.flags & 2u) != 0u && (flags & CONDITIONAL) != 0u {
        let c = (projected(placed(instance, control_a)).xy - a.xy) * frame.half_size;
        let d = (projected(placed(instance, control_b)).xy - a.xy) * frame.half_size;
        if dot(c, across) * dot(d, across) < -1e-6 {
            out.position = vec4f(2.0, 2.0, 2.0, 1.0);
            return out;
        }
    }
    let is_far = (flags & FAR_END) != 0u;
    let half_width = style.width * 0.5;
    // One more pixel around for a soft border.
    let reach = half_width + 1.0;
    let side = select(-reach, reach, (flags & OTHER_SIDE) != 0u);
    let beyond = select(-reach, reach, is_far);
    let corner = select(a, b, is_far);
    out.position = corner;
    let shift = (along * beyond + across * side) / frame.half_size;
    out.position.x += shift.x;
    out.position.y += shift.y;
    out.position.z = max(out.position.z - style.lift, 0.0);
    out.at = vec2f(select(0.0, length, is_far) + beyond, side);
    out.length = length;
    out.colour = ink(flags, colour, instance);
    if (style.flags & 1u) != 0u { out.colour = style.colour; }
    out.strength = 1.0;
    if style.fade > 0.0 {
        let place = select(start_placed, end_placed, is_far);
        out.strength = 1.0 - smoothstep(style.fade * 0.25, style.fade, length_xz(place));
    }
    return out;
}

fn length_xz(point: vec3f) -> f32 {
    return length(point.xz);
}

@fragment
fn stroke_colour(in: StrokePoint) -> @location(0) vec4f {
    // The distance to the stroke, whose ends are round.
    let beside = vec2f(max(max(-in.at.x, in.at.x - in.length), 0.0), in.at.y);
    let half_width = style.width * 0.5;
    let cover = clamp(half_width + 0.5 - length(beside), 0.0, 1.0) * min(style.width, 1.0);
    let alpha = in.colour.a * cover * in.strength;
    if alpha < 0.004 { discard; }
    return vec4f(in.colour.rgb * alpha, alpha);
}

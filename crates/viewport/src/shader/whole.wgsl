// What covers a whole picture or a whole view.

struct Sheet {
    // How far a pixel is along the two directions of the sheet: times its place, plus z.
    across: vec4f,
    along: vec4f,
    colour: vec4f,
    // The lowest and the highest place of the shadow.
    shadow: vec4f,
    step: f32,
    circles: f32,
    // Zero for sheets that don't fade.
    fade: f32,
    width: f32,
    softness: f32,
    strength: f32,
    strong: u32,
}

@group(0) @binding(0) var<uniform> sheet: Sheet;
@group(0) @binding(0) var picture: texture_2d<f32>;

@vertex
fn whole_vertex(@builtin(vertex_index) at: u32) -> @builtin(position) vec4f {
    // One triangle that is larger than the picture.
    return vec4f(f32(at & 1u) * 4.0 - 1.0, f32(at >> 1u) * 4.0 - 1.0, 0.5, 1.0);
}

@fragment
fn whole_picture(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return textureLoad(picture, vec2i(at.xy), 0);
}

@fragment
fn left_eye(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let colour = textureLoad(picture, vec2i(at.xy), 0);
    // Its brightness, as a red part would be black for the other eye.
    return vec4f(dot(colour.rgb, vec3f(0.3, 0.59, 0.11)), 0.0, 0.0, colour.a);
}

@fragment
fn right_eye(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let colour = textureLoad(picture, vec2i(at.xy), 0);
    return vec4f(0.0, colour.gba);
}

fn stroke_cover(distance: f32, width: f32) -> f32 {
    return clamp(width * 0.5 + 0.5 - distance, 0.0, 1.0) * min(width, 1.0);
}

fn line_cover(at: f32, way: vec2f) -> f32 {
    let number = round(at / sheet.step);
    let pixels = sheet.step / length(way);
    var width = sheet.width;
    var room = pixels;
    if sheet.strong != 0u && i32(number) % i32(sheet.strong) == 0 {
        width *= 2.0;
        room *= f32(sheet.strong);
    }
    // Lines close together would become a grey surface.
    return stroke_cover(abs(at / sheet.step - number) * pixels, width) * smoothstep(2.0, 8.0, room);
}

@fragment
fn sheet_colour(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let pixel = vec3f(position.xy, 1.0);
    let at = vec2f(dot(sheet.across.xyz, pixel), dot(sheet.along.xyz, pixel));
    var cover = max(line_cover(at.x, sheet.across.xy), line_cover(at.y, sheet.along.xy));
    if sheet.circles > 0.0 {
        let inside = (fract(at / sheet.step) - 0.5) * sheet.step;
        let away = max(length(inside), 1e-4);
        let growth = length(inside.x * sheet.across.xy + inside.y * sheet.along.xy) / away;
        let pixels = sheet.step / max(length(sheet.across.xy), length(sheet.along.xy));
        cover = max(cover, stroke_cover(abs(away - sheet.circles) / growth, sheet.width) * smoothstep(4.0, 12.0, pixels));
    }
    cover *= sheet.colour.a;
    if sheet.fade > 0.0 { cover *= 1.0 - smoothstep(sheet.fade * 0.25, sheet.fade, length(at)); }
    var shadow = 0.0;
    if sheet.strength > 0.0 {
        let beyond = max(max(sheet.shadow.xy - at, at - sheet.shadow.zw), vec2f(0.0)) / sheet.softness;
        shadow = sheet.strength * exp(-dot(beyond, beyond));
    }
    return vec4f(sheet.colour.rgb * cover, cover + shadow * (1.0 - cover));
}

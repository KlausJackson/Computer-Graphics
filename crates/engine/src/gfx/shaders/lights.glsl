// Light data and shadow lookups shared by the surface and the atmosphere shader.
// Mirrors `GpuLights` in renderer.rs.

const int MAX_SPOTS = 8;
const int MAX_GLOWS = 24;
const float SHADOW_NEAR = 0.2;
const float SHADOW_TEXEL = 1.0 / float(SHADOW_RESOLUTION);
const float PI = 3.14159265;

struct Spot {
    mat4 view_projection;
    vec4 position_range;
    vec4 direction_outer;
    vec4 color_inner;
    vec4 parameters; // source radius, haze, tan(half fov)
};

layout(std140) uniform Lights {
    Spot spots[MAX_SPOTS];
    vec4 glow_position_range[MAX_GLOWS];
    vec4 glow_color[MAX_GLOWS];
    vec4 ambient_sky;
    vec4 ambient_ground;
    vec4 camera_position;
    ivec4 counts; // spots, glows
};

uniform sampler2DArrayShadow u_shadow_compare;
uniform sampler2DArray u_shadow_depth;

// Cheap per-pixel noise whose error is easily blurred away.
float interleaved_noise(vec2 pixel) {
    return fract(52.9829189 * fract(dot(pixel, vec2(0.06711056, 0.00583715))));
}

// Evenly spread sample `i` of `count` on the unit disk.
vec2 disk_sample(int i, int count, float angle) {
    float r = sqrt((float(i) + 0.5) / float(count));
    float a = float(i) * 2.39996323 + angle;
    return r * vec2(cos(a), sin(a));
}

// 1 at the light, fading smoothly to 0 at its range.
float falloff(float dist, float range) {
    float x = dist / range;
    float window = clamp(1.0 - x * x * x * x, 0.0, 1.0);
    return window * window / (1.0 + 12.0 * x * x);
}

float cone(Spot spot, vec3 to_light) {
    return smoothstep(spot.direction_outer.w, spot.color_inner.w, dot(-to_light, spot.direction_outer.xyz));
}

vec3 shadow_coordinates(Spot spot, vec3 position) {
    vec4 clip = spot.view_projection * vec4(position, 1.0);
    return clip.xyz / clip.w * 0.5 + 0.5;
}

// Half-resolution pass: light scattered by dusty air (rgb) and ambient occlusion (a).
in vec2 v_uv;

uniform sampler2D u_depth;
uniform mat4 u_view_projection;
uniform mat4 u_inverse_view_projection;

out vec4 o_color;

const int OCCLUSION_SAMPLES = 10;
const float OCCLUSION_RADIUS = 0.9;

vec3 world_position(vec2 uv) {
    vec4 clip = vec4(vec3(uv, textureLod(u_depth, uv, 0.0).r) * 2.0 - 1.0, 1.0);
    vec4 world = u_inverse_view_projection * clip;
    return world.xyz / world.w;
}

vec3 light_in_air(vec3 position, vec3 ray) {
    vec3 sum = vec3(0.0);
    for (int i = 0; i < counts.x; i++) {
        float haze = spots[i].parameters.y;
        vec3 offset = spots[i].position_range.xyz - position;
        float dist = length(offset);
        vec3 to_light = offset / dist;
        float strength = haze * falloff(dist, spots[i].position_range.w) * cone(spots[i], to_light);
        if (strength < 1e-5) continue;
        // Dust scatters mostly forward, so beams glow when looking towards the light.
        float forward = max(dot(ray, to_light), 0.0);
        float phase = 0.45 + 1.4 * pow(forward, 6.0);
        vec3 uvz = shadow_coordinates(spots[i], position);
        sum += spots[i].color_inner.rgb * strength * phase * texture(u_shadow_compare, vec4(uvz.xy, i, uvz.z));
    }
    return sum;
}

float ambient_occlusion(vec3 position, float dist, float angle) {
    vec3 normal = normalize(cross(dFdx(position), dFdy(position)));
    float radius = OCCLUSION_RADIUS * 0.9 / max(dist, 0.5);
    float occlusion = 0.0;
    float aspect = float(textureSize(u_depth, 0).x) / float(textureSize(u_depth, 0).y);
    for (int i = 0; i < OCCLUSION_SAMPLES; i++) {
        vec2 offset = disk_sample(i, OCCLUSION_SAMPLES, angle) * min(radius, 0.25);
        vec3 v = world_position(v_uv + offset * vec2(1.0 / aspect, 1.0)) - position;
        float d2 = dot(v, v);
        float near = clamp(1.0 - d2 / (OCCLUSION_RADIUS * OCCLUSION_RADIUS), 0.0, 1.0);
        occlusion += near * max(dot(v, normal) / sqrt(d2 + 1e-4) - 0.12, 0.0);
    }
    return clamp(1.0 - 1.9 * occlusion / float(OCCLUSION_SAMPLES), 0.0, 1.0);
}

void main() {
    vec3 surface = world_position(v_uv);
    vec3 offset = surface - camera_position.xyz;
    float dist = length(offset);
    vec3 ray = offset / dist;
    float dither = interleaved_noise(gl_FragCoord.xy);

    float march = min(dist, 110.0);
    float step_length = march / float(AIR_STEPS);
    vec3 scattered = vec3(0.0);
    for (int i = 0; i < AIR_STEPS; i++) {
        scattered += light_in_air(camera_position.xyz + ray * step_length * (float(i) + dither), ray);
    }
    o_color = vec4(scattered * step_length, ambient_occlusion(surface, dist, dither * 2.0 * PI));
}

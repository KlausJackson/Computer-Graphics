in vec3 v_position;
in vec3 v_normal;
in vec3 v_local;
in vec3 v_local_normal;
in vec3 v_color;
flat in float v_emission;
flat in vec4 v_parameters;

uniform bool u_additive;

out vec4 o_color;

struct Shading {
    vec3 albedo;
    vec3 normal;
    vec3 geometric_normal;
    vec3 view;
    float roughness;
    float metallic;
    float translucency;
};

// Light reflected (and, for thin materials, transmitted) towards the viewer.
vec3 reflect_light(Shading s, vec3 to_light, vec3 radiance) {
    float n_l = dot(s.normal, to_light);
    vec3 through = s.albedo * s.translucency * max(-n_l, 0.0);
    n_l = max(n_l, 0.0);

    vec3 halfway = normalize(to_light + s.view);
    float n_h = max(dot(s.normal, halfway), 0.0);
    float n_v = max(dot(s.normal, s.view), 1e-3);
    float a = s.roughness * s.roughness;
    float a2 = a * a;
    float d = n_h * n_h * (a2 - 1.0) + 1.0;
    float distribution = a2 / (PI * d * d);
    float k = a * 0.5;
    float visibility = 0.25 / ((n_l * (1.0 - k) + k) * (n_v * (1.0 - k) + k));
    vec3 f0 = mix(vec3(0.04), s.albedo, s.metallic);
    vec3 fresnel = f0 + (1.0 - f0) * pow(1.0 - max(dot(halfway, s.view), 0.0), 5.0);
    vec3 diffuse = s.albedo * (1.0 - s.metallic);
    return radiance * (n_l * (diffuse + distribution * visibility * fresnel) + through);
}

// Soft shadow whose blur grows with the distance between caster and receiver.
float soft_shadow(int index, Shading s, vec3 to_light) {
    Spot spot = spots[index];
    float facing = dot(s.geometric_normal, to_light);
    float tan_half = spot.parameters.z;
    float depth = dot(v_position - spot.position_range.xyz, spot.direction_outer.xyz);
    float texel = 2.0 * depth * tan_half * SHADOW_TEXEL;
    vec3 receiver = v_position + s.geometric_normal * sign(facing) * texel * 2.0;
    vec3 uvz = shadow_coordinates(spot, receiver);

    float far = spot.position_range.w;
    float angle = interleaved_noise(gl_FragCoord.xy) * 2.0 * PI;
    float slope = min(sqrt(1.0 - facing * facing) / max(abs(facing), 0.05), 6.0);
    // Converts a distance along the light's axis into a depth map difference.
    float to_depth = SHADOW_NEAR * far / ((far - SHADOW_NEAR) * depth * depth);

    float search = clamp(0.5 * spot.parameters.x / (depth * tan_half), SHADOW_TEXEL * 2.0, 0.02);
    float blockers = 0.0, blocker_depth = 0.0;
    for (int i = 0; i < BLOCKER_SAMPLES; i++) {
        vec2 offset = disk_sample(i, BLOCKER_SAMPLES, angle) * search;
        float stored = texture(u_shadow_depth, vec3(uvz.xy + offset, index)).r;
        float bias = length(offset) * 2.0 * depth * tan_half * slope * to_depth;
        if (stored < uvz.z - bias) {
            blocker_depth += SHADOW_NEAR * far / (far - stored * (far - SHADOW_NEAR));
            blockers += 1.0;
        }
    }
    if (blockers == float(BLOCKER_SAMPLES)) return 0.0;
    if (blockers == 0.0) {
        // The search can miss thin casters such as legs, so look again up close.
        float near_lit = 0.0;
        for (int i = 0; i < 4; i++) {
            vec2 offset = disk_sample(i, 4, angle) * SHADOW_TEXEL * 1.5;
            near_lit += texture(u_shadow_compare, vec4(uvz.xy + offset, index, uvz.z));
        }
        if (near_lit > 3.99) return 1.0;
    }
    blocker_depth = blockers > 0.0 ? blocker_depth / blockers : depth;

    float penumbra = spot.parameters.x * max(depth - blocker_depth, 0.0) / blocker_depth;
    float radius = clamp(penumbra / (2.0 * depth * tan_half), SHADOW_TEXEL * 1.5, 0.02);
    float lit = 0.0;
    for (int i = 0; i < FILTER_SAMPLES; i++) {
        vec2 offset = disk_sample(i, FILTER_SAMPLES, angle) * radius;
        float bias = length(offset) * 2.0 * depth * tan_half * slope * to_depth;
        lit += texture(u_shadow_compare, vec4(uvz.xy + offset, index, uvz.z - bias));
    }
    return lit / float(FILTER_SAMPLES);
}

vec3 spot_lights(Shading s) {
    vec3 sum = vec3(0.0);
    for (int i = 0; i < counts.x; i++) {
        vec3 offset = spots[i].position_range.xyz - v_position;
        float dist = length(offset);
        vec3 to_light = offset / dist;
        float strength = falloff(dist, spots[i].position_range.w) * cone(spots[i], to_light);
        bool faces = dot(s.normal, to_light) > 0.0 || s.translucency > 0.0;
        if (strength < 1e-4 || !faces) continue;
        vec3 radiance = spots[i].color_inner.rgb * strength * soft_shadow(i, s, to_light);
        sum += reflect_light(s, to_light, radiance);
    }
    return sum;
}

vec3 glow_lights(Shading s) {
    vec3 sum = vec3(0.0);
    for (int i = 0; i < counts.y; i++) {
        vec3 offset = glow_position_range[i].xyz - v_position;
        float dist = max(length(offset), 0.05);
        if (dist > glow_position_range[i].w) continue;
        sum += reflect_light(s, offset / dist, glow_color[i].rgb * falloff(dist, glow_position_range[i].w));
    }
    return sum;
}

void main() {
    if (u_additive) {
        o_color = vec4(v_color * v_emission, 1.0);
        return;
    }
    int kind = int(v_parameters.w + 0.5);
    SurfaceSample texture_sample = sample_surface(kind, v_local, v_local_normal);

    Shading s;
    s.view = normalize(camera_position.xyz - v_position);
    s.geometric_normal = normalize(v_normal);
    // Paper is a single sheet, visible from both sides.
    if (kind == PAPER && dot(s.geometric_normal, s.view) < 0.0) s.geometric_normal = -s.geometric_normal;
    // Bumps smaller than a pixel would only flicker.
    float detail = clamp(1.0 - 12.0 * length(fwidth(v_position)), 0.0, 1.0);
    s.normal = bump_normal(s.geometric_normal, v_position, texture_sample.height * detail);
    s.albedo = v_color * texture_sample.tint;
    s.roughness = clamp(v_parameters.x + texture_sample.roughness, 0.08, 1.0);
    s.metallic = v_parameters.y;
    s.translucency = v_parameters.z;

    vec3 ambient = mix(ambient_ground.rgb, ambient_sky.rgb, s.normal.y * 0.5 + 0.5);
    vec3 color = ambient * s.albedo + spot_lights(s) + glow_lights(s);
    if (kind == FUR) {
        // Backlit hair tips.
        float rim = pow(1.0 - max(dot(s.normal, s.view), 0.0), 3.0);
        color += rim * (ambient * 2.0 + color) * 0.8;
    }
    o_color = vec4(color + v_color * v_emission, 1.0);
}

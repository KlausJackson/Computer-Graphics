in vec2 v_uv;

uniform sampler2D u_source;
uniform vec2 u_texel;
uniform bool u_first;

out vec4 o_color;

vec3 fetch(vec2 offset) {
    vec3 c = min(textureLod(u_source, v_uv + offset * u_texel, 0.0).rgb, vec3(24.0));
    if (!u_first) return c;
    // Only what is brighter than white blooms.
    float brightness = max(c.r, max(c.g, c.b));
    return c * smoothstep(0.7, 1.8, brightness);
}

void main() {
    vec3 sum = fetch(vec2(0.0)) * 4.0;
    sum += fetch(vec2(-1.0, -1.0)) + fetch(vec2(1.0, -1.0)) + fetch(vec2(-1.0, 1.0)) + fetch(vec2(1.0, 1.0));
    o_color = vec4(sum / 8.0, 1.0);
}

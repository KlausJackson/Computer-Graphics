// Puts the passes together and maps HDR to the screen.
in vec2 v_uv;

uniform sampler2D u_color;
uniform sampler2D u_depth;
uniform sampler2D u_atmosphere;
uniform sampler2D u_bloom;
uniform vec2 u_atmosphere_texel;
uniform vec2 u_clip; // near, far
uniform float u_time;

out vec4 o_color;

float view_depth(vec2 uv) {
    float z = textureLod(u_depth, uv, 0.0).r;
    return u_clip.x * u_clip.y / (u_clip.y - z * (u_clip.y - u_clip.x));
}

// 4x4 blur that removes the dither pattern but does not cross depth edges.
vec4 smooth_atmosphere() {
    float center = view_depth(v_uv);
    vec4 sum = vec4(0.0);
    float total = 0.0;
    for (int y = 0; y < 4; y++) {
        for (int x = 0; x < 4; x++) {
            vec2 uv = v_uv + (vec2(x, y) - 1.5) * u_atmosphere_texel;
            float difference = abs(view_depth(uv) - center) / center;
            float weight = 1e-3 + exp(-difference * 9.0);
            sum += weight * textureLod(u_atmosphere, uv, 0.0);
            total += weight;
        }
    }
    return sum / total;
}

// ACES fit by Krzysztof Narkowicz.
vec3 tone_map(vec3 x) {
    return clamp(x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

void main() {
    vec4 atmosphere = smooth_atmosphere();
    vec3 color = textureLod(u_color, v_uv, 0.0).rgb * atmosphere.a + atmosphere.rgb;
    color += 0.09 * textureLod(u_bloom, v_uv, 0.0).rgb;

    vec2 centered = v_uv - 0.5;
    color *= 1.0 - 0.65 * dot(centered, centered);
    color = pow(tone_map(color), vec3(1.0 / 2.2));
    // Grain hides banding in the dark gradients.
    float grain = fract(sin(dot(gl_FragCoord.xy + fract(u_time) * 97.0, vec2(12.9898, 78.233))) * 43758.5453);
    o_color = vec4(color + (grain - 0.5) / 140.0, 1.0);
}

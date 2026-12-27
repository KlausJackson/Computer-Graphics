in vec2 v_uv;

uniform sampler2D u_source;
uniform vec2 u_texel;

out vec4 o_color;

void main() {
    vec3 sum = vec3(0.0);
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            float weight = float((2 - abs(x)) * (2 - abs(y))) / 16.0;
            sum += weight * textureLod(u_source, v_uv + vec2(x, y) * u_texel, 0.0).rgb;
        }
    }
    o_color = vec4(sum * 0.8, 1.0);
}

layout(location = 0) in vec3 a_position;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec3 a_color;
layout(location = 3) in mat4 i_model;
layout(location = 7) in vec4 i_color_emission;
layout(location = 8) in vec4 i_parameters;

invariant gl_Position;

uniform mat4 u_view_projection;

out vec3 v_position;
out vec3 v_normal;
out vec3 v_local;        // object space, but in world units
out vec3 v_local_normal;
out vec3 v_color;
flat out float v_emission;
flat out vec4 v_parameters;

void main() {
    mat3 linear = mat3(i_model);
    vec3 scale = vec3(length(linear[0]), length(linear[1]), length(linear[2]));
    vec4 world = i_model * vec4(a_position, 1.0);
    v_position = world.xyz;
    v_normal = linear * (a_normal / (scale * scale));
    v_local = a_position * scale;
    v_local_normal = a_normal;
    v_color = a_color * i_color_emission.rgb;
    v_emission = i_color_emission.a;
    v_parameters = i_parameters;
    gl_Position = u_view_projection * (i_model * vec4(a_position, 1.0));
}

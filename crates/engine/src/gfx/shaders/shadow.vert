layout(location = 0) in vec3 a_position;
layout(location = 3) in mat4 i_model;

// The depth pre-pass must match the scene pass exactly.
invariant gl_Position;

uniform mat4 u_view_projection;

void main() {
    gl_Position = u_view_projection * (i_model * vec4(a_position, 1.0));
}

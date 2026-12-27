// Procedural textures. The numbers match `Surface` in scene.rs.

const int SMOOTH = 0;
const int PLASTER = 1;
const int WOOD = 2;
const int FUR = 3;
const int PAPER = 4;
const int METAL = 5;
const int TILES = 6;
const int CARDBOARD = 7;

struct SurfaceSample {
    vec3 tint;
    float height;    // world units, turned into a bump
    float roughness; // added to the material's
};

// "Hash without sine" by Dave Hoskins.
float hash(vec3 p) {
    p = fract(p * 0.1031);
    p += dot(p, p.zyx + 31.32);
    return fract((p.x + p.y) * p.z);
}

float noise(vec3 p) {
    vec3 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    vec2 o = vec2(0.0, 1.0);
    return mix(
        mix(mix(hash(i + o.xxx), hash(i + o.yxx), f.x), mix(hash(i + o.xyx), hash(i + o.yyx), f.x), f.y),
        mix(mix(hash(i + o.xxy), hash(i + o.yxy), f.x), mix(hash(i + o.xyy), hash(i + o.yyy), f.x), f.y),
        f.z);
}

float fbm(vec3 p) {
    float sum = 0.0, weight = 0.5;
    for (int i = 0; i < 4; i++) {
        sum += weight * noise(p);
        p = p * 2.03 + 11.7;
        weight *= 0.5;
    }
    return sum;
}

// Flat coordinates on the side of the object that faces along `normal`.
vec2 side_coordinates(vec3 p, vec3 normal) {
    vec3 a = abs(normal);
    if (a.y > a.x && a.y > a.z) return p.xz;
    return a.x > a.z ? p.zy : p.xy;
}

SurfaceSample sample_surface(int kind, vec3 p, vec3 normal) {
    vec2 uv = side_coordinates(p, normal);
    if (kind == PLASTER) {
        float stains = fbm(p * 0.35);
        float grain = fbm(p * 7.0);
        return SurfaceSample(vec3(0.78 + 0.3 * stains + 0.1 * grain), grain * 0.007, 0.0);
    }
    if (kind == WOOD) {
        vec2 plank = vec2(uv.x / 1.6, uv.y / 9.0);
        float column = floor(plank.x);
        plank.y += hash(vec3(column, 3.0, 7.0));
        float id = hash(vec3(column, floor(plank.y), 1.0));
        float grain = fbm(vec3(uv.x * 7.0, uv.y * 0.55, id * 40.0));
        float rings = 0.5 + 0.5 * sin(grain * 26.0);
        float edge = min(fract(plank.x), 1.0 - fract(plank.x)) * 1.6;
        float gap = smoothstep(0.0, 0.035, edge);
        float shade = mix(0.35, 1.0, gap) * (0.62 + 0.25 * id + 0.35 * grain - 0.1 * rings);
        return SurfaceSample(vec3(shade), gap * 0.006 + grain * 0.004, 0.15 * grain);
    }
    if (kind == FUR) {
        float strands = noise(p * vec3(60.0, 60.0, 22.0));
        return SurfaceSample(vec3(0.55 + 0.7 * strands), strands * 0.012, 0.0);
    }
    if (kind == PAPER) {
        float fibres = noise(p * 38.0);
        return SurfaceSample(vec3(0.92 + 0.1 * fibres), fibres * 0.0015, 0.0);
    }
    if (kind == METAL) {
        float brushed = noise(vec3(uv.x * 3.0, uv.y * 90.0, 0.0));
        float wear = fbm(p * 1.7);
        return SurfaceSample(vec3(0.75 + 0.4 * wear), brushed * 0.001, 0.22 * (wear - 0.4) + 0.1 * brushed);
    }
    if (kind == TILES) {
        vec2 cell = uv / 2.5;
        vec2 edge = min(fract(cell), 1.0 - fract(cell)) * 2.5;
        float grout = smoothstep(0.02, 0.07, min(edge.x, edge.y));
        float id = hash(vec3(floor(cell), 5.0));
        float dirt = fbm(p * 0.8);
        float shade = mix(0.35, 0.72 + 0.16 * id, grout) * (0.75 + 0.45 * dirt);
        return SurfaceSample(vec3(shade), grout * 0.008, mix(0.4, 0.35 * (dirt - 0.35), grout));
    }
    if (kind == CARDBOARD) {
        float flutes = 0.5 + 0.5 * sin(uv.x * 42.0);
        float spots = fbm(p * 2.2);
        return SurfaceSample(vec3(0.78 + 0.32 * spots + 0.03 * flutes), flutes * 0.002, 0.0);
    }
    return SurfaceSample(vec3(1.0), 0.0, 0.0);
}

// Tilts `normal` by the screen-space slope of `height` (Mikkelsen 2010).
vec3 bump_normal(vec3 normal, vec3 position, float height) {
    vec3 dx = dFdx(position), dy = dFdy(position);
    vec3 r1 = cross(dy, normal), r2 = cross(normal, dx);
    float det = dot(dx, r1);
    vec3 slope = sign(det) * (dFdx(height) * r1 + dFdy(height) * r2);
    return normalize(abs(det) * normal - slope + normal * 1e-12);
}

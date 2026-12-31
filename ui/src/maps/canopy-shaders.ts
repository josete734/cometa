/** The GLSL of the scenery trees. Metres east, north and up from an anchor. */

const HEAD = `#version 300 es
precision highp float;
precision highp int;
`

const TREE = `
layout(location = 4) in vec4 i_stand; // east, north, foot, height
layout(location = 5) in vec4 i_shape; // crown radius, seed, opacity, metres from the lens
uniform mat4 u_matrix;
uniform vec3 u_eye;
uniform vec3 u_sun;
float trunk() { return min(0.021 * i_stand.w, 0.068 * i_shape.x); }
`

const TREE_VERT = `${HEAD}${TREE}
// Wood in trunk radii and fractions of the height; the crown in the unit ball.
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_corner; // of a spray, from its middle
layout(location = 2) in vec4 a_normal; // and how much sky reaches it
layout(location = 3) in vec4 a_face; // the plane of a spray, then 0 wood, 0.5 heart, 1 spray
uniform vec3 u_swap; // metres where one mesh gives way to the other, and 1 for the near one
uniform float u_sink;
out vec2 v_leaf;
out vec4 v_tint;
out float v_flat;
flat out float v_part;
const vec3 SUNSHINE = vec3(2.02, 1.73, 1.25);
void main() {
  float height = i_stand.w;
  float radius = i_shape.x;
  vec4 roll = fract(i_shape.y * vec4(1.0, 7.13, 31.7, 113.9));
  float turn = 6.2832 * roll.y;
  mat2 spin = mat2(cos(turn), sin(turn), -sin(turn), cos(turn));
  bool spray = a_face.w > 0.75;
  v_part = a_face.w;

  vec3 p;
  if (v_part < 0.25) {
    p = vec3(a_pos.xy * trunk(), a_pos.z * height);
    if (a_pos.z < 0.0) p.z = -u_sink;
  } else {
    // No two crowns bulge or lean alike.
    float lobe = 0.5 + 0.5 * sin(6.2832 * roll.z + a_pos.x * 3.1 - a_pos.y * 1.7 + a_pos.z * 2.3);
    vec3 ball = a_pos;
    ball.xy *= 1.0 - 0.14 * lobe + mix(-0.24, 0.06, roll.w) * ball.z;
    ball.z *= 1.0 - 0.10 * lobe;
    p = vec3(ball.xy * radius, height * (0.63 + 0.37 * ball.z));
    // Sprays shrink in one mesh while they grow in the other: nothing pops.
    float swap = smoothstep(u_swap.x, u_swap.y, i_shape.w);
    // The far mesh has fewer of them. Larger, and lit a little more below, it covers and looks the same.
    p += a_corner * mix(0.33, 0.3, u_swap.z) * radius * sqrt(mix(swap, 1.0 - swap, u_swap.z));
  }
  p = vec3(spin * p.xy + i_stand.xy, p.z + i_stand.z);
  gl_Position = u_matrix * vec4(p, 1.0);

  vec3 n = vec3(spin * a_normal.xy, a_normal.z);
  vec3 eye = normalize(u_eye - p);
  float open = a_normal.w;
  float sun = dot(n, u_sun);
  // The crown shades its own far side, and the trunk under it.
  float direct = v_part < 0.25
    ? max(sun, 0.0) * (1.0 - smoothstep(0.02, 0.22, a_pos.z))
    : clamp(0.22 + 0.78 * sun, 0.0, 1.0) * smoothstep(-0.35, 0.45, sun);
  vec3 light = mix(vec3(0.185, 0.165, 0.125), vec3(0.36, 0.45, 0.60), 0.5 + 0.5 * n.z) * open
    + SUNSHINE * direct * (0.35 + 0.65 * open);
  if (v_part > 0.25) light *= mix(1.1, 1.0, u_swap.z);
  int leaf = gl_VertexID >> 2;
  if (spray) {
    // Light through the leaves when looking towards the sun.
    light += vec3(0.62, 0.66, 0.16) * pow(max(-dot(u_sun, eye), 0.0), 3.0) * open;
    light *= mix(vec3(0.86, 0.90, 0.92), vec3(1.18, 1.10, 0.92), fract(float(leaf) * 0.618));
  }
  vec3 tone = v_part < 0.25 ? vec3(0.085, 0.071, 0.054)
    : mix(vec3(0.95, 1.12, 0.90), vec3(1.65, 1.60, 0.95), roll.w) * (0.85 + 0.35 * roll.x);
  // The photo and the buildings are display colours: so is this from here on.
  v_tint = vec4(pow(1.1 * light * tone, vec3(1.0 / 2.2)), i_shape.z);

  v_flat = 1.0;
  if (spray) {
    v_leaf = (vec2(gl_VertexID & 1, (gl_VertexID >> 1) & 1) + vec2(leaf & 1, 0)) * 0.5;
    v_flat = smoothstep(0.15, 0.45, abs(dot(vec3(spin * a_face.xy, a_face.z), eye)));
  } else {
    v_leaf = 0.25 + (v_part < 0.25 ? vec2(a_pos.x + a_pos.y, a_pos.z * 7.0) * 0.06 : a_pos.xy * 0.2 + a_pos.z * vec2(0.11, -0.13));
  }
}`

const TREE_FRAG = `${HEAD}
uniform sampler2D u_leaves;
in vec2 v_leaf;
in vec4 v_tint;
in float v_flat;
flat in float v_part;
out vec4 color;
void main() {
  vec4 leaf = texture(u_leaves, v_leaf);
  vec2 texel = fwidth(v_leaf) * 1024.0;
  float cover = 1.0;
  vec3 rgb;
  if (v_part > 0.75) {
    // The smaller copies of a spray are thinner: give it back its body far away. On edge it is a sliver.
    float body = leaf.a * v_flat * (1.0 + 0.12 * log2(max(1.0, max(texel.x, texel.y))));
    if (body < 0.25) discard;
    cover = smoothstep(0.25, 0.6, body);
    rgb = leaf.rgb / leaf.a;
  } else if (v_part > 0.25) {
    rgb = 0.55 * leaf.rgb + (1.0 - leaf.a) * vec3(0.05, 0.06, 0.04);
  } else {
    rgb = vec3(0.75 + 0.5 * leaf.a);
  }
  cover *= v_tint.a;
  color = vec4(rgb * v_tint.rgb * cover, cover);
}`

/** The pool of shade a tree stands in: what tells the eye that it touches the ground. */
const SHADE_VERT = `${HEAD}${TREE}
out vec2 v_at;
out vec3 v_shape; // radius of the pool in trunk radii, opacity
void main() {
  v_at = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0 - 1.0;
  float radius = 1.3 * i_shape.x;
  vec3 p = vec3(i_stand.xy + (v_at - 0.3 * u_sun.xy) * radius, i_stand.z);
  v_at -= 0.3 * u_sun.xy;
  v_shape = vec3(radius / trunk(), i_shape.z, 0.0);
  // A slope would cut it with a straight line: bring it towards the lens along its own line of
  // sight, enough for one of 12 %. Not further than 4 m, or it would show through a wall.
  vec3 ray = u_eye - p;
  float far = length(ray);
  p += ray * min(0.5, clamp(0.12 * radius * far / max(ray.z, 0.1), 1.5, 4.0) / far);
  gl_Position = u_matrix * vec4(p, 1.0);
}`

const SHADE_FRAG = `${HEAD}
uniform vec3 u_sun;
in vec2 v_at;
in vec3 v_shape;
out vec4 color;
void main() {
  vec2 q = v_at + 0.3 * u_sun.xy;
  float pool = 0.42 * pow(max(0.0, 1.0 - dot(q, q)), 1.4);
  float foot = 0.45 * exp(-pow(length(v_at) * v_shape.x / 3.2, 2.0));
  float a = (1.0 - (1.0 - pool) * (1.0 - foot)) * v_shape.y;
  color = vec4(vec3(0.05, 0.06, 0.07) * a, a);
}`

export const CANOPY = { tree: [TREE_VERT, TREE_FRAG], shade: [SHADE_VERT, SHADE_FRAG] } as const

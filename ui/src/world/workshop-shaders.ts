import { AIR, AIRFRAME_SHADOW, HEAD } from './shaders'

const VERTEX = `${HEAD}
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in float a_material;
layout(location = 3) in vec4 a_surface;
layout(location = 4) in vec2 a_light;
uniform mat4 u_vp;
out vec3 v_world;
flat out vec3 v_normal;
flat out int v_mat;
out vec4 v_surface;
out vec2 v_light;
void main() {
  v_world = a_pos;
  v_normal = a_normal;
  v_mat = int(a_material);
  v_surface = a_surface;
  v_light = a_light;
  gl_Position = u_vp * vec4(a_pos, 1.0);
}`

const WINDOWS = `
uniform vec4 u_windows[2]; // YZ bounds of the two glazed bays on the west wall
float pane(vec2 p, vec4 bounds, float feather) {
  vec2 side = min(p - bounds.xy, bounds.zw - p);
  return smoothstep(-feather, feather, min(side.x, side.y));
}
float panes(vec2 p, float feather) {
  return max(pane(p, u_windows[0], feather), pane(p, u_windows[1], feather));
}`

// The solid wall behind the glazing remains solid for the collision solver.
// Only the light sees an opening. Frames, furniture and the divider cast shadows.
const SHADE = `${HEAD}${WINDOWS}
in vec3 v_world;
flat in int v_mat;
void main() {
  if (v_mat == 8 || (v_mat == 1 && v_world.x < -5.99 && panes(v_world.yz, 0.001) > 0.5)) discard;
}`

const FRAGMENT = `${HEAD}${AIR}${WINDOWS}${AIRFRAME_SHADOW}
in vec3 v_world;
flat in vec3 v_normal;
flat in int v_mat;
in vec4 v_surface;
in vec2 v_light;
uniform sampler2D u_ambient;
uniform highp sampler2DShadow u_daylight;
uniform sampler2D u_detail;
uniform mat4 u_light;
uniform vec3 u_eye;
uniform vec3 u_drone;
out vec4 color;

// A tent over 5x5 texels in nine bilinear reads: with fewer, the edges of the window light wave.
float daylight(vec3 position) {
  vec3 p = (u_light * vec4(position, 1.0)).xyz * 0.5 + 0.5;
  p.z -= 0.000024;
  vec2 size = vec2(textureSize(u_daylight, 0));
  vec2 texel = p.xy * size + 0.5;
  vec2 s = fract(texel);
  mat3x2 weight = mat3x2(4.0 - 3.0 * s, vec2(7.0), 1.0 + 3.0 * s);
  mat3x2 at = mat3x2((3.0 - 2.0 * s) / weight[0] - 2.0, (3.0 + s) / 7.0, s / weight[2] + 2.0);
  float sum = 0.0;
  for (int i = 0; i < 9; i++) {
    int x = i % 3, y = i / 3;
    vec2 uv = (floor(texel) - 0.5 + vec2(at[x].x, at[y].y)) / size;
    sum += weight[x].x * weight[y].y * texture(u_daylight, vec3(uv, p.z));
  }
  return sum / 144.0;
}

float lines(float distance_, float width, float feather) {
  return 1.0 - smoothstep(width, width + feather, abs(distance_));
}

float rectangle(vec2 p, vec2 extent, float feather) {
  vec2 d = abs(p) - extent;
  return 1.0 - smoothstep(0.0, feather, max(d.x, d.y));
}

// A soft reflection in the sealed floor. Project the reflection ray back to
// the actual glazed bays and the two rows of overhead fixtures.
vec3 reflectedGlazing(vec3 p, vec3 ray, float polish) {
  vec3 result = vec3(0.0);
  if (ray.x < -0.02) {
    vec2 hit = p.yz + ray.yz * ((-5.95 - p.x) / ray.x);
    float mullion = abs(fract((hit.x + (hit.x < 4.0 ? 3.0 : -5.0)) / 1.45 + 0.5) - 0.5);
    float bay = panes(hit, 0.45) * (0.32 + 0.68 * smoothstep(0.0, 0.15, mullion));
    bay *= 0.65 + 0.35 * smoothstep(0.0, 0.16, abs(hit.y - 2.53));
    result += vec3(0.32, 0.43, 0.54) * bay;
  }
  if (ray.y > 0.02 && p.y > 4.1) {
    vec2 hit = p.xz + ray.xz * ((11.94 - p.y) / ray.y);
    result += vec3(0.27, 0.36, 0.46) * pane(hit, vec4(-5., 1.48, 1.5, 3.26), 0.36);
  }
  vec2 top = p.xy + ray.xy * (3.67 / max(ray.z, 0.02));
  float toLamp = min(abs(abs(top.y - 0.4) - 2.0), abs(abs(top.y - 7.6) - 2.0));
  result += vec3(0.31, 0.26, 0.18) * rectangle(vec2(abs(top.x) - 2.325, toLamp), vec2(0.6, 0.03), 0.3);
  return result * polish * (0.16 + 0.86 * pow(1.0 - max(0.0, ray.z), 3.0));
}

void main() {
  vec3 p = v_world;
  vec3 n = v_normal;
  vec3 eye = normalize(u_eye - p);
  vec2 uv = v_surface.xy;
  vec2 size = v_surface.zw;
  vec2 st = uv / size;
  vec2 edge = min(uv, size - uv);
  float aa = clamp(max(length(dFdx(uv)), length(dFdy(uv))), 0.00045, 0.05);
  vec2 plan = abs(n.z) > 0.5 ? p.xy : vec2(abs(n.x) > 0.5 ? p.y : p.x, p.z);
  float dirt = vnoise(plan * 1.7);
  float rough = vnoise(plan * 18.0 + dirt * 1.6);
  vec4 grit = texture(u_detail, plan * 0.31) - 0.5;
  float grain = (grit.x + 0.46 * grit.y) * 0.13;
  float bevel = 1.0 - smoothstep(0.0, 0.008 + aa, min(edge.x, edge.y));
  vec3 paint = vec3(0.92, 0.92, 0.87);
  vec3 teal = vec3(0.15, 0.36, 0.385);
  vec3 orange = vec3(0.945, 0.405, 0.098);
  vec3 base = paint;
  vec3 reflected = vec3(0.0);
  float finish = 0.025;

  if (v_mat == 0) {
    // The lines stop short of obstacles. Scuffs and wear are attached to
    // the floor, independent of the pilot's speed and camera orientation.
    vec2 joint = abs(fract((p.xy + vec2(1.12, 0.75)) / 2.4 + 0.5) - 0.5) * 2.4;
    float seam = lines(min(joint.x, joint.y), 0.003, aa);
    vec2 swath = p.xy + (dirt - 0.5) * 0.012;
    float arc = abs(length(swath - vec2(-0.9, 2.2)) - 2.9);
    float skid = lines(arc - 0.16, 0.03, aa) + lines(arc - 0.02, 0.017, aa);
    float mottled = vnoise(p.xy * vec2(0.6, 0.8) + rough * 0.14);
    base = vec3(0.56, 0.56, 0.53) * (0.88 + 0.16 * mottled + 0.08 * rough + 0.065 * dirt
        + grain - 0.32 * seam - 0.1 * skid * dirt);
    // Faded floor paint at the service aisle and around the workbench.
    vec2 e = abs(p.xy - vec2(0.0, 7.0));
    vec2 zone = e - vec2(1.84, 0.94);
    float safety = lines(max(zone.x, zone.y), 0.027, aa) * step(0.74, max(e.x * 0.55, e.y));
    float path = lines(abs(p.x) - 1.03, 0.026, aa) * step(-0.47, p.y) * step(p.y, 5.55);
    float worn = 0.45 + 0.55 * rough;
    base = mix(base, vec3(0.94, 0.66, 0.21), max(safety, path) * worn);
    float radius = length(p.xy);
    float h = max(lines(abs(p.x) - 0.19, 0.04, aa) * step(abs(p.y), 0.32),
                  lines(p.y, 0.04, aa) * step(abs(p.x), 0.19));
    base = mix(base, teal, 0.87 * (1.0 - smoothstep(0.71, 0.73, radius)));
    base = mix(base, paint, max(h, lines(radius - 0.7, 0.0325, aa)) * (0.45 + 0.55 * worn));
    reflected = reflectedGlazing(p, reflect(-eye, n), 0.48 + 0.34 * dirt + grain);
    finish = 0.1;
  } else if (v_mat == 1) {
    // Limewashed blockwork, painted skirting and a line at bench height.
    float row = floor(p.z * 4.0);
    vec2 block = fract(plan * vec2(1.75, 4.) + vec2(0.5 * mod(row, 2.0), 0.0));
    vec2 gap = min(block, 1.0 - block) / vec2(1.75, 4.0);
    float mortar = lines(min(gap.x, gap.y), 0.002, aa);
    base = mix(teal, vec3(0.874, 0.848, 0.76), smoothstep(0.87, 0.87 + aa, p.z));
    base = mix(base, orange, lines(p.z - 0.98, 0.017, aa));
    if (p.z < 0.112) base = vec3(0.14, 0.174, 0.18);
    base *= 0.938 + dirt * 0.057 + rough * 0.066 - 0.094 * mortar + grain * 0.53;
  } else if (v_mat == 2) {
    float seam = abs(fract(p.x * 1.61 + 0.5) - 0.5);
    base = vec3(0.73, 0.73, 0.69) * (0.98 - 0.25 * lines(seam, 0.008, aa) + 0.03 * rough);
  } else if (v_mat == 3) {
    // A sawn end exposes plies; the face has small, meandering growth rings.
    float crossGrain = size.x > size.y ? uv.y : uv.x;
    float rings = crossGrain * (n.z == 0.0 ? 126.0 : 41.0) + dirt * 1.6 + rough * 0.31;
    float line = sin(rings * 6.2832) * (1.0 - smoothstep(0.004, 0.027, aa));
    base = vec3(0.77, 0.548, 0.31) * (0.90 + dirt * 0.20 + grain * 0.60 + line * 0.067);
    finish = 0.065;
  } else if (v_mat == 4 || v_mat == 5) {
    base = v_mat == 4 ? vec3(0.20, 0.249, 0.261) : orange;
    // Black warning bands stay on the front and back faces of the jambs.
    if (v_mat == 5 && size.y > 2.6 && size.x < 0.2 && n.y != 0.0) {
      float stripe = smoothstep(0.43, 0.50, fract((p.z + p.x) * 4.4));
      if (p.z < 0.42 || p.z > 2.31) base = mix(base, vec3(0.157, 0.147, 0.133), stripe);
    }
    base *= 0.94 + 0.09 * dirt + 0.07 * rough + grain * 0.7;
    finish = 0.21;
  } else if (v_mat == 6) {
    // Kraft paper with a tape seam, a way-up mark and a shipping sticker.
    base = vec3(0.724, 0.531, 0.31) * (0.96 + 0.1 * dirt + grain);
    float tape = lines(st.x - 0.5, 0.06, aa) * (n.z != 0.0 ? 1.0 : step(0.82, st.y));
    base = mix(base, vec3(0.855, 0.685, 0.436), tape);
    if (n.z == 0.0) {
      vec2 label = st - vec2(0.285, 0.55);
      float paper = rectangle(label, vec2(0.176, 0.119), aa);
      float code = step(0.58, hash21(vec2(floor(st.x * 173.0), 17.))) * step(0.0, label.y);
      base = mix(base, vec3(0.94, 0.92, 0.83) * (1.0 - 0.76 * code), paper * 0.87);
      vec2 a = st - vec2(st.x > 0.77 ? 0.84 : 0.70, 0.28);
      float arrows = max(rectangle(a, vec2(0.012, 0.073), aa),
        step(abs(a.x), 0.052) * step(0.04, a.y) * step(a.y + 1.3 * abs(a.x), 0.107));
      base = mix(base, vec3(0.16, 0.116, 0.095), arrows);
    }
  } else if (v_mat == 7) {
    color = vec4(screen(vec3(2.35, 1.98, 1.29) * (1.0 - 0.36 * bevel)), 1.0);
    return;
  } else if (v_mat == 8) {
    // Soft tree line outside. Its angular position is stable when the pilot
    // moves from one pane to the adjacent one.
    vec3 outRay = -eye;
    float horizon = vnoise(outRay.xy * 5.0) * 0.115 - 0.065 + 0.064 * vnoise(outRay.xy * 37.0);
    float sky = smoothstep(horizon - 0.086, horizon + 0.012, outRay.z);
    vec3 glass = mix(vec3(0.41, 0.53, 0.41), vec3(0.72, 0.98, 1.28), sky);
    float haze = smoothstep(0.0, 0.48, abs(outRay.z));
    color = vec4(screen(glass * (0.84 + 0.27 * haze + 0.06 * dirt + 0.077 * rough)), 1.0);
    return;
  } else if (v_mat == 9) {
    base = teal;
    if (size.x > 5.5 && size.y > 1.6 && n.x < -0.5) {
      // A pegboard with metal hooks and screwdrivers above the long bench.
      vec2 holes = fract(uv * 16.0) - 0.5;
      float hole = lines(length(holes), 0.078, aa * 10.) * (1.0 - smoothstep(0.014, 0.074, aa));
      base *= 1.0 - 0.72 * hole;
      vec2 pt = vec2(fract(uv.x * 4.0) - 0.5, uv.y - 0.93);
      float id = floor(uv.x * 4.0);
      float style = hash21(vec2(id, 4.0));
      if (style > 0.33) {
        float tool = rectangle(pt, vec2(0.15, 0.11), aa);
        float steel = rectangle(pt + vec2(0.0, 0.18), vec2(0.037, 0.12 + style * 0.08), aa);
        base = mix(base, paint, steel);
        base = mix(base, style > 0.65 ? orange : vec3(0.093, 0.109, 0.118), tool);
      }
    } else if (size.y > 2.8 && n.y < -0.5) {
      base *= 0.9 + 0.10 * smoothstep(0.0, 0.2, abs(fract(p.x * 7.0) - 0.5));
    }
    finish = 0.095;
  } else if (v_mat == 10) {
    base = vec3(0.145, 0.162, 0.172) * (1.0 + grain + 0.09 * rough);
  }

  float occlusion = texture(u_ambient, v_light / vec2(textureSize(u_ambient, 0))).r;
  float tilt = 0.5 + 0.5 * n.z;
  float windowWash = (1.0 - smoothstep(-6.0, 2.0, p.x)) * (1.0 - 0.70 * max(n.x, 0.0));
  float direct = max(0., dot(n, u_sun)) * daylight(p);
  vec3 bounce = mix(vec3(0.39, 0.34, 0.285), vec3(0.60, 0.71, 0.81), tilt);
  bounce += vec3(0.36, 0.50, 0.65) * windowWash;
  float toLamp = min(abs(abs(p.y - 0.4) - 2.0), abs(abs(p.y - 7.6) - 2.0));
  float lamp = exp(-0.35 * (toLamp * toLamp + pow(abs(abs(p.x) - 2.325), 2.0)));
  bounce += vec3(0.30, 0.256, 0.18) * lamp * (0.52 + 0.48 * max(n.z, 0.0));
  vec3 reflection = reflect(-eye, n);
  vec3 spec = vec3(1.0, 0.78, 0.5) * pow(max(0.0, dot(reflection, u_sun)), 32.0) * direct;
  float rim = pow(1.0 - max(0.0, dot(n, eye)), 4.0);
  vec3 diffuse = bounce * occlusion + vec3(3.92, 2.82, 1.65) * direct;
  vec3 radiance = linear(base) * diffuse + reflected * occlusion;
  radiance += finish * (spec + vec3(0.26, 0.31, 0.37) * (bevel + rim)) * occlusion;
  // Project a soft, height-dependent contact on the actual surface below.
  float up = u_drone.z - p.z;
  bool watched = u_aircraft.w > 0.0;
  if (watched) radiance *= aircraftShadow(p, n, direct);
  if (n.z > 0.0 && up >= 0.0 && up < 2.8) {
    float r = length(p.xy - u_drone.xy);
    // On the ground the shadow of the aircraft already has its own contact.
    float depth = 0.61 * exp(-up * 1.5) * (watched ? 1.0 - exp(-up * 9.0) : 1.0);
    radiance *= 1.0 - depth * (1.0 - smoothstep(0.045, 0.11 + 0.26 * up, r));
  }
  color = vec4(screen(radiance), 1.0);
}`

export const WORKSHOP = {
  shade: [VERTEX, SHADE],
  room: [VERTEX, FRAGMENT],
} as const

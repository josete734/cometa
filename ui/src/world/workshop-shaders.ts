import { INTERIOR } from './interiors'
import { AIR, AIRFRAME_SHADOW, HEAD } from './shaders'

const VERTEX = `${HEAD}
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in float a_material;
layout(location = 3) in vec4 a_surface;
layout(location = 4) in vec2 a_light;
uniform mat4 u_vp;
uniform bool u_mirror;
out vec3 v_world;
out vec3 v_normal;
flat out int v_mat;
out vec4 v_surface;
out vec2 v_light;
void main() {
  v_world = a_pos;
  v_normal = a_normal;
  v_mat = int(a_material);
  v_surface = a_surface;
  v_light = a_light;
  gl_Position = u_vp * vec4(a_pos.xy, u_mirror ? -a_pos.z : a_pos.z, 1.0);
  if(u_mirror && v_mat==0)gl_Position=vec4(2.,2.,2.,1.);
}`

// The glazing of the west wall, framed as in demo_workshop.rs: four bays to a window, and a transom.
// The wall behind the glass is solid for the collision solver. Only the light sees it open.
export const SUNBEAM = `
uniform vec4 u_windows[2]; // YZ bounds of the glass
float band(float x, float from, float to, float soft) {
  return smoothstep(from - soft, from + soft, x) - smoothstep(to - soft, to + soft, x);
}
// Share of the sun that gets past the frames. The texels of a shadow map would show along lines
// that long. The sun is half a degree wide, so the farther from the glass, the softer they are.
float sunbeam(vec3 p, float footprint) {
  float far = (p.x + 6.0) / -u_sun.x;
  vec2 q = p.yz + u_sun.yz * far;
  float soft = 0.0047 * far + footprint;
  vec4 glass = q.x < 4.0 ? u_windows[0] : u_windows[1];
  float mullion = mod(q.x - glass.x + 0.725, 1.45) - 0.725;
  return band(q.x, glass.x, glass.z, soft) * (1.0 - band(mullion, -0.061, 0.035, soft))
    * band(q.y, 1.11, glass.w, soft) * (1.0 - band(q.y, 2.49, 2.602, soft));
}`

// Everything but that wall and its frames: furniture and the divider.
const SHADE = `${HEAD}
in vec3 v_world;
flat in int v_mat;
void main() {
  if (v_mat == 8 || v_world.x < -5.87) discard;
}`

const FRAGMENT = `${HEAD}${AIR}${SUNBEAM}${AIRFRAME_SHADOW}
in vec3 v_world;
in vec3 v_normal;
flat in int v_mat;
in vec4 v_surface;
in vec2 v_light;
uniform sampler2D u_ambient; // workshopLight: contact, sky, sunlit floor and lamps
uniform highp sampler2DShadow u_daylight;
uniform sampler2D u_detail;
uniform sampler2D u_dome;
uniform float u_turn; // of the sky, so that its sun is the one that comes in
uniform mat4 u_light;
uniform vec3 u_eye;
uniform vec3 u_drone;
out vec4 color;
const vec3 PAINT = vec3(0.92, 0.92, 0.87);
const vec3 TEAL = vec3(0.15, 0.36, 0.385);
const vec3 ORANGE = vec3(0.945, 0.405, 0.098);
const vec3 LIME = vec3(0.874, 0.848, 0.76);
// The sky seen from inside: far brighter than anything the windows light.
const vec3 OUTSIDE = vec3(2.5, 3.0, 3.6);

// A tent over 5x5 texels in nine bilinear reads: with fewer, the edges of the shadows wave.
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

// Share of a rectangle that is left once a reflection blurs it over some metres.
float seen(vec2 p, vec4 bounds, float soft) {
  return band(p.x, bounds.x, bounds.z, soft) * band(p.y, bounds.y, bounds.w, soft);
}

// What a ray finds in the room: its shell, the windows and the lamps. The rougher
// the surface that reflects them and the farther they are, the softer their edges.
vec3 surroundings(vec3 p, vec3 ray, float spread) {
  bool south = p.y < 4.0;
  vec3 pace = 1.0 / max(abs(ray), 1e-4);
  vec3 shell = vec3(ray.x < 0.0 ? p.x + 6.0 : 6.0 - p.x, ray.y < 0.0 ? p.y - (south ? -4.0 : 4.1) : (south ? 3.9 : 12.0) - p.y,
    ray.z < 0.0 ? p.z : 4.0 - p.z);
  vec3 reach = max(shell, 0.0) * pace;
  float t = min(reach.x, min(reach.y, reach.z));
  float soft = 0.02 + spread * t;
  float rise = p.z + ray.z * t;
  vec3 found = mix(linear(TEAL) * 0.5, linear(LIME) * 0.6, smoothstep(0.87 - soft, 0.87 + soft, rise));
  found = mix(vec3(0.20, 0.19, 0.175), found, smoothstep(-soft, soft, rise));
  found = mix(found, vec3(0.30, 0.295, 0.28), smoothstep(4.0 - 2.0 * soft, 4.0 + soft, rise));
  if (ray.z > 0.01) {
    float far = (3.67 - p.z) / ray.z;
    vec2 hit = p.xy + ray.xy * far;
    float blur = 0.02 + spread * far;
    vec2 off = vec2(abs(hit.x) - 2.325, abs(abs(hit.y - (south ? 0.4 : 7.6)) - 2.0));
    if (far > 0.0) found += vec3(6.5, 5.7, 4.3) * seen(off, vec4(-0.775, -0.07, 0.775, 0.07), blur);
  }
  float open = 0.0;
  if (ray.x < -0.01) {
    float far = (p.x + 5.95) / -ray.x;
    open = seen(p.yz + ray.yz * far, south ? u_windows[0] : u_windows[1], 0.02 + spread * far);
  }
  if (ray.y > 0.01) {
    float far = (11.94 - p.y) / ray.y;
    float door = (4.0 - p.y) / ray.y;
    float north = seen(p.xz + ray.xz * far, vec4(-5.0, 1.48, 1.5, 3.26), 0.02 + spread * far);
    if (south) north *= seen(p.xz + ray.xz * door, vec4(-1.24, -9.0, 1.24, 2.76), 0.02 + spread * door);
    open += north;
  }
  return mix(found, OUTSIDE, min(open, 1.0));
}

// How much of its surroundings a painted, sealed or bare surface reflects: the
// fit of the environment BRDF by Karis (2014) for a dielectric of four per cent.
float sheen(float rough, float facing) {
  vec4 r = rough * vec4(-1.0, -0.0275, -0.572, 0.022) + vec4(1.0, 0.0425, 1.04, -0.04);
  float a = min(r.x * r.x, exp2(-9.28 * facing)) * r.x + r.y;
  return max(0.0, 0.04 * (r.z - 1.04 * a) + 1.04 * a + r.w);
}

${INTERIOR}
void main() {
  vec3 p = v_world;
  float depth=gl_FragCoord.w/(1.+gl_FragCoord.w);
  vec3 n = normalize(v_normal);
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
  // Up close every material has a grain of its own: sand, brush marks that run
  // down a wall or the fibres along a board.
  bool lengthwise = size.x > size.y;
  vec2 fibre = v_mat == 3 ? (lengthwise ? plan * vec2(0.21, 3.7) : plan * vec2(3.7, 0.21))
    : v_mat == 1 ? plan * vec2(1.31, 0.23) : plan * 2.3;
  vec4 fine = texture(u_detail, fibre) - 0.5;
  float near = 1.0 - smoothstep(0.0012, 0.006, aa);
  float grain = (grit.x + 0.46 * grit.y) * 0.13 + 0.10 * near * fine.r;
  // The two axes of the face, and how much its surface leans along them.
  vec3 side = abs(n.x) > 0.5 ? vec3(0.0, 1.0, 0.0) : vec3(1.0, 0.0, 0.0);
  vec3 rise = abs(n.z) > 0.5 ? vec3(0.0, 1.0, 0.0) : vec3(0.0, 0.0, 1.0);
  vec2 lean = near * 0.10 * fine.ra;
  // Edges are rounded by a few millimetres: a glint when close, nothing from afar.
  float corner = v_mat < 3 ? 0.0 : v_mat == 6 ? 0.002 : 0.004;
  lean += sign(uv - 0.5 * size) * (1.0 - smoothstep(vec2(0.0), vec2(corner + aa), edge)) * min(1.0, corner / aa) * 0.9;
  if (u_room>0) {
    color=vec4(screen(interior(p,n,eye,uv,size,plan,edge,aa,grain,dirt,rough,side,rise,lean)),depth);
    return;
  }
  vec3 base = PAINT;
  float polish = 0.5; // roughness

  if (v_mat == 0) {
    // Power-floated concrete: burnished clouds, fine aggregate where it is worn,
    // oil by the benches and dust along the walls.
    vec2 joint = abs(fract((p.xy + vec2(1.12, 0.75)) / 2.4 + 0.5) - 0.5) * 2.4;
    float saw = min(joint.x, joint.y);
    float seam = lines(saw, 0.0016, aa) * min(1.0, 0.0032 / aa);
    vec2 swath = p.xy + (dirt - 0.5) * 0.012;
    float arc = abs(length(swath - vec2(-0.9, 2.2)) - 2.9);
    float skid = lines(arc - 0.16, 0.03, 0.02 + aa) + lines(arc - 0.02, 0.017, 0.02 + aa);
    float cloud = vnoise(p.xy * vec2(0.6, 0.8) + rough * 0.14);
    float oil = smoothstep(0.66, 0.86, vnoise(p.xy * 0.83 + 7.3) + 0.12 * grit.x) * smoothstep(1.6, 4.0, abs(p.x));
    float stones = near * (smoothstep(0.24, 0.42, fine.a) - 0.8 * smoothstep(0.30, 0.46, fine.b + 0.3 * fine.a));
    float dust = exp(-3.5 * min(edge.x, edge.y));
    base = vec3(0.565, 0.555, 0.525) * (0.82 + 0.20 * cloud + 0.10 * rough + 0.085 * dirt + 1.15 * grain
      + 0.10 * stones - 0.55 * seam - 0.05 * lines(saw, 0.004, 0.012 + aa) - 0.13 * skid * dirt - 0.20 * oil);
    base = mix(base, vec3(0.60, 0.565, 0.50), 0.30 * dust);
    polish = 0.46 - 0.16 * cloud + 0.12 * rough + 0.22 * dust - 0.10 * oil + 0.10 * grit.x;
    // Floor paint chips at the scale of the sand under it, more where feet pass.
    vec2 e = abs(p.xy - vec2(0.0, 7.0));
    vec2 zone = e - vec2(1.84, 0.94);
    float safety = lines(max(zone.x, zone.y), 0.027, aa) * step(0.74, max(e.x * 0.55, e.y));
    float path = lines(abs(p.x) - 1.03, 0.026, aa) * step(-0.47, p.y) * step(p.y, 5.55);
    float wear = rough + 0.55 * dirt + 0.55 * grit.x + 0.5 * near * fine.r;
    float kept = 0.30 + 0.70 * smoothstep(0.42, 0.62, wear);
    float radius = length(p.xy);
    float h = max(lines(abs(p.x) - 0.19, 0.04, aa) * step(abs(p.y), 0.32),
                  lines(p.y, 0.04, aa) * step(abs(p.x), 0.19));
    float disc = 1.0 - smoothstep(0.71, 0.71 + aa, radius);
    float mark = max(h, lines(radius - 0.7, 0.0325, aa));
    base = mix(base, vec3(0.94, 0.66, 0.21) * (0.93 + grain), max(safety, path) * kept);
    base = mix(base, TEAL * (0.92 + 0.12 * dirt + grain), disc * (0.62 + 0.38 * smoothstep(0.12, 0.34, wear)));
    base = mix(base, PAINT * (0.93 + 0.07 * dirt + grain), mark * (0.55 + 0.45 * smoothstep(0.14, 0.36, wear)));
    polish = mix(polish, 0.40 + 0.10 * rough, max(disc, max(safety, path)));
    lean += (joint.x < joint.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0)) * 0.3 * seam;
  } else if (v_mat == 1) {
    // Limewashed blockwork with raked joints, painted skirting and a line at bench height.
    float row = floor(p.z * 4.0);
    vec2 block = fract(plan * vec2(1.75, 4.) + vec2(0.5 * mod(row, 2.0), 0.0));
    vec2 gap = min(block, 1.0 - block) / vec2(1.75, 4.0);
    float mortar = lines(min(gap.x, gap.y), 0.0025, 0.004 + aa) * min(1.0, 0.007 / aa);
    lean += sign(block - 0.5) * (1.0 - smoothstep(vec2(0.002), vec2(0.011) + aa, gap)) * min(1.0, 0.011 / aa) * 0.5;
    float tone = hash21(vec2(floor(plan.x * 1.75 + 0.5 * mod(row, 2.0)), row)) - 0.5;
    float painted = smoothstep(0.87 + aa, 0.87, p.z);
    base = mix(LIME, TEAL, painted);
    base = mix(base, ORANGE, lines(p.z - 0.98, 0.017, aa));
    if (p.z < 0.112) base = vec3(0.14, 0.174, 0.18);
    // Water and dust have run down it for years.
    float streaks = grit.x * 0.5 + fine.a * 0.55 + fine.r * 0.35;
    base *= 0.93 + 0.075 * dirt + 0.06 * rough + 0.045 * tone - 0.10 * mortar + 0.45 * grain
      + 0.055 * streaks - 0.13 * exp(-7.0 * p.z) - 0.05 * exp(-3.0 * max(0.0, 4.0 - p.z));
    polish = mix(0.88, 0.56 + 0.14 * rough, max(painted, lines(p.z - 0.98, 0.017, aa)));
  } else if (v_mat == 2) {
    float panel = p.x * 1.61 + 0.5;
    float seam = abs(fract(panel) - 0.5);
    base = vec3(0.73, 0.73, 0.69) * (0.96 + 0.05 * hash21(vec2(floor(panel + 0.5), 3.0)) + 0.03 * rough
      + 0.35 * grain - 0.30 * lines(seam, 0.006, aa * 1.6));
    polish = 0.9;
  } else if (v_mat == 3) {
    // A sawn end shows its plies; the face, fibres and a few darker growth rings.
    bool sawn = n.z == 0.0;
    float crossGrain = lengthwise ? uv.y : uv.x;
    float veins = smoothstep(0.30, 0.72, vnoise(vec2(crossGrain * 13.0 + 0.7 * dirt, (lengthwise ? uv.x : uv.y) * 0.6)));
    float plies = sawn && size.y < 0.2 ? step(0.5, fract(uv.y / 0.017)) * (1.0 - smoothstep(0.004, 0.012, aa)) : 0.0;
    base = vec3(0.77, 0.548, 0.31) * (0.89 + 0.14 * dirt + 0.6 * grain + 0.14 * fine.r + 0.10 * fine.a
      - (sawn ? 0.24 * plies : 0.13 * veins));
    polish = 0.52 + 0.2 * fine.a;
  } else if (v_mat == 4 || v_mat == 5) {
    base = v_mat == 4 ? vec3(0.20, 0.249, 0.261) : ORANGE;
    // Black warning bands stay on the front and back faces of the jambs.
    if (v_mat == 5 && size.y > 2.6 && size.x < 0.2 && n.y != 0.0) {
      float stripe = smoothstep(0.43, 0.50, fract((p.z + p.x) * 4.4));
      if (p.z < 0.42 || p.z > 2.31) base = mix(base, vec3(0.157, 0.147, 0.133), stripe);
    }
    base *= 0.95 + 0.07 * dirt + 0.05 * rough + grain * 0.6;
    polish = 0.44 + 0.14 * dirt;
  } else if (v_mat == 6) {
    // Kraft paper over fluted board, with a tape seam, a way-up mark and a shipping sticker.
    float flutes = sin(uv.x * 900.0) * (1.0 - smoothstep(0.0008, 0.0022, aa));
    base = vec3(0.724, 0.531, 0.31) * (0.95 + 0.1 * dirt + grain + 0.012 * flutes);
    float tape = lines(st.x - 0.5, 0.06, aa) * (n.z != 0.0 ? 1.0 : step(0.82, st.y));
    base = mix(base, vec3(0.855, 0.685, 0.436), tape);
    polish = mix(0.86, 0.3, tape);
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
    float cap = 1.0 - smoothstep(0.0, 0.03 + aa, edge.x);
    color = vec4(screen(vec3(2.35, 1.98, 1.29) * (1.0 - 0.6 * cap)), depth);
    return;
  } else if (v_mat == 8) {
    // The photographed sky over a line of trees. Exposed for the room, it is all but white.
    vec3 ray = -eye;
    float heading = atan(ray.x, ray.y);
    float trees = -0.02 + 0.035 * vnoise(vec2(heading * 9.0, 3.0)) + 0.035 * vnoise(vec2(heading * 31.0, 8.0)) + 0.012 * vnoise(vec2(heading * 140.0, 5.0));
    vec3 sky = scene(textureLod(u_dome, vec2((heading + u_turn) / 6.2831853, 1.0 - asin(clamp(ray.z, 0.0, 1.0)) / 1.5707963), 0.0).rgb);
    float glare = pow(max(0.0, dot(ray, u_sun)), 5.0);
    vec3 yard = mix(vec3(0.42, 0.48, 0.40), vec3(1.05, 0.96, 0.74), smoothstep(-0.03, -0.09, ray.z));
    vec3 glass = mix(yard, sky * 1.8, smoothstep(trees - 0.018, trees + 0.018, ray.z));
    glass += vec3(0.9, 0.76, 0.54) * glare;
    // Dust in the corners of the pane, and the room in it when seen at a slant.
    glass *= 1.0 - 0.10 * exp(-24.0 * min(edge.x, edge.y)) - 0.05 * dirt;
    glass += sheen(0.08, max(0.0, dot(n, eye))) * surroundings(p, reflect(ray, n), 0.01);
    color = vec4(screen(glass), depth);
    return;
  } else if (v_mat == 9) {
    base = TEAL;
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
        // Each hangs a finger off the board, and shades it.
        base *= 1.0 - 0.42 * max(rectangle(pt + vec2(-0.07, 0.03), vec2(0.15, 0.11), 0.07),
          rectangle(pt + vec2(-0.05, 0.21), vec2(0.037, 0.12 + style * 0.08), 0.05));
        base = mix(base, PAINT, steel);
        base = mix(base, style > 0.65 ? ORANGE : vec3(0.093, 0.109, 0.118), tool);
      }
    } else if (size.y > 2.8 && n.y < -0.5) {
      float rib = abs(fract(p.x * 7.0) - 0.5);
      base *= 0.9 + 0.10 * smoothstep(0.0, 0.2, rib);
      lean.x += (fract(p.x * 7.0) < 0.5 ? 1.0 : -1.0) * 0.3 * (1.0 - smoothstep(0.02, 0.08, rib)) * min(1.0, 0.01 / aa);
    }
    base *= 0.96 + 0.06 * dirt + 0.6 * grain;
    polish = 0.52 + 0.12 * dirt;
  } else if (v_mat == 10) {
    base = vec3(0.145, 0.162, 0.172) * (1.0 + grain + 0.09 * rough);
    polish = 0.7;
  }

  vec4 baked = texture(u_ambient, v_light / vec2(textureSize(u_ambient, 0)));
  vec3 lightly = baked.gba * baked.gba; // stored as square roots
  vec3 m = normalize(n + side * lean.x + rise * lean.y);
  vec3 albedo = linear(base);
  // Pale walls send light into their own corners, tinted by them (Jimenez et al., 2016).
  vec3 open = baked.r / (1.0 - 0.9 * albedo * (1.0 - baked.r));
  float direct = max(0.0, dot(m, u_sun)) * daylight(p) * sunbeam(p, 0.5 * aa);
  // Relief takes the light of the windows from one side.
  vec3 west = normalize(vec3(-5.95, p.y < 4.0 ? -0.1 : 7.9, 2.15) - p);
  float raking = clamp(1.0 + 1.2 * dot(m - n, west), 0.3, 1.9);
  vec3 arriving = mix(vec3(0.170, 0.165, 0.155), vec3(0.225, 0.243, 0.257), 0.5 + 0.5 * m.z) * open;
  arriving += vec3(2.55, 3.0, 3.45) * lightly.r * raking;
  arriving += vec3(0.86, 0.71, 0.52) * lightly.g * mix(1.0, open.r, 0.6);
  arriving += vec3(1.65, 1.50, 1.20) * lightly.b * (1.0 + 0.6 * dot(m - n, vec3(0.0, 0.0, 1.0)));
  arriving += vec3(3.92, 2.82, 1.65) * direct;
  vec3 radiance = albedo * arriving;
  polish = clamp(polish, 0.12, 1.0);
  vec3 mirrored = reflect(-eye, m);
  radiance += sheen(polish, max(0.0, dot(m, eye))) * mix(0.35, 1.0, baked.r)
    * surroundings(p, mirrored, 0.9 * polish * polish);
  // The sun itself, wide and faint on whatever is not polished.
  float gloss = 2.0 / (polish * polish * polish * polish) - 2.0;
  radiance += vec3(3.9, 2.8, 1.6) * direct * 0.007 * (gloss + 2.0) * pow(max(1e-4, dot(mirrored, u_sun)), gloss * 0.25);

  // Project a soft, height-dependent contact on the actual surface below.
  float up = u_drone.z - p.z;
  radiance *= aircraftShadow(p, n, direct);
  if (n.z > 0.0 && up >= 0.0 && up < 2.8) {
    float r = length(p.xy - u_drone.xy);
    // On the ground the shadow of the aircraft already has its own contact.
    float depth = 0.61 * exp(-up * 1.5) * (1.0 - exp(-up * 9.0));
    radiance *= 1.0 - depth * (1.0 - smoothstep(0.045, 0.11 + 0.26 * up, r));
  }
  color = vec4(screen(radiance), depth);
}`

export const WORKSHOP = {
  shade: [VERTEX, SHADE],
  room: [VERTEX, FRAGMENT],
} as const

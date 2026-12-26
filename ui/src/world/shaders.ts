import { MEADOW_M, RELIEF_M } from './materials'

/** Half a portrait of a tree, in crown radii across and in heights up: a little air around it. */
export const EDGE = [1.05, 0.53] as const

/** The GLSL of El Encinar: a late afternoon over a holm oak wood. */

export const HEAD = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
`

// Shared by the sky and everything that fades into it, so the horizon has no seam.
export const AIR = `
uniform vec3 u_sun;
uniform float u_exposure;
uniform float u_time;
// What a horizontal surface gets from the sky and from the sun.
const vec3 SKYLIGHT = vec3(0.215, 0.285, 0.395);
const vec3 SUNSHINE = vec3(1.42, 1.22, 0.93);
vec3 linear(vec3 c) { return pow(clamp(c, 0.0, 1.0), vec3(2.2)); }
vec3 screen(vec3 c) {
  // A soft shoulder keeps sunlit straw from clipping to white.
  c *= u_exposure;
  c = c * (1.0 + c / 3.6) / (1.0 + c / 1.68);
  return pow(clamp(c * 1.12, 0.0, 1.0), vec3(1.0 / 2.2));
}
// The light that gives a colour of a photo back once it goes through screen().
vec3 scene(vec3 c) {
  c = pow(c, vec3(2.2)) / 1.12;
  vec3 b = 1.0 - c / 1.68;
  return 1.8 * (sqrt(b * b + c / 0.9) - b);
}
// Fitted to the horizon of the photographed sky: the hills fade into it without a seam.
vec3 haze(vec3 dir) {
  float towards = 0.5 + 0.5 * dot(normalize(dir.xy + 1e-5), normalize(u_sun.xy));
  return scene(mix(vec3(0.588, 0.651, 0.694), vec3(0.851, 0.918, 0.957), towards * towards));
}
vec3 fogged(vec3 col, vec3 from_eye) {
  float d = length(from_eye);
  float fog = (1.0 - exp(-d / 2100.0)) * (1.0 - 0.45 * clamp(from_eye.z / 160.0, 0.0, 1.0));
  return mix(col, haze(from_eye), fog);
}
float hash21(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}
float vnoise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  vec2 s = f * f * (3.0 - 2.0 * f);
  float a = hash21(i);
  float b = hash21(i + vec2(1.0, 0.0));
  float c = hash21(i + vec2(0.0, 1.0));
  float d = hash21(i + vec2(1.0, 1.0));
  return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}
`

// Same WSW gusts and spatial phase as Sim::wind. The undisturbed ambient
// field is attached to each plant, independent of the pilot and airframe.
const WIND = `
uniform bool u_wind;
uniform float u_windTime;
vec2 breeze(vec2 en) {
  if (!u_wind) return vec2(0.0);
  float t = u_windTime + dot(en, vec2(0.022, 0.013));
  float along = 1.2 * sin(0.37 * t) + 0.6 * sin(1.13 * t + 1.0);
  float across = 0.5 * sin(0.71 * t + 2.0);
  return vec2(2.82, 1.03) + vec2(0.94, 0.342) * along + vec2(0.342, -0.94) * across;
}`

// Where the ground is, and which photo paints it.
const GROUND = `
uniform sampler2D u_heights;
uniform vec4 u_grid; // west, south, cell
uniform sampler2D u_ortho0;
uniform sampler2D u_ortho1;
uniform sampler2D u_ortho2;
uniform vec4 u_xform[3]; // home u, v; photo widths and heights per metre
uniform vec2 u_edge[3];
uniform vec3 u_mean;

float height(vec2 en) {
  ivec2 size = textureSize(u_heights, 0);
  vec2 g = clamp((en - u_grid.xy) / u_grid.z, vec2(0.0), vec2(size - 1));
  ivec2 i = min(ivec2(floor(g)), size - 2);
  vec2 f = g - vec2(i);
  float a = texelFetch(u_heights, i, 0).r;
  float b = texelFetch(u_heights, i + ivec2(1, 0), 0).r;
  float c = texelFetch(u_heights, i + ivec2(0, 1), 0).r;
  float d = texelFetch(u_heights, i + ivec2(1, 1), 0).r;
  return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}
// Coarse to fine: each photo fades into the wider one at its edge.
#define LAYER(tex, n) { \\
  vec2 uv = vec2(u_xform[n].x + en.x * u_xform[n].z, u_xform[n].y - en.y * u_xform[n].w); \\
  vec2 edge = clamp(min(uv, 1.0 - uv) / u_edge[n], 0.0, 1.0); \\
  col = mix(col, texture(tex, uv).rgb, min(edge.x, edge.y)); }
vec3 photo(vec2 en) {
  vec3 col = u_mean;
  LAYER(u_ortho2, 2)
  LAYER(u_ortho1, 1)
  LAYER(u_ortho0, 0)
  return col;
}
`

export const SUNLIGHT = `
uniform highp sampler2DShadow u_shadow;
uniform highp sampler2DShadow u_close;
uniform mat4 u_focus;
uniform sampler2D u_canopy;
uniform mat4 u_light;
// 1 in the sun, 0 in the shade of a tree.
float lit(vec3 world, float bias) {
  vec3 p = (u_light * vec4(world, 1.0)).xyz * 0.5 + 0.5;
  vec3 q = (u_focus * vec4(world, 1.0)).xyz * 0.5 + 0.5;
  float edge = max(abs(q.x - 0.5), abs(q.y - 0.5));
  // Linear depth comparison gives four-tap PCF per lookup. A tighter
  // second projection keeps the small gaps between branches near home.
  float clear = 1.0;
  if (edge < 0.5) {
    q.z -= bias * 0.19;
    clear = texture(u_close, q);
    if (edge < 0.42) return clear;
  }
  float border = min(min(p.x, 1.0 - p.x), min(p.y, 1.0 - p.y));
  p.z -= bias * 0.52;
  float farLight = mix(1.0, texture(u_shadow, p), smoothstep(0.01, 0.05, border));
  return mix(clear, farLight, smoothstep(0.42, 0.5, edge));
}
// How much of the sky the crowns above take away.
float canopy(vec2 en) {
  return texture(u_canopy, en / 520.0 + 0.5).r * (1.0 - smoothstep(245.0, 260.0, max(abs(en.x), abs(en.y))));
}
`

// In the pilot view project the four actual guards along the sun ray. Also
// darken the surface nearest the aircraft, even when it is a wall in shadow.
export const AIRFRAME_SHADOW = `
uniform vec4 u_aircraft; // centre, guard radius in metres. Zero radius in FPV.
uniform mat3 u_body;
float aircraftShadow(vec3 p, vec3 n, float direct) {
  vec3 delta = u_aircraft.xyz - p;
  float above = dot(delta, n);
  if (above <= 0.0 || above >= 14.0) return 1.0;
  float radius = u_aircraft.w;
  float contact = exp(-above * 9.0) * (1.0 - smoothstep(radius, 3.2 * radius + 0.33 * above, length(delta - n * above)));
  float along = dot(delta, u_sun);
  vec3 ray = delta - u_sun * along;
  float soft = 0.0018 + 0.009 * max(0.0, along);
  float primary = 1.0;
  if (direct > 0.001 && along > 0.0 && length(ray) < 3.1 * radius + soft) {
    vec2 axle = radius < 0.025 ? vec2(0.0265) : vec2(0.0335, 0.033);
    float hull = 1.0 - smoothstep(0.55 * radius, 1.35 * radius + soft, length(ray));
    float duct = 0.0;
    for (int i = 0; i < 4; i++) {
      vec2 side = vec2(i < 2 ? 1.0 : -1.0, (i & 1) == 1 ? 1.0 : -1.0);
      vec3 rotor = delta + u_body * vec3(axle * side, 0.0);
      float d = length(rotor - u_sun * dot(rotor, u_sun));
      float guard = 1.0 - smoothstep(0.002, 0.003 + soft, abs(d - radius * 0.88));
      float disk = 1.0 - smoothstep(radius * 0.15, radius + soft, d);
      duct = max(duct, 0.58 * disk + 0.61 * guard);
    }
    primary -= min(1.0, 1.6 * direct) * exp(-along / 2.45) * min(0.78, max(hull, duct));
  }
  return primary * (1.0 - 0.63 * contact);
}
`

const SKY_VERT = `${HEAD}
out vec2 ndc;
void main() {
  ndc = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
  gl_Position = vec4(ndc, 0.0, 1.0);
}`

const SKY_FRAG = `${HEAD}${AIR}
in vec2 ndc;
out vec4 color;
uniform sampler2D u_dome; // north first, clockwise, from the zenith down to the horizon
uniform vec3 u_f;
uniform vec3 u_r; // times the tangent of half the field of view
uniform vec3 u_u;
// Four bilinear lookups that add up to a cubic one: no squares when the pilot's eye zooms in.
vec3 dome(vec2 uv) {
  vec2 size = vec2(textureSize(u_dome, 0));
  vec2 p = uv * size - 0.5;
  vec2 f = fract(p);
  p -= f;
  vec2 w0 = (1.0 - f) * (1.0 - f) * (1.0 - f) / 6.0;
  vec2 w1 = (4.0 + f * f * (3.0 * f - 6.0)) / 6.0;
  vec2 w3 = f * f * f / 6.0;
  vec2 g1 = 1.0 - w0 - w1;
  vec2 a = (p - 0.5 + w1 / (w0 + w1)) / size;
  vec2 b = (p + 1.5 + w3 / g1) / size;
  return mix(mix(textureLod(u_dome, a, 0.0).rgb, textureLod(u_dome, vec2(b.x, a.y), 0.0).rgb, g1.x),
    mix(textureLod(u_dome, vec2(a.x, b.y), 0.0).rgb, textureLod(u_dome, b, 0.0).rgb, g1.x), g1.y);
}
void main() {
  vec3 dir = normalize(u_f + u_r * ndc.x + u_u * ndc.y);
  vec2 at = vec2(atan(dir.x, dir.y) / 6.2831853, 1.0 - asin(clamp(dir.z, 0.0, 1.0)) / 1.5707963);
  color = vec4(screen(scene(dome(at))), 1.0);
}`

// Line surveyed on the bundled ortho through the first two oaks.
// On both sides the tyre ruts fade into the original path.
const TRACK = `
float track(vec2 p) {
  float n = p.y;
  float x = -15.1 - 0.279 * n + 2.27 * smoothstep(10.0, 35.0, n) - 4.3 * smoothstep(48.0, 68.0, n)
    + 0.42 * sin(0.29 * n + 0.42);
  return abs(p.x - x) + 8.0 * smoothstep(47.0, 60.0, abs(n - 19.0));
}`

const TERRAIN_VERT = `${HEAD}${GROUND}
layout(location = 0) in vec2 a_xy;
uniform mat4 u_vp;
uniform vec2 u_origin;
out vec3 v_world;
out vec3 v_normal;
void main() {
  vec2 en = u_origin + a_xy;
  float d = max(u_grid.z, 0.5);
  float dx = (height(en + vec2(d, 0.0)) - height(en - vec2(d, 0.0))) / (2.0 * d);
  float dy = (height(en + vec2(0.0, d)) - height(en - vec2(0.0, d))) / (2.0 * d);
  v_world = vec3(en, height(en));
  v_normal = vec3(-dx, -dy, 1.0);
  gl_Position = u_vp * vec4(v_world, 1.0);
}`

const TERRAIN_FRAG = `${HEAD}${AIR}${WIND}${GROUND}${SUNLIGHT}${TRACK}${AIRFRAME_SHADOW}
uniform sampler2D u_detail;
uniform sampler2D u_meadow;
uniform sampler2D u_relief;
uniform vec3 u_straw; // mean of the meadow
const float MEADOW_M = ${MEADOW_M.toFixed(2)};
const float RELIEF_M = ${RELIEF_M.toFixed(2)};
in vec3 v_world;
in vec3 v_normal;
out vec4 color;
uniform vec3 u_eye;
uniform vec3 u_drone;
uniform vec3 u_walker; // east, north, present
// Averaged over the pixel. At a grazing angle it is metres long, and a single
// lookup would draw the gaps between the leaves as a comb.
float sunlight(vec3 p) {
  vec3 x = dFdx(p);
  vec3 y = dFdy(p);
  vec3 along = dot(x, x) > dot(y, y) ? x : y;
  along *= min(1.0, 3.0 / max(length(along), 1e-4));
  vec3 d = vec3(0.049, 0.025, 0.0);
  vec3 t = vec3(0.025, -0.049, 0.0);
  return 0.25 * (lit(p + 0.375 * along + d, 0.0014) + lit(p - 0.375 * along - d, 0.0014)
    + lit(p + 0.125 * along + t, 0.0014) + lit(p - 0.125 * along - t, 0.0014));
}
void main() {
  vec2 en = v_world.xy;
  vec3 mosaic = photo(en);
  vec3 ray = v_world - u_eye;
  float dist = length(ray);
  float footprint = max(length(dFdx(en)), length(dFdy(en)));
  // Two copies of each material at unrelated angles and sizes: no tile shows from the air.
  vec4 lie = texture(u_relief, en / RELIEF_M);
  vec4 roll = texture(u_relief, mat2(0.31, 0.12, -0.12, 0.31) * en / RELIEF_M);
  float dry = lie.a + roll.a - 1.0;
  float tussock = lie.b + 0.7 * (roll.b - 0.5);
  float which = smoothstep(0.42, 0.58, lie.a);
  vec3 straw = mix(texture(u_meadow, en / MEADOW_M).rgb,
    texture(u_meadow, mat2(0.47, -0.62, 0.62, 0.47) * en / MEADOW_M).rgb, which);
  straw /= u_straw;
  vec4 detail = texture(u_detail, en * vec2(0.185, -0.185)) - 0.5;
  vec4 fleck = texture(u_detail, mat2(0.52, 0.22, 0.22, -0.52) * en) - 0.5;
  float grit = detail.r * 0.61 + fleck.a * 0.47;
  float gravel = grit + detail.g * 1.48 + fleck.g * 1.16;

  // The photo says what grows where; the materials, what it looks like up close.
  // Beaten earth is the only thing on it brighter than straw.
  float bare = smoothstep(0.535, 0.70, mosaic.g + 0.10 * dry);
  float worn = smoothstep(0.52, 0.80, 0.5 + 0.55 * dry + 0.42 * (0.5 - tussock)) * (1.0 - bare);
  float road = track(en);
  float rutDist = abs(road - 0.89 + 0.10 * (tussock - 0.5) + 0.12 * dry);
  float path = (1.0 - smoothstep(1.14, 2.20, road + 0.35 * lie.a)) * smoothstep(0.48, 0.71, mosaic.g);
  float fine = 1.0 - smoothstep(0.06, 0.29, footprint);
  float rut = (1.0 - smoothstep(0.07, 0.31 + footprint * 0.24, rutDist)) * (0.62 + 0.38 * fine);
  float ridge = (1.0 - smoothstep(0.0, 0.06 + footprint, abs(rutDist - 0.21))) * fine;
  float berm = 1.0 - smoothstep(0.12, 0.68, road);

  // What is dark on the photo is a bush and its shadow: under the ones that
  // stand here it is shade, and without one, low growth. Never a hole.
  float scrub = 1.0 - smoothstep(0.30, 0.47, mosaic.g);
  vec3 ground = linear(mix(mosaic, vec3(0.45, 0.46, 0.38), 0.62 * scrub));
  vec3 pasture = ground * mix(vec3(1.24, 1.05, 0.70), vec3(1.02, 1.06, 0.62), smoothstep(0.02, 0.34, -dry));
  pasture *= mix(vec3(1.0), straw, 0.86) * (1.0 + 0.30 * dry + 0.62 * (tussock - 0.5)) * (1.0 + 0.55 * grit);
  vec3 earth = ground * vec3(1.16, 0.99, 0.78) * max(0.2, 1.0 + 0.72 * gravel) * (1.0 + 0.16 * dry);
  vec3 albedo = mix(pasture, earth, max(bare, 0.62 * worn));
  albedo *= 1.0 + path * (0.062 - 0.47 * rut + 0.14 * ridge - 0.18 * berm);
  vec3 bumps = vec3((lie.xy - 0.5) * 2.1 + mat2(0.93, -0.37, 0.37, 0.93) * (roll.xy - 0.5) * 1.1, 0.0)
    * (1.0 - 0.72 * max(bare, path));
  // Clumps cast a short, diffuse contact. Use exactly the same jittered cells
  // as the tall grass and taper their contribution away with the mesh.
  if (dist < 23.0 && length(en) > 2.3) {
    vec2 cell = floor(en / 0.53 + 0.5);
    vec2 jitter = vec2(hash21(cell), hash21(cell + 17.0)) - 0.5;
    vec2 centre = (cell + jitter * 0.76) * 0.53;
    vec2 q = en - centre + u_sun.xy * 0.055;
    float coverAtRoot = smoothstep(0.08, 0.48, hash21(cell + 8.0) + vnoise(centre * 0.62) * 0.96 +
          (1.0 - smoothstep(0.53, 0.75, mosaic.g)) * 0.64 - 0.69);
    float shadow = exp(-dot(q, q) * 93.0) * coverAtRoot * (1.0 - smoothstep(15., 23., dist));
    albedo *= 1.0 - 0.44 * shadow * smoothstep(1.18, 2.1, road);
  }

  // The take-off pad, 2.3 m, as the core draws it.
  float home = length(en);
  if (home < 2.3) {
    vec2 a = abs(en);
    float h = min(max(abs(a.x - 0.675) - 0.125, a.y - 1.0), max(a.x - 0.8, a.y - 0.12));
    float edge = min(abs(home - 1.95) - 0.1, h);
    float aa = clamp(0.52 * fwidth(edge), 0.0007, 0.07);
    float mark = 1.0 - smoothstep(-aa, aa, edge);
    float stain = vnoise(en * 2.4) * 0.24 + vnoise(en * 16.0) * 0.12;
    float close = 1.0 - smoothstep(0.00055, 0.0018, footprint);
    float weave = sin(en.x * 1830.0) * sin(en.y * 1830.0) * close;
    vec2 weaveUV = mat2(1.0, -0.5, 0.5, 1.0) * en * 1.24;
    vec2 fibre = texture(u_detail, weaveUV).ra - 0.5;
    float flecks = max(0.0, vnoise(en * 210.0) * 0.7 + fibre.g - 0.61);
    float wear = 0.82 + stain + 0.27 * grit + 0.11 * weave + 0.20 * fibre.r - 0.77 * flecks;
    vec3 pad = linear(mix(vec3(0.185, 0.229, 0.26), vec3(0.855, 0.844, 0.798), mark)) * wear;
    // At touchdown the lens is only centimetres above the H. Its stitched
    // edging follows the crossbar and the two uprights all the way around.
    vec2 stitch = vec2(abs(fract((en.x + en.y) * 113.0) - 0.5) * 0.00885, edge + 0.004);
    float seam = 1.0 - smoothstep(0.00046, 0.0012 + aa, abs(stitch.y));
    float thread = 1.0 - smoothstep(0.00030, 0.00064 + aa, length(vec2(max(0.0, stitch.x - 0.0026), stitch.y)));
    pad *= 1.0 + (0.32 * thread - 0.46 * seam) * (1.0 - smoothstep(0.0009, 0.004, footprint));
    // Raised edge, radial folds and brass eyelets in the landing mat.
    float fold = min(min(a.x, a.y), abs(a.x - a.y) * 0.707);
    pad *= 1.0 - 0.21 * (1.0 - smoothstep(0.0, 0.017 + footprint, fold));
    pad *= 1.0 - 0.29 * (1.0 - smoothstep(0.0, 0.026 + footprint, abs(home - 2.145)));
    if (abs(home - 2.19) < 0.029 && fold < 0.03) {
      float d = length(vec2(home - 2.19, fold));
      if (d < 0.027) pad = d < 0.014 ? vec3(0.028) : vec3(0.53, 0.36, 0.16);
    }
    albedo = mix(albedo, pad, 1.0 - smoothstep(2.22, 2.30, home));
  }

  // On the mat there are no tussocks.
  vec3 n = normalize(normalize(v_normal) + bumps * smoothstep(2.2, 2.6, home));
  float sun = max(dot(n, u_sun), 0.0) * sunlight(v_world);
  float shade = canopy(en);
  float contact = texture(u_canopy, en / 520.0 + 0.5).g;
  // Dappled light between branches, with the same gusts as the leaf layer.
  if (shade > 0.001) {
    vec2 gaps = en + breeze(en) * (0.016 * sin(u_time * 2.23 - en.x * 1.4));
    sun += (1.0 - sun) * shade * 0.51 * smoothstep(0.52, 0.92, vnoise(gaps * 3.8));
  }
  // Straight down the sun every blade hides its own shadow: the bright patch
  // that follows the shadow of a drone.
  float behind = max(dot(ray / dist, -u_sun), 0.0);
  vec3 light = (SKYLIGHT * (1.0 - 0.48 * shade)
      + SUNSHINE * sun * (1.0 - 0.23 * shade) * (0.94 + 0.30 * pow(behind, 14.0)))
    * (1.0 - 0.94 * contact);

  // The drone's shadow along the sun's ray: the higher, the wider and fainter.
  float agl = max(u_drone.z - v_world.z, 0.0);
  if (u_aircraft.w > 0.0) {
    light *= aircraftShadow(v_world, n, sun);
  } else if (agl < 24.0) {
    vec2 under = u_drone.xy - u_sun.xy * (agl / max(u_sun.z, 0.25));
    vec2 delta = abs(en - under);
    float soft = 0.009 + 0.041 * agl;
    float hull = length(delta * vec2(0.94, 1.21));
    float rotors = length(delta - 0.052);
    float body = 1.0 - smoothstep(0.028, 0.045 + soft, hull);
    float props = 1.0 - smoothstep(0.022, 0.038 + soft, rotors);
    float dark = (0.1 + 0.75 * sun) * exp(-agl / 4.5) * max(body, 0.85 * props);
    light *= 1.0 - dark;
  }
  if (u_walker.z > 0.5) {
    vec2 away = normalize(-u_sun.xy);
    vec2 to = en - u_walker.xy;
    float along = dot(to, away);
    float across = dot(to, vec2(-away.y, away.x));
    float d = length(vec2((along - 0.55) / 0.95, across / 0.30));
    light *= 1.0 - 0.5 * (1.0 - smoothstep(0.55, 1.15, d));
  }
  color = vec4(screen(fogged(albedo * light, v_world - u_eye)), 1.0);
}`

// Trunk and limbs in multiples of the trunk radius; crown and sprays inside the ellipsoid.
const PLACE = `
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec2 a_part;
layout(location = 3) in vec4 i_stand; // east, north, base, height
layout(location = 4) in vec4 i_shape; // crown radius, trunk radius, turn, seed
uniform vec2 u_crown; // centre and half height, as fractions of the height
vec3 place(out mat2 turn) {
  float c = cos(i_shape.z);
  float s = sin(i_shape.z);
  turn = mat2(c, s, -s, c);
  float h = i_stand.w;
  vec3 local = a_part.x < 0.5
    ? vec3(a_pos.xy * max(i_shape.y, 0.08), a_pos.z * h)
    : vec3(a_pos.xy * i_shape.x, u_crown.x * h + a_pos.z * u_crown.y * h);
  // A tree's seed stays fixed through a change in mesh. Slightly bend each
  // fork and vary the lobes instead of repeating the same three-pronged oak.
  float phase = i_shape.w * 62.83;
  if (a_part.x < 0.5) {
    vec2 curve = vec2(sin(phase + local.z * 1.94), cos(phase + local.z * 2.45));
    float offAxis = smoothstep(1.1, 6.3, length(a_pos.xy));
    local.xy += curve * min(i_shape.y * 0.26, local.z * 0.046);
    local.xy *= 1.0 + offAxis * 0.125 * sin(phase * 2.12 + a_pos.y * 0.41);
    local.z += offAxis * 0.042 * h * cos(phase + a_pos.x * 0.43);
  } else {
    // Lopsided crowns, always inside the volume that the drone collides with.
    vec2 habit = vec2(sin(phase * 1.317), cos(phase * 0.541));
    float lobe = 0.5 + 0.5 * sin(phase + a_pos.x * 3.1 - a_pos.y * 1.7 + a_pos.z * 2.3);
    local.xy *= 1.0 - 0.11 * lobe - 0.05 * habit * a_pos.xy;
    local.xy += habit * i_shape.x * 0.05 * a_pos.z;
    local.z -= u_crown.y * h * 0.10 * lobe * a_pos.z;
  }
  return vec3(i_stand.xy + turn * local.xy, i_stand.z + local.z);
}
`

const TREE_VERT = `${HEAD}${PLACE}
uniform float u_time;
${WIND}
uniform mat4 u_vp;
uniform ivec2 u_sheet; // first quarter of the sheet of leaves, and how many
out vec3 v_world;
out vec3 v_normal;
out vec3 v_grown;
out vec2 v_leaf;
flat out float v_part;
out float v_open;
flat out float v_tone;
void main() {
  mat2 turn;
  v_world = place(turn);
  v_grown = v_world;
  if (a_part.x > 0.5) {
    // Leaf motion is rooted at the branches. Gusts travel downwind, not in unison.
    float pulse = sin(u_time * 2.7 - dot(v_world.xy, vec2(0.74, 0.32)) + i_shape.z);
    float flutter = sin(u_time * 7.5 + dot(v_world, vec3(3.1, 1.2, 1.44)));
    float loose = a_part.x > 1.5 ? 1.0 : 0.34;
    vec2 gust = breeze(i_stand.xy);
    v_world.xy += gust * loose * (0.008 + 0.007 * pulse + 0.0016 * flutter);
    v_world.z += length(gust) * 0.0025 * loose * pulse;
  }
  v_normal = vec3(turn * a_normal.xy, a_normal.z);
  v_part = a_part.x;
  v_open = a_part.y;
  int spray = gl_VertexID >> 2;
  int quarter = u_sheet.x + (spray + int(i_shape.w * 47.0)) % u_sheet.y;
  v_leaf = (vec2(gl_VertexID & 1, (gl_VertexID >> 1) & 1) + vec2(quarter & 1, quarter >> 1)) * 0.5;
  // No two trees are the same green, and no two sprays catch the same light.
  v_tone = (0.84 + 0.32 * fract(i_shape.w * 25.71)) * (0.84 + 0.32 * fract(float(spray) * 0.618));
  gl_Position = u_vp * vec4(v_world, 1.0);
}`

// What a tree is made of, up close and in the picture that stands for it far away.
const SURFACE = `
in vec3 v_world;
in vec3 v_normal;
in vec3 v_grown;
in vec2 v_leaf;
flat in float v_part;
in float v_open;
flat in float v_tone;
uniform vec3 u_heart;
uniform sampler2D u_detail;
uniform sampler2D u_leaves;
// Reflectance of bark, of a leaf or of the shade between two, and the relief of
// the bark. The gaps between leaves come out of the coverage.
vec4 surface(vec3 eye, inout float coverage) {
  float footprint = max(length(dFdx(v_world)), length(dFdy(v_world)));
  if (v_part < 0.5) {
    // Grey bark with split ridges, light lichen and darker, twisted fissures.
    float ring = dot(v_world.xy, vec2(0.68, 0.81));
    vec2 uv = vec2(ring + vnoise(v_world.xy * 5.0 + v_world.z * 0.58) * 0.072, v_world.z);
    float furrow = vnoise(uv * vec2(19.0, 3.7));
    float crack = vnoise(vec2(dot(v_world.xy, vec2(51.0, -41.0)) + furrow, v_world.z * 6.0));
    float lichen = smoothstep(0.72, 0.96, vnoise(uv * vec2(4.5, 3.1)) + crack * 0.11);
    float hair = vnoise(v_world.xy * vec2(117.0, 73.0) + v_world.z * 11.0 + crack) - 0.5;
    float grit = texture(u_detail, vec2(uv.x * 0.35, uv.y * 0.094)).a - 0.5;
    grit += 0.82 * hair * (1.0 - smoothstep(0.005, 0.028, footprint));
    float ridges = smoothstep(0.11, 0.37, furrow * 0.6 + crack * 0.4);
    // Small plates with a dark crack around each, until they are finer than a pixel.
    float plate = abs(vnoise(uv * vec2(41.0, 13.0) + 1.3 * crack) - 0.5) + abs(vnoise(uv.yx * vec2(17.0, 29.0) + 1.9 * furrow) - 0.5);
    float split = mix(0.80, 0.30 + 0.70 * smoothstep(0.03, 0.26, plate), 1.0 - smoothstep(0.006, 0.030, footprint));
    vec3 wood = mix(vec3(0.355, 0.315, 0.268), vec3(0.45, 0.445, 0.40), lichen);
    return vec4(linear(wood) * mix(0.2, 1.0, ridges) * split * (0.56 + 0.5 * furrow + 0.5 * crack + 0.68 * grit), crack - 0.5 + 0.8 * (split - 0.8));
  }
  if (v_part > 1.5) {
    vec4 spray = texture(u_leaves, v_leaf);
    vec3 face = cross(dFdx(v_world), dFdy(v_world));
    float front = abs(dot(face, eye)) / max(length(face), 1e-12);
    // The smaller copies of a spray are thinner: give it back its body far away.
    // Seen on edge a sheet must not leave a solid sliver against the sky.
    float body = spray.a * (1.0 + 0.1 * log2(max(1.0, footprint * 600.0))) * smoothstep(0.2, 0.5, front);
    if (body < 0.2) discard;
    coverage *= smoothstep(0.2, 0.62, body);
    return vec4(linear(spray.rgb / spray.a) * v_tone, 0.0);
  }
  // Between the masses there is more foliage in the shade, never a smooth ball.
  float inner = vnoise(v_grown.xy * 9.0 + v_grown.z * 7.0) * vnoise(v_grown.yx * 23.0 - v_grown.z * 19.0);
  return vec4(u_heart * (0.25 + 3.4 * inner), 0.0);
}
`
// The sky above, the warm ground below and the sun on whatever faces it.
const SHINE = `
float facing(vec3 n) { return clamp(0.22 + 0.78 * dot(n, u_sun), 0.0, 1.0); }
vec3 shine(vec3 n, float direct, float open) {
  vec3 ambient = mix(vec3(0.185, 0.165, 0.125), vec3(0.36, 0.45, 0.60), 0.5 + 0.5 * n.z);
  return ambient * open + SUNSHINE * 1.42 * direct * (0.35 + 0.65 * open);
}
`

const TREE_FRAG = `${HEAD}${AIR}${SUNLIGHT}${SURFACE}${SHINE}
out vec4 color;
uniform vec3 u_eye;
uniform vec4 u_fade; // swaps in between x and y metres, out between z and w
void main() {
  float dist = length(v_world.xy - u_eye.xy);
  // Overlap the two LODs through the middle of the band. Multisample coverage
  // smooths silhouettes without a screen-space checkerboard that crawls in flight.
  float coverage = 1.0 - smoothstep(mix(u_fade.z, u_fade.w, 0.47), u_fade.w, dist);
  if (u_fade.y > u_fade.x) coverage *= smoothstep(u_fade.x, mix(u_fade.x, u_fade.y, 0.53), dist);
  if (coverage <= 0.0) discard;
  vec3 n = normalize(v_normal);
  vec3 eye = normalize(u_eye - v_world);
  vec4 made = surface(eye, coverage);
  float ndl = v_part < 0.5 ? max(dot(n, u_sun) + 0.27 * made.a, 0.0) : facing(n);
  float sun = lit(v_world, 0.0024);
  vec3 light = shine(n, ndl * sun, v_open);
  // Light through the leaves when looking towards the sun.
  if (v_part > 1.5) light += vec3(0.62, 0.66, 0.16) * pow(max(dot(-u_sun, eye), 0.0), 3.0) * sun * v_open;
  color = vec4(screen(fogged(made.rgb * light, v_world - u_eye)), coverage);
}`

// A tree seen from the south, without its light: colour, and which way it faces.
const PORTRAIT_FRAG = `${HEAD}${AIR}${SURFACE}
layout(location = 0) out vec4 o_tint;
layout(location = 1) out vec4 o_face;
void main() {
  float coverage = 1.0;
  vec4 made = surface(vec3(0.0, -1.0, 0.0), coverage);
  if (coverage < 0.5) discard;
  vec3 n = normalize(v_normal);
  o_tint = vec4(pow(made.rgb, vec3(1.0 / 2.2)), 1.0);
  o_face = vec4(0.5 + 0.5 * n.x, 0.5 + 0.5 * n.z, v_open, 1.0);
}`

const FAR_VERT = `${HEAD}
layout(location = 0) in vec4 i_stand; // east, north, base, height
layout(location = 1) in vec4 i_shape; // crown radius, kind (and 4 if it never has a mesh), turn, seed
uniform mat4 u_vp;
uniform vec3 u_eye;
uniform vec2 u_swap;
out vec3 v_world;
out vec2 v_at;
flat out vec3 v_right;
flat out vec3 v_up;
flat out vec3 v_back;
flat out vec2 v_look; // its own shade of green, and how much of it the mesh has left
void main() {
  float seen = i_shape.y > 3.5 ? 1.0
    : smoothstep(u_swap.x, mix(u_swap.x, u_swap.y, 0.53), distance(i_stand.xy, u_eye.xy));
  if (seen <= 0.0) {
    gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
    return;
  }
  vec2 q = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  vec3 centre = i_stand.xyz + vec3(0.0, 0.0, 0.5 * i_stand.w);
  vec3 look = normalize(centre - u_eye);
  v_right = normalize(vec3(look.y, -look.x, 0.0));
  v_up = cross(v_right, look);
  v_world = centre + v_right * ((2.0 * q.x - 1.0) * ${EDGE[0]} * i_shape.x) + v_up * ((2.0 * q.y - 1.0) * ${EDGE[1]} * i_stand.w);
  gl_Position = u_vp * vec4(v_world, 1.0);
  // Four portraits of each kind, and the same four in a mirror.
  float side = fract(i_shape.w * 8.0) < 0.5 ? 1.0 : -1.0;
  v_at = (vec2(floor(i_shape.w * 4.0), mod(i_shape.y, 4.0)) + vec2(0.5 + side * (q.x - 0.5), q.y)) / vec2(4.0, 3.0);
  v_right *= side;
  v_back = -look;
  v_look = vec2(0.80 + 0.40 * fract(i_shape.w * 25.71), seen);
}`
const FAR_FRAG = `${HEAD}${AIR}${SHINE}
in vec3 v_world;
in vec2 v_at;
flat in vec3 v_right;
flat in vec3 v_up;
flat in vec3 v_back;
flat in vec2 v_look;
uniform sampler2D u_tint;
uniform sampler2D u_face;
uniform vec3 u_eye;
out vec4 color;
void main() {
  vec4 tint = texture(u_tint, v_at);
  if (tint.a < 0.1) discard;
  vec3 face = texture(u_face, v_at).rgb / tint.a;
  vec2 lean = 2.0 * face.xy - 1.0;
  vec3 n = normalize(v_right * lean.x + v_up * lean.y + v_back * sqrt(max(0.05, 1.0 - dot(lean, lean))));
  // No shadow map out here: a crown shades its own far side.
  float sun = facing(n) * smoothstep(-0.35, 0.45, dot(n, u_sun));
  color = vec4(screen(fogged(linear(tint.rgb / tint.a) * v_look.x * shine(n, sun, face.b), v_world - u_eye)),
    smoothstep(0.1, 0.55, tint.a) * v_look.y);
}`

const SHADOW_VERT = `${HEAD}${PLACE}
uniform mat4 u_vp;
out vec3 v_world;
out vec2 v_corner;
flat out float v_part;
void main() {
  mat2 turn;
  v_world = place(turn);
  v_corner = vec2(gl_VertexID & 1, (gl_VertexID >> 1) & 1) * 2.0 - 1.0;
  v_part = a_part.x;
  gl_Position = u_vp * vec4(v_world, 1.0);
}`
const SHADOW_FRAG = `${HEAD}${AIR}
in vec3 v_world;
in vec2 v_corner;
flat in float v_part;
void main() {
  // Shafts of light break up solid shadows on dusty ground.
  // The heart of a holm oak lets none through: only its rim is dappled.
  if (v_part > 1.5 && (length(v_corner) > 0.73 || vnoise(v_world.xy * 2.5 + v_world.z) < 0.32)) discard;
}`

// Two intersecting sprays per tuft, plus a denser, shorter layer near the pilot.
const GRASS_VERT = `${HEAD}${AIR}${WIND}${GROUND}${SUNLIGHT}${TRACK}
uniform mat4 u_vp;
uniform vec3 u_eye;
uniform vec3 u_drone;
uniform vec2 u_origin;
uniform float u_step;
uniform int u_side;
out vec3 v_col;
out vec2 v_uv;
void main() {
  vec2 cell = u_origin + (vec2(gl_InstanceID % u_side, gl_InstanceID / u_side) - float(u_side) * 0.5) * u_step;
  vec2 seed = floor(cell / u_step + 0.5);
  float a = hash21(seed);
  float b = hash21(seed + 17.0);
  vec2 en = cell + (vec2(a, b) - 0.5) * u_step * 0.76;
  float z = height(en);
  vec3 ground = photo(en);
  float dist = length(vec3(en, z) - u_eye);
  float reach = float(u_side) * 0.49 * u_step;
  float clump = vnoise(en * 0.62);
  float density = 1.0 - smoothstep(0.53, 0.75, ground.g);
  float grow = (1.0 - smoothstep(reach * 0.67, reach, dist))
    * smoothstep(2.31, 2.7, length(en))
    * smoothstep(1.18, 2.1, track(en))
    * smoothstep(0.08, 0.48, hash21(seed + 8.0) + clump * 0.96 + density * 0.64 - 0.69);
  int blade = gl_VertexID / 6;
  int corner = int[6](0, 1, 2, 2, 1, 3)[gl_VertexID % 6];
  vec2 q = vec2(corner & 1, (corner >> 1) & 1);
  float turn = a * 6.28 + float(blade) * 1.57;
  vec2 side = vec2(cos(turn), sin(turn));
  float kind = floor(hash21(seed + 2.53) * 4.0);
  // From straight above two crossed sheets are a cross, and the ground already shows the grass.
  grow *= 1.0 - smoothstep(0.80, 0.97, (u_eye.z - z) / dist);
  float tall = u_step * (0.24 + 0.40 * b * b) * grow * (0.54 + 0.83 * clump) * (kind == 2.0 ? 1.35 : 1.0);
  vec3 p = vec3(en + side * (q.x - 0.5) * tall * 2.1, z + tall * (q.y - 0.05));
  // Match the simulated WSW gusts. Local wind also bends the tallest stems.
  float wave = sin(3.13 * u_time - dot(en, vec2(1.12, 0.43)) + clump);
  vec2 gust = breeze(en) * (0.067 + 0.041 * wave);
  vec2 delta = en - u_drone.xy;
  float wash = 1.0 - smoothstep(0.07, 0.72, length(vec3(delta, 0.72 * (u_drone.z - z))));
  p.xy += q.y * tall * (gust + wash * delta * 2.6);
  p.z -= q.y * tall * wash * 0.45;
  v_uv = (vec2(q.x, 1.0 - q.y) * 0.98 + vec2(kind + 0.01, 0.01)) * vec2(0.25, 1.0);
  float sun = u_sun.z * lit(vec3(en, z + 0.12), 0.0014);
  float shade = canopy(en);
  vec3 light = SKYLIGHT * (1.0 - 0.56 * shade) + SUNSHINE * 0.92 * sun;
  // The foot of a tuft takes the light of the ground it grows from.
  v_col = light * (0.62 + 0.62 * q.y) * (0.82 + 0.38 * a);
  gl_Position = u_vp * vec4(p, 1.0);
}`
const GRASS_FRAG = `${HEAD}${AIR}
uniform sampler2D u_sprays;
in vec3 v_col;
in vec2 v_uv;
out vec4 color;
void main() {
  vec4 blade = texture(u_sprays, v_uv);
  if (blade.a < 0.08) discard;
  vec3 rgb = linear(blade.rgb / blade.a) * v_col;
  color = vec4(screen(rgb), smoothstep(0.08, 0.84, blade.a));
}`

const WALKER_VERT = `${HEAD}
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_col;
uniform mat4 u_vp;
out vec3 v_col;
out vec3 v_world;
void main() {
  v_col = a_col;
  v_world = a_pos;
  gl_Position = u_vp * vec4(a_pos, 1.0);
}`
const WALKER_FRAG = `${HEAD}${AIR}
in vec3 v_col;
in vec3 v_world;
uniform vec3 u_eye;
out vec4 color;
void main() { color = vec4(screen(fogged(linear(v_col) * 1.15, v_world - u_eye)), 1.0); }`

// What the glass and the chip of a small camera do to the light. Positions are in
// halves of the width of the picture, from its centre.
const LENS = `${HEAD}
uniform sampler2D u_picture;
uniform vec4 u_lens; // tangent of half the view drawn, width over height, bend of the glass, side up
`
const LENS_VERT = `${LENS}
uniform vec3 u_sun; // to the right, up and ahead of the lens
out vec2 v_at;
flat out vec3 v_glare; // where the sun falls, and how much of it gets past the trees
void main() {
  v_at = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
  gl_Position = vec4(v_at.x, v_at.y * u_lens.w, 0.0, 1.0);
  v_at.y /= u_lens.y;
  v_glare = vec3(u_sun.xy / (max(u_sun.z, 0.05) * u_lens.x), 0.0);
  if (u_sun.z <= 0.05) return;
  for (int i = 0; i < 9; i++) {
    vec2 p = v_glare.xy + 0.018 * vec2(i % 3 - 1, i / 3 - 1);
    vec3 c = textureLod(u_picture, clamp(vec2(p.x, p.y * u_lens.y) * 0.5 + 0.5, 0.003, 0.997), 0.0).rgb;
    v_glare.z += smoothstep(0.84, 0.97, min(c.r, min(c.g, c.b))) / 9.0;
  }
}`
const LENS_FRAG = `${LENS}
uniform mat3 u_was; // from this view to the one before
uniform float u_shutter; // how much of the time between both the exposure takes
uniform vec4 u_chip; // sharpening, colour fringes, dark corners and grain
uniform float u_time;
in vec2 v_at;
flat in vec3 v_glare;
out vec4 color;
vec3 at(vec2 p) { return textureLod(u_picture, vec2(p.x, p.y * u_lens.y) * 0.5 + 0.5, 0.0).rgb; }
void main() {
  float r2 = dot(v_at, v_at);
  float corner = 1.0 + 1.0 / (u_lens.y * u_lens.y);
  // Corner on corner: the middle is magnified and the edges, squeezed.
  vec2 p = v_at * (1.0 + u_lens.z * r2) / (1.0 + u_lens.z * corner);
  float dot1 = 2.0 / float(textureSize(u_picture, 0).x);
  vec3 middle = at(p);
  vec3 c = middle;
  vec3 before = u_was * vec3(p * u_lens.x, 1.0);
  vec2 run = u_shutter * (before.xy / (max(before.z, 0.1) * u_lens.x) - p);
  float smear = length(run) / dot1;
  if (smear > 1.0) {
    c = vec3(0.0);
    for (int i = 0; i < 8; i++) c += at(p + run * ((float(i) + 0.5) / 8.0 - 0.5));
    c /= 8.0;
  } else if (u_chip.x > 0.0) {
    vec3 around = at(p + vec2(dot1, 0.0)) + at(p - vec2(dot1, 0.0)) + at(p + vec2(0.0, dot1)) + at(p - vec2(0.0, dot1));
    c += u_chip.x * (1.0 - smear) * (c - 0.25 * around);
  }
  // A smeared picture has no edges left to fringe.
  float edges = 1.0 - smoothstep(0.5, 2.5, smear);
  if (u_chip.y * edges > 0.0) {
    vec2 fringe = p * r2 * u_chip.y;
    c.r += edges * (at(p + fringe).r - middle.r);
    c.b += edges * (at(p - fringe).b - middle.b);
  }
  // The sun in the glass veils what is near it.
  float away = length(p - v_glare.xy);
  c = 1.0 - (1.0 - clamp(c, 0.0, 1.0))
    * (1.0 - v_glare.z * (0.40 * exp(-5.5 * away) + 0.13 * exp(-1.3 * away)) * vec3(1.0, 0.95, 0.86));
  c = mix(c, c * c * (3.0 - 2.0 * c), 0.24);
  float grey = dot(c, vec3(0.2126, 0.7152, 0.0722));
  c = mix(vec3(grey), c, 1.10) * (1.0 - u_chip.z * (r2 * r2) / (corner * corner));
  // Also keeps the sky free of bands.
  vec3 seed = fract(vec3(gl_FragCoord.xyx) * 0.1031 + fract(u_time * 7.13) * 3.7);
  seed += dot(seed, seed.yzx + 33.33);
  color = vec4(c + (fract((seed.x + seed.y) * seed.z) - 0.5) * u_chip.w * (1.0 - 0.6 * grey), 1.0);
}`

export const SHADERS = {
  sky: [SKY_VERT, SKY_FRAG],
  terrain: [TERRAIN_VERT, TERRAIN_FRAG],
  tree: [TREE_VERT, TREE_FRAG],
  portrait: [TREE_VERT, PORTRAIT_FRAG],
  far: [FAR_VERT, FAR_FRAG],
  shadow: [SHADOW_VERT, SHADOW_FRAG],
  grass: [GRASS_VERT, GRASS_FRAG],
  walker: [WALKER_VERT, WALKER_FRAG],
  lens: [LENS_VERT, LENS_FRAG],
} as const

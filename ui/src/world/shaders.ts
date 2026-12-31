import { GEOLOGY, SURFACE as LAND, WEATHER } from './landscapes'
import { BARK_M, MEADOW_M, RELIEF_M } from './materials'

/** Half a portrait of a tree, in crown radii across and in heights up: a little air around it. */
export const EDGE = [1.05, 0.53] as const
/** Metres between the tufts of the tall grass. The short grass grows at 0.44 of that. */
export const GRASS_STEP = 0.53

const SITE = 'uniform int u_site;'

/** One immutable field per context. Compile out the other landscapes'
 *  materials and the coastal reflection pass on inland flights. */
export function forSite([vertex, fragment]: readonly [string, string], site: number) {
  const definition = `const int u_site = ${site};`
  return [vertex.replace(SITE, definition), fragment.replace(SITE, definition)] as const
}

export const HEAD = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
${SITE}
`

// Shared by the sky and everything that fades into it, so the horizon has no seam.
export const AIR = `
uniform vec3 u_sun;
uniform vec3 u_viewOrigin;
uniform int u_weather;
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
  if (u_weather==3) return mix(vec3(0.21,0.272,0.34),vec3(0.51,0.605,0.696),towards*towards);
  if (u_weather==1) return mix(vec3(0.28,0.37,0.46),vec3(0.73,0.77,0.80),towards*towards);
  if (u_weather==2) return mix(vec3(0.66,0.72,0.79),vec3(1.,0.87,0.69),towards*towards);
  if (u_site==1) return mix(vec3(0.52,0.465,0.43),vec3(1.,0.674,0.40),towards*towards);
  if (u_site==2) return mix(vec3(0.39,0.58,0.795),vec3(0.84,0.92,1.02),towards*towards);
  if (u_site==3) return mix(vec3(0.38,0.54,0.63),vec3(1.,0.76,0.58),towards*towards);
  return scene(mix(vec3(0.588, 0.651, 0.694), vec3(0.851, 0.918, 0.957), towards * towards));
}
float vnoise(vec2 p);
// Project a moving cloud field along the sunlight vector. Sky, ground,
// foliage and the sea use one clock, including when a replay is paused.
vec2 cloudUV(vec2 p) {
  return (p-vec2(4.5,1.64)*u_time)*vec2(0.0056,0.0074)+vec2(3.21,4.2);
}
float overcast(vec2 p) {
  return 0.62*vnoise(p)+0.26*vnoise(p*2.15+11.7)+0.12*vnoise(p*4.61-6.1);
}
float transmission(vec3 p) {
  if(u_site==0)return 1.;
  if(u_weather==3)return 0.055;
  if(u_weather==2)return mix(0.42,0.97,smoothstep(0.,85.,p.z));
  vec2 q=cloudUV(p.xy+u_sun.xy*((490.-p.z)/u_sun.z));
  float cloud=overcast(q);
  if(u_weather==1)return 1.-0.945*smoothstep(0.24,0.56,cloud);
  return 1.-0.44*smoothstep(0.48,0.78,cloud);
}
vec3 fogged(vec3 col, vec3 from_eye) {
  float d = length(from_eye);
  float fog = (1.0 - exp(-d / 2100.0)) * (1.0 - 0.45 * clamp(from_eye.z / 160.0, 0.0, 1.0));
  if(u_site!=0) {
    float mist=(u_site==2?0.00089:u_site==1?0.00113:0.00079)*exp(-max(from_eye.z,0.)*0.0013);
    if(u_weather==1)mist+=0.00053;
    if(u_weather==3)mist+=0.0043;
    if(u_weather==2){
      // Integrate an exponential layer along the sightline. Climbing
      // clears the valley, looking back down still sees the trapped mist.
      float k=clamp(from_eye.z/27.,-12.,12.);
      float avg=abs(k)<0.001?1.-0.5*k:(1.-exp(-k))/k;
      vec2 q=(u_viewOrigin.xy+0.58*from_eye.xy-vec2(1.37,0.5)*u_time)*0.024;
      float hanging=0.61+0.72*vnoise(q)+0.23*vnoise(q*3.1);
      mist+=0.020*hanging*exp(-u_viewOrigin.z/27.)*avg;
    }
    fog=1.-exp(-d*mist);
    fog=mix(fog,1.,smoothstep(530.,810.,length(from_eye.xy)));
  }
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
  if(u_site==1) return vec3(0.65,0.59,0.31);
  if(u_site==2) return vec3(0.396,0.475,0.215);
  if(u_site==3) return vec3(0.427,0.492,0.23);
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

// Project the four actual guards along the sun ray. Also darken the surface
// nearest the aircraft, even when it is a wall in shadow.
export const AIRFRAME_SHADOW = `
uniform vec4 u_aircraft; // centre, guard radius in metres
uniform mat3 u_body;
float aircraftShadow(vec3 p, vec3 n, float direct) {
  vec3 delta = u_aircraft.xyz - p;
  float above = dot(delta, n);
  if (above <= 0.0 || above >= 14.0) return 1.0;
  float radius = u_aircraft.w;
  float contact = exp(-above * 9.0) * (1.0 - smoothstep(radius, 3.2 * radius + 0.33 * above, length(delta - n * above)));
  float along = dot(delta, u_sun);
  vec3 ray = delta - u_sun * along;
  // The sun is half a degree wide: 9 mm of penumbra for each metre of the way,
  // and what is narrower than its penumbra never hides the whole sun.
  float soft = 0.0018 + 0.0093 * max(0.0, along);
  float primary = 1.0;
  if (direct > 0.001 && along > 0.0 && length(ray) < 3.1 * radius + soft) {
    vec2 axle = radius < 0.025 ? vec2(0.0265) : vec2(0.0335, 0.033);
    float hull = (1.0 - smoothstep(0.55 * radius, 1.35 * radius + soft, length(ray))) * min(1.0, pow(2.2 * radius / soft, 2.0));
    float duct = 0.0;
    for (int i = 0; i < 4; i++) {
      vec2 side = vec2(i < 2 ? 1.0 : -1.0, (i & 1) == 1 ? 1.0 : -1.0);
      vec3 rotor = delta + u_body * vec3(axle * side, 0.0);
      float d = length(rotor - u_sun * dot(rotor, u_sun));
      float guard = (1.0 - smoothstep(0.002, 0.003 + soft, abs(d - radius * 0.88))) * min(1.0, 0.012 / soft);
      float disk = (1.0 - smoothstep(radius * 0.15, radius + soft, d)) * min(1.0, 2.0 * radius / soft);
      duct = max(duct, 0.58 * disk + 0.61 * guard);
    }
    primary -= min(1.0, 1.6 * direct) * (1.0 - smoothstep(7.0, 14.0, above)) * min(0.78, max(hull, duct));
  }
  return primary * (1.0 - 0.63 * contact);
}
`

const SKY_VERT = `${HEAD}
out vec2 ndc;
void main() {
  ndc = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
  gl_Position = vec4(ndc, 1.0, 1.0);
}`

const SKY_FRAG = `${HEAD}${AIR}${WEATHER}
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
  color = vec4(screen(u_site==0 ? scene(dome(at)) : skyLight(dir)), 0.0);
}`

// Line surveyed on the bundled ortho through the first two oaks: metres to its middle.
// On both sides the tyre ruts fade into the original path.
const TRACK = `
// Low grass holds on between the wheels, and then beyond the edge.
float verge(float road) {
  return max(smoothstep(1.18, 2.1, road), 0.42 * (1.0 - smoothstep(0.22, 0.46, road)));
}
float lane(vec2 p) {
  float n = p.y;
  return p.x + 15.1 + 0.279 * n - 2.27 * smoothstep(10.0, 35.0, n) + 4.3 * smoothstep(48.0, 68.0, n)
    - 0.42 * sin(0.29 * n + 0.42);
}
float track(vec2 p) {
  if(u_site!=0)return 9.;
  return abs(lane(p)) + 8.0 * smoothstep(47.0, 60.0, abs(p.y - 19.0));
}`

// Where the grass of a grid grows and how tall, for the blades and for the shade at
// their feet. It comes up in patches of a stride or two, and none on the mat.
const TUFTS = `
const float TALL = ${GRASS_STEP.toFixed(4)};
// What is dark on the photo is a bush and its shadow: under the ones that stand here it
// is shade, and without one, low growth. Never a hole.
vec3 soil(vec3 mosaic) {
  return linear(mix(mosaic, vec3(0.45, 0.46, 0.38), 0.62 * (1.0 - smoothstep(0.30, 0.47, mosaic.g))));
}
// How grass does at a point: how tall in that patch, a stride or two across, how likely to
// take, and none on the mat or under the wheels.
vec3 turf(vec2 en, float green, float road) {
  float clump = vnoise(en * 0.62);
  if (u_site!=0) clump=0.44*clump+0.37*vnoise(en*0.27)+0.19*vnoise(en*1.72);
  if (u_site==1) return vec3(0.81,clump*1.42-0.974,smoothstep(2.4,3.0,length(en)));
  if (u_site==3 && height(en)<-4.1) return vec3(0.);
  if (u_site==2 && height(en)>45.) return vec3(0.);
  if(u_site!=0) return vec3(0.24+1.57*clump, 2.71*clump-1.11, smoothstep(2.31, 2.67, length(en)));
  return vec3(0.54 + 0.83 * clump, 1.5 * clump + 0.64 * (1.0 - smoothstep(0.53, 0.75, green)) - 0.92,
    smoothstep(2.31, 2.7, length(en)) * verge(road));
}
float cover(vec3 turf, float luck) {
  float c = smoothstep(0.08, 0.48, 0.6 * luck + turf.y);
  return c * step(0.3, c) * turf.z;
}
// The tuft of a cell: where it stands and its dice. Then, how tall it is.
vec4 tuft(vec2 cell, float pace) {
  vec2 dice = vec2(hash21(cell), hash21(cell + 17.0));
  return vec4((cell + (dice - 0.5) * (u_site==0?0.76:1.26)) * pace, dice);
}
float grown(vec2 cell, float pace, float dice, vec3 turf) {
  return pace * (0.24 + 0.40 * dice * dice) * turf.x * cover(turf, hash21(cell + 8.0));
}`

const TERRAIN_VERT = `${HEAD}${GROUND}
layout(location = 0) in vec2 a_xy;
uniform mat4 u_vp;
uniform vec2 u_origin;
layout(location = 1) in vec2 a_tile;
out vec3 v_world;
out vec3 v_normal;
void main() {
  vec2 en = u_origin + a_xy;
  if(u_site!=0) en+=a_tile;
  if (u_site!=0) {
    // All vertices coincide with actual height samples, even at the horizon.
    ivec2 last=textureSize(u_heights,0)-1;
    ivec2 a=ivec2(round((en-u_grid.xy)/u_grid.z));
    float z=texelFetch(u_heights,clamp(a,ivec2(0),last),0).r;
    float east=texelFetch(u_heights,clamp(a+ivec2(1,0),ivec2(0),last),0).r;
    float west=texelFetch(u_heights,clamp(a-ivec2(1,0),ivec2(0),last),0).r;
    float north=texelFetch(u_heights,clamp(a+ivec2(0,1),ivec2(0),last),0).r;
    float south=texelFetch(u_heights,clamp(a-ivec2(0,1),ivec2(0),last),0).r;
    v_world=vec3(en,z);
    v_normal=vec3((west-east)/(2.*u_grid.z),(south-north)/(2.*u_grid.z),1.);
    gl_Position=u_vp*vec4(v_world,1.);
    return;
  }
  float d = max(u_grid.z, 0.5);
  float dx = (height(en + vec2(d, 0.0)) - height(en - vec2(d, 0.0))) / (2.0 * d);
  float dy = (height(en + vec2(0.0, d)) - height(en - vec2(0.0, d))) / (2.0 * d);
  v_world = vec3(en, height(en));
  v_normal = vec3(-dx, -dy, 1.0);
  gl_Position = u_vp * vec4(v_world, 1.0);
}`

const TERRAIN_FRAG = `${HEAD}${AIR}${WIND}${GROUND}${SUNLIGHT}${TRACK}${TUFTS}${AIRFRAME_SHADOW}
uniform sampler2D u_detail;
uniform sampler2D u_meadow;
uniform sampler2D u_relief;
uniform vec4 u_straw; // mean of the meadow
const float MEADOW_M = ${MEADOW_M.toFixed(2)};
const float RELIEF_M = ${RELIEF_M.toFixed(2)};
in vec3 v_world;
in vec3 v_normal;
out vec4 color;
uniform vec3 u_eye;
uniform vec3 u_walker; // east, north, present
// What the hiker takes from the sun and from the sky. The outline is that of anybody
// with a pack and a hat: which way they face and which foot goes ahead is not known here.
vec2 walkerShadow(vec3 p) {
  vec2 to = u_walker.xy - p.xy;
  if (dot(to, to) > 16.0) return vec2(0.0);
  float along = dot(to, u_sun.xy) / dot(u_sun.xy, u_sun.xy);
  float up = p.z + along * u_sun.z - height(u_walker.xy);
  float aside = length(to - along * u_sun.xy);
  float edge = max(aside - 0.15 - 0.11 * smoothstep(0.70, 0.95, up) + 0.20 * smoothstep(1.36, 1.54, up), up - 1.6);
  // The brim lies flat: along the ray of the sun it reaches as far up and down as this.
  float brim = 0.16 * u_sun.z / length(u_sun.xy);
  edge = min(edge, 0.16 * length(vec2(aside / 0.16, (up - 1.66) / brim)) - 0.16);
  // The sun is half a degree wide, and the legs let part of it through as they swing.
  float soft = 0.025 + 0.0047 * max(along, 0.0);
  float body = (1.0 - smoothstep(-soft, soft, edge)) * smoothstep(-0.12, 0.03, up)
    * mix(0.72, 1.0, smoothstep(0.35, 0.85, up));
  return vec2(body, exp(-9.0 * dot(to, to)));
}
// Averaged over the pixel. At a grazing angle it is metres long, and a single
// lookup would draw the gaps between the leaves as a comb.
${GEOLOGY}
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
  vec4 lying = mix(texture(u_meadow, en / MEADOW_M), texture(u_meadow, mat2(0.47, -0.62, 0.62, 0.47) * en / MEADOW_M), which);
  vec3 straw = lying.rgb / u_straw.rgb;
  vec4 detail = texture(u_detail, en * vec2(0.185, -0.185)) - 0.5;
  vec4 fleck = texture(u_detail, mat2(0.52, 0.22, 0.22, -0.52) * en) - 0.5;
  float grit = detail.r * 0.61 + fleck.a * 0.47;
  float gravel = grit + detail.g * 1.48 + fleck.g * 1.16;
  // Sand and chaff, for a lens at the height of a hand.
  float near = 1.0 - smoothstep(0.0011, 0.0042, footprint);
  if (near > 0.0) {
    vec4 sand = textureLod(u_detail, en * vec2(2.9, -2.9), log2(max(1.0, footprint * 1485.0))) - 0.5;
    grit += near * (0.50 * sand.r + 0.34 * sand.b);
    gravel += near * (0.72 * sand.r + 1.5 * sand.g);
  }

  // The photo says what grows where; the materials, what it looks like up close.
  // Beaten earth is the only thing on it brighter than straw.
  float bare = smoothstep(0.535, 0.70, mosaic.g + 0.10 * dry);
  float worn = smoothstep(0.52, 0.80, 0.5 + 0.55 * dry + 0.42 * (0.5 - tussock)) * (1.0 - bare);
  float road = track(en);
  float wheel = road - 0.89 + 0.10 * (tussock - 0.5) + 0.12 * dry;
  float path = (1.0 - smoothstep(1.14, 2.20, road + 0.35 * lie.a)) * smoothstep(0.48, 0.71, mosaic.g);
  // Tyres leave two shallow troughs of fine dust, with the gravel pushed to their
  // sides. Between them the track keeps its stones and a little grass.
  float rut = exp(-wheel * wheel * 34.0) * path;
  float kerb = exp(-pow(abs(wheel) - 0.27, 2.0) * 160.0) * path;
  float crest = (1.0 - smoothstep(0.10, 0.56, road)) * path;

  vec3 ground = soil(mosaic);
  vec3 pasture = ground * mix(vec3(1.14, 1.03, 0.83), vec3(1.03, 1.03, 0.76), smoothstep(0.02, 0.34, -dry));
  pasture *= mix(vec3(1.0), straw, 0.86) * (1.0 + 0.30 * dry + 0.62 * (tussock - 0.5)) * (1.0 + 0.55 * grit);
  gravel *= 1.0 - 0.62 * rut + 0.55 * kerb;
  vec3 earth = ground * vec3(1.10, 0.99, 0.86) * max(0.2, 1.0 + 0.72 * gravel) * (1.0 + 0.16 * dry);
  // Straw lies on the earth, so where both meet the earth shows through its gaps (Andersson, 2007).
  float open = max(bare, 0.62 * worn) * (1.0 - 0.34 * crest);
  open = clamp(open - 3.2 * open * (1.0 - open) * (lying.a - u_straw.a), 0.0, 1.0);
  vec3 albedo = mix(pasture, earth, open);
  albedo *= 1.0 - 0.17 * rut - 0.07 * kerb - 0.10 * crest;
  vec3 bumps = vec3((lie.xy - 0.5) * 2.1 + mat2(0.93, -0.37, 0.37, 0.93) * (roll.xy - 0.5) * 1.1, 0.0)
    * (1.0 - 0.72 * max(bare, path));
  // The walls of the troughs, 4 cm deep. The track runs a little west of north.
  bumps.xy -= vec2(0.963, 0.269) * sign(lane(en)) * wheel * rut * 2.7;
  // The low grass shades the ground it stands on, and every tuft its foot and, away
  // from the sun, as far as it is tall.
  float shaded = 0.0;
  if (dist < 22.0) {
    vec3 grass = turf(en, mosaic.g, road);
    vec2 away = normalize(-u_sun.xy);
    vec2 at = en / TALL - 0.17 * away;
    vec2 cell = floor(at + 0.5);
    vec4 root = tuft(cell, TALL);
    float tall = grown(cell, TALL, root.w, grass);
    vec2 q = en - root.xy;
    q -= away * clamp(dot(q, away), 0.0, 0.8 * tall);
    vec2 inside = abs(at - cell);
    shaded = (1.0 - smoothstep(0.08, 0.42, length(q) / max(tall, 0.01)))
      * step(0.01, tall) * (1.0 - smoothstep(0.40, 0.5, max(inside.x, inside.y)))
      * (1.0 - smoothstep(14.0, 22.0, dist)) * (1.0 - smoothstep(0.62, 0.90, -ray.z / dist));
    shaded = max(shaded, 0.45 * cover(grass, 0.5) * (1.0 - smoothstep(5.0, 9.0, dist)));
  }

${LAND}
  // The take-off pad, 2.3 m, as the core draws it.
  float home = length(en);
  // The wind has blown straw over its hem, which stands a finger off the ground.
  float hem = home - 2.27 + 0.09 * max(0.0, lying.a - 0.5);
  if (hem < 0.12) {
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
    albedo *= 1.0 - 0.55 * exp(-34.0 * max(hem, 0.0));
    albedo = mix(albedo, pad, 1.0 - smoothstep(-0.6 * footprint - 0.001, 0.6 * footprint + 0.001, hem));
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
  vec2 hiker = u_walker.z > 0.5 ? walkerShadow(v_world) : vec2(0.0);
  // The blades of the fringe do not know about it and stay sunlit: under them, a lighter shadow.
  hiker.x *= 1.0 - 0.3 * (1.0 - smoothstep(6.9, 10.3, dist)) * (1.0 - smoothstep(0.32, 0.64, -ray.z / dist));
  sun *= 1.0 - hiker.x;
  // Straight down the sun every blade hides its own shadow: the bright patch
  // that follows the shadow of a drone.
  float behind = max(dot(ray / dist, -u_sun), 0.0);
  vec3 light = (SKYLIGHT * (1.0 - 0.48 * shade)
      + SUNSHINE * sun * (1.0 - 0.23 * shade) * (0.94 + 0.30 * pow(behind, 14.0)))
    * (1.0 - 0.94 * contact);

  if(u_site!=0){
    vec3 fill=u_site==1?vec3(0.31,0.255,0.265):vec3(0.191,0.267,0.397);
    vec3 key=u_site==2?vec3(1.44,1.30,1.16):vec3(1.79,1.21,0.75);
    float beam=rockMap.r*sun*transmission(v_world);
    if(u_weather==1)fill=vec3(0.28,0.348,0.435);
    if(u_weather==2)fill=vec3(0.30,0.33,0.37);
    if(u_weather==3)fill=vec3(0.34,0.413,0.50);
    light=(fill*(0.78+0.22*n.z)*(1.-0.51*shade)+key*beam)*(1.-0.94*contact);
    if(u_weather==3){
      float wet=(1.-frost)*smoothstep(2.35,3.0,home);
      float pool=smoothstep(0.963,1.,slope.z)*smoothstep(0.49,0.69,0.57*vnoise(en*0.97)+0.43*vnoise(en*0.31)+0.18*dry);
      vec3 mirror=reflect(ray/dist,normalize(mix(n,slope,0.79*pool)));
      float gleam=pow(1.-clamp(dot(n,-ray/dist),0.,1.),3.);
      albedo*=1.-wet*(0.29+0.14*pool);
      float spec=(0.026+0.27*pool)*(0.18+0.82*gleam)*smoothstep(-0.02,0.21,mirror.z);
      albedo+=wet*spec*(1.-shade*0.87)*vec3(0.51,0.61,0.69);
    }
    light+=frost*beam*0.4*pow(max(0.,dot(normalize(u_sun-ray/dist),n)),30.);
  }
  light *= aircraftShadow(v_world, n, sun) * (1.0 - 0.42 * shaded) * (1.0 - 0.3 * hiker.y);
  color = vec4(screen(fogged(albedo * light, v_world - u_eye)), gl_FragCoord.w/(1.+gl_FragCoord.w));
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
flat out vec3 v_tone;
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
  // No two trees are the same green, and in each the young sprays are paler and yellower.
  v_tone = (0.84 + 0.32 * fract(i_shape.w * 25.71))
    * mix(vec3(0.82, 0.86, 0.92), vec3(1.22, 1.14, 0.90), fract(float(spray) * 0.618));
  if (u_site==2 && a_part.x>1.5){
    float r=fract(i_shape.w*63.34);
    v_tone*=mix(vec3(0.34,0.72,0.76),vec3(0.97,1.04,0.90),r);
  }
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
flat in vec3 v_tone;
uniform vec3 u_heart;
uniform sampler2D u_bark;
uniform sampler2D u_leaves;
const float BARK_M = ${BARK_M.toFixed(2)};
// Reflectance of bark, of a leaf or of the shade between two, and the relief of
// the bark. The gaps between leaves come out of the coverage.
vec4 surface(vec3 eye, inout float coverage) {
  float footprint = max(length(dFdx(v_world)), length(dFdy(v_world)));
  if (v_part < 0.5) {
    // Bark from the two sides that face each stretch of trunk, with paler lichen in patches.
    vec2 side = abs(v_normal.xy);
    float wood = mix(texture(u_bark, v_world.xz / BARK_M).r, texture(u_bark, v_world.yz / BARK_M + 0.37).r,
      smoothstep(0.4, 0.6, side.x / (side.x + side.y + 1e-4)));
    float patches = vnoise(vec2(dot(v_world.xy, vec2(2.3, 2.7)), v_world.z * 2.4));
    vec3 tint = mix(vec3(0.395, 0.355, 0.31), vec3(0.47, 0.465, 0.42), smoothstep(0.5, 0.85, patches));
    return vec4(linear(tint) * wood * 1.6, 1.5 * (wood - 0.6));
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
  // What reaches the inside of a crown has been through other leaves: it is no longer blue.
  vec3 ambient = mix(vec3(0.185, 0.165, 0.125), vec3(0.36, 0.45, 0.60) * mix(vec3(1.06, 1.0, 0.70), vec3(1.0), open), 0.5 + 0.5 * n.z);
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
  float sun = lit(v_world, 0.0024)*transmission(v_world);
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
  float sun = transmission(v_world) * facing(n) * smoothstep(-0.35, 0.45, dot(n, u_sun));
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

// Three sprays around each tuft, plus a denser, shorter layer near the pilot.
const GRASS_VERT = `${HEAD}${AIR}${WIND}${GROUND}${SUNLIGHT}${TRACK}${TUFTS}
uniform mat4 u_vp;
uniform vec3 u_eye;
uniform vec3 u_drone;
uniform vec2 u_origin;
uniform float u_step;
uniform int u_side;
out vec3 v_light;
out vec3 v_soil;
out vec2 v_uv;
void main() {
  vec2 cell = u_origin + (vec2(gl_InstanceID % u_side, gl_InstanceID / u_side) - float(u_side) * 0.5) * u_step;
  vec2 seed = floor(cell / u_step + 0.5);
  vec4 root = tuft(seed, u_step);
  vec2 en = root.xy;
  float a = root.z;
  float z = height(en);
  float dist = length(vec3(en, z) - u_eye);
  float reach = float(u_side) * 0.49 * u_step;
  // Most of them are behind the lens, too far or have not come up: leave those out early.
  gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
  if (dist > reach || (u_vp * vec4(en, z, 1.0)).w < -1.0) return;
  vec3 ground = photo(en);
  float full = grown(seed, u_step, root.w, turf(en, ground.g, track(en)));
  if (full <= 0.0) return;
  int blade = gl_VertexID >> 2;
  vec2 q = vec2(gl_VertexID & 1, (gl_VertexID >> 1) & 1);
  float turn = a * 6.28 + float(blade) * 2.094;
  vec2 side = vec2(cos(turn), sin(turn));
  // The short layer is a fringe: its sheets are wider than their cell and stand around
  // it, so they join up in a carpet instead of showing one by one.
  bool low = u_step < 0.4;
  float kind = low ? 0.0 : 1.0 + floor(hash21(seed + 2.53) * 3.0);
  if (low && fract(a * 7.0 + float(blade) * 0.37) < 0.5) q.x = 1.0 - q.x;
  // From straight above upright sheets are a star, and on edge a stroke. The ground already
  // shows the grass.
  vec3 look = (vec3(en, z) - u_eye) / dist;
  float tall = full * (1.0 - smoothstep(reach * 0.67, reach, dist))
    * (1.0 - (low ? smoothstep(0.32, 0.64, -look.z) : smoothstep(0.62, 0.90, -look.z)))
    * smoothstep(0.06, 0.26, abs(dot(look.xy, vec2(-side.y, side.x))))
    * (kind == 2.0 ? 1.35 : 1.0);
  float wide = low ? min(1.55 * u_step, 4.5 * tall) : (1.5 + 0.7 * a) * tall;
  if(u_site!=0){
    wide*=low?1.18:0.91;
    tall*=low?1.16:(0.51+0.65*hash21(seed+0.31));
  }
  float apart = low ? 0.27 * u_step : 0.10 * tall;
  vec3 p = vec3(en + side * (q.x - 0.5) * wide + vec2(-side.y, side.x) * apart, z + tall * (q.y - 0.05));
  // Match the simulated WSW gusts. Local wind also bends the tallest stems.
  // It has laid them down for months, each in its own way.
  vec2 lean = vec2(0.13, 0.05) + 0.45 * (vec2(hash21(seed + 3.1), hash21(seed + 5.7)) - 0.5);
  float wave = sin(3.13 * u_time - dot(en, vec2(1.12, 0.43)) + a);
  vec2 gust = breeze(en) * (0.067 + 0.041 * wave);
  vec2 delta = en - u_drone.xy;
  float wash = 1.0 - smoothstep(0.07, 0.72, length(vec3(delta, 0.72 * (u_drone.z - z))));
  p.xy += q.y * tall * (lean + gust + wash * delta * 2.6);
  p.z -= q.y * tall * wash * 0.45;
  v_uv = (vec2(q.x, 1.0 - q.y) * 0.98 + vec2(kind + 0.01, 0.01)) * vec2(0.25, 1.0);
  // Upright blades take the sun from the side, and glow against it (Sousa, 2007).
  float through = pow(max(dot(look, u_sun), 0.0), 4.0);
  // They also get back what the sunlit ground around them returns.
  v_light = (SKYLIGHT + vec3(0.13, 0.10, 0.06)) * (1.0 - 0.5 * canopy(en))
    + SUNSHINE * (0.70 + 0.85 * through) * lit(p + vec3(0.0, 0.0, 0.04), 0.0014);
  // The foot of a tuft is in the shade of its own blades.
  v_light *= (0.82 + 0.36 * a) * mix(low ? 0.74 : 0.46, 1.16, q.y);
  v_soil = soil(ground) * vec3(1.13, 1.04, 0.80);
  if(u_site!=0) {
    vec2 uv=(vec2(0.5)+(en-u_grid.xy)/u_grid.z)/vec2(textureSize(u_ortho0,0));
    vec4 rock=textureLod(u_ortho0,uv,0.);
    float exposure=rock.r;
    v_light*=0.29+0.71*exposure*transmission(p);
    float dry = 0.54*vnoise(en*0.47)+0.29*vnoise(en*0.071)+0.17*a;
    v_soil=u_site==1 ? mix(vec3(0.10,0.049,0.013),vec3(0.55,0.335,0.112),dry):
      mix(vec3(0.026,0.087,0.032),vec3(0.31,0.245,0.076),smoothstep(0.28,0.78,dry));
    if(u_site==2) {
      // Share the meadow's damp patches. Within them the tips are warmer
      // than the roots, with occasional stalks whose seed heads have dried.
      float patchiness=0.58*vnoise(en*0.051+rock.b)+0.42*vnoise(en*0.23+rock.b);
      float straw=smoothstep(0.39,0.70,patchiness+0.08*rock.b+0.17*(dry-0.5));
      v_soil=mix(vec3(0.036,0.106,0.031),vec3(0.25,0.204,0.079),straw);
      v_soil*=mix(vec3(0.56,0.72,0.47),vec3(1.12,1.,0.87),q.y);
      if(kind==2.)v_soil+=vec3(0.066,0.041,0.016)*q.y;
    }
    if(u_site==3)v_soil*=vec3(1.28,1.04,0.85);
  }
  gl_Position = u_vp * vec4(p, 1.0);
}`
const GRASS_FRAG = `${HEAD}${AIR}
uniform sampler2D u_sprays;
in vec3 v_light;
in vec3 v_soil;
in vec2 v_uv;
out vec4 color;
void main() {
  vec4 blade = texture(u_sprays, v_uv);
  if (blade.a < 0.08) discard;
  // As dry as the pasture around it: the sheet only says how each blade differs from the rest.
  vec3 rgb = v_soil * (0.12 + 0.88 * linear(blade.rgb / blade.a) / vec3(0.42, 0.32, 0.15));
  color = vec4(screen(rgb * v_light), smoothstep(0.08, 0.76, blade.a));
}`

// The hiker. What walker.ts packs in three numbers comes apart here.
const WALKER_VERT = `${HEAD}${AIR}
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_look; // tint and open sky; normal and sun; place on the body and stuff
uniform mat4 u_vp;
out vec3 v_world;
out vec3 v_normal;
out vec3 v_tint;
out vec3 v_cloth;
out vec2 v_open; // to the sky and to the sun, past the rest of the body
flat out vec2 v_feel; // how deep it creases and how much it shines
vec4 digits(float n, float base) {
  vec4 d = floor(n / vec4(1.0, base, base * base, base * base * base));
  return d - base * floor(d / base);
}
const vec2 FEEL[6] = vec2[](vec2(1.0, 0.03), vec2(1.0, 0.09), vec2(0.4, 0.07), vec2(0.0, 0.12), vec2(0.25, 0.09), vec2(0.0, 0.9));
void main() {
  vec4 tint = digits(a_look.x, 64.0) / 63.0;
  vec4 facing = digits(a_look.y, 512.0);
  vec4 cloth = digits(a_look.z, 128.0);
  vec2 e = facing.xy / 255.5 - 1.0;
  vec3 n = vec3(e, 1.0 - abs(e.x) - abs(e.y));
  float under = max(-n.z, 0.0);
  n.xy -= vec2(n.x < 0.0 ? -under : under, n.y < 0.0 ? -under : under);
  v_normal = n;
  v_tint = linear(tint.rgb);
  v_open = vec2(tint.a, facing.z / 63.0);
  v_cloth = cloth.xyz / vec3(127.0, 127.0, 63.5);
  v_feel = FEEL[int(cloth.w)];
  v_world = a_pos;
  gl_Position = u_vp * vec4(a_pos, 1.0);
}`
const WALKER_FRAG = `${HEAD}${AIR}${SUNLIGHT}
in vec3 v_world;
in vec3 v_normal;
in vec3 v_tint;
in vec3 v_cloth;
in vec2 v_open;
flat in vec2 v_feel;
uniform vec3 u_eye;
out vec4 color;
void main() {
  vec3 n = normalize(v_normal);
  vec3 eye = normalize(u_eye - v_world);
  vec3 dx = dFdx(v_world);
  vec3 dy = dFdy(v_world);
  float footprint = max(length(dx), length(dy));
  // Cloth hangs in long folds and bunches up at the ankles, the knees, and the waist and
  // elbows. The folds fade before they get thinner than a pixel.
  vec3 p = v_cloth;
  vec3 joint = exp(vec3(-200.0, -140.0, -90.0) * pow(p.z - vec3(0.17, 0.52, 1.10), vec3(2.0)));
  vec2 folds = vec2(vnoise(vec2(p.x + 0.7 * p.y, p.z * 0.45 + p.y * 0.3) * 17.0),
    vnoise(vec2((p.y - 0.6 * p.x) * 12.0, p.z * 31.0 + p.x * 17.0)));
  folds = 1.08 - sqrt(pow(2.0 * folds - 1.0, vec2(2.0)) + 0.03);
  float crumpled = v_feel.x * (1.0 - smoothstep(0.007, 0.03, footprint));
  float bunched = 0.25 + joint.x + joint.y + joint.z;
  float crease = crumpled * dot(folds, vec2(0.0065, 0.0045 * bunched));
  vec3 rx = cross(dy, n);
  vec3 ry = cross(n, dx);
  float area = dot(dx, rx);
  n = normalize(abs(area) * n - sign(area) * (dFdx(crease) * rx + dFdy(crease) * ry));
  float sun = max(dot(n, u_sun), 0.0) * v_open.y * lit(v_world + 0.03 * n, 0.002);
  // Half of what is around is sky and the other half, straw in the same light.
  float shade = canopy(v_world.xy);
  vec3 sky = SKYLIGHT * (1.0 - 0.48 * shade);
  vec3 straw = vec3(0.36, 0.28, 0.16) * (sky + 0.72 * SUNSHINE * (1.0 - 0.8 * shade));
  // Less of both gets to the bottom of a fold.
  float open = v_open.x * (1.0 - crumpled * (0.34 - 0.26 * folds.x - 0.26 * min(bunched, 1.0) * (folds.y - 0.3)));
  vec3 light = mix(straw, 1.25 * sky, 0.5 + 0.5 * n.z) * open + SUNSHINE * sun * mix(1.0, open / v_open.x, 0.5);
  float glint = pow(max(dot(reflect(-eye, n), u_sun), 0.0), 18.0) * sun;
  float rim = pow(1.0 - max(dot(n, eye), 0.0), 4.0) * v_open.x;
  vec3 col = v_tint * light + v_feel.y * (SUNSHINE * glint + 0.8 * sky * rim);
  color = vec4(screen(fogged(col, v_world - u_eye)), gl_FragCoord.w/(1.+gl_FragCoord.w));
}`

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
uniform vec3 u_shift; // camera travel in the previous optical basis, metres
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
  // Opaque surfaces pack 1/(1+distance) in spare alpha. Sky is at
  // infinity. Grass and foliage keep the underlying terrain's depth.
  vec4 centre=textureLod(u_picture,vec2(p.x,p.y*u_lens.y)*0.5+0.5,0.);
  vec3 middle = centre.rgb;
  float inverseDepth=centre.a/max(1.-centre.a,0.015);
  vec3 c = middle;
  vec3 before = u_was * vec3(p * u_lens.x, 1.0) + u_shift*inverseDepth;
  vec2 run = u_shutter * (before.xy / (max(before.z, 0.1) * u_lens.x) - p);
  run*=min(1.,0.034/max(length(run),0.00001));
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

// Drops travel through a repeating world-space volume. The tile wraps
// beyond the fade radius. Velocity is relative to the moving camera during
// the exposure. Occlusion uses the same depth buffer as the forest.
const RAIN_VERT = `${HEAD}${AIR}
uniform mat4 u_vp;
uniform vec3 u_velocity;
uniform vec3 u_air;
uniform float u_pixel;
uniform bool u_wind;
out vec2 v_drop;
flat out float v_strength;
void main(){
  float i=float(gl_InstanceID);
  vec2 seed=vec2(mod(i,131.),floor(i/131.));
  vec3 jitter=vec3(hash21(seed),hash21(seed+3.1),hash21(seed+9.7));
  float fall=5.4+3.9*hash21(seed-5.4);
  vec3 speed=vec3(u_wind?vec2(2.82,1.03):vec2(0.),-fall);
  vec3 delta=mod(16.*jitter+speed*u_time-u_viewOrigin+8.,16.)-8.;
  float d=length(delta);
  // Use the measured flow for exposure. A fixed mean drift transports
  // the volume between frames so a local gust cannot teleport the drops.
  vec3 run=u_air-vec3(0.,0.,fall)-u_velocity;
  vec3 across=cross(delta,run);
  across/=max(length(across),0.0001);
  float near=smoothstep(0.10,0.65,d);
  float width=max(0.0014,d*u_pixel*0.88);
  v_drop=vec2(float(gl_VertexID & 1),float(gl_VertexID >> 1))*2.-1.;
  vec3 p=u_viewOrigin+delta+run*v_drop.y*0.009+across*v_drop.x*width;
  v_strength=near*(1.-smoothstep(4.,7.9,d))*min(0.51,0.0017/width)*(0.47+0.52*jitter.z);
  gl_Position=u_vp*vec4(p,1.);
}`
const RAIN_FRAG = `${HEAD}
in vec2 v_drop;
flat in float v_strength;
out vec4 color;
void main(){
  float profile=(1.-v_drop.x*v_drop.x)*(1.-v_drop.y*v_drop.y);
  color=vec4(0.84,0.93,1.,v_strength*profile);
}`

export const SHADERS = {
  rain: [RAIN_VERT, RAIN_FRAG],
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

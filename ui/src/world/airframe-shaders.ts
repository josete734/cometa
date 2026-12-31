import { AIR, HEAD, SUNLIGHT } from './shaders'
import { SUNBEAM } from './workshop-shaders'

const VERTEX = `${HEAD}
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec3 a_colour;
layout(location = 3) in float a_finish;
layout(location = 4) in vec2 a_disc;
uniform mat4 u_vp;
uniform mat3 u_body;
uniform vec3 u_centre;
uniform bool u_whoop;
uniform vec2 u_lens;
out vec3 v_world;
out vec3 v_normal;
out vec3 v_colour;
flat out int v_finish;
out vec2 v_disc;
out vec3 v_local;
void main() {
  vec3 p = a_pos;
  vec3 n = a_normal;
  v_finish = int(a_finish);
  v_disc = a_disc;
  if (v_finish >= 10) {
    // The pilot sees the gimbal follow the onboard lens, even during a lean.
    vec2 pivot = u_whoop ? vec2(0.015, 0.011) : vec2(0.045, 0.0);
    mat2 tilt = mat2(u_lens.x, u_lens.y, -u_lens.y, u_lens.x);
    v_disc = (p.xz - vec2(0.0, pivot.y)) / (u_whoop ? 0.0043 : 0.0066);
    p.yz = pivot + tilt * (p.yz - pivot);
    n.yz = tilt * n.yz;
    v_finish -= 10;
  }
  v_world = u_centre + u_body * p;
  v_normal = u_body * n;
  v_colour = a_colour;
  v_local = p;
  gl_Position = u_vp * vec4(v_world, 1.0);
}`

const FRAGMENT = `${HEAD}${AIR}${SUNLIGHT}${SUNBEAM}
in vec3 v_world;
in vec3 v_normal;
in vec3 v_colour;
flat in int v_finish;
in vec2 v_disc;
in vec3 v_local;
uniform vec3 u_eye;
uniform bool u_indoor;
uniform bool u_whoop;
uniform vec4 u_hz;
uniform vec4 u_turns;
out vec4 color;

// Integrated coverage of a periodic train of blades. A slowly turning prop has
// crisp swept tips. At speed the same area is spread over the camera exposure.
float sweep(float x, float width) {
  return floor(x) * width + min(fract(x), width);
}
float propeller(int i, float r) {
  float blades = u_whoop ? 3.0 : 2.0;
  float spin = (i == 0 || i == 3) ? -1.0 : 1.0;
  float turns = atan(v_disc.y, v_disc.x) / 6.2831853 - u_turns[i] + spin * r * r * 0.039;
  float chord = (0.117 + 0.11 * sin(3.14159 * r)) * (1.0 - 0.48 * smoothstep(0.82, 1.0, r));
  float width = clamp(blades * chord / (6.2831853 * max(0.21, r)), 0.033, 0.54);
  float aa = clamp(fwidth(r), 0.001, 0.2);
  float span = min(1.0, max(aa * blades / (6.2831853 * max(0.21, r)), u_hz[i] * blades / 160.0));
  float t = turns * blades + 0.5 * (width - span);
  float opacity = (sweep(t + span, width) - sweep(t, width)) / span;
  return opacity * smoothstep(0.08, 0.22, r) * (1.0 - smoothstep(1.0 - aa, 1.0, r));
}

void main() {
  vec3 n = normalize(v_normal);
  vec3 eye = normalize(u_eye - v_world);
  vec3 tint = v_colour;
  float alpha = 1.0;
  if (v_finish >= 4 && v_finish < 8) {
    float r = length(v_disc);
    if (r < 0.075) discard;
    alpha = propeller(v_finish - 4, r);
    if (alpha < 0.004) discard;
    if (dot(n, eye) < 0.0) n = -n;
    if (r > 0.86 && r < 0.95) tint = u_whoop ? vec3(1.0, 0.39, 0.07) : vec3(0.93, 0.91, 0.76);
  }

  if (v_finish == 8) {
    // A recessed mould seam and the darker lower edge of the canopy.
    float aa = clamp(fwidth(v_local.z), 0.0001, 0.0025);
    float seam = 1.0 - smoothstep(0.00019, 0.00049 + aa, abs(v_local.z - 0.0048));
    tint *= (0.74 + 0.26 * smoothstep(0.003, 0.011, v_local.z)) * (1.0 - 0.42 * seam);
  }
  float sky = clamp(0.5 + n.z * 0.5, 0.0, 1.0);
  float visibility;
  vec3 ambient;
  if (u_indoor) {
    vec3 uv = (u_light * vec4(v_world, 1.0)).xyz * 0.5 + 0.5;
    visibility = texture(u_shadow, uv) * sunbeam(v_world, 0.0);
    ambient = mix(vec3(0.36, 0.34, 0.30), vec3(0.95, 1.02, 1.05), sky);
    ambient += max(0.0, -n.x) * vec3(0.23, 0.34, 0.44);
  } else {
    visibility = lit(v_world, 0.002);
    ambient = mix(vec3(0.43, 0.34, 0.26), vec3(0.56, 0.73, 1.02), sky);
    ambient *= 1.0 - 0.17 * canopy(v_world.xy);
  }
  float diffuse = max(dot(n, u_sun), 0.0) * visibility;
  vec3 key = u_indoor ? vec3(3.17, 2.4, 1.6) : vec3(1.56, 1.26, 0.89);
  float occlusion = 0.72 + 0.28 * smoothstep(0.0, 0.013, abs(v_local.z));
  vec3 col = linear(tint) * (ambient + diffuse * key * 0.78) * occlusion;
  float specular = v_finish == 1 ? 0.46 : 0.14;
  vec3 reflection = reflect(-eye, n);
  float rim = pow(1.0 - clamp(dot(n, eye), 0.0, 1.0), 4.0);
  float glint = pow(max(dot(reflection, u_sun), 0.0), v_finish == 1 ? 52.0 : 25.0);
  col += specular * (glint * visibility * key + rim * vec3(0.31, 0.37, 0.47));
  if (v_finish == 2) {
    float window = smoothstep(0.20, 0.27, reflection.z) * (1.0 - smoothstep(0.29, 0.37, reflection.z));
    float glint_ = 1.0 - smoothstep(0.02, 0.21, length(v_disc - vec2(-0.3, 0.36)));
    float iris = smoothstep(0.21, 0.65, length(v_disc));
    col *= 0.34 + 0.66 * iris;
    col += vec3(0.15, 0.43, 0.72) * (0.045 + 0.25 * window + 0.29 * rim) + vec3(1.0,1.05,1.07) * glint_;
  }
  vec2 marker = u_whoop ? vec2(0.0265, 0.0503) : vec2(0.0335, 0.0647);
  float nearLed = length(vec3(abs(v_local.xy) - marker, v_local.z - 0.00065));
  vec3 led = v_local.y > 0.0 ? vec3(0.56, 1.0, 0.94) : vec3(1.0, 0.024, 0.009);
  col += led * (1.0 - smoothstep(0.001, 0.008, nearLed)) * 0.46;
  if (v_finish == 3) col = linear(tint) * 3.75 + vec3(0.1, 0.012, 0.006);
  if (!u_indoor) col = fogged(col, v_world - u_eye);
  color = vec4(screen(col), alpha);
}`

export const AIRFRAME = [VERTEX, FRAGMENT] as const

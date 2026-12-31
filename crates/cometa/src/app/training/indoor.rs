//! Local coordinates in metres. Only the private simulator below can receive
//! the controller's inputs. Nothing here prepares a cockpit lesson or mission.
use super::*;
use cometa_core::demo_sim::{SimConfig, SimInput};
use cometa_core::interiors::Interior;

const DT: f64 = 1. / 30.;
const RESERVE: f64 = 0.09;
type Point = [f64; 3];

pub(super) fn available(app: &CometaApp) -> bool {
    app.bench.is_none()
        && app.confirm.is_none()
        && !app.guiding()
        && app.replaying().is_none()
        && !app.controller.closing()
        && app.controller.idle_for_demo()
        && !(app.page_draws() && app.need_gpu_readback())
        && match &app.demo {
            None => app.can_start_demo(),
            Some(d) => {
                d.video.is_none()
                    && d.fpv.is_some()
                    && !d.challenge.active()
                    && !d.challenge.finished()
            }
        }
}

pub(super) fn routes(selected: Option<Interior>) -> Value {
    json!({
        "selected":selected.map(Interior::id),
        "loft":[
            [[0,5.1,1.58],[0,9.7,1.58]],
            [[0,5.1,1.55],[0,9.8,1.55],[-4.05,9.8,1.55],[-4.05,2.52,1.55],[0,2.52,1.55],[0,0,1.2]]
        ],
        "museum":[
            [[0,10.45,1.62]],
            [[0,10.4,1.62],[4.2,10.4,1.62],[4.2,0,1.62],[0,0,1.2]]
        ],
        "garage":[
            [[0,4.4,0.65],[0,10,0.65]],
            [[0,9.85,1.72],[-4.1,9.85,1.72],[-4.1,0,1.72],[0,0,1.2]]
        ],
        "room":[
            [[0,4.9,0.62],[0,9,0.62]],
            [[0,5.25,1.55],[3.58,5.25,1.55],[3.58,0,1.55],[0,0,1.2]]
        ]
    })
}

fn clearance(boxes: &[[f64; 7]], pos: Point, radius: f64) -> f64 {
    let mut squared = f64::INFINITY;
    for b in boxes {
        let mut d = 0.;
        for k in 0..3 {
            d += (pos[k] - pos[k].clamp(b[k], b[k + 3])).powi(2);
            if d >= squared {
                break;
            }
        }
        squared = squared.min(d);
    }
    (squared.sqrt() - radius).max(0.)
}

fn position(p: &Pose) -> Point {
    [p.e, p.n, p.up]
}

fn sample(p: &Pose, mark: Point, gap: f64, index: usize) -> Value {
    let v = View::new(p);
    json!({"t":p.time,"at":v.pos,"f":v.f,"u":v.u,"drone":position(p),"agl":p.up,
           "walker":null,"mark":mark,"gap":gap,"leg":index})
}

pub(super) fn trial(app: &CometaApp, args: &Args) -> Result<Value, String> {
    if !available(app) {
        return Ok(Value::Null);
    }
    let room = Interior::from_id(args.str("room")?).ok_or("room")?;
    let speed = args.num("speed")?;
    if !(0.5..=1.6).contains(&speed) || !matches!(args.list_len("points"), Some(1..=8)) {
        return Err("route".into());
    }
    let points: Vec<Point> = args.get("points")?;
    if !points.iter().all(|[x, y, z]| {
        (-5.7..=5.7).contains(x) && (-3.7..=11.7).contains(y) && (0.35..=3.45).contains(z)
    }) {
        return Err("point".into());
    }
    let mut sim = Sim::new(&cometa_core::demo::demo_snapshot());
    sim.reset_indoor(false, room);
    let cfg = SimConfig {
        gain: 0.6,
        batt_land_soc: 15,
        geofence_alt_m: 60.,
        geofence_dist_m: 60.,
        geofence_land: false,
    };
    let boxes = room.boxes();
    let radius = sim.hull_radius();
    let initial = sim.pose();
    let mut least = clearance(boxes, position(&initial), radius);
    let mut closest = 0.;
    let mut closest_frame = None;
    let mut samples = vec![sample(&initial, points[0], least, 0)];
    let mut reached = 0;
    let mut distance = 0.;
    let mut reason = "timeout";
    let mut bearing = 0.;
    let mut stable = 0;
    // Keep an explicit time limit even for an impossible or hostile route.
    // The simulated body turns toward the next gate, settles to the requested
    // height, then brakes at the gate. Every step uses measured pose feedback.
    for tick in 1..=2700 {
        let p = sim.pose();
        let mark = points[reached];
        let [dx, dy, dz] = std::array::from_fn(|k| mark[k] - position(&p)[k]);
        let range = dx.hypot(dy);
        if range > 0.32 {
            bearing = dx.atan2(dy).to_degrees();
        }
        let error = (bearing - p.yaw + 180.).rem_euclid(360.) - 180.;
        let (s, c) = p.yaw.to_radians().sin_cos();
        let slew = (1. - error.abs() / 65.).clamp(0., 1.);
        let level = (1. - (dz.abs() - 0.12).max(0.) / 0.32).clamp(0., 1.);
        let gain = (speed / range.max(0.001)).min(1.7) * slew * level / 3.;
        let mut input = SimInput::neutral();
        input.pitch = (s * dx + c * dy) * gain;
        input.roll = (c * dx - s * dy) * gain;
        input.yaw = (error * 0.047).clamp(-0.88, 0.88);
        input.throttle = (dz * 1.35).clamp(-0.56, 0.56);
        sim.step(DT, &input, &cfg);
        let next = sim.pose();
        let step = position(&next)
            .into_iter()
            .zip(position(&p))
            .map(|(x, y)| (x - y).powi(2))
            .sum::<f64>()
            .sqrt();
        distance += step;
        let gap = clearance(boxes, position(&next), radius);
        let near = gap < least;
        if near {
            least = gap;
            closest = next.time;
            closest_frame = Some((next, mark, reached));
        }
        let abort = if sim.contact_count() != 0 || sim.crashed() || gap <= RESERVE {
            Some("clearance")
        } else if sim.phase() != Phase::Flying {
            Some("flight")
        } else {
            None
        };
        let arrived = range < 0.107 && dz.abs() < 0.075 && step / DT < 0.19;
        stable = if arrived { stable + 1 } else { 0 };
        let gate = stable >= 6;
        if tick % 3 == 0 || gate || abort.is_some() {
            samples.push(sample(&next, mark, gap, reached));
        }
        if let Some(stop) = abort {
            reason = stop;
            break;
        }
        if gate {
            reached += 1;
            if reached == points.len() {
                reason = "complete";
                break;
            }
            stable = 0;
        }
    }
    // Retain the exact instant even if it fell between two camera frames.
    if let Some((pose, mark, index)) = closest_frame {
        let i = samples.partition_point(|p| p["t"].as_f64().unwrap() < closest);
        if samples.get(i).is_none_or(|p| p["t"] != closest) {
            samples.insert(i, sample(&pose, mark, least, index));
        }
    }
    Ok(json!({
        "site":app.demo_site.id(),"interior":room.id(),"version":env!("CARGO_PKG_VERSION"),
        "quality":app.gpu_quality_scale,"tan":initial.hfov_tan(),"label":t("Vuelo en interiores"),
        "credit":t("Simulación local"),"wind":false,"lost":false,"samples":samples,
        "complete":reason=="complete","end":reason,"reached":reached,"distance":distance,
        "nearest":least,"closest":closest,"reserve":RESERVE,
        "solids":boxes.iter().skip(2).map(|b|&b[..6]).collect::<Vec<_>>(),
        "webgl":world::renders_in_page(),
    }))
}

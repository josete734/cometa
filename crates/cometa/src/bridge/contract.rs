//! What the page believes about the core, checked by both compilers: this test
//! writes the shape of every slice in many situations to `ui/test/states.ts`,
//! and TypeScript refuses it when a type of the page says otherwise.
use super::*;
use std::collections::BTreeMap;

/// The same value without its figures: the file only changes when a shape does.
fn shape(value: &Value) -> Value {
    match value {
        Value::Number(_) => json!(0),
        Value::String(text) => {
            let mut out = String::new();
            for c in text.chars() {
                if !c.is_ascii_digit() {
                    out.push(c);
                } else if out.ends_with("0.") || out.ends_with("0,") {
                    // «950 ms» and «1.200 ms» are the same shape.
                    out.pop();
                } else if !out.ends_with('0') {
                    out.push('0');
                }
            }
            json!(out)
        }
        Value::Array(items) => {
            let mut items: Vec<_> = items.iter().map(shape).collect();
            // Preserve fixed tuples, including the five coordinates, times
            // and issue code of a review event. Collapse longer samples.
            if items.len() > 5 {
                let mut seen = HashSet::new();
                items.retain(|item| seen.insert(item.to_string()));
            }
            json!(items)
        }
        Value::Object(fields) => {
            let fields = fields
                .iter()
                .map(|(name, value)| (name.clone(), shape(value)));
            Value::Object(fields.collect())
        }
        other => other.clone(),
    }
}

#[test]
fn a_review_event_keeps_all_five_slots_while_a_long_path_is_reduced() {
    let event = json!([4.3, 5.1, 15., 3., 16.]);
    assert_eq!(shape(&event), json!([0, 0, 0, 0, 0]));
    assert_eq!(shape(&json!(vec![event; 20])), json!([[0, 0, 0, 0, 0]]));
}

/// The shape of every slice in this app, unless the class names changed while looking.
fn look(app: &mut CometaApp) -> Option<Vec<(&'static str, Value)>> {
    app.settle();
    let classes = cometa_core::detect::DetectorClasses::shared();
    let seen = ZONES
        .iter()
        .flat_map(|zone| zone.slices)
        .map(|slice| (slice.name, shape(&(slice.make)(app))))
        .collect();
    let still = Arc::ptr_eq(&classes, &cometa_core::detect::DetectorClasses::shared());
    // With Vision off no slice shows them.
    (still || !app.settings.detect).then_some(seen)
}

/// The whole file, as the core would write it now.
fn states() -> String {
    let mut shapes: BTreeMap<&str, BTreeMap<String, Value>> = BTreeMap::new();
    let mut names = HashSet::new();
    for slice in ZONES.iter().flat_map(|zone| zone.slices) {
        assert!(names.insert(slice.name), "two zones send «{}»", slice.name);
    }
    for zone in ZONES {
        for (i, mut app) in (zone.scenes)().into_iter().enumerate() {
            // Tests running beside this one make apps, and each new app writes the class names
            // they all share. If they change while looking, a new copy of the scene is looked
            // at, as the same one has moved on by then: its map folder has been read, say.
            let seen = (0..50)
                .find_map(|attempt| {
                    if attempt > 0 {
                        app = (zone.scenes)().swap_remove(i);
                    }
                    look(&mut app)
                })
                .expect("the class names never stayed still while looking");
            for (name, seen) in seen {
                let known = shapes.entry(name).or_default();
                known.insert(seen.to_string(), seen);
            }
        }
    }
    let shapes: BTreeMap<_, Vec<_>> = shapes
        .into_iter()
        .map(|(name, seen)| (name, seen.into_values().collect()))
        .collect();
    let body = serde_json::to_string_pretty(&shapes).unwrap();
    format!(
        "// Written by the test `the_page_knows_every_shape_the_core_sends`. Do not edit.\n\
         import type {{ Slices }} from '../src/bridge/types'\n\n\
         export const states: {{ [K in keyof Slices]: Slices[K][] }} = {body}\n"
    )
}

#[test]
fn the_page_knows_every_shape_the_core_sends() {
    // Some texts name the system: a single one can own the file.
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ui/test/states.ts");
    let known = std::fs::read_to_string(path).unwrap_or_default();
    let mut file = states();
    if cfg!(target_os = "macos") && file != known {
        // On a busy machine a scene can grow old while it waits its turn: look twice.
        file = states();
        if file != known {
            // Without them a failure on another machine cannot be understood from its log.
            let old: HashSet<&str> = known.lines().collect();
            let new: Vec<&str> = file.lines().filter(|l| !old.contains(l)).take(20).collect();
            std::fs::write(path, &file).unwrap();
            panic!("ui/test/states.ts was old and has been written again: run `pnpm check` in ui/, which says whether the page agrees. New lines: {new:#?}");
        }
    }
}

//! Recursos de la interfaz dentro del ejecutable e icono en el de Windows.
use std::fmt::Write;
use std::path::Path;

/// The faces that `ui/src/app.css` names.
const FONTS: [&str; 5] = [
    "BigShouldersDisplay.woff2",
    "Geist-Regular.ttf",
    "Geist-Medium.ttf",
    "Geist-SemiBold.ttf",
    "GeistMono-Regular.ttf",
];

/// The updater replaces only the executable, so the page travels inside it:
/// what `ui/` builds into `assets/ui`, and its fonts.
fn main() {
    let assets = Path::new(&std::env::var("CARGO_MANIFEST_DIR").expect("cargo")).join("assets");
    println!("cargo:rerun-if-changed=assets/ui");
    println!("cargo:rerun-if-changed=assets/fonts");
    let mut files: Vec<_> = std::fs::read_dir(assets.join("ui"))
        .expect("recursos de la interfaz: ejecuta `pnpm build` en ui/")
        .map(|entry| entry.expect("recurso").path())
        .inspect(|path| {
            assert!(
                path.is_file(),
                "UI bundles must be flat: {}",
                path.display()
            )
        })
        // The licences are text for the About page, not something the page loads.
        .filter(|path| path.extension().is_some_and(|ext| ext != "md"))
        .map(|path| {
            (
                path.file_name().expect("nombre").to_string_lossy().into(),
                path,
            )
        })
        .chain(FONTS.map(|name| (format!("fonts/{name}"), assets.join("fonts").join(name))))
        .collect();
    files.sort();
    let mut table = String::from("pub(super) static EMBEDDED: &[(&str, &[u8])] = &[\n");
    for (name, path) in files {
        // A shared Cargo cache may outlive an extracted source tree.
        // Resolve paths in the crate being compiled, never in the old checkout.
        let relative = path.strip_prefix(&assets).expect("asset path");
        writeln!(
            table,
            r#"    ({name:?}, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/", {relative:?}))),"#
        ).expect("tabla");
    }
    table.push_str("];\n");
    let out = std::env::var("OUT_DIR").expect("cargo");
    std::fs::write(Path::new(&out).join("embedded.rs"), table).expect("tabla de recursos");

    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.compile().expect("recursos de Windows (icono)");
    }
}

//! Icono de Cometa en el ejecutable de Windows.
fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.compile().expect("recursos de Windows (icono)");
    }
}

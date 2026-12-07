//! Recursos de Windows: icono del exe (el mismo dron-ámbar del original ally-neo).
fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.compile().expect("recursos de Windows (icono)");
    }
}

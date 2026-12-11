## Qué cambia

<!-- Una o dos frases. Enlaza el issue si lo hay. -->

## Cómo se ha probado

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] Probado en `--demo` (si toca la interfaz)
- [ ] Probado con el dron o en banco (si toca vuelo, enlace o failsafes): describe cómo

## Seguridad de vuelo

- [ ] No debilita SEGURO, el gate de GPS ni los failsafes, o lo explico aquí y añado tests
- [ ] Entrada nueva en `CHANGELOG.md` si el cambio se nota al usar la app

# Cometa (public repository)

Read CONTRIBUTING.md before changing code: it rules setup, safety-critical code and releases. This file only adds what bites.

## Checks
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --locked -- -D warnings
    cargo test --workspace --locked
    python3 -X utf8 -B scripts/verify_flight_review.py

- macOS without pkg-config: prefix cargo with `FFMPEG_DIR="$(brew --prefix ffmpeg)"`.
- UI changes (Node 24): in `ui/`, `pnpm install --frozen-lockfile && pnpm check && pnpm test && pnpm build`; commit `crates/cometa/assets/ui` with the change.
- `scripts/verify.sh` (macOS) runs everything and ends with a demo in a real window.
- After a core change, contract tests rewrite `ui/test/camera.json` or `states.ts` and fail once: check them with `pnpm test` and `pnpm check` in `ui/`, then run again. Never set `COMETA_NO_AUDIO` for `cargo test`: it rewrites `states.ts` wrongly.

## Running the app
- Never on the real profile: point `COMETA_HOME`, `COMETA_FLIGHTS` and `COMETA_MODELS_DIR` to temporary folders, as `scripts/verify.sh` does. `COMETA_HOME` alone still writes flights to a removable disk if one is mounted.
- Do not launch or close Cometa where someone may be flying. Release builds ignore `COMETA_NO_WINDOW`.

## Never
- Weaken a failsafe or a gate, or claim something was flown or tested when it was not.
- Build a mode that spins motors to discharge a battery, or ship `DirectML.dll` in a package (Microsoft licence; Cometa is GPL).
- Run a bare `cargo clean`: `target/` may hold local benches that are not in git. Use `cargo clean --profile dev`.
- Commit personal data: user paths, network names, keys, real coordinates, captures or logs.
- Tag or deploy unless asked. A `vX.Y.Z` tag starts `release.yml`. A push to `main` touching `site/**`, `docs/img/**`, `docs/examples/oaks.csv`, the app icon or fonts, or `pages.yml` republishes GitHub Pages. `pnpm run deploy` in `cloud/site` or `cloud/app` is production.

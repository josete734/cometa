// Assemble the panel SPA and its cloud-only pages into ./public before Vite builds.
// Canonical panel assets stay in crates/cometa/assets/web so local and cloud share one UI.
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync, existsSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const project = resolve(here, "..");
const repo = resolve(project, "..", "..");
const out = join(project, "public");
const web = join(repo, "crates", "cometa", "assets", "web");
const fonts = join(repo, "crates", "cometa", "assets", "fonts");
const extra = join(project, "static");

rmSync(out, { recursive: true, force: true });
mkdirSync(join(out, "fonts"), { recursive: true });
cpSync(join(web, "i18n.js"), join(out, "i18n.js"));
// Keep the same two assets and restrictive CSP as the Rust panel.
for (const ext of ["css", "js"]) {
  const review = readFileSync(join(repo, "site", "review." + ext), "utf8");
  const panel = readFileSync(join(web, "app." + ext), "utf8");
  writeFileSync(join(out, "app." + ext), review + "\n" + panel);
}
// Same single source as the desktop build: the workspace version from Cargo.toml.
const cargo = readFileSync(join(repo, "Cargo.toml"), "utf8");
const version = /\[workspace\.package\][^[]*?\bversion\s*=\s*"([^"]+)"/.exec(cargo)?.[1];
if (!version) throw new Error("workspace version not found in Cargo.toml");
writeFileSync(join(out, "index.html"), readFileSync(join(web, "index.html"), "utf8").replaceAll("{{VERSION}}", version));
for (const file of ["Inter-Regular.ttf", "Inter-SemiBold.ttf", "GeistMono-Regular.ttf", "BigShouldersDisplay.woff2"]) {
  cpSync(join(fonts, file), join(out, "fonts", file));
}
cpSync(join(repo, "crates", "cometa", "assets", "icon.png"), join(out, "icon.png"));
if (existsSync(extra)) {
  cpSync(extra, out, { recursive: true });
}
const csp = [
  "default-src 'self'",
  "script-src 'self'",
  "style-src 'self'",
  "img-src 'self' data:",
  "font-src 'self'",
  "connect-src 'self'",
  "frame-ancestors 'none'",
  "base-uri 'none'",
  "form-action 'self'",
].join("; ");
writeFileSync(
  join(out, "_headers"),
  [
    "/*",
    `  Content-Security-Policy: ${csp}`,
    "  X-Content-Type-Options: nosniff",
    "  X-Frame-Options: DENY",
    "  Referrer-Policy: no-referrer",
    "  Cache-Control: no-cache",
    "",
  ].join("\n"),
);
console.log(`cloud assets ready in ${out}`);

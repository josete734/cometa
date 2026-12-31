"""Exercise only an isolated local Cloudflare worker. Requires the installed pnpm lockfile."""
import os
from pathlib import Path
import re
import secrets
import shutil
import signal
import socket
import subprocess
import tempfile
import time
import urllib.request

repo = Path(__file__).resolve().parents[1]
source = repo / "cloud/app"
with tempfile.TemporaryDirectory(prefix="cometa-worker-") as work:
    app = Path(work) / "cloud/app"
    app.mkdir(parents=True)
    for name in ("src", "scripts", "migrations", "static"):
        shutil.copytree(source / name, app / name)
    for name in ("cloudflare.config.ts", "vite.config.ts", "tsconfig.json", "package.json", "pnpm-lock.yaml", "pnpm-workspace.yaml"):
        shutil.copyfile(source / name, app / name)
    shutil.copytree(source / "node_modules", app / "node_modules",symlinks=True,ignore=shutil.ignore_patterns(".vite",".mf"))
    shutil.copyfile(repo / "Cargo.toml", Path(work) / "Cargo.toml")
    (Path(work) / "crates").symlink_to(repo / "crates", target_is_directory=True)
    (Path(work) / "site").mkdir()
    for name in ("review.css", "review.js"):
        shutil.copyfile(repo / "site" / name, Path(work) / "site" / name)
    (app / ".dev.vars").write_text("DEV_LOGIN_EMAIL=dev@cometapp.local\nAUTH_SECRET=" + secrets.token_hex(32) + "\n")
    env = {**os.environ, "CI":"true", "CF_TELEMETRY_DISABLED":"1"}
    subprocess.run(["node","scripts/assets.mjs"],cwd=app,env=env,check=True)
    # Run the same migrations as a new deployment, on the temporary local D1.
    # The CLI accepts only database IDs, not resource names or bindings.
    config = (app / "cloudflare.config.ts").read_text(encoding="utf-8")
    binding = re.search(r'\bDB:\s*bindings\.d1\(\{[^}]*\bid:\s*"([a-f0-9-]+)"', config)
    if not binding:
        raise RuntimeError("Missing local D1 binding for DB")
    subprocess.run(
        ["node_modules/.bin/cf", "d1", "migrations", "apply", binding[1], "--local"],
        cwd=app, env=env, check=True, timeout=90,
    )
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0))
        port = sock.getsockname()[1]
    url = f"http://127.0.0.1:{port}"
    env.update(BASE=url, COMETA_CLOUD_TEST_BASE=url)
    dev = subprocess.Popen(["node_modules/.bin/cf","dev","--host","127.0.0.1","--port",str(port),"--strictPort"],
                           cwd=app, env=env, start_new_session=True)
    try:
        for attempt in range(90):
            if dev.poll() is not None:
                raise RuntimeError("local worker stopped")
            try:
                with urllib.request.urlopen(url + "/api/health",timeout=1) as response:
                    if response.status == 200:
                        break
            except OSError:
                time.sleep(0.5)
        else:
            raise TimeoutError("local worker did not start")
        subprocess.run(["node_modules/.bin/tsc","--noEmit"],cwd=app,env=env,check=True)
        subprocess.run(["node","scripts/smoke.mjs"],cwd=app,env=env,check=True,timeout=120)
        if os.getenv("COMETA_WORKER_RUST"):
            # A stale filter also exits successfully when it runs zero tests.
            case = "cloud_worker::desktop_client_syncs_against_local_worker"
            result = subprocess.run(
                ["cargo", "test", "--locked", "-p", "cometa-core", "--test", "integration",
                 "--", "--ignored", "--exact", case, "--format", "pretty", "--color", "never"],
                cwd=repo, env=env, timeout=180, stdout=subprocess.PIPE,
                text=True, encoding="utf-8", errors="replace",
            )
            print(result.stdout, flush=True)
            result.check_returncode()
            if f"test {case} ... ok" not in result.stdout.splitlines():
                raise RuntimeError(f"Local worker test did not run: {case}")
    finally:
        if dev.poll() is None:
            os.killpg(dev.pid,signal.SIGTERM)
            try:
                dev.wait(timeout=10)
            except subprocess.TimeoutExpired:
                os.killpg(dev.pid,signal.SIGKILL)
                dev.wait()

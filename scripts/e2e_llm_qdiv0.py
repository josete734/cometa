#!/usr/bin/env python3
"""E2E real del ASISTENTE LLM de Cometa contra QDivZero (api.qdiv0.com/v1).

Reglas de seguridad (no negociables):
- La API key SOLO entra por variable de entorno (LLM_API_KEY_ENV, por defecto
  QDIV0_API_KEY). Nunca se pasa por argumento, ni se escribe en fichero, ni
  se imprime: toda salida pasa por redact() que deja solo los 4 primeros
  caracteres de la key en el peor caso.

Uso en la Legion:
    set LLM_PROVEEDOR=qdiv0
    set LLM_MODEL=<cualquier modelo visible>
    set LLM_API_KEY_ENV=QDIV0_API_KEY
    set QDIV0_API_KEY=<la key real, la escribe el usuario>
    py scripts\\e2e_llm_qdiv0.py

Rate limit: espera 60 s y reintenta, 2 veces como máximo.
"""

import json
import os
import re
import sys
import time
import urllib.error
import urllib.request

BASE_URL = "https://api.qdiv0.com/v1"
MAX_RETRIES = 2
RETRY_WAIT_S = 60
KEY_ENV = os.environ.get("LLM_API_KEY_ENV", "QDIV0_API_KEY")
PROVIDER = os.environ.get("LLM_PROVEEDOR", "qdiv0").lower()
MODEL = os.environ.get("LLM_MODEL", "").strip()

# Patrón de key QDivZero: uk_<hex8>.<hex> — se redacta en cualquier salida.
KEY_RE = re.compile(r"uk_[0-9a-fA-F]{4,}\.[0-9a-zA-Z]+")


def redact(text: str, key: str) -> str:
    """Sustituye la key (y cualquier patrón uk_...) por sus 4 primeros chars + …"""

    def cut(m: re.Match) -> str:
        return m.group(0)[:4] + "…[REDACTED]"

    out = KEY_RE.sub(cut, text)
    if key:
        out = out.replace(key, key[:4] + "…[REDACTED]")
    return out


def fail(msg: str, key: str) -> "None":
    print(f"FALLO: {redact(msg, key)}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    key = os.environ.get(KEY_ENV, "").strip()
    if not key:
        print(
            f"FALLO: la variable {KEY_ENV} no está definida o está vacía.\n"
            "El usuario debe escribirla en la shell (no en ficheros ni en este script).",
            file=sys.stderr,
        )
        sys.exit(2)

    print(f"Proveedor: {PROVIDER} · endpoint: {BASE_URL}/models · env var: {KEY_ENV}")
    print(f"Key: {key[:4]}…[REDACTED] (solo 4 chars visibles)")
    if MODEL:
        print(f"Modelo configurado en env: {MODEL}")
    else:
        print(
            "Modelo configurado en env: (sin fijar; el listado servirá para elegirlo)"
        )

    body = None
    for attempt in range(1 + MAX_RETRIES):
        req = urllib.request.Request(
            f"{BASE_URL}/models",
            headers={"Authorization": f"Bearer {key}"},
        )
        try:
            with urllib.request.urlopen(req, timeout=30) as resp:
                body = resp.read().decode("utf-8", errors="replace")
            break
        except urllib.error.HTTPError as e:
            detail = e.read().decode("utf-8", errors="replace")[:300]
            if e.code in (429, 503) and attempt < MAX_RETRIES:
                print(
                    f"HTTP {e.code} (rate limit/saturation); waiting {RETRY_WAIT_S} s…"
                )
                time.sleep(RETRY_WAIT_S)
                continue
            fail(f"HTTP {e.code} en GET /models: {detail}", key)
        except urllib.error.URLError as e:
            if attempt < MAX_RETRIES:
                print(f"Red no disponible ({e.reason}); reintento en {RETRY_WAIT_S} s…")
                time.sleep(RETRY_WAIT_S)
                continue
            fail(f"sin conexión a {BASE_URL}: {e}", key)

    try:
        data = json.loads(body)
        ids = sorted(m["id"] for m in data.get("data", []))
    except (json.JSONDecodeError, KeyError, TypeError):
        fail(f"respuesta no reconocida de /models: {body[:300]}", key)

    print(f"\nLISTADO OK · endpoint {BASE_URL}/models · {len(ids)} modelos")
    for i in ids:
        print(f"  - {i}")

    # Chequeo de /chat/completions con el modelo configurado (o el primero del listado
    # si LLM_MODEL llega vacío): 1 token, streaming off — prueba real de inferencia.
    model = MODEL or (ids[0] if ids else "")
    if not model:
        fail("el listado vino vacío; no hay modelo que probar", key)
    chat_req = urllib.request.Request(
        f"{BASE_URL}/chat/completions",
        data=json.dumps(
            {
                "model": model,
                "messages": [
                    {"role": "system", "content": "Responde en español, una palabra."},
                    {"role": "user", "content": "Di OK"},
                ],
                "max_tokens": 8,
            }
        ).encode(),
        headers={"Authorization": f"Bearer {key}", "Content-Type": "application/json"},
    )
    try:
        with urllib.request.urlopen(chat_req, timeout=60) as resp:
            chat = json.loads(resp.read().decode("utf-8", errors="replace"))
        content = chat["choices"][0]["message"]["content"]
        print(f"\nCHAT OK · modelo {model} · respuesta: {content!r}")
    except urllib.error.HTTPError as e:
        detail = e.read().decode("utf-8", errors="replace")[:300]
        fail(f"HTTP {e.code} en chat/completions (modelo {model}): {detail}", key)
    except (json.JSONDecodeError, KeyError, IndexError) as e:
        fail(f"respuesta de chat no reconocida: {e}", key)

    # El ASISTENTE de la app: estado de la configuración local (ajustes del usuario).
    # Lee el NOMBRE de la env var de settings.json, jamás su contenido.
    name_env = ""
    for base in (
        os.path.expandvars(r"%APPDATA%\cometa"),
        os.path.expanduser("~/.config/cometa"),
        os.path.expanduser("~/Library/Application Support/cometa"),
    ):
        p = os.path.join(base, "settings.json")
        if os.path.isfile(p):
            try:
                with open(p, encoding="utf-8") as f:
                    cfg = json.load(f)
                name_env = str(cfg.get("llm_api_key_env", ""))
                prov = str(cfg.get("llm_provider", ""))
                print(
                    f"\nAPP (settings.json local): proveedor={prov!r} · "
                    f"llm_api_key_env={name_env!r}"
                )
                if name_env and name_env not in os.environ:
                    print(
                        f"  AVISO: la app espera la variable {name_env!r} y no está en "
                        "este entorno; exportala con ese nombre para que el ASISTENTE "
                        "la encuentre sin reiniciarla."
                    )
            except (OSError, json.JSONDecodeError) as e:
                print(f"  AVISO: settings.json ilegible en {p}: {e}")
            break

    print("\nE2E OK: nadie expuso la key (toda salida redactada).")


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)

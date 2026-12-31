// Written by the test `the_page_knows_every_shape_the_core_sends`. Do not edit.
import type { Slices } from '../src/bridge/types'

export const states: { [K in keyof Slices]: Slices[K][] } = {
  "aim": [
    null,
    {
      "x": 0,
      "y": 0,
      "label": "Piloto virtual, 0 m",
      "tone": "info",
      "ring": null
    },
    {
      "x": 0,
      "y": 0,
      "label": "Punto de observación, 0 m",
      "tone": "info",
      "ring": [
        [
          0,
          0
        ]
      ]
    }
  ],
  "airspace": [
    {
      "zones": {
        "loading": true,
        "updating": false,
        "error": "No se pudieron descargar las zonas",
        "data": {
          "updated": "0-0-0",
          "downloaded": "0-0-0",
          "days": 0,
          "old": true,
          "counts": [
            0,
            0,
            0
          ],
          "discarded": 0
        },
        "overlay": "airspace/abc.json"
      },
      "pilot": {
        "fix": null,
        "status": "Sin receptor GNSS",
        "searching": false,
        "port": "",
        "windows": false,
        "ip": false,
        "canSearch": false
      },
      "weather": {
        "demo": true,
        "wind": {
          "text": "0 m/s",
          "aloft": "A 0 m: 0 m/s · a 0 m: 0 m/s",
          "from": 0,
          "tone": "ok"
        },
        "loading": false,
        "error": null,
        "place": "Despegue",
        "located": true,
        "neo": true
      },
      "traffic": {
        "demo": true,
        "status": {
          "text": "Aviones simulados, sin red",
          "tone": "info"
        },
        "url": "",
        "cloud": false,
        "hasKey": false
      }
    },
    {
      "zones": {
        "loading": true,
        "updating": false,
        "error": null,
        "data": null,
        "overlay": null
      },
      "pilot": {
        "fix": null,
        "status": "Sin receptor GNSS",
        "searching": false,
        "port": "",
        "windows": false,
        "ip": false,
        "canSearch": false
      },
      "weather": {
        "demo": false,
        "wind": null,
        "loading": false,
        "error": null,
        "place": "Despegue",
        "located": true,
        "neo": false
      },
      "traffic": {
        "demo": false,
        "status": {
          "text": "Desactivado",
          "tone": "idle"
        },
        "url": "",
        "cloud": false,
        "hasKey": false
      }
    },
    {
      "zones": {
        "loading": true,
        "updating": false,
        "error": null,
        "data": null,
        "overlay": null
      },
      "pilot": {
        "fix": null,
        "status": "Sin receptor GNSS",
        "searching": false,
        "port": "",
        "windows": false,
        "ip": false,
        "canSearch": false
      },
      "weather": {
        "demo": false,
        "wind": null,
        "loading": false,
        "error": null,
        "place": "Despegue",
        "located": true,
        "neo": true
      },
      "traffic": {
        "demo": false,
        "status": {
          "text": "Desactivado",
          "tone": "idle"
        },
        "url": "",
        "cloud": false,
        "hasKey": false
      }
    },
    {
      "zones": {
        "loading": true,
        "updating": false,
        "error": null,
        "data": null,
        "overlay": null
      },
      "pilot": {
        "fix": null,
        "status": "Sin receptor GNSS",
        "searching": false,
        "port": "",
        "windows": false,
        "ip": false,
        "canSearch": false
      },
      "weather": {
        "demo": false,
        "wind": null,
        "loading": false,
        "error": null,
        "place": null,
        "located": false,
        "neo": false
      },
      "traffic": {
        "demo": false,
        "status": {
          "text": "Desactivado",
          "tone": "idle"
        },
        "url": "",
        "cloud": false,
        "hasKey": false
      }
    },
    {
      "zones": {
        "loading": true,
        "updating": false,
        "error": null,
        "data": null,
        "overlay": null
      },
      "pilot": {
        "fix": null,
        "status": "Sin receptor GNSS",
        "searching": false,
        "port": "",
        "windows": false,
        "ip": false,
        "canSearch": false
      },
      "weather": {
        "demo": false,
        "wind": null,
        "loading": false,
        "error": null,
        "place": null,
        "located": false,
        "neo": true
      },
      "traffic": {
        "demo": false,
        "status": {
          "text": "Desactivado",
          "tone": "idle"
        },
        "url": "",
        "cloud": false,
        "hasKey": false
      }
    },
    {
      "zones": {
        "loading": true,
        "updating": false,
        "error": null,
        "data": null,
        "overlay": null
      },
      "pilot": {
        "fix": null,
        "status": "Sin receptor GNSS",
        "searching": false,
        "port": "",
        "windows": false,
        "ip": false,
        "canSearch": false
      },
      "weather": {
        "demo": true,
        "wind": {
          "text": "0 m/s",
          "aloft": "A 0 m: 0 m/s · a 0 m: 0 m/s",
          "from": 0,
          "tone": "ok"
        },
        "loading": false,
        "error": null,
        "place": "Despegue",
        "located": true,
        "neo": true
      },
      "traffic": {
        "demo": true,
        "status": {
          "text": "Aviones simulados, sin red",
          "tone": "info"
        },
        "url": "",
        "cloud": false,
        "hasKey": false
      }
    },
    {
      "zones": {
        "loading": true,
        "updating": false,
        "error": null,
        "data": null,
        "overlay": null
      },
      "pilot": {
        "fix": null,
        "status": "Sin receptor GNSS",
        "searching": false,
        "port": "",
        "windows": false,
        "ip": false,
        "canSearch": false
      },
      "weather": {
        "demo": true,
        "wind": {
          "text": "0 m/s",
          "aloft": "A 0 m: 0 m/s · a 0 m: 0 m/s",
          "from": 0,
          "tone": "ok"
        },
        "loading": false,
        "error": null,
        "place": "Piloto virtual",
        "located": true,
        "neo": true
      },
      "traffic": {
        "demo": true,
        "status": {
          "text": "Aviones simulados, sin red",
          "tone": "info"
        },
        "url": "",
        "cloud": false,
        "hasKey": false
      }
    },
    {
      "zones": {
        "loading": true,
        "updating": false,
        "error": null,
        "data": null,
        "overlay": null
      },
      "pilot": {
        "fix": null,
        "status": "Sin receptor GNSS",
        "searching": false,
        "port": "",
        "windows": false,
        "ip": false,
        "canSearch": true
      },
      "weather": {
        "demo": false,
        "wind": null,
        "loading": false,
        "error": null,
        "place": "Última posición del dron",
        "located": true,
        "neo": false
      },
      "traffic": {
        "demo": false,
        "status": {
          "text": "Desactivado",
          "tone": "idle"
        },
        "url": "",
        "cloud": false,
        "hasKey": false
      }
    },
    {
      "zones": {
        "loading": true,
        "updating": false,
        "error": null,
        "data": null,
        "overlay": null
      },
      "pilot": {
        "fix": null,
        "status": "Sin receptor GNSS",
        "searching": false,
        "port": "",
        "windows": false,
        "ip": false,
        "canSearch": true
      },
      "weather": {
        "demo": false,
        "wind": null,
        "loading": false,
        "error": null,
        "place": null,
        "located": false,
        "neo": false
      },
      "traffic": {
        "demo": false,
        "status": {
          "text": "Desactivado",
          "tone": "idle"
        },
        "url": "",
        "cloud": false,
        "hasKey": false
      }
    },
    {
      "zones": {
        "loading": true,
        "updating": false,
        "error": null,
        "data": {
          "updated": null,
          "downloaded": "0-0-0",
          "days": 0,
          "old": false,
          "counts": [
            0,
            0,
            0
          ],
          "discarded": 0
        },
        "overlay": null
      },
      "pilot": {
        "fix": null,
        "status": "Sin receptor GNSS",
        "searching": false,
        "port": "",
        "windows": false,
        "ip": false,
        "canSearch": false
      },
      "weather": {
        "demo": true,
        "wind": {
          "text": "0 m/s",
          "aloft": "A 0 m: 0 m/s · a 0 m: 0 m/s",
          "from": 0,
          "tone": "ok"
        },
        "loading": false,
        "error": null,
        "place": "Despegue",
        "located": true,
        "neo": true
      },
      "traffic": {
        "demo": true,
        "status": {
          "text": "Aviones simulados, sin red",
          "tone": "info"
        },
        "url": "",
        "cloud": false,
        "hasKey": false
      }
    }
  ],
  "alerts": [
    {
      "main": null,
      "second": null,
      "toasts": []
    },
    {
      "main": null,
      "second": {
        "title": "Flechas para moverte · W/S altura · A/D giro",
        "detail": "L aterriza. Esc: pausa",
        "tone": "info"
      },
      "toasts": []
    },
    {
      "main": {
        "title": "Seguro activo con los motores en marcha",
        "detail": "Pulsa Aterrizar.",
        "tone": "warn"
      },
      "second": null,
      "toasts": []
    },
    {
      "main": {
        "title": "Sin GPS",
        "detail": "Espera un momento",
        "tone": "warn"
      },
      "second": null,
      "toasts": [
        {
          "title": "Foto guardada",
          "detail": "0 × 0",
          "tone": "ok",
          "id": 0
        }
      ]
    },
    {
      "main": {
        "title": "Sin datos desde hace 0 s",
        "detail": "El dron aplicará su propia maniobra; no la podemos comprobar.",
        "tone": "danger"
      },
      "second": null,
      "toasts": []
    },
    {
      "main": {
        "title": "Sin telemetría del dron",
        "detail": "El control sigue activo, pero no llega confirmación.",
        "tone": "danger"
      },
      "second": null,
      "toasts": []
    }
  ],
  "around": [
    {
      "wind": null,
      "zone": null
    },
    {
      "wind": null,
      "zone": {
        "text": "Zona sin comprobar",
        "tone": "idle"
      }
    },
    {
      "wind": {
        "text": "0 m/s",
        "aloft": "A 0 m: 0 m/s · a 0 m: 0 m/s",
        "from": 0,
        "tone": "ok"
      },
      "zone": null
    }
  ],
  "assistant": [
    {
      "prompts": [
        "¿Qué tiempo hace?",
        "¿Hay espacio aéreo restringido?",
        "¿Hay tráfico cerca?",
        "¿Cuál fue el último vuelo?"
      ],
      "provider": "none",
      "model": "",
      "needsKey": false,
      "hasKey": false,
      "ready": false,
      "models": {
        "loading": false,
        "list": null,
        "error": "El proveedor no acepta la clave · Revísala"
      },
      "share": {
        "telemetry": false,
        "archive": false,
        "history": false
      },
      "messages": [],
      "partial": null,
      "error": null,
      "needsProvider": false,
      "demo": false,
      "voice": {
        "on": false,
        "state": "idle",
        "note": "",
        "flying": false,
        "level": 0,
        "seconds": 0,
        "limit": 0,
        "model": "missing",
        "modelBytes": 0,
        "canDownload": true,
        "download": null,
        "downloadError": "x",
        "compiled": true
      }
    },
    {
      "prompts": [
        "¿Qué tiempo hace?",
        "¿Hay espacio aéreo restringido?",
        "¿Hay tráfico cerca?",
        "¿Cuál fue el último vuelo?"
      ],
      "provider": "none",
      "model": "",
      "needsKey": false,
      "hasKey": false,
      "ready": false,
      "models": {
        "loading": false,
        "list": null,
        "error": null
      },
      "share": {
        "telemetry": false,
        "archive": false,
        "history": false
      },
      "messages": [],
      "partial": null,
      "error": null,
      "needsProvider": false,
      "demo": false,
      "voice": {
        "on": false,
        "state": "idle",
        "note": "",
        "flying": false,
        "level": 0,
        "seconds": 0,
        "limit": 0,
        "model": "missing",
        "modelBytes": 0,
        "canDownload": true,
        "download": null,
        "downloadError": null,
        "compiled": true
      }
    },
    {
      "prompts": [
        "¿Qué tiempo hace?",
        "¿Hay espacio aéreo restringido?",
        "¿Hay tráfico cerca?",
        "¿Cuál fue el último vuelo?"
      ],
      "provider": "none",
      "model": "",
      "needsKey": false,
      "hasKey": false,
      "ready": false,
      "models": {
        "loading": false,
        "list": null,
        "error": null
      },
      "share": {
        "telemetry": false,
        "archive": false,
        "history": false
      },
      "messages": [],
      "partial": null,
      "error": null,
      "needsProvider": false,
      "demo": false,
      "voice": {
        "on": false,
        "state": "idle",
        "note": "",
        "flying": true,
        "level": 0,
        "seconds": 0,
        "limit": 0,
        "model": "missing",
        "modelBytes": 0,
        "canDownload": true,
        "download": null,
        "downloadError": null,
        "compiled": true
      }
    },
    {
      "prompts": [
        "¿Qué tiempo hace?",
        "¿Hay espacio aéreo restringido?",
        "¿Hay tráfico cerca?",
        "¿Cuál fue el último vuelo?"
      ],
      "provider": "none",
      "model": "",
      "needsKey": false,
      "hasKey": false,
      "ready": false,
      "models": {
        "loading": false,
        "list": null,
        "error": null
      },
      "share": {
        "telemetry": false,
        "archive": false,
        "history": false
      },
      "messages": [],
      "partial": null,
      "error": null,
      "needsProvider": false,
      "demo": true,
      "voice": {
        "on": false,
        "state": "idle",
        "note": "",
        "flying": false,
        "level": 0,
        "seconds": 0,
        "limit": 0,
        "model": "missing",
        "modelBytes": 0,
        "canDownload": true,
        "download": null,
        "downloadError": null,
        "compiled": true
      }
    },
    {
      "prompts": [
        "¿Qué tiempo hace?",
        "¿Hay espacio aéreo restringido?",
        "¿Hay tráfico cerca?",
        "¿Cuál fue el último vuelo?"
      ],
      "provider": "ollama",
      "model": "",
      "needsKey": false,
      "hasKey": false,
      "ready": false,
      "models": {
        "loading": false,
        "list": [
          "llama"
        ],
        "error": null
      },
      "share": {
        "telemetry": false,
        "archive": false,
        "history": false
      },
      "messages": [
        {
          "mine": true,
          "text": "¿Qué tiempo hace?"
        },
        {
          "mine": false,
          "text": "Calma."
        }
      ],
      "partial": null,
      "error": {
        "text": "El proveedor no ha contestado nada",
        "tone": "warn"
      },
      "needsProvider": false,
      "demo": false,
      "voice": {
        "on": false,
        "state": "listening",
        "note": "",
        "flying": false,
        "level": 0,
        "seconds": 0,
        "limit": 0,
        "model": "ready",
        "modelBytes": 0,
        "canDownload": true,
        "download": {
          "done": 0,
          "total": 0
        },
        "downloadError": null,
        "compiled": true
      }
    }
  ],
  "basemap": [
    null,
    {
      "revision": 0,
      "streets": null,
      "heights": {
        "deepest": 0,
        "bounds": [
          0,
          0,
          0,
          0
        ],
        "credit": "Obra derivada de MDT0-cob0 0-0 CC-BY 0 scne.es"
      },
      "aerial": {
        "deepest": 0,
        "bounds": [
          0,
          0,
          0,
          0
        ],
        "credit": "Obra derivada de PNOA (consulta 0) CC-BY 0 scne.es"
      },
      "topo": null,
      "forest": null
    },
    {
      "revision": 0,
      "streets": {
        "deepest": 0,
        "bounds": [
          0,
          0,
          0,
          0
        ],
        "credit": "© OpenStreetMap contributors · Protomaps"
      },
      "heights": {
        "deepest": 0,
        "bounds": [
          0,
          0,
          0,
          0
        ],
        "credit": "Obra derivada de MDT0-cob0 0-0 CC-BY 0 scne.es"
      },
      "aerial": {
        "deepest": 0,
        "bounds": [
          0,
          0,
          0,
          0
        ],
        "credit": "Obra derivada de PNOA (consulta 0) CC-BY 0 scne.es"
      },
      "topo": {
        "deepest": 0,
        "bounds": [
          0,
          0,
          0,
          0
        ],
        "credit": "MTN · IGN / CNIG · CC BY 0 scne.es"
      },
      "forest": {
        "deepest": 0,
        "bounds": [
          0,
          0,
          0,
          0
        ],
        "credit": "ICGC · Cobertes del sòl 0 · Catalunya · CC BY 0"
      }
    }
  ],
  "bench": [
    {
      "board": "BETAFPVG0",
      "firmware": "Betaflight 0",
      "waiting": null,
      "statusStalled": false,
      "attitude": {
        "roll": 0,
        "pitch": 0,
        "yaw": 0,
        "turn": 0
      },
      "verdict": "0 cosas por revisar",
      "tone": "danger",
      "review": [
        {
          "id": "B0",
          "title": "Banderas de armado",
          "value": "",
          "why": "El dron está armado.",
          "action": "Quita la batería ya, sin acercar las manos a las hélices.",
          "tone": "danger",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Versión más reciente",
          "value": "0 → 0 (0)",
          "why": "Hay una versión más nueva de la misma rama.",
          "action": "Actualizar es opcional y se hace en el Configurator.",
          "tone": "warn",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Señal del receptor",
          "value": "RSSI 0",
          "why": "Llegan canales pero el RSSI es 0.",
          "action": "",
          "tone": "warn",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Receptor y puertos",
          "value": "RX_SERIAL OSD AIRMODE ANTI_GRAVITY · RX CRSF · VCP MSP · UART0 RX",
          "why": "Como el perfil, pero TELEMETRY está apagada: el dron no devolverá datos por radio.",
          "action": "Para volar con Cometa por ELRS hará falta activarla en el Configurator.",
          "tone": "warn",
          "flags": []
        }
      ],
      "good": [
        {
          "id": "B0",
          "title": "Conexión",
          "value": "BTFL · API 0",
          "why": "La placa contesta.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Firmware",
          "value": "0",
          "why": "Es el firmware de la copia de seguridad.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Placa",
          "value": "BETAFPVG0 · SG0 · UID #0c0edd0b0",
          "why": "Placa del perfil.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Sensores",
          "value": "GYRO ACC",
          "why": "Giroscopio y acelerómetro presentes.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Ciclo y carga",
          "value": "0 µs · CPU 0 % · I0C 0",
          "why": "Bucle de control y carga normales.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Temperatura",
          "value": "0 °C",
          "why": "Temperatura del procesador normal.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Acelerómetro calibrado",
          "value": "",
          "why": "Calibrado.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Acelerómetro (0 G)",
          "value": "0 G",
          "why": "Mide 0 G en reposo.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Giroscopio en reposo",
          "value": "0 / 0 °/s",
          "why": "Quieto: el giroscopio no deriva.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Nivel",
          "value": "alabeo 0° · cabeceo 0°",
          "why": "Plano en reposo.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Canales del receptor",
          "value": "",
          "why": "Llegan los canales y sus valores son válidos.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Batería",
          "value": "0S · 0 V/celda",
          "why": "Batería cargada.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "ESC y DShot",
          "value": "0/0 ESC",
          "why": "Los ESC contestan.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Caja negra",
          "value": "0 / 0 MB · 0 %",
          "why": "La memoria está lista y con espacio.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Modos",
          "value": "ARM AUX0 0-0 · ANGLE AUX0 0-0 · HORIZON AUX0 0-0 · BEEPER AUX0 0-0 · FLIP OVER AFTER CRASH AUX0 0-0",
          "why": "Igual que el perfil.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Failsafe",
          "value": "DROP · 0 s",
          "why": "La configuración de failsafe coincide con el perfil.",
          "action": "",
          "tone": "ok",
          "flags": []
        }
      ],
      "skipped": [
        {
          "id": "B0",
          "title": "Prueba de ejes",
          "value": "—",
          "why": "Sin hacer: la prueba está en la pestaña Ejes.",
          "action": "",
          "tone": "idle",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Corriente en reposo",
          "value": "",
          "why": "Solo se mide con la placa desarmada.",
          "action": "",
          "tone": "idle",
          "flags": []
        }
      ],
      "power": {
        "cells": 0,
        "volts": 0,
        "amps": 0,
        "age": null,
        "load": 0,
        "celsius": 0
      },
      "level": {
        "state": "checking",
        "detail": "Midiendo el nivel. Deja el dron quieto.",
        "roll": null,
        "pitch": null,
        "ticket": null
      },
      "axes": {
        "state": "idle",
        "interrupted": false,
        "move": null,
        "prompt": null,
        "stage": "move",
        "index": 0,
        "degrees": 0,
        "target": 0,
        "peaks": [
          0
        ],
        "seconds": 0,
        "homeTurn": 0,
        "progress": null,
        "passed": 0,
        "steps": [
          {
            "label": "Inclinar a la derecha",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Inclinar a la izquierda",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Subir el morro",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Bajar el morro",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Girar a la derecha",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Girar a la izquierda",
            "detail": "",
            "state": "todo"
          }
        ],
        "start": {
          "label": "Empezar la prueba",
          "can": false,
          "why": "El dron está armado."
        }
      },
      "rc": {
        "channels": [
          {
            "name": "Alabeo",
            "does": "",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "Cabeceo",
            "does": "",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "Guiñada",
            "does": "",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "Gas",
            "does": "",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "AUX0",
            "does": "ARM",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "AUX0",
            "does": "ANGLE, HORIZON",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "AUX0",
            "does": "FLIP OVER AFTER CRASH",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "AUX0",
            "does": "BEEPER",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "AUX0",
            "does": "",
            "us": 0,
            "min": 0,
            "max": 0
          }
        ],
        "lost": false,
        "mode": 0,
        "sticks": [
          {
            "label": "Alabeo",
            "detail": "De 0 a 0 µs · reposo 0, temblor 0"
          },
          {
            "label": "Cabeceo",
            "detail": "De 0 a 0 µs · reposo 0, temblor 0"
          },
          {
            "label": "Guiñada",
            "detail": "De 0 a 0 µs · reposo 0, temblor 0"
          },
          {
            "label": "Gas",
            "detail": "De 0 a 0 µs · reposo 0, temblor 0"
          }
        ],
        "alerts": [],
        "quality": "0 lecturas con enlace, 0 sin respuesta"
      },
      "failsafe": {
        "state": "failed",
        "title": "El failsafe ha fallado",
        "detail": "La señal ha caído a cero y el receptor sigue mandando canales: la placa no se entera. Configúralo para que no mande nada al perder la señal.",
        "tone": "danger",
        "steps": [],
        "evidence": [
          {
            "label": "Placa desarmada",
            "detail": "En 0 lecturas",
            "state": "seen"
          },
          {
            "label": "Enlace con la emisora",
            "detail": "",
            "state": "seen"
          },
          {
            "label": "Aviso de señal perdida",
            "detail": "",
            "state": "wrong"
          },
          {
            "label": "El gas baja solo",
            "detail": "",
            "state": "missing"
          },
          {
            "label": "Enlace recuperado",
            "detail": "",
            "state": "missing"
          },
          {
            "label": "Motores en vuelo",
            "detail": "Desde la mesa no se puede ver",
            "state": "missing"
          }
        ],
        "start": {
          "label": "Repetir la prueba",
          "can": false,
          "why": "El dron está armado."
        }
      },
      "blackbox": {
        "supported": true,
        "used": 0,
        "total": 0,
        "state": "failed",
        "done": 0,
        "size": 0,
        "message": "La flash está vacía (0 B).",
        "file": null,
        "sha": null,
        "logs": [],
        "start": {
          "label": "Descargar la caja negra",
          "can": false,
          "why": "No se descarga la caja negra con el dron armado."
        }
      },
      "update": {
        "note": "Sin comprobar en internet: se compara con las versiones que trae Cometa.",
        "tone": "idle",
        "busy": false
      },
      "report": {
        "label": "Guardar el informe",
        "can": true,
        "why": null
      },
      "reads": "0 lecturas pedidas, 0 rechazadas"
    },
    {
      "board": "BETAFPVG0",
      "firmware": "Betaflight 0",
      "waiting": null,
      "statusStalled": false,
      "attitude": {
        "roll": 0,
        "pitch": 0,
        "yaw": 0,
        "turn": 0
      },
      "verdict": "0 cosas por revisar",
      "tone": "danger",
      "review": [
        {
          "id": "B0",
          "title": "Prueba de ejes",
          "value": "0/0",
          "why": "Sin respuesta en algún eje al inclinar el dron.",
          "action": "Repite la prueba. Si sigue igual, revisa el giroscopio.",
          "tone": "danger",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Versión más reciente",
          "value": "0 → 0 (0)",
          "why": "Hay una versión más nueva de la misma rama.",
          "action": "Actualizar es opcional y se hace en el Configurator.",
          "tone": "warn",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Canales del receptor",
          "value": "",
          "why": "Hay algo que revisar en las palancas o en el enlace.",
          "action": "Está explicado en la pestaña Receptor.",
          "tone": "warn",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Receptor y puertos",
          "value": "RX_SERIAL OSD AIRMODE ANTI_GRAVITY · RX CRSF · VCP MSP · UART0 RX",
          "why": "Como el perfil, pero TELEMETRY está apagada: el dron no devolverá datos por radio.",
          "action": "Para volar con Cometa por ELRS hará falta activarla en el Configurator.",
          "tone": "warn",
          "flags": []
        }
      ],
      "good": [
        {
          "id": "B0",
          "title": "Conexión",
          "value": "BTFL · API 0",
          "why": "La placa contesta.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Firmware",
          "value": "0",
          "why": "Es el firmware de la copia de seguridad.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Placa",
          "value": "BETAFPVG0 · SG0 · UID #0c0edd0b0",
          "why": "Placa del perfil.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Sensores",
          "value": "GYRO ACC",
          "why": "Giroscopio y acelerómetro presentes.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Ciclo y carga",
          "value": "0 µs · CPU 0 % · I0C 0",
          "why": "Bucle de control y carga normales.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Temperatura",
          "value": "0 °C",
          "why": "Temperatura del procesador normal.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Banderas de armado",
          "value": "",
          "why": "Solo las banderas normales en la mesa.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Acelerómetro calibrado",
          "value": "",
          "why": "Calibrado.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Acelerómetro (0 G)",
          "value": "0 G",
          "why": "Mide 0 G en reposo.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Giroscopio en reposo",
          "value": "0 / 0 °/s",
          "why": "Quieto: el giroscopio no deriva.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Nivel",
          "value": "alabeo 0° · cabeceo 0°",
          "why": "Plano en reposo.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Señal del receptor",
          "value": "RSSI 0",
          "why": "La placa recibe la emisora. Esta cifra no mide la calidad del enlace: mira el LQ en la emisora.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Batería",
          "value": "0S · 0 V/celda",
          "why": "Batería cargada.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Corriente en reposo",
          "value": "0 A",
          "why": "Consumo en reposo normal.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "ESC y DShot",
          "value": "0/0 ESC",
          "why": "Los ESC contestan.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Caja negra",
          "value": "0 / 0 MB · 0 %",
          "why": "La memoria está lista y con espacio.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Modos",
          "value": "ARM AUX0 0-0 · ANGLE AUX0 0-0 · HORIZON AUX0 0-0 · BEEPER AUX0 0-0 · FLIP OVER AFTER CRASH AUX0 0-0",
          "why": "Igual que el perfil.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Failsafe",
          "value": "DROP · 0 s",
          "why": "La configuración de failsafe coincide con el perfil.",
          "action": "",
          "tone": "ok",
          "flags": []
        }
      ],
      "skipped": [],
      "power": {
        "cells": 0,
        "volts": 0,
        "amps": 0,
        "age": null,
        "load": 0,
        "celsius": 0
      },
      "level": {
        "state": "checking",
        "detail": "Midiendo el nivel. Deja el dron quieto.",
        "roll": null,
        "pitch": null,
        "ticket": null
      },
      "axes": {
        "state": "done",
        "interrupted": false,
        "move": null,
        "prompt": null,
        "stage": "move",
        "index": 0,
        "degrees": 0,
        "target": 0,
        "peaks": [
          0
        ],
        "seconds": 0,
        "homeTurn": 0,
        "progress": null,
        "passed": 0,
        "steps": [
          {
            "label": "Inclinar a la derecha",
            "detail": "Responde bien",
            "state": "done"
          },
          {
            "label": "Inclinar a la izquierda",
            "detail": "Responde bien",
            "state": "done"
          },
          {
            "label": "Subir el morro",
            "detail": "Responde al revés",
            "state": "failed"
          },
          {
            "label": "Bajar el morro",
            "detail": "Se mueve otro eje",
            "state": "failed"
          },
          {
            "label": "Girar a la derecha",
            "detail": "Sin respuesta",
            "state": "failed"
          },
          {
            "label": "Girar a la izquierda",
            "detail": "Solo se ha movido 0° de 0°",
            "state": "todo"
          }
        ],
        "start": {
          "label": "Repetir la prueba",
          "can": false,
          "why": "La prueba de ejes requiere solo USB, sin batería."
        }
      },
      "rc": {
        "channels": [
          {
            "name": "Alabeo",
            "does": "",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "Cabeceo",
            "does": "",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "Guiñada",
            "does": "",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "Gas",
            "does": "",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "AUX0",
            "does": "ARM",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "AUX0",
            "does": "ANGLE, HORIZON",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "AUX0",
            "does": "FLIP OVER AFTER CRASH",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "AUX0",
            "does": "BEEPER",
            "us": 0,
            "min": 0,
            "max": 0
          },
          {
            "name": "AUX0",
            "does": "",
            "us": 0,
            "min": 0,
            "max": 0
          }
        ],
        "lost": false,
        "mode": 0,
        "sticks": [
          {
            "label": "Alabeo",
            "detail": "De 0 a 0 µs · reposo 0, temblor 0"
          },
          {
            "label": "Cabeceo",
            "detail": "De 0 a 0 µs · sin ver en reposo"
          },
          {
            "label": "Guiñada",
            "detail": "De 0 a 0 µs · reposo 0, temblor 0"
          },
          {
            "label": "Gas",
            "detail": "De 0 a 0 µs · reposo 0, temblor 0"
          }
        ],
        "alerts": [
          "Cortes del enlace que han vuelto solos: 0. Acerca la emisora y revisa las antenas."
        ],
        "quality": "0 lecturas con enlace, 0 sin respuesta"
      },
      "failsafe": {
        "state": "passed",
        "title": "Superada en la mesa",
        "detail": "Sin emisora, la placa lo nota y baja el gas sola. Al volver la señal, recupera el enlace. Lo que harían los motores en vuelo no se ha probado.",
        "tone": "ok",
        "steps": [],
        "evidence": [
          {
            "label": "Placa desarmada",
            "detail": "En 0 lecturas",
            "state": "seen"
          },
          {
            "label": "Enlace con la emisora",
            "detail": "",
            "state": "seen"
          },
          {
            "label": "Aviso de señal perdida",
            "detail": "",
            "state": "seen"
          },
          {
            "label": "El gas baja solo",
            "detail": "De 0 a 0 µs",
            "state": "seen"
          },
          {
            "label": "Enlace recuperado",
            "detail": "",
            "state": "seen"
          },
          {
            "label": "Motores en vuelo",
            "detail": "Desde la mesa no se puede ver",
            "state": "missing"
          }
        ],
        "start": {
          "label": "Repetir la prueba",
          "can": true,
          "why": null
        }
      },
      "blackbox": {
        "supported": true,
        "used": 0,
        "total": 0,
        "state": "done",
        "done": 0,
        "size": 0,
        "message": "",
        "file": "blackbox.bbl",
        "sha": "0f0a0f0a0f0a0f0a",
        "logs": [
          {
            "index": 0,
            "bytes": 0,
            "date": "0-0-0T0:0:0",
            "volts": 0
          }
        ],
        "start": {
          "label": "Descargar la caja negra",
          "can": true,
          "why": null
        }
      },
      "update": {
        "note": "Sin comprobar en internet: se compara con las versiones que trae Cometa.",
        "tone": "idle",
        "busy": false
      },
      "report": {
        "label": "Guardar el informe",
        "can": true,
        "why": null
      },
      "reads": "0 lecturas pedidas, 0 rechazadas"
    },
    {
      "board": "BETAFPVG0",
      "firmware": "Betaflight 0",
      "waiting": null,
      "statusStalled": false,
      "attitude": {
        "roll": 0,
        "pitch": 0,
        "yaw": 0,
        "turn": 0
      },
      "verdict": "0 cosas por revisar",
      "tone": "warn",
      "review": [
        {
          "id": "B0",
          "title": "Versión más reciente",
          "value": "0 → 0 (0)",
          "why": "Hay una versión más nueva de la misma rama.",
          "action": "Actualizar es opcional y se hace en el Configurator.",
          "tone": "warn",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Banderas de armado",
          "value": "",
          "why": "Hay banderas que conviene revisar: mira la explicación de cada una.",
          "action": "",
          "tone": "warn",
          "flags": [
            {
              "name": "RXLOSS",
              "why": "No llega señal del receptor. Es normal sin emisora encendida y enlazada.",
              "tone": "ok"
            },
            {
              "name": "CLI",
              "why": "Hay un CLI abierto (lo dejó el Configurator u otro programa). Desenchufa el USB y vuelve a enchufarlo.",
              "tone": "warn"
            },
            {
              "name": "DSHOT_TELEM",
              "why": "La batería no da datos recientes",
              "tone": "idle"
            }
          ]
        },
        {
          "id": "B0",
          "title": "Receptor y puertos",
          "value": "RX_SERIAL OSD AIRMODE ANTI_GRAVITY · RX CRSF · VCP MSP · UART0 RX",
          "why": "Como el perfil, pero TELEMETRY está apagada: el dron no devolverá datos por radio.",
          "action": "Para volar con Cometa por ELRS hará falta activarla en el Configurator.",
          "tone": "warn",
          "flags": []
        }
      ],
      "good": [
        {
          "id": "B0",
          "title": "Conexión",
          "value": "BTFL · API 0",
          "why": "La placa contesta.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Firmware",
          "value": "0",
          "why": "Es el firmware de la copia de seguridad.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Placa",
          "value": "BETAFPVG0 · SG0 · UID #0c0edd0b0",
          "why": "Placa del perfil.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Sensores",
          "value": "GYRO ACC",
          "why": "Giroscopio y acelerómetro presentes.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Ciclo y carga",
          "value": "0 µs · CPU 0 % · I0C 0",
          "why": "Bucle de control y carga normales.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Temperatura",
          "value": "0 °C",
          "why": "Temperatura del procesador normal.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Acelerómetro calibrado",
          "value": "",
          "why": "Calibrado.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Acelerómetro (0 G)",
          "value": "0 G",
          "why": "Mide 0 G en reposo.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Giroscopio en reposo",
          "value": "0 / 0 °/s",
          "why": "Quieto: el giroscopio no deriva.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Nivel",
          "value": "alabeo 0° · cabeceo 0°",
          "why": "Plano en reposo.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Caja negra",
          "value": "0 / 0 MB · 0 %",
          "why": "La memoria está lista y con espacio.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Modos",
          "value": "ARM AUX0 0-0 · ANGLE AUX0 0-0 · HORIZON AUX0 0-0 · BEEPER AUX0 0-0 · FLIP OVER AFTER CRASH AUX0 0-0",
          "why": "Igual que el perfil.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Failsafe",
          "value": "DROP · 0 s",
          "why": "La configuración de failsafe coincide con el perfil.",
          "action": "",
          "tone": "ok",
          "flags": []
        }
      ],
      "skipped": [
        {
          "id": "B0",
          "title": "Prueba de ejes",
          "value": "0/0",
          "why": "Prueba de ejes en marcha: sigue las indicaciones.",
          "action": "",
          "tone": "idle",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Canales del receptor",
          "value": "",
          "why": "Sin emisora · no aplica",
          "action": "",
          "tone": "idle",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Señal del receptor",
          "value": "Sin emisora · no aplica",
          "why": "Sin emisora · no aplica",
          "action": "",
          "tone": "idle",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Batería",
          "value": "0 V",
          "why": "La batería no da datos recientes",
          "action": "",
          "tone": "idle",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Corriente en reposo",
          "value": "",
          "why": "La batería no da datos recientes",
          "action": "",
          "tone": "idle",
          "flags": []
        },
        {
          "id": "B0",
          "title": "ESC y DShot",
          "value": "",
          "why": "La batería no da datos recientes",
          "action": "",
          "tone": "idle",
          "flags": []
        }
      ],
      "power": {
        "cells": 0,
        "volts": 0,
        "amps": 0,
        "age": 0,
        "load": 0,
        "celsius": 0
      },
      "level": {
        "state": "blocked",
        "detail": "Espera a que termine la otra prueba o descarga.",
        "roll": null,
        "pitch": null,
        "ticket": null
      },
      "axes": {
        "state": "running",
        "interrupted": false,
        "move": "rollRight",
        "prompt": "Inclina el dron a la derecha (unos 0°).",
        "stage": "center",
        "index": 0,
        "degrees": 0,
        "target": 0,
        "peaks": [
          0
        ],
        "seconds": 0,
        "homeTurn": 0,
        "progress": 0,
        "passed": 0,
        "steps": [
          {
            "label": "Inclinar a la derecha",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Inclinar a la izquierda",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Subir el morro",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Bajar el morro",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Girar a la derecha",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Girar a la izquierda",
            "detail": "",
            "state": "todo"
          }
        ],
        "start": {
          "label": "Empezar la prueba",
          "can": false,
          "why": "La batería no da datos recientes"
        }
      },
      "rc": {
        "channels": [
          {
            "name": "Alabeo",
            "does": "",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "Cabeceo",
            "does": "",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "Guiñada",
            "does": "",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "Gas",
            "does": "",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "AUX0",
            "does": "ARM",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "AUX0",
            "does": "ANGLE, HORIZON",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "AUX0",
            "does": "FLIP OVER AFTER CRASH",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "AUX0",
            "does": "BEEPER",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "AUX0",
            "does": "",
            "us": 0,
            "min": null,
            "max": null
          }
        ],
        "lost": true,
        "mode": 0,
        "sticks": [],
        "alerts": [],
        "quality": null
      },
      "failsafe": {
        "state": "running",
        "title": "Enciende la emisora",
        "detail": "Con las hélices quitadas, enciende la emisora.",
        "tone": "info",
        "steps": [
          {
            "label": "Comprobar el enlace",
            "detail": "Con la emisora encendida",
            "state": "now"
          },
          {
            "label": "Apagar la emisora",
            "detail": "La placa tiene que notar que no está",
            "state": "todo"
          },
          {
            "label": "El gas baja solo",
            "detail": "Lo hace la placa, sin tocar la palanca",
            "state": "todo"
          },
          {
            "label": "Encender la emisora",
            "detail": "El enlace tiene que volver",
            "state": "todo"
          }
        ],
        "evidence": [],
        "start": {
          "label": "Empezar la prueba",
          "can": false,
          "why": null
        }
      },
      "blackbox": {
        "supported": true,
        "used": 0,
        "total": 0,
        "state": "downloading",
        "done": 0,
        "size": 0,
        "message": "",
        "file": null,
        "sha": null,
        "logs": [],
        "start": {
          "label": "Descargar la caja negra",
          "can": false,
          "why": null
        }
      },
      "update": {
        "note": "Sin comprobar en internet: se compara con las versiones que trae Cometa.",
        "tone": "idle",
        "busy": false
      },
      "report": {
        "label": "Guardar el informe",
        "can": true,
        "why": null
      },
      "reads": "0 lecturas pedidas, 0 rechazadas"
    },
    {
      "board": "BETAFPVG0",
      "firmware": "Betaflight 0",
      "waiting": null,
      "statusStalled": false,
      "attitude": {
        "roll": 0,
        "pitch": 0,
        "yaw": 0,
        "turn": 0
      },
      "verdict": "0 cosas por revisar",
      "tone": "warn",
      "review": [
        {
          "id": "B0",
          "title": "Versión más reciente",
          "value": "0 → 0 (0)",
          "why": "Hay una versión más nueva de la misma rama.",
          "action": "Actualizar es opcional y se hace en el Configurator.",
          "tone": "warn",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Receptor y puertos",
          "value": "RX_SERIAL OSD AIRMODE ANTI_GRAVITY · RX CRSF · VCP MSP · UART0 RX",
          "why": "Como el perfil, pero TELEMETRY está apagada: el dron no devolverá datos por radio.",
          "action": "Para volar con Cometa por ELRS hará falta activarla en el Configurator.",
          "tone": "warn",
          "flags": []
        }
      ],
      "good": [
        {
          "id": "B0",
          "title": "Conexión",
          "value": "BTFL · API 0",
          "why": "La placa contesta.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Firmware",
          "value": "0",
          "why": "Es el firmware de la copia de seguridad.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Placa",
          "value": "BETAFPVG0 · SG0 · UID #0c0edd0b0",
          "why": "Placa del perfil.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Sensores",
          "value": "GYRO ACC",
          "why": "Giroscopio y acelerómetro presentes.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Ciclo y carga",
          "value": "0 µs · CPU 0 % · I0C 0",
          "why": "Bucle de control y carga normales.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Temperatura",
          "value": "0 °C",
          "why": "Temperatura del procesador normal.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Banderas de armado",
          "value": "",
          "why": "Solo las banderas normales en la mesa.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Acelerómetro calibrado",
          "value": "",
          "why": "Calibrado.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Acelerómetro (0 G)",
          "value": "0 G",
          "why": "Mide 0 G en reposo.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Giroscopio en reposo",
          "value": "0 / 0 °/s",
          "why": "Quieto: el giroscopio no deriva.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Nivel",
          "value": "alabeo 0° · cabeceo 0°",
          "why": "Plano en reposo.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Caja negra",
          "value": "0 / 0 MB · 0 %",
          "why": "La memoria está lista y con espacio.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Modos",
          "value": "ARM AUX0 0-0 · ANGLE AUX0 0-0 · HORIZON AUX0 0-0 · BEEPER AUX0 0-0 · FLIP OVER AFTER CRASH AUX0 0-0",
          "why": "Igual que el perfil.",
          "action": "",
          "tone": "ok",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Failsafe",
          "value": "DROP · 0 s",
          "why": "La configuración de failsafe coincide con el perfil.",
          "action": "",
          "tone": "ok",
          "flags": []
        }
      ],
      "skipped": [
        {
          "id": "B0",
          "title": "Prueba de ejes",
          "value": "—",
          "why": "Sin hacer: la prueba está en la pestaña Ejes.",
          "action": "",
          "tone": "idle",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Canales del receptor",
          "value": "",
          "why": "Sin emisora · no aplica",
          "action": "",
          "tone": "idle",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Señal del receptor",
          "value": "Sin emisora · no aplica",
          "why": "Sin emisora · no aplica",
          "action": "",
          "tone": "idle",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Batería",
          "value": "0 V",
          "why": "Sin batería: solo USB.",
          "action": "",
          "tone": "idle",
          "flags": []
        },
        {
          "id": "B0",
          "title": "Corriente en reposo",
          "value": "",
          "why": "Sin batería: solo USB.",
          "action": "",
          "tone": "idle",
          "flags": []
        },
        {
          "id": "B0",
          "title": "ESC y DShot",
          "value": "",
          "why": "Normal con solo USB: sin batería los ESC no contestan.",
          "action": "",
          "tone": "idle",
          "flags": []
        }
      ],
      "power": {
        "cells": 0,
        "volts": 0,
        "amps": 0,
        "age": null,
        "load": null,
        "celsius": null
      },
      "level": {
        "state": "checking",
        "detail": "Midiendo el nivel. Deja el dron quieto.",
        "roll": null,
        "pitch": null,
        "ticket": null
      },
      "axes": {
        "state": "idle",
        "interrupted": false,
        "move": null,
        "prompt": null,
        "stage": "move",
        "index": 0,
        "degrees": 0,
        "target": 0,
        "peaks": [
          0
        ],
        "seconds": 0,
        "homeTurn": 0,
        "progress": null,
        "passed": 0,
        "steps": [
          {
            "label": "Inclinar a la derecha",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Inclinar a la izquierda",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Subir el morro",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Bajar el morro",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Girar a la derecha",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Girar a la izquierda",
            "detail": "",
            "state": "todo"
          }
        ],
        "start": {
          "label": "Empezar la prueba",
          "can": false,
          "why": "La placa no ha dicho si está armada."
        }
      },
      "rc": {
        "channels": [
          {
            "name": "Alabeo",
            "does": "",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "Cabeceo",
            "does": "",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "Guiñada",
            "does": "",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "Gas",
            "does": "",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "AUX0",
            "does": "ARM",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "AUX0",
            "does": "ANGLE, HORIZON",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "AUX0",
            "does": "FLIP OVER AFTER CRASH",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "AUX0",
            "does": "BEEPER",
            "us": 0,
            "min": null,
            "max": null
          },
          {
            "name": "AUX0",
            "does": "",
            "us": 0,
            "min": null,
            "max": null
          }
        ],
        "lost": null,
        "mode": 0,
        "sticks": [],
        "alerts": [],
        "quality": null
      },
      "failsafe": {
        "state": "unsure",
        "title": "Sin concluir",
        "detail": "La placa nota la pérdida y recupera el enlace, pero no se ha visto bajar el gas: ya estaba abajo o se movía. Mira en la pestaña Failsafe del Configurator que el gas no esté en «Hold».",
        "tone": "warn",
        "steps": [],
        "evidence": [
          {
            "label": "Placa desarmada",
            "detail": "En 0 lecturas",
            "state": "seen"
          },
          {
            "label": "Enlace con la emisora",
            "detail": "",
            "state": "seen"
          },
          {
            "label": "Aviso de señal perdida",
            "detail": "",
            "state": "seen"
          },
          {
            "label": "El gas baja solo",
            "detail": "De 0 a 0 µs",
            "state": "missing"
          },
          {
            "label": "Enlace recuperado",
            "detail": "",
            "state": "missing"
          },
          {
            "label": "Motores en vuelo",
            "detail": "Desde la mesa no se puede ver",
            "state": "missing"
          }
        ],
        "start": {
          "label": "Repetir la prueba",
          "can": false,
          "why": "La placa no ha dicho si está armada."
        }
      },
      "blackbox": {
        "supported": true,
        "used": 0,
        "total": 0,
        "state": "idle",
        "done": 0,
        "size": 0,
        "message": "",
        "file": null,
        "sha": null,
        "logs": [],
        "start": {
          "label": "Descargar la caja negra",
          "can": false,
          "why": "No se puede descargar hasta confirmar que la placa está desarmada."
        }
      },
      "update": {
        "note": "Sin comprobar en internet: se compara con las versiones que trae Cometa.",
        "tone": "idle",
        "busy": false
      },
      "report": {
        "label": "Guardar el informe",
        "can": true,
        "why": null
      },
      "reads": "0 lecturas pedidas, 0 rechazadas"
    },
    {
      "board": null,
      "firmware": null,
      "waiting": "Desenchufado: esperando a que vuelva (0 de 0 s)",
      "statusStalled": false,
      "attitude": null,
      "verdict": "Leyendo la placa",
      "tone": "idle",
      "review": [],
      "good": [],
      "skipped": [],
      "power": {
        "cells": null,
        "volts": null,
        "amps": null,
        "age": null,
        "load": null,
        "celsius": null
      },
      "level": {
        "state": "checking",
        "detail": "Midiendo el nivel. Deja el dron quieto.",
        "roll": null,
        "pitch": null,
        "ticket": null
      },
      "axes": {
        "state": "idle",
        "interrupted": false,
        "move": null,
        "prompt": null,
        "stage": "move",
        "index": 0,
        "degrees": 0,
        "target": 0,
        "peaks": [
          0
        ],
        "seconds": 0,
        "homeTurn": 0,
        "progress": null,
        "passed": 0,
        "steps": [
          {
            "label": "Inclinar a la derecha",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Inclinar a la izquierda",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Subir el morro",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Bajar el morro",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Girar a la derecha",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Girar a la izquierda",
            "detail": "",
            "state": "todo"
          }
        ],
        "start": {
          "label": "Empezar la prueba",
          "can": false,
          "why": "La placa no ha dicho si está armada."
        }
      },
      "rc": {
        "channels": [],
        "lost": null,
        "mode": 0,
        "sticks": [],
        "alerts": [],
        "quality": null
      },
      "failsafe": {
        "state": "idle",
        "title": "Qué hace si pierde la emisora",
        "detail": "Quita las hélices. Apagarás y encenderás la emisora mientras Cometa mira.",
        "tone": "idle",
        "steps": [
          {
            "label": "Comprobar el enlace",
            "detail": "Con la emisora encendida",
            "state": "todo"
          },
          {
            "label": "Apagar la emisora",
            "detail": "La placa tiene que notar que no está",
            "state": "todo"
          },
          {
            "label": "El gas baja solo",
            "detail": "Lo hace la placa, sin tocar la palanca",
            "state": "todo"
          },
          {
            "label": "Encender la emisora",
            "detail": "El enlace tiene que volver",
            "state": "todo"
          }
        ],
        "evidence": [],
        "start": {
          "label": "Empezar la prueba",
          "can": false,
          "why": "La placa no ha dicho si está armada."
        }
      },
      "blackbox": {
        "supported": null,
        "used": null,
        "total": null,
        "state": "idle",
        "done": 0,
        "size": 0,
        "message": "",
        "file": null,
        "sha": null,
        "logs": [],
        "start": {
          "label": "Descargar la caja negra",
          "can": false,
          "why": "Esta versión de Betaflight no deja copiar la caja negra."
        }
      },
      "update": {
        "note": "Sin comprobar en internet: se compara con las versiones que trae Cometa.",
        "tone": "idle",
        "busy": false
      },
      "report": {
        "label": "Guardar el informe",
        "can": false,
        "why": null
      },
      "reads": "0 lecturas pedidas, 0 rechazadas"
    },
    {
      "board": null,
      "firmware": null,
      "waiting": null,
      "statusStalled": false,
      "attitude": null,
      "verdict": "Leyendo la placa",
      "tone": "idle",
      "review": [],
      "good": [],
      "skipped": [],
      "power": {
        "cells": null,
        "volts": null,
        "amps": null,
        "age": null,
        "load": null,
        "celsius": null
      },
      "level": {
        "state": "checking",
        "detail": "Midiendo el nivel. Deja el dron quieto.",
        "roll": null,
        "pitch": null,
        "ticket": null
      },
      "axes": {
        "state": "idle",
        "interrupted": false,
        "move": null,
        "prompt": null,
        "stage": "move",
        "index": 0,
        "degrees": 0,
        "target": 0,
        "peaks": [
          0
        ],
        "seconds": 0,
        "homeTurn": 0,
        "progress": null,
        "passed": 0,
        "steps": [
          {
            "label": "Inclinar a la derecha",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Inclinar a la izquierda",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Subir el morro",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Bajar el morro",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Girar a la derecha",
            "detail": "",
            "state": "todo"
          },
          {
            "label": "Girar a la izquierda",
            "detail": "",
            "state": "todo"
          }
        ],
        "start": {
          "label": "Empezar la prueba",
          "can": false,
          "why": "La placa no ha dicho si está armada."
        }
      },
      "rc": {
        "channels": [],
        "lost": null,
        "mode": 0,
        "sticks": [],
        "alerts": [],
        "quality": null
      },
      "failsafe": {
        "state": "idle",
        "title": "Qué hace si pierde la emisora",
        "detail": "Quita las hélices. Apagarás y encenderás la emisora mientras Cometa mira.",
        "tone": "idle",
        "steps": [
          {
            "label": "Comprobar el enlace",
            "detail": "Con la emisora encendida",
            "state": "todo"
          },
          {
            "label": "Apagar la emisora",
            "detail": "La placa tiene que notar que no está",
            "state": "todo"
          },
          {
            "label": "El gas baja solo",
            "detail": "Lo hace la placa, sin tocar la palanca",
            "state": "todo"
          },
          {
            "label": "Encender la emisora",
            "detail": "El enlace tiene que volver",
            "state": "todo"
          }
        ],
        "evidence": [],
        "start": {
          "label": "Empezar la prueba",
          "can": false,
          "why": "La placa no ha dicho si está armada."
        }
      },
      "blackbox": {
        "supported": null,
        "used": null,
        "total": null,
        "state": "idle",
        "done": 0,
        "size": 0,
        "message": "",
        "file": null,
        "sha": null,
        "logs": [],
        "start": {
          "label": "Descargar la caja negra",
          "can": false,
          "why": "Esta versión de Betaflight no deja copiar la caja negra."
        }
      },
      "update": {
        "note": "Sin comprobar en internet: se compara con las versiones que trae Cometa.",
        "tone": "idle",
        "busy": false
      },
      "report": {
        "label": "Guardar el informe",
        "can": false,
        "why": null
      },
      "reads": "0 lecturas pedidas, 0 rechazadas"
    }
  ],
  "boxes": [
    [],
    [
      {
        "x": 0,
        "y": 0,
        "w": 0,
        "h": 0,
        "label": "+ persona 0 %",
        "tone": "danger"
      }
    ],
    [
      {
        "x": 0,
        "y": 0,
        "w": 0,
        "h": 0,
        "label": "Guía: Copas",
        "tone": "ok"
      }
    ]
  ],
  "cameraPad": [
    null
  ],
  "compare": [
    {
      "a": "topo",
      "b": "aerial",
      "split": 0,
      "sheets": [
        {
          "id": "map-cc0a0b0f0_0px",
          "layer": "aerial",
          "corners": [
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          "metres": 0,
          "perPixel": 0,
          "date": null
        },
        {
          "id": "map-bc0b0fe0d_0px",
          "layer": "topo",
          "corners": [
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          "metres": 0,
          "perPixel": 0,
          "date": null
        }
      ]
    },
    {
      "a": null,
      "b": null,
      "split": 0,
      "sheets": []
    }
  ],
  "confirm": [
    null,
    {
      "id": 0,
      "title": "Despegar sin GPS",
      "body": "",
      "points": [
        "Primera línea",
        "Segunda línea"
      ],
      "yes": "Despegar",
      "no": "Cancelar",
      "tone": "danger",
      "keyCheck": "waiting"
    },
    {
      "id": 0,
      "title": "Salir",
      "body": "Una línea",
      "points": [],
      "yes": "Salir",
      "no": "Cancelar",
      "tone": "plain",
      "keyCheck": null
    }
  ],
  "connect": [
    {
      "family": "fpv",
      "stage": "idle",
      "note": "Conecta la radio por USB y enciende el dron.",
      "tone": "idle",
      "go": {
        "label": "Conectar",
        "can": false,
        "why": "Elige el puerto de la radio."
      },
      "stop": null,
      "steps": [
        {
          "label": "Radio",
          "detail": "Abrir el puerto USB",
          "state": "todo"
        },
        {
          "label": "Dron",
          "detail": "Recibir su telemetría",
          "state": "todo"
        }
      ],
      "problem": null,
      "offers": [],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [
          {
            "value": "COM0",
            "label": "COM0 · Silicon Labs CP0x (0c0:ea0)",
            "disabled": false
          },
          {
            "value": "COM0",
            "label": "COM0 · ELRS",
            "disabled": false
          }
        ],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": null
      },
      "video": {
        "devices": [
          {
            "value": "0",
            "label": "0 · USB Video",
            "disabled": false
          }
        ],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": false,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "neo",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    },
    {
      "family": "fpv",
      "stage": "live",
      "note": "Con vídeo",
      "tone": "ok",
      "go": {
        "label": "Ir a la cabina",
        "can": true,
        "why": null
      },
      "stop": {
        "label": "Desconectar",
        "can": true,
        "why": null
      },
      "steps": [
        {
          "label": "Radio",
          "detail": "Abrir el puerto USB",
          "state": "done"
        },
        {
          "label": "Dron",
          "detail": "Recibir su telemetría",
          "state": "done"
        }
      ],
      "problem": {
        "title": "El dron se nivela solo, la altura la llevas tú",
        "detail": "El gas mínimo no desarma. LB + RB durante 0 s desarma si están asignados. En vuelo, el dron cae.",
        "tone": "info"
      },
      "offers": [],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": [
          0,
          0
        ]
      },
      "video": {
        "devices": [],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": false,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "neo",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    },
    {
      "family": "fpv",
      "stage": "live",
      "note": "Sin señal",
      "tone": "danger",
      "go": {
        "label": "Ir a la cabina",
        "can": true,
        "why": null
      },
      "stop": {
        "label": "Desconectar",
        "can": true,
        "why": null
      },
      "steps": [
        {
          "label": "Radio",
          "detail": "Abrir el puerto USB",
          "state": "done"
        },
        {
          "label": "Dron",
          "detail": "Recibir su telemetría",
          "state": "done"
        }
      ],
      "problem": {
        "title": "Con vídeo",
        "detail": "",
        "tone": "danger"
      },
      "offers": [],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": null
      },
      "video": {
        "devices": [],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": false,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "neo",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    },
    {
      "family": "mav",
      "stage": "idle",
      "note": "Escucha a cualquier dron con ArduPilot o PX0.",
      "tone": "idle",
      "go": {
        "label": "Conectar",
        "can": true,
        "why": null
      },
      "stop": null,
      "steps": [
        {
          "label": "Enlace",
          "detail": "Abrir la dirección UDP",
          "state": "todo"
        },
        {
          "label": "Dron",
          "detail": "Recibir su primer latido",
          "state": "todo"
        }
      ],
      "problem": null,
      "offers": [],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": null
      },
      "video": {
        "devices": [],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": false,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "neo",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    },
    {
      "family": "mav",
      "stage": "live",
      "note": "Conectado.",
      "tone": "ok",
      "go": {
        "label": "Ir a la cabina",
        "can": true,
        "why": null
      },
      "stop": {
        "label": "Desconectar",
        "can": true,
        "why": null
      },
      "steps": [
        {
          "label": "Enlace",
          "detail": "Abrir la dirección UDP",
          "state": "done"
        },
        {
          "label": "Dron",
          "detail": "Recibir su primer latido",
          "state": "done"
        }
      ],
      "problem": null,
      "offers": [],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": null
      },
      "video": {
        "devices": [],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": false,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "neo",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    },
    {
      "family": "neo",
      "stage": "connecting",
      "note": "El dron aún no está listo",
      "tone": "info",
      "go": {
        "label": "Conectando",
        "can": false,
        "why": null
      },
      "stop": {
        "label": "Cancelar",
        "can": true,
        "why": null
      },
      "steps": [
        {
          "label": "Bluetooth",
          "detail": "Buscar el dron y pedirle la clave",
          "state": "done"
        },
        {
          "label": "Wi-Fi",
          "detail": "Unirse a la red del dron",
          "state": "done"
        },
        {
          "label": "Vídeo y mandos",
          "detail": "Recibir su primera imagen",
          "state": "now"
        }
      ],
      "problem": null,
      "offers": [],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": null
      },
      "video": {
        "devices": [],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": false,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "neo",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    },
    {
      "family": "neo",
      "stage": "error",
      "note": "No se pudo conectar",
      "tone": "danger",
      "go": {
        "label": "Reintentar",
        "can": true,
        "why": null
      },
      "stop": null,
      "steps": [
        {
          "label": "Bluetooth",
          "detail": "Buscar el dron y pedirle la clave",
          "state": "done"
        },
        {
          "label": "Wi-Fi",
          "detail": "Unirse a la red del dron",
          "state": "failed"
        },
        {
          "label": "Vídeo y mandos",
          "detail": "Recibir su primera imagen",
          "state": "todo"
        }
      ],
      "problem": {
        "title": "El dron no da dirección de red",
        "detail": "Comprueba que está encendido y con la app de DJI cerrada",
        "tone": "danger"
      },
      "offers": [
        {
          "does": "connect.repair",
          "label": "Emparejar de nuevo"
        },
        {
          "does": "connect.udp",
          "label": "Ya estoy en su red"
        }
      ],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": null
      },
      "video": {
        "devices": [],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": false,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "neo",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    },
    {
      "family": "neo",
      "stage": "idle",
      "note": "Enciéndelo y ponlo en el suelo. Cometa se conecta sola.",
      "tone": "idle",
      "go": {
        "label": "Conectar",
        "can": true,
        "why": null
      },
      "stop": null,
      "steps": [
        {
          "label": "Bluetooth",
          "detail": "Buscar el dron y pedirle la clave",
          "state": "todo"
        },
        {
          "label": "Wi-Fi",
          "detail": "Unirse a la red del dron",
          "state": "todo"
        },
        {
          "label": "Vídeo y mandos",
          "detail": "Recibir su primera imagen",
          "state": "todo"
        }
      ],
      "problem": null,
      "offers": [],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": null
      },
      "video": {
        "devices": [],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": false,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "neo",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    },
    {
      "family": "neo",
      "stage": "live",
      "note": "Conectado.",
      "tone": "ok",
      "go": {
        "label": "Ir a la cabina",
        "can": true,
        "why": null
      },
      "stop": {
        "label": "Desconectar",
        "can": true,
        "why": null
      },
      "steps": [
        {
          "label": "Bluetooth",
          "detail": "Buscar el dron y pedirle la clave",
          "state": "done"
        },
        {
          "label": "Wi-Fi",
          "detail": "Unirse a la red del dron",
          "state": "done"
        },
        {
          "label": "Vídeo y mandos",
          "detail": "Recibir su primera imagen",
          "state": "now"
        }
      ],
      "problem": null,
      "offers": [],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": null
      },
      "video": {
        "devices": [],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": false,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "neo",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    },
    {
      "family": "neo",
      "stage": "live",
      "note": "Sin señal",
      "tone": "danger",
      "go": {
        "label": "Ir a la cabina",
        "can": true,
        "why": null
      },
      "stop": {
        "label": "Desconectar",
        "can": true,
        "why": null
      },
      "steps": [
        {
          "label": "Bluetooth",
          "detail": "Buscar el dron y pedirle la clave",
          "state": "done"
        },
        {
          "label": "Wi-Fi",
          "detail": "Unirse a la red del dron",
          "state": "done"
        },
        {
          "label": "Vídeo y mandos",
          "detail": "Recibir su primera imagen",
          "state": "now"
        }
      ],
      "problem": null,
      "offers": [],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": null
      },
      "video": {
        "devices": [],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": false,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "neo",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    },
    {
      "family": "sim",
      "stage": "idle",
      "note": "Elige un dron y vuela con el mando o el teclado.",
      "tone": "idle",
      "go": {
        "label": "Volar",
        "can": true,
        "why": null
      },
      "stop": null,
      "steps": [],
      "problem": null,
      "offers": [],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": null
      },
      "video": {
        "devices": [],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": false,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "neo",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    },
    {
      "family": "sim",
      "stage": "live",
      "note": "En marcha.",
      "tone": "ok",
      "go": {
        "label": "Ir a la cabina",
        "can": true,
        "why": null
      },
      "stop": {
        "label": "Salir del simulador",
        "can": true,
        "why": null
      },
      "steps": [],
      "problem": null,
      "offers": [],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": null
      },
      "video": {
        "devices": [],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": false,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "angle",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    },
    {
      "family": "sim",
      "stage": "live",
      "note": "En marcha.",
      "tone": "ok",
      "go": {
        "label": "Ir a la cabina",
        "can": true,
        "why": null
      },
      "stop": {
        "label": "Salir del simulador",
        "can": true,
        "why": null
      },
      "steps": [],
      "problem": null,
      "offers": [],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": null
      },
      "video": {
        "devices": [],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": false,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "neo",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    },
    {
      "family": "usb",
      "stage": "connecting",
      "note": "Desenchufado: esperando a que vuelva (0 de 0 s)",
      "tone": "warn",
      "go": {
        "label": "Conectando",
        "can": false,
        "why": null
      },
      "stop": {
        "label": "Cancelar",
        "can": true,
        "why": null
      },
      "steps": [
        {
          "label": "Puerto",
          "detail": "Buscar la placa",
          "state": "now"
        },
        {
          "label": "Lectura",
          "detail": "Leer versión, sensores y batería",
          "state": "todo"
        }
      ],
      "problem": null,
      "offers": [],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": null
      },
      "video": {
        "devices": [],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": true,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "neo",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    },
    {
      "family": "usb",
      "stage": "idle",
      "note": "Conecta la placa por USB, sin hélices. La calibración requiere confirmación.",
      "tone": "idle",
      "go": {
        "label": "Conectar",
        "can": false,
        "why": "Conecta la placa por USB."
      },
      "stop": null,
      "steps": [
        {
          "label": "Puerto",
          "detail": "Buscar la placa",
          "state": "todo"
        },
        {
          "label": "Lectura",
          "detail": "Leer versión, sensores y batería",
          "state": "todo"
        }
      ],
      "problem": null,
      "offers": [],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": null
      },
      "video": {
        "devices": [],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": false,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "neo",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    },
    {
      "family": "usb",
      "stage": "live",
      "note": "En vivo por USB",
      "tone": "ok",
      "go": null,
      "stop": {
        "label": "Desconectar",
        "can": true,
        "why": null
      },
      "steps": [
        {
          "label": "Puerto",
          "detail": "Buscar la placa",
          "state": "done"
        },
        {
          "label": "Lectura",
          "detail": "Leer versión, sensores y batería",
          "state": "done"
        }
      ],
      "problem": null,
      "offers": [],
      "neo": {
        "ssid": "",
        "hasKey": false
      },
      "fpv": {
        "ports": [],
        "port": "",
        "searching": false,
        "channel": "0",
        "channels": [
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          },
          {
            "value": "0",
            "label": "CH0"
          }
        ],
        "baud": "0",
        "bauds": [
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          },
          {
            "value": "0",
            "label": "0k"
          }
        ],
        "angle": null,
        "reach": null,
        "soft": null,
        "level": null
      },
      "video": {
        "devices": [],
        "device": "",
        "open": false,
        "can": false,
        "note": "Llega con retraso: para pilotar, usa las gafas.",
        "tone": "idle",
        "manual": null
      },
      "mav": {
        "endpoint": "udpin:0:0",
        "presets": [
          {
            "value": "udpout:0:0",
            "label": "DroneBridge"
          },
          {
            "value": "udpin:0:0",
            "label": "Simulador SITL"
          }
        ],
        "note": "Cometa escucha en ese puerto.",
        "tone": "idle"
      },
      "usb": {
        "open": true,
        "ports": [],
        "port": ""
      },
      "sim": {
        "craft": "neo",
        "crafts": [
          {
            "value": "neo",
            "label": "Neo, estable",
            "detail": "Se queda quieto al soltar los mandos."
          },
          {
            "value": "gas",
            "label": "Meteor0, gas manual",
            "detail": "Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe."
          },
          {
            "value": "angle",
            "label": "Meteor0, Angle",
            "detail": "Se nivela solo y ayuda a mantener la altura."
          },
          {
            "value": "acro",
            "label": "Meteor0, Acro",
            "detail": "Sin nivelar: para practicar freestyle."
          }
        ]
      }
    }
  ],
  "deck": [
    {
      "safe": null,
      "main": null,
      "arm": null,
      "home": null,
      "brake": null,
      "force": null,
      "input": null,
      "mode": null,
      "photo": null,
      "record": null,
      "capture": null,
      "stream": null,
      "vision": null,
      "gimbal": null
    },
    {
      "safe": null,
      "main": null,
      "arm": null,
      "home": null,
      "brake": null,
      "force": null,
      "input": null,
      "mode": null,
      "photo": {
        "label": "Foto",
        "can": true,
        "why": null
      },
      "record": {
        "label": "Grabar",
        "can": true,
        "why": null,
        "on": false,
        "since": null
      },
      "capture": null,
      "stream": {
        "label": "Emitir",
        "can": true,
        "why": "Simulación local",
        "on": false
      },
      "vision": {
        "label": "Visión",
        "can": true,
        "why": null,
        "on": false
      },
      "gimbal": null
    },
    {
      "safe": null,
      "main": null,
      "arm": {
        "label": "Activar control",
        "can": false,
        "why": "No se ha armado · Sin lectura válida del mando",
        "on": false
      },
      "home": null,
      "brake": null,
      "force": null,
      "input": null,
      "mode": null,
      "photo": null,
      "record": null,
      "capture": {
        "label": "HDMI",
        "can": true,
        "why": "Vídeo externo",
        "on": false
      },
      "stream": null,
      "vision": null,
      "gimbal": null
    },
    {
      "safe": null,
      "main": {
        "label": "Iniciar subida",
        "can": false,
        "why": "Sin confirmar",
        "does": "takeoff",
        "kind": "primary"
      },
      "arm": {
        "label": "Desarmar",
        "can": true,
        "why": "LB + RB, 0 s",
        "on": true
      },
      "home": null,
      "brake": null,
      "force": null,
      "input": null,
      "mode": null,
      "photo": null,
      "record": null,
      "capture": {
        "label": "HDMI",
        "can": true,
        "why": "Vídeo externo",
        "on": false
      },
      "stream": null,
      "vision": null,
      "gimbal": null
    },
    {
      "safe": {
        "label": "Mandos activos",
        "can": true,
        "why": null,
        "on": false
      },
      "main": {
        "label": "Aterrizar",
        "can": true,
        "why": null,
        "does": "land",
        "kind": "primary"
      },
      "arm": null,
      "home": null,
      "brake": null,
      "force": {
        "label": "Aterrizar ya",
        "can": true,
        "why": "Mantén pulsado un segundo"
      },
      "input": null,
      "mode": {
        "label": "Modo normal",
        "can": true,
        "why": "Velocidad al 0 %",
        "sport": false
      },
      "photo": {
        "label": "Foto",
        "can": true,
        "why": null
      },
      "record": {
        "label": "Grabar",
        "can": true,
        "why": null,
        "on": false,
        "since": null
      },
      "capture": null,
      "stream": {
        "label": "Emitir",
        "can": true,
        "why": "Simulación local",
        "on": false
      },
      "vision": {
        "label": "Visión",
        "can": true,
        "why": null,
        "on": false
      },
      "gimbal": {
        "can": true,
        "target": 0
      }
    },
    {
      "safe": {
        "label": "Mandos activos",
        "can": true,
        "why": null,
        "on": false
      },
      "main": {
        "label": "Aterrizar",
        "can": true,
        "why": null,
        "does": "land",
        "kind": "primary"
      },
      "arm": null,
      "home": null,
      "brake": null,
      "force": {
        "label": "Aterrizar ya",
        "can": true,
        "why": "Mantén pulsado un segundo"
      },
      "input": null,
      "mode": {
        "label": "Siguiendo el plan",
        "can": true,
        "why": null,
        "sport": null
      },
      "photo": null,
      "record": null,
      "capture": {
        "label": "HDMI",
        "can": true,
        "why": "Vídeo externo",
        "on": false
      },
      "stream": null,
      "vision": null,
      "gimbal": null
    },
    {
      "safe": {
        "label": "Mandos activos",
        "can": true,
        "why": null,
        "on": false
      },
      "main": {
        "label": "Aterrizar",
        "can": true,
        "why": null,
        "does": "land",
        "kind": "primary"
      },
      "arm": null,
      "home": null,
      "brake": {
        "label": "Frenar en SIM",
        "can": false,
        "why": "Solo en vuelo libre. Centra el alabeo y el cabeceo mientras el dron se desplaza.",
        "on": false,
        "speed": 0
      },
      "force": {
        "label": "Aterrizar ya",
        "can": true,
        "why": "Mantén pulsado un segundo"
      },
      "input": null,
      "mode": null,
      "photo": {
        "label": "Foto",
        "can": true,
        "why": null
      },
      "record": {
        "label": "Grabar",
        "can": true,
        "why": null,
        "on": false,
        "since": null
      },
      "capture": null,
      "stream": {
        "label": "Emitir",
        "can": true,
        "why": "Simulación local",
        "on": false
      },
      "vision": {
        "label": "Visión",
        "can": true,
        "why": null,
        "on": false
      },
      "gimbal": null
    },
    {
      "safe": {
        "label": "Mandos activos",
        "can": true,
        "why": null,
        "on": false
      },
      "main": {
        "label": "Aterrizar",
        "can": true,
        "why": null,
        "does": "land",
        "kind": "primary"
      },
      "arm": null,
      "home": {
        "label": "Volver a casa",
        "can": true,
        "why": null
      },
      "brake": null,
      "force": {
        "label": "Aterrizar ya",
        "can": true,
        "why": "Mantén pulsado un segundo"
      },
      "input": null,
      "mode": {
        "label": "Modo normal",
        "can": true,
        "why": "Velocidad al 0 %",
        "sport": false
      },
      "photo": {
        "label": "Foto",
        "can": true,
        "why": null
      },
      "record": {
        "label": "Grabar",
        "can": true,
        "why": null,
        "on": false,
        "since": null
      },
      "capture": null,
      "stream": {
        "label": "Emitir",
        "can": true,
        "why": "Simulación local",
        "on": false
      },
      "vision": {
        "label": "Visión",
        "can": true,
        "why": null,
        "on": false
      },
      "gimbal": {
        "can": true,
        "target": 0
      }
    },
    {
      "safe": {
        "label": "Mandos activos",
        "can": true,
        "why": null,
        "on": false
      },
      "main": {
        "label": "Aterrizar",
        "can": true,
        "why": null,
        "does": "land",
        "kind": "primary"
      },
      "arm": null,
      "home": {
        "label": "Volver a casa",
        "can": true,
        "why": null
      },
      "brake": null,
      "force": {
        "label": "Aterrizar ya",
        "can": true,
        "why": "Mantén pulsado un segundo"
      },
      "input": null,
      "mode": {
        "label": "Modo normal",
        "can": true,
        "why": "Velocidad al 0 %",
        "sport": false
      },
      "photo": {
        "label": "Foto",
        "can": true,
        "why": null
      },
      "record": {
        "label": "Parar",
        "can": true,
        "why": null,
        "on": true,
        "since": 0
      },
      "capture": null,
      "stream": {
        "label": "Emitir",
        "can": true,
        "why": "Simulación local",
        "on": false
      },
      "vision": {
        "label": "Visión",
        "can": true,
        "why": null,
        "on": false
      },
      "gimbal": {
        "can": true,
        "target": 0
      }
    },
    {
      "safe": {
        "label": "Seguro",
        "can": true,
        "why": null,
        "on": true
      },
      "main": {
        "label": "Despegar",
        "can": false,
        "why": "No puede despegar · La batería no da datos recientes",
        "does": "takeoff",
        "kind": "primary"
      },
      "arm": null,
      "home": {
        "label": "Volver a casa",
        "can": false,
        "why": "Seguro puesto · Quítalo y vuelve a pulsar Volver a casa"
      },
      "brake": null,
      "force": null,
      "input": {
        "label": "Mando",
        "can": false,
        "why": "Pon el seguro antes de cambiar de control",
        "now": "pad"
      },
      "mode": {
        "label": "Modo normal",
        "can": true,
        "why": "Velocidad al 0 %",
        "sport": false
      },
      "photo": {
        "label": "Foto",
        "can": true,
        "why": null
      },
      "record": {
        "label": "Grabar",
        "can": true,
        "why": null,
        "on": false,
        "since": null
      },
      "capture": null,
      "stream": {
        "label": "Emitir",
        "can": true,
        "why": "Simulación local",
        "on": false
      },
      "vision": {
        "label": "Visión",
        "can": true,
        "why": null,
        "on": false
      },
      "gimbal": {
        "can": false,
        "target": 0
      }
    },
    {
      "safe": {
        "label": "Seguro",
        "can": true,
        "why": null,
        "on": true
      },
      "main": {
        "label": "Despegar",
        "can": false,
        "why": "Seguro puesto · Quítalo para despegar",
        "does": "takeoff",
        "kind": "primary"
      },
      "arm": null,
      "home": {
        "label": "Volver a casa",
        "can": false,
        "why": "Seguro puesto · Quítalo y vuelve a pulsar Volver a casa"
      },
      "brake": null,
      "force": null,
      "input": {
        "label": "Mando",
        "can": false,
        "why": "Sin datos del dron en tierra no se puede cambiar de control",
        "now": "pad"
      },
      "mode": {
        "label": "Modo normal",
        "can": true,
        "why": "Velocidad al 0 %",
        "sport": false
      },
      "photo": {
        "label": "Foto",
        "can": true,
        "why": null
      },
      "record": {
        "label": "Grabar",
        "can": true,
        "why": null,
        "on": false,
        "since": null
      },
      "capture": null,
      "stream": {
        "label": "Emitir",
        "can": true,
        "why": "Simulación local",
        "on": false
      },
      "vision": {
        "label": "Visión",
        "can": true,
        "why": null,
        "on": false
      },
      "gimbal": {
        "can": true,
        "target": 0
      }
    }
  ],
  "diagnosis": [
    {
      "rows": [
        {
          "label": "Cámara",
          "value": "CPU · 0 × 0",
          "tone": "idle"
        },
        {
          "label": "Imágenes nuevas",
          "value": "0 fps",
          "tone": "idle"
        },
        {
          "label": "Último fotograma",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "Descartados por antigüedad (>0 ms)",
          "value": "0",
          "tone": "idle"
        }
      ],
      "notes": []
    },
    {
      "rows": [
        {
          "label": "Enlace",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "OSD",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "Batería",
          "value": "0 min",
          "tone": "warn"
        },
        {
          "label": "Vídeo",
          "value": "0 fps",
          "tone": "idle"
        },
        {
          "label": "Último fotograma",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Decodificados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Errores",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados por antigüedad (>0 ms)",
          "value": "0",
          "tone": "idle"
        }
      ],
      "notes": [
        "No puede despegar · La batería no da datos recientes",
        "Bloquea el despegue. Un descenso activo continúa."
      ]
    },
    {
      "rows": [
        {
          "label": "Enlace",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "OSD",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "Batería",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "Vídeo",
          "value": "0 fps",
          "tone": "idle"
        },
        {
          "label": "Último fotograma",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Decodificados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Errores",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Decodificador",
          "value": "CPU",
          "tone": "idle"
        },
        {
          "label": "Descartados por antigüedad (>0 ms)",
          "value": "0",
          "tone": "idle"
        }
      ],
      "notes": []
    },
    {
      "rows": [
        {
          "label": "Enlace",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "OSD",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "Batería",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "Vídeo",
          "value": "0 fps",
          "tone": "idle"
        },
        {
          "label": "Último fotograma",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Decodificados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Errores",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados por antigüedad (>0 ms)",
          "value": "0",
          "tone": "idle"
        }
      ],
      "notes": [
        "Desarmado"
      ]
    },
    {
      "rows": [
        {
          "label": "Enlace",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "OSD",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "Batería",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "Vídeo",
          "value": "0 fps",
          "tone": "idle"
        },
        {
          "label": "Último fotograma",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Decodificados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Errores",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados por antigüedad (>0 ms)",
          "value": "0",
          "tone": "idle"
        }
      ],
      "notes": [
        "Sin confirmar"
      ]
    },
    {
      "rows": [
        {
          "label": "Enlace",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "OSD",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "Batería",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "Vídeo",
          "value": "0 fps",
          "tone": "idle"
        },
        {
          "label": "Último fotograma",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Decodificados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Errores",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados por antigüedad (>0 ms)",
          "value": "0",
          "tone": "idle"
        }
      ],
      "notes": [
        "Sin probar en banco. Quitar el seguro no arma ni despega."
      ]
    },
    {
      "rows": [
        {
          "label": "Enlace",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "OSD",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "Batería",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "Vídeo",
          "value": "0 fps",
          "tone": "idle"
        },
        {
          "label": "Último fotograma",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Decodificados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Errores",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados por antigüedad (>0 ms)",
          "value": "0",
          "tone": "idle"
        }
      ],
      "notes": []
    },
    {
      "rows": [
        {
          "label": "Enlace",
          "value": "0 s",
          "tone": "warn"
        },
        {
          "label": "OSD",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "Batería",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "Vídeo",
          "value": "0 fps",
          "tone": "idle"
        },
        {
          "label": "Último fotograma",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Decodificados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Errores",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados por antigüedad (>0 ms)",
          "value": "0",
          "tone": "idle"
        }
      ],
      "notes": []
    },
    {
      "rows": [
        {
          "label": "Enlace",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "OSD",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Batería",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Vídeo",
          "value": "0 fps",
          "tone": "idle"
        },
        {
          "label": "Último fotograma",
          "value": "0 ms",
          "tone": "idle"
        },
        {
          "label": "Decodificados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Errores",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados por antigüedad (>0 ms)",
          "value": "0",
          "tone": "idle"
        }
      ],
      "notes": []
    },
    {
      "rows": [
        {
          "label": "Enlace",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "OSD",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Batería",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Vídeo",
          "value": "0 fps",
          "tone": "idle"
        },
        {
          "label": "Último fotograma",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Decodificados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Errores",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados por antigüedad (>0 ms)",
          "value": "0",
          "tone": "idle"
        }
      ],
      "notes": [
        "Bloquea el despegue. Un descenso activo continúa."
      ]
    },
    {
      "rows": [
        {
          "label": "Enlace",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "OSD",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Batería",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Vídeo",
          "value": "0 fps",
          "tone": "idle"
        },
        {
          "label": "Último fotograma",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Decodificados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Errores",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados",
          "value": "0",
          "tone": "idle"
        },
        {
          "label": "Descartados por antigüedad (>0 ms)",
          "value": "0",
          "tone": "idle"
        }
      ],
      "notes": []
    },
    {
      "rows": [
        {
          "label": "Imágenes nuevas",
          "value": "0 fps",
          "tone": "idle"
        },
        {
          "label": "Último fotograma",
          "value": "—",
          "tone": "idle"
        },
        {
          "label": "Descartados por antigüedad (>0 ms)",
          "value": "0",
          "tone": "idle"
        }
      ],
      "notes": []
    }
  ],
  "download": [
    {
      "choice": {
        "reach": "view",
        "streets": true,
        "aerial": true,
        "topo": false,
        "relief": true,
        "detail": 0,
        "px": null,
        "png": false,
        "cell_m": null,
        "relief_zoom": null,
        "street_zoom": null
      },
      "centered": null,
      "route": 0,
      "corridor": [],
      "parts": [
        {
          "part": "streets",
          "bytes": null,
          "have": false,
          "why": "Mueve el mapa para elegir la zona"
        },
        {
          "part": "aerial",
          "bytes": null,
          "have": false,
          "why": "Mueve el mapa para elegir la zona"
        },
        {
          "part": "topo",
          "bytes": null,
          "have": false,
          "why": "Mueve el mapa para elegir la zona"
        },
        {
          "part": "relief",
          "bytes": null,
          "have": false,
          "why": "Mueve el mapa para elegir la zona"
        }
      ],
      "ready": true,
      "total": 0,
      "free": 0,
      "fits": true,
      "with": {
        "streetZoom": 0,
        "reliefZoom": 0,
        "cell": 0,
        "px": 0,
        "metres": 0
      },
      "job": {
        "part": "streets",
        "value": 0,
        "bytes": 0,
        "of": 0,
        "stopping": false
      },
      "done": [
        {
          "part": "streets",
          "why": null
        },
        {
          "part": "aerial",
          "why": "No se pudo descargar"
        }
      ]
    },
    {
      "choice": {
        "reach": "view",
        "streets": true,
        "aerial": true,
        "topo": false,
        "relief": true,
        "detail": 0,
        "px": null,
        "png": false,
        "cell_m": null,
        "relief_zoom": null,
        "street_zoom": null
      },
      "centered": null,
      "route": 0,
      "corridor": [],
      "parts": [
        {
          "part": "streets",
          "bytes": null,
          "have": false,
          "why": null
        },
        {
          "part": "aerial",
          "bytes": null,
          "have": false,
          "why": null
        },
        {
          "part": "topo",
          "bytes": null,
          "have": false,
          "why": null
        },
        {
          "part": "relief",
          "bytes": null,
          "have": false,
          "why": null
        }
      ],
      "ready": false,
      "total": 0,
      "free": 0,
      "fits": true,
      "with": {
        "streetZoom": 0,
        "reliefZoom": 0,
        "cell": 0,
        "px": 0,
        "metres": 0
      },
      "job": null,
      "done": null
    }
  ],
  "film": [
    null,
    {
      "at": 0,
      "length": 0,
      "playing": false,
      "speed": 0,
      "repeat": null,
      "video": "absent",
      "why": null,
      "clip": null,
      "hud": null,
      "both": false,
      "warning": "stale_telemetry",
      "reading": {
        "alt": null,
        "datum": null,
        "speed": null,
        "battery": null,
        "sats": null,
        "age": 0
      },
      "position": null,
      "heading": null
    },
    {
      "at": 0,
      "length": 0,
      "playing": false,
      "speed": 0,
      "repeat": null,
      "video": "absent",
      "why": null,
      "clip": null,
      "hud": null,
      "both": false,
      "warning": null,
      "reading": {
        "alt": 0,
        "datum": "sin referencia",
        "speed": 0,
        "battery": 0,
        "sats": 0,
        "age": 0
      },
      "position": [
        0,
        0
      ],
      "heading": 0
    }
  ],
  "flight": [
    {
      "source": "clip",
      "name": "Simulador",
      "link": {
        "stage": "live",
        "text": "",
        "tone": "ok",
        "age": "0 ms"
      },
      "flying": false,
      "airborne": null,
      "battery": null,
      "power": null,
      "gps": null,
      "heightLabel": "Altura",
      "readings": [],
      "level": null,
      "motion": null
    },
    {
      "source": "elrs",
      "name": "ELRS",
      "link": {
        "stage": "live",
        "text": "",
        "tone": "ok",
        "age": "0 ms"
      },
      "flying": true,
      "airborne": null,
      "battery": {
        "percent": 0,
        "volts": 0,
        "tone": "ok",
        "stale": false,
        "byVolts": false,
        "estimated": false
      },
      "power": {
        "amps": null,
        "mah": null,
        "seconds": null,
        "temp": null,
        "still": false,
        "offline": false,
        "hot": false,
        "high": false
      },
      "gps": {
        "satellites": 0,
        "tone": "ok"
      },
      "heightLabel": "Altitud",
      "readings": [
        "throttle",
        "height",
        "speed"
      ],
      "level": {
        "angles": [
          0,
          0
        ],
        "state": "ANGLE · Control inactivo",
        "warn": false
      },
      "motion": {
        "progress": null,
        "simulated": false,
        "state": "Sin vídeo HDMI",
        "side": null,
        "truth": null,
        "on": true,
        "autoBrake": false
      }
    },
    {
      "source": "elrs",
      "name": "ELRS",
      "link": {
        "stage": "lost",
        "text": "Sin señal",
        "tone": "danger",
        "age": "0 ms"
      },
      "flying": false,
      "airborne": null,
      "battery": {
        "percent": 0,
        "volts": 0,
        "tone": "ok",
        "stale": false,
        "byVolts": false,
        "estimated": false
      },
      "power": {
        "amps": null,
        "mah": null,
        "seconds": null,
        "temp": null,
        "still": false,
        "offline": false,
        "hot": false,
        "high": false
      },
      "gps": null,
      "heightLabel": "Altitud",
      "readings": [
        "throttle"
      ],
      "level": {
        "angles": null,
        "state": "Sin actitud reciente",
        "warn": true
      },
      "motion": {
        "progress": null,
        "simulated": false,
        "state": "Sin vídeo HDMI",
        "side": null,
        "truth": null,
        "on": true,
        "autoBrake": false
      }
    },
    {
      "source": "mavlink",
      "name": "MAVLink",
      "link": {
        "stage": "live",
        "text": "",
        "tone": "ok",
        "age": "0 ms"
      },
      "flying": true,
      "airborne": 0,
      "battery": {
        "percent": 0,
        "volts": 0,
        "tone": "ok",
        "stale": false,
        "byVolts": false,
        "estimated": false
      },
      "power": null,
      "gps": {
        "satellites": 0,
        "tone": "ok"
      },
      "heightLabel": "Altura",
      "readings": [
        "height",
        "speed",
        "climb",
        "distance"
      ],
      "level": null,
      "motion": null
    },
    {
      "source": "neo",
      "name": "DJI Neo",
      "link": {
        "stage": "live",
        "text": "",
        "tone": "ok",
        "age": "0 ms"
      },
      "flying": false,
      "airborne": 0,
      "battery": {
        "percent": null,
        "volts": null,
        "tone": "warn",
        "stale": true
      },
      "power": null,
      "gps": {
        "satellites": 0,
        "tone": "warn"
      },
      "heightLabel": "Altura",
      "readings": [
        "height",
        "speed",
        "climb",
        "distance"
      ],
      "level": null,
      "motion": null
    },
    {
      "source": "neo",
      "name": "DJI Neo",
      "link": {
        "stage": "live",
        "text": "",
        "tone": "ok",
        "age": "0 ms"
      },
      "flying": true,
      "airborne": 0,
      "battery": {
        "percent": 0,
        "volts": 0,
        "tone": "ok",
        "stale": false,
        "byVolts": false,
        "estimated": false
      },
      "power": null,
      "gps": {
        "satellites": 0,
        "tone": "ok"
      },
      "heightLabel": "Altura",
      "readings": [
        "height",
        "speed",
        "climb",
        "distance"
      ],
      "level": null,
      "motion": null
    },
    {
      "source": "neo",
      "name": "DJI Neo",
      "link": {
        "stage": "lost",
        "text": "Sin señal",
        "tone": "danger",
        "age": "0 s"
      },
      "flying": true,
      "airborne": 0,
      "battery": {
        "percent": null,
        "volts": null,
        "tone": "idle",
        "stale": true
      },
      "power": null,
      "gps": {
        "satellites": 0,
        "tone": "idle"
      },
      "heightLabel": "Altura",
      "readings": [
        "height",
        "speed",
        "climb",
        "distance"
      ],
      "level": null,
      "motion": null
    },
    {
      "source": "none",
      "name": "Sin dron",
      "link": {
        "stage": "connecting",
        "text": "El dron aún no está listo",
        "tone": "info",
        "age": ""
      },
      "flying": false,
      "airborne": null,
      "battery": null,
      "power": null,
      "gps": null,
      "heightLabel": "Altura",
      "readings": [],
      "level": null,
      "motion": null
    },
    {
      "source": "none",
      "name": "Sin dron",
      "link": {
        "stage": "error",
        "text": "No se pudo conectar",
        "tone": "danger",
        "age": ""
      },
      "flying": false,
      "airborne": null,
      "battery": null,
      "power": null,
      "gps": null,
      "heightLabel": "Altura",
      "readings": [],
      "level": null,
      "motion": null
    },
    {
      "source": "none",
      "name": "Sin dron",
      "link": {
        "stage": "off",
        "text": "Sin conexión",
        "tone": "idle",
        "age": ""
      },
      "flying": false,
      "airborne": null,
      "battery": null,
      "power": null,
      "gps": null,
      "heightLabel": "Altura",
      "readings": [],
      "level": null,
      "motion": null
    },
    {
      "source": "sim",
      "name": "Simulador",
      "link": {
        "stage": "live",
        "text": "",
        "tone": "ok",
        "age": ""
      },
      "flying": true,
      "airborne": 0,
      "battery": {
        "percent": 0,
        "volts": 0,
        "tone": "ok",
        "stale": false,
        "byVolts": false,
        "estimated": false
      },
      "power": null,
      "gps": null,
      "heightLabel": "Altura",
      "readings": [
        "height",
        "speed",
        "climb",
        "distance"
      ],
      "level": null,
      "motion": null
    },
    {
      "source": "sim",
      "name": "Simulador",
      "link": {
        "stage": "live",
        "text": "",
        "tone": "ok",
        "age": ""
      },
      "flying": true,
      "airborne": 0,
      "battery": {
        "percent": 0,
        "volts": 0,
        "tone": "ok",
        "stale": false,
        "byVolts": false,
        "estimated": false
      },
      "power": null,
      "gps": {
        "satellites": 0,
        "tone": "ok"
      },
      "heightLabel": "Altura",
      "readings": [
        "height",
        "speed",
        "climb",
        "distance"
      ],
      "level": null,
      "motion": null
    },
    {
      "source": "sim",
      "name": "Simulador",
      "link": {
        "stage": "live",
        "text": "",
        "tone": "ok",
        "age": ""
      },
      "flying": true,
      "airborne": 0,
      "battery": {
        "percent": 0,
        "volts": 0,
        "tone": "ok",
        "stale": false,
        "byVolts": true,
        "estimated": false
      },
      "power": null,
      "gps": null,
      "heightLabel": "Altura",
      "readings": [
        "height",
        "speed",
        "climb",
        "distance"
      ],
      "level": null,
      "motion": {
        "progress": null,
        "simulated": true,
        "state": "Esperando imagen",
        "side": null,
        "truth": 0,
        "on": false,
        "autoBrake": false
      }
    }
  ],
  "flight_setup": [
    {
      "curve": [
        0
      ],
      "axes": [
        "throttle",
        "yaw",
        "pitch",
        "roll"
      ],
      "profiles": [
        {
          "id": "primer-vuelo",
          "name": "Primer vuelo",
          "own": false,
          "current": false,
          "gain": 0,
          "battery": 0,
          "height": 0,
          "distance": 0,
          "vision": false
        },
        {
          "id": "fauna",
          "name": "Fauna",
          "own": false,
          "current": false,
          "gain": 0,
          "battery": 0,
          "height": 0,
          "distance": 0,
          "vision": true
        },
        {
          "id": "bosque",
          "name": "Bosque",
          "own": false,
          "current": false,
          "gain": 0,
          "battery": 0,
          "height": 0,
          "distance": 0,
          "vision": false
        }
      ],
      "own_rates": false,
      "demo": false
    },
    {
      "curve": [
        0
      ],
      "axes": [
        "throttle",
        "yaw",
        "pitch",
        "roll"
      ],
      "profiles": [
        {
          "id": "primer-vuelo",
          "name": "Primer vuelo",
          "own": false,
          "current": false,
          "gain": 0,
          "battery": 0,
          "height": 0,
          "distance": 0,
          "vision": false
        },
        {
          "id": "fauna",
          "name": "Fauna",
          "own": false,
          "current": false,
          "gain": 0,
          "battery": 0,
          "height": 0,
          "distance": 0,
          "vision": true
        },
        {
          "id": "bosque",
          "name": "Bosque",
          "own": false,
          "current": false,
          "gain": 0,
          "battery": 0,
          "height": 0,
          "distance": 0,
          "vision": false
        }
      ],
      "own_rates": false,
      "demo": true
    },
    {
      "curve": [
        0
      ],
      "axes": [
        "throttle",
        "yaw",
        "pitch",
        "roll"
      ],
      "profiles": [
        {
          "id": "primer-vuelo",
          "name": "Primer vuelo",
          "own": false,
          "current": false,
          "gain": 0,
          "battery": 0,
          "height": 0,
          "distance": 0,
          "vision": false
        },
        {
          "id": "fauna",
          "name": "Fauna",
          "own": false,
          "current": false,
          "gain": 0,
          "battery": 0,
          "height": 0,
          "distance": 0,
          "vision": true
        },
        {
          "id": "bosque",
          "name": "Bosque",
          "own": false,
          "current": false,
          "gain": 0,
          "battery": 0,
          "height": 0,
          "distance": 0,
          "vision": false
        }
      ],
      "own_rates": true,
      "demo": false
    },
    {
      "curve": [
        0
      ],
      "axes": [
        "throttle",
        "yaw",
        "pitch",
        "roll"
      ],
      "profiles": [
        {
          "id": "primer-vuelo",
          "name": "Primer vuelo",
          "own": false,
          "current": false,
          "gain": 0,
          "battery": 0,
          "height": 0,
          "distance": 0,
          "vision": false
        },
        {
          "id": "fauna",
          "name": "Fauna",
          "own": false,
          "current": false,
          "gain": 0,
          "battery": 0,
          "height": 0,
          "distance": 0,
          "vision": true
        },
        {
          "id": "bosque",
          "name": "Bosque",
          "own": false,
          "current": false,
          "gain": 0,
          "battery": 0,
          "height": 0,
          "distance": 0,
          "vision": false
        }
      ],
      "own_rates": true,
      "demo": true
    }
  ],
  "flights": [
    {
      "loading": false,
      "rows": "flight/rows-0.json",
      "open": false,
      "journal": {
        "on": true,
        "recording": 0
      },
      "recovering": false
    },
    {
      "loading": false,
      "rows": "flight/rows-0.json",
      "open": false,
      "journal": {
        "on": true,
        "recording": null
      },
      "recovering": false
    },
    {
      "loading": false,
      "rows": "flight/rows-0.json",
      "open": true,
      "journal": {
        "on": true,
        "recording": null
      },
      "recovering": false
    },
    {
      "loading": true,
      "rows": null,
      "open": false,
      "journal": {
        "on": true,
        "recording": null
      },
      "recovering": false
    }
  ],
  "flown": [
    null,
    {
      "task": "follow",
      "title": "Sígueme",
      "end": {
        "text": "Maniobra detenida",
        "tone": "info"
      },
      "length": 0,
      "heights": [
        0
      ],
      "top": 0,
      "moments": [
        {
          "at": 0,
          "to": null,
          "tone": "info",
          "text": "Maniobra detenida",
          "time": "0 s"
        }
      ],
      "facts": [
        {
          "label": "Duración",
          "value": "0 s"
        },
        {
          "label": "Distancia media al piloto",
          "value": "0 m"
        },
        {
          "label": "Lo más lejos",
          "value": "0 m"
        }
      ],
      "followed": "Piloto virtual",
      "bearing": 0,
      "path": [
        [
          0,
          0
        ]
      ],
      "reference": [
        [
          0,
          0
        ]
      ],
      "passes": [],
      "ring": null,
      "extent": [
        [
          0,
          0
        ]
      ],
      "outline": null,
      "note": null
    },
    {
      "task": "follow",
      "title": "Sígueme",
      "end": {
        "text": "Se perdió la referencia",
        "tone": "warn"
      },
      "length": 0,
      "heights": [
        0
      ],
      "top": 0,
      "moments": [
        {
          "at": 0,
          "to": null,
          "tone": "warn",
          "text": "Se perdió la referencia",
          "time": "0 s"
        }
      ],
      "facts": [
        {
          "label": "Duración",
          "value": "0 s"
        },
        {
          "label": "Distancia media al piloto",
          "value": "0 m"
        },
        {
          "label": "Lo más lejos",
          "value": "0 m"
        }
      ],
      "followed": "Piloto virtual",
      "bearing": 0,
      "path": [
        [
          0,
          0
        ]
      ],
      "reference": [
        [
          0,
          0
        ]
      ],
      "passes": [],
      "ring": null,
      "extent": [
        [
          0,
          0
        ]
      ],
      "outline": null,
      "note": null,
      "lossAt": 0
    },
    {
      "task": "orbit",
      "title": "Órbita",
      "end": {
        "text": "Tomaste el mando",
        "tone": "info"
      },
      "length": 0,
      "heights": [
        0
      ],
      "top": 0,
      "moments": [
        {
          "at": 0,
          "to": null,
          "tone": "info",
          "text": "Tomaste el mando",
          "time": "0 s"
        }
      ],
      "facts": [
        {
          "label": "Duración",
          "value": "0 s"
        },
        {
          "label": "Cuartos de vuelta",
          "value": "0/0"
        },
        {
          "label": "Se desvió del círculo",
          "value": "0 m"
        }
      ],
      "followed": "Círculo previsto",
      "bearing": 0,
      "path": [
        [
          0,
          0
        ]
      ],
      "reference": [],
      "passes": [
        {
          "label": "Cuarto de vuelta 0 de 0",
          "time": "0 s",
          "line": [
            [
              0,
              0
            ]
          ],
          "from": 0,
          "to": 0
        },
        {
          "label": "Cuarto de vuelta 0 de 0",
          "time": "0 s",
          "line": [
            [
              0,
              0
            ]
          ],
          "from": 0,
          "to": null
        },
        {
          "label": "Cuarto de vuelta 0 de 0",
          "time": "—",
          "line": [
            [
              0,
              0
            ]
          ],
          "from": null,
          "to": null
        },
        {
          "label": "Cuarto de vuelta 0 de 0",
          "time": "—",
          "line": [
            [
              0,
              0
            ]
          ],
          "from": null,
          "to": null
        }
      ],
      "ring": null,
      "extent": [
        [
          0,
          0
        ]
      ],
      "outline": null,
      "note": null
    },
    {
      "task": "search",
      "title": "Buscar",
      "end": {
        "text": "Tomaste el mando",
        "tone": "info"
      },
      "length": 0,
      "heights": [
        0
      ],
      "top": 0,
      "moments": [
        {
          "at": 0,
          "to": null,
          "tone": "info",
          "text": "Tomaste el mando",
          "time": "0 s"
        }
      ],
      "facts": [
        {
          "label": "Duración",
          "value": "0 s"
        },
        {
          "label": "Pasadas completas",
          "value": "0/0"
        },
        {
          "label": "Superficie",
          "value": "0 m²"
        }
      ],
      "followed": "Pasadas previstas",
      "bearing": 0,
      "path": [
        [
          0,
          0
        ]
      ],
      "reference": [],
      "passes": [
        {
          "label": "Pasada 0 de 0",
          "time": "0 s",
          "line": [
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          "from": 0,
          "to": 0
        },
        {
          "label": "Pasada 0 de 0",
          "time": "0 s",
          "line": [
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          "from": 0,
          "to": 0
        },
        {
          "label": "Pasada 0 de 0",
          "time": "—",
          "line": [
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          "from": null,
          "to": null
        },
        {
          "label": "Pasada 0 de 0",
          "time": "—",
          "line": [
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          "from": null,
          "to": null
        },
        {
          "label": "Pasada 0 de 0",
          "time": "—",
          "line": [
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          "from": null,
          "to": null
        }
      ],
      "ring": null,
      "extent": [
        [
          0,
          0
        ],
        [
          0,
          0
        ],
        [
          0,
          0
        ],
        [
          0,
          0
        ]
      ],
      "outline": [
        [
          0,
          0
        ],
        [
          0,
          0
        ],
        [
          0,
          0
        ],
        [
          0,
          0
        ],
        [
          0,
          0
        ]
      ],
      "note": "Se mide el recorrido. La simulación no detecta objetos"
    },
    {
      "task": "watch",
      "title": "Vigilar",
      "end": {
        "text": "Se perdió la referencia",
        "tone": "warn"
      },
      "length": 0,
      "heights": [
        0
      ],
      "top": 0,
      "moments": [
        {
          "at": 0,
          "to": 0,
          "tone": "info",
          "text": "Cruce simulado",
          "time": "0 s"
        },
        {
          "at": 0,
          "to": null,
          "tone": "warn",
          "text": "Se perdió la referencia",
          "time": "0 s"
        }
      ],
      "facts": [
        {
          "label": "Duración",
          "value": "0 s"
        },
        {
          "label": "Se movió del sitio",
          "value": "0 m"
        }
      ],
      "followed": "Punto de observación",
      "bearing": 0,
      "path": [
        [
          0,
          0
        ]
      ],
      "reference": [],
      "passes": [],
      "ring": [
        [
          0,
          0
        ]
      ],
      "extent": [
        [
          0,
          0
        ]
      ],
      "outline": null,
      "note": null
    }
  ],
  "forest": [
    {
      "busy": false,
      "sheets": [],
      "result": null,
      "read": false
    },
    {
      "busy": false,
      "sheets": [
        {
          "id": "map-cc0a0b0f0_0px",
          "layer": "aerial",
          "corners": [
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          "metres": 0,
          "perPixel": 0,
          "date": null
        }
      ],
      "result": {
        "sheet": {
          "id": "map-cc0a0b0f0_0px",
          "layer": "aerial",
          "corners": [
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          "metres": 0,
          "perPixel": 0,
          "date": null
        },
        "fraction": 0,
        "area": 0,
        "green": 0,
        "total": 0,
        "cell": 0
      },
      "read": false
    }
  ],
  "here": [
    null,
    {
      "at": [
        0,
        0
      ],
      "coords": "0, -0",
      "from": "A 0 m de ti, al S",
      "looking": false,
      "height": null,
      "zones": {
        "data": true,
        "title": "Zona publicada",
        "tone": "danger",
        "hits": [
          {
            "title": "CTR de prueba",
            "layer": 0,
            "kind": "Condicional",
            "group": "Aeronáuticas",
            "limits": "0–∞ m AGL",
            "reason": "Tránsito aéreo",
            "message": "Coordinar",
            "contact": "Torre",
            "active": true
          }
        ],
        "more": 0,
        "date": "0-0-0"
      },
      "wind": {
        "wind": {
          "text": "0 m/s",
          "aloft": "A 0 m: 0 m/s · a 0 m: 0 m/s",
          "from": 0,
          "tone": "ok"
        },
        "why": null
      }
    }
  ],
  "hold": [
    0
  ],
  "links": [
    {
      "panel": {
        "on": false,
        "scope": "local",
        "port": 0,
        "state": "off",
        "error": null,
        "url": null,
        "devices": []
      },
      "cloud": {
        "on": false,
        "state": "unlinked",
        "codeReady": false,
        "account": null,
        "quota": null,
        "syncing": false,
        "status": null,
        "error": null,
        "syncedAgo": null,
        "retryIn": null,
        "paused": false,
        "skipped": 0,
        "auto": true,
        "videos": true,
        "photos": true,
        "sightings": true,
        "live": false
      }
    },
    {
      "panel": {
        "on": true,
        "scope": "local",
        "port": 0,
        "state": "active",
        "error": null,
        "url": "http://0:0",
        "devices": [
          {
            "id": "a",
            "name": "Phone",
            "minutes": 0,
            "connected": false
          }
        ]
      },
      "cloud": {
        "on": false,
        "state": "linked",
        "codeReady": false,
        "account": "pilot@example.invalid",
        "quota": {
          "used": 0,
          "total": 0,
          "warn": true
        },
        "syncing": false,
        "status": null,
        "error": "La nube no responde",
        "syncedAgo": 0,
        "retryIn": 0,
        "paused": false,
        "skipped": 0,
        "auto": true,
        "videos": true,
        "photos": true,
        "sightings": true,
        "live": false
      }
    },
    {
      "panel": {
        "on": true,
        "scope": "local",
        "port": 0,
        "state": "error",
        "error": "Puerto ocupado o sin permiso.",
        "url": null,
        "devices": []
      },
      "cloud": {
        "on": false,
        "state": "unlinked",
        "codeReady": false,
        "account": null,
        "quota": null,
        "syncing": false,
        "status": null,
        "error": null,
        "syncedAgo": null,
        "retryIn": null,
        "paused": false,
        "skipped": 0,
        "auto": true,
        "videos": true,
        "photos": true,
        "sightings": true,
        "live": false
      }
    }
  ],
  "log": [
    {
      "last": 0,
      "cleared": 0,
      "warnings": 0,
      "errors": 0,
      "sending": false
    }
  ],
  "maps": [
    {
      "places": [
        {
          "id": "drone",
          "name": "Dron",
          "at": [
            0,
            0
          ],
          "detail": "0 m"
        },
        {
          "id": "pilot",
          "name": "Tú",
          "at": [
            0,
            0
          ],
          "detail": null
        },
        {
          "id": "home",
          "name": "Despegue",
          "at": [
            0,
            0
          ],
          "detail": "0 m"
        },
        {
          "id": "encinar",
          "name": "El Encinar, el campo del simulador",
          "at": [
            0,
            0
          ],
          "detail": "0 m"
        }
      ],
      "canRehearse": false,
      "saved": [
        {
          "id": "0acb0a0",
          "kind": "photo",
          "layer": "aerial",
          "zoom": null,
          "sheets": 0,
          "metres": 0,
          "date": null,
          "bytes": 0,
          "bounds": [
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          "anchor": [
            0,
            0
          ],
          "near": "Guadalajara",
          "away": "0 km"
        },
        {
          "id": "c0cd0ec0ab0",
          "kind": "photo",
          "layer": "aerial",
          "zoom": null,
          "sheets": 0,
          "metres": 0,
          "date": null,
          "bytes": 0,
          "bounds": [
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          "anchor": [
            0,
            0
          ],
          "near": null,
          "away": "0 m"
        }
      ],
      "exporting": null,
      "busy": true
    },
    {
      "places": [
        {
          "id": "drone",
          "name": "Dron",
          "at": [
            0,
            0
          ],
          "detail": "0 m"
        },
        {
          "id": "pilot",
          "name": "Tú",
          "at": [
            0,
            0
          ],
          "detail": null
        },
        {
          "id": "home",
          "name": "Despegue",
          "at": [
            0,
            0
          ],
          "detail": "0 m"
        },
        {
          "id": "encinar",
          "name": "El Encinar, el campo del simulador",
          "at": [
            0,
            0
          ],
          "detail": "0 m"
        }
      ],
      "canRehearse": false,
      "saved": null,
      "exporting": null,
      "busy": false
    },
    {
      "places": [
        {
          "id": "drone",
          "name": "Dron",
          "at": [
            0,
            0
          ],
          "detail": null
        },
        {
          "id": "pilot",
          "name": "Tú",
          "at": null,
          "detail": "Sin tu posición: mira Ajustes, Espacio aéreo"
        },
        {
          "id": "home",
          "name": "Despegue",
          "at": [
            0,
            0
          ],
          "detail": null
        },
        {
          "id": "encinar",
          "name": "El Encinar, el campo del simulador",
          "at": [
            0,
            0
          ],
          "detail": null
        }
      ],
      "canRehearse": false,
      "saved": null,
      "exporting": null,
      "busy": false
    },
    {
      "places": [
        {
          "id": "drone",
          "name": "Dron",
          "at": [
            0,
            0
          ],
          "detail": null
        },
        {
          "id": "pilot",
          "name": "Tú",
          "at": null,
          "detail": "Sin tu posición: mira Ajustes, Espacio aéreo"
        },
        {
          "id": "home",
          "name": "Despegue",
          "at": null,
          "detail": "Aún no hay punto de casa"
        },
        {
          "id": "encinar",
          "name": "El Encinar, el campo del simulador",
          "at": [
            0,
            0
          ],
          "detail": null
        }
      ],
      "canRehearse": false,
      "saved": null,
      "exporting": null,
      "busy": false
    },
    {
      "places": [
        {
          "id": "drone",
          "name": "Dron",
          "at": null,
          "detail": "Sin posición: conecta un dron con GPS"
        },
        {
          "id": "pilot",
          "name": "Tú",
          "at": [
            0,
            0
          ],
          "detail": null
        },
        {
          "id": "home",
          "name": "Despegue",
          "at": null,
          "detail": "Aún no hay punto de casa"
        },
        {
          "id": "encinar",
          "name": "El Encinar, el campo del simulador",
          "at": [
            0,
            0
          ],
          "detail": "0 m"
        }
      ],
      "canRehearse": false,
      "saved": null,
      "exporting": null,
      "busy": false
    },
    {
      "places": [
        {
          "id": "drone",
          "name": "Dron",
          "at": null,
          "detail": "Sin posición: conecta un dron con GPS"
        },
        {
          "id": "pilot",
          "name": "Tú",
          "at": null,
          "detail": "Sin tu posición: mira Ajustes, Espacio aéreo"
        },
        {
          "id": "home",
          "name": "Despegue",
          "at": [
            0,
            0
          ],
          "detail": null
        },
        {
          "id": "encinar",
          "name": "El Encinar, el campo del simulador",
          "at": [
            0,
            0
          ],
          "detail": null
        }
      ],
      "canRehearse": false,
      "saved": null,
      "exporting": null,
      "busy": false
    },
    {
      "places": [
        {
          "id": "drone",
          "name": "Dron",
          "at": null,
          "detail": "Sin posición: conecta un dron con GPS"
        },
        {
          "id": "pilot",
          "name": "Tú",
          "at": null,
          "detail": "Sin tu posición: mira Ajustes, Espacio aéreo"
        },
        {
          "id": "home",
          "name": "Despegue",
          "at": null,
          "detail": "Aún no hay punto de casa"
        },
        {
          "id": "encinar",
          "name": "El Encinar, el campo del simulador",
          "at": [
            0,
            0
          ],
          "detail": null
        }
      ],
      "canRehearse": false,
      "saved": null,
      "exporting": null,
      "busy": false
    },
    {
      "places": [
        {
          "id": "drone",
          "name": "Última posición del dron",
          "at": [
            0,
            0
          ],
          "detail": null,
          "when": 0,
          "height": 0
        },
        {
          "id": "pilot",
          "name": "Tú",
          "at": null,
          "detail": "Sin tu posición: mira Ajustes, Espacio aéreo"
        },
        {
          "id": "home",
          "name": "Despegue",
          "at": null,
          "detail": "Aún no hay punto de casa"
        },
        {
          "id": "encinar",
          "name": "El Encinar, el campo del simulador",
          "at": [
            0,
            0
          ],
          "detail": null
        }
      ],
      "canRehearse": false,
      "saved": null,
      "exporting": null,
      "busy": false
    }
  ],
  "mini": [
    null,
    {
      "ground": null,
      "scale": "",
      "note": "",
      "lost": "",
      "trail": [],
      "route": [],
      "marks": [],
      "workshop": {
        "interior": "room",
        "x": 0,
        "y": 0,
        "yaw": 0,
        "height": 0,
        "solid": "M-0 -0H-0V0H-0ZM0 -0H0V0H0ZM-0 0H0V0H-0ZM-0 -0H0V-0H-0ZM-0 -0H-0V-0H-0ZM0 -0H0V-0H0ZM0 -0H0V-0H0ZM-0 -0H-0V-0H-0ZM0 -0H0V-0H0ZM0 -0H0V-0H0ZM0 -0H0V-0H0ZM-0 -0H0V-0H-0ZM-0 -0H0V-0H-0ZM0 -0H0V-0H0ZM-0 -0H-0V-0H-0ZM-0 -0H-0V0H-0ZM-0 0H-0V0H-0ZM-0 0H-0V0H-0ZM-0 0H-0V0H-0ZM-0 -0H-0V-0H-0ZM-0 -0H-0V-0H-0ZM-0 -0H-0V-0H-0ZM-0 -0H-0V-0H-0ZM-0 -0H-0V-0H-0ZM-0 -0H-0V-0H-0ZM-0 -0H-0V-0H-0ZM-0 -0H-0V-0H-0ZM-0 -0H-0V-0H-0ZM-0 -0H-0V-0H-0ZM0 -0H0V0H0ZM0 -0H0V0H0ZM0 -0H0V-0H0ZM-0 -0H-0V-0H-0ZM0 -0H0V-0H0ZM0 -0H0V-0H0ZM0 -0H0V-0H0ZM0 -0H0V-0H0Z",
        "outline": "M0 -0H0V-0H0ZM0 -0H0V-0H0ZM0 -0H0V-0H0ZM0 -0H0V-0H0ZM0 -0H0V-0H0ZM-0 -0H-0V0H-0ZM-0 -0H-0V0H-0ZM-0 -0H-0V-0H-0ZM-0 -0H-0V-0H-0ZM-0 -0H0V-0H-0ZM-0 -0H0V-0H-0ZM-0 -0H-0V-0H-0ZM-0 -0H-0V-0H-0ZM0 -0H0V0H0ZM0 -0H0V0H0ZM-0 -0H-0V-0H-0ZM-0 -0H-0V-0H-0ZM-0 -0H-0V-0H-0ZM0 -0H0V-0H0ZM0 -0H0V-0H0ZM0 -0H0V-0H0ZM0 -0H0V-0H0Z",
        "blocked": []
      }
    },
    {
      "ground": null,
      "scale": "",
      "note": "Sin GPS",
      "lost": "",
      "trail": [],
      "route": [],
      "marks": []
    },
    {
      "ground": null,
      "scale": "0 m",
      "note": "",
      "lost": "",
      "trail": [
        [
          0,
          0
        ],
        [
          0,
          0
        ]
      ],
      "route": [],
      "marks": [
        {
          "kind": "home",
          "turn": null,
          "label": "",
          "stale": false,
          "x": 0,
          "y": 0
        },
        {
          "kind": "drone",
          "turn": 0,
          "label": "",
          "stale": false,
          "x": 0,
          "y": 0
        }
      ]
    },
    {
      "ground": null,
      "scale": "0 m",
      "note": "",
      "lost": "",
      "trail": [],
      "route": [],
      "marks": [
        {
          "kind": "drone",
          "turn": 0,
          "label": "",
          "stale": false,
          "x": 0,
          "y": 0
        }
      ]
    },
    {
      "ground": null,
      "scale": "0 m",
      "note": "",
      "lost": "",
      "trail": [],
      "route": [],
      "marks": [
        {
          "kind": "home",
          "turn": null,
          "label": "",
          "stale": false,
          "x": 0,
          "y": 0
        },
        {
          "kind": "drone",
          "turn": 0,
          "label": "",
          "stale": false,
          "x": 0,
          "y": 0
        }
      ]
    },
    {
      "ground": {
        "src": "world/demo-ortho-z0.jpg",
        "x": 0,
        "y": 0,
        "w": 0,
        "h": 0
      },
      "scale": "0 m",
      "note": "",
      "lost": "",
      "trail": [],
      "route": [],
      "marks": [
        {
          "kind": "home",
          "turn": null,
          "label": "",
          "stale": false,
          "x": 0,
          "y": 0
        },
        {
          "kind": "drone",
          "turn": 0,
          "label": "",
          "stale": false,
          "x": 0,
          "y": 0
        }
      ]
    },
    {
      "ground": {
        "src": "world/demo-ortho-z0.jpg",
        "x": 0,
        "y": 0,
        "w": 0,
        "h": 0
      },
      "scale": "0 m",
      "note": "",
      "lost": "",
      "trail": [],
      "route": [],
      "marks": [
        {
          "kind": "home",
          "turn": null,
          "label": "",
          "stale": false,
          "x": 0,
          "y": 0
        },
        {
          "kind": "pilot",
          "turn": null,
          "label": "0 m NE",
          "stale": false,
          "x": 0,
          "y": 0
        },
        {
          "kind": "drone",
          "turn": 0,
          "label": "",
          "stale": false,
          "x": 0,
          "y": 0
        }
      ]
    },
    {
      "ground": {
        "src": "world/demo-ortho-z0.jpg",
        "x": 0,
        "y": 0,
        "w": 0,
        "h": 0
      },
      "scale": "0 m",
      "note": "",
      "lost": "",
      "trail": [],
      "route": [],
      "marks": [
        {
          "kind": "home",
          "turn": null,
          "label": "",
          "stale": false,
          "x": 0,
          "y": 0
        },
        {
          "kind": "pilot",
          "turn": null,
          "label": "0 m S",
          "stale": false,
          "x": 0,
          "y": 0
        },
        {
          "kind": "drone",
          "turn": 0,
          "label": "",
          "stale": false,
          "x": 0,
          "y": 0
        }
      ]
    }
  ],
  "models": [
    {
      "items": [
        {
          "id": "yolo0n-coco",
          "name": "YOLO0n · RGB",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-fire",
          "name": "Fire & Smoke",
          "title": "Fuego y humo",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-crowns",
          "name": "DeepForest",
          "title": "Copas y verdor",
          "topics": [
            "plants"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "tree-photo",
          "name": "DINOv0 · French Trees",
          "title": "Especies de árboles",
          "topics": [
            "plants"
          ],
          "video": false,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "megadetector-mit",
          "name": "MegaDetector V0 MIT",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "rfdetr-medium",
          "name": "RF-DETR Medium",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "wildlife-na",
          "name": "UWyo · Wildlife",
          "title": "Fauna norteamericana",
          "topics": [
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-smoke",
          "name": "YOLO0s · Wildfire Smoke",
          "title": "Humo forestal",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-smoke-nano",
          "name": "YOLO0n · FireSmockDetect",
          "title": "Humo forestal",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "thermal-fire",
          "name": "YOLO0 · Thermal Fire",
          "title": "Fuego térmico",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "bird-photo",
          "name": "ConvNeXt · European Birds",
          "title": "Aves europeas",
          "topics": [
            "fauna"
          ],
          "video": false,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "yolo0m-bambi",
          "name": "BAMBI · térmico",
          "title": "Fauna en térmica",
          "topics": [
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        }
      ],
      "card": {
        "id": "yolo0n-coco",
        "name": "YOLO0n · RGB",
        "title": "Fauna y entorno",
        "good": "Personas, animales y vehículos en el vídeo en color. El primero que conviene probar.",
        "bad": "No dice qué especie es. Con cámara térmica no sirve.",
        "video": true,
        "classes": [
          "persona",
          "vehículo",
          "animal"
        ],
        "more": 0,
        "license": "AGPL-0",
        "publisher": "Hugging Face",
        "file": null,
        "size": 0,
        "state": "missing",
        "inUse": false,
        "watching": false,
        "example": "model/yolo0n-coco",
        "result": null,
        "speed": null,
        "weights": [
          {
            "key": "n",
            "name": "YOLO0n",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "s-fp0",
            "name": "YOLO0s FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "m-fp0",
            "name": "YOLO0m FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "l-fp0",
            "name": "YOLO0l FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "x-fp0",
            "name": "YOLO0x FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "n-fp0",
            "name": "YOLO0n FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "s",
            "name": "YOLO0s",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "m",
            "name": "YOLO0m",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "l",
            "name": "YOLO0l",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "x",
            "name": "YOLO0x",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          }
        ]
      },
      "work": null,
      "blocked": "Desconecta el dron antes de cambiar archivos.",
      "warning": null
    },
    {
      "items": [
        {
          "id": "yolo0n-coco",
          "name": "YOLO0n · RGB",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-fire",
          "name": "Fire & Smoke",
          "title": "Fuego y humo",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-crowns",
          "name": "DeepForest",
          "title": "Copas y verdor",
          "topics": [
            "plants"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "tree-photo",
          "name": "DINOv0 · French Trees",
          "title": "Especies de árboles",
          "topics": [
            "plants"
          ],
          "video": false,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "megadetector-mit",
          "name": "MegaDetector V0 MIT",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "rfdetr-medium",
          "name": "RF-DETR Medium",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "wildlife-na",
          "name": "UWyo · Wildlife",
          "title": "Fauna norteamericana",
          "topics": [
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-smoke",
          "name": "YOLO0s · Wildfire Smoke",
          "title": "Humo forestal",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-smoke-nano",
          "name": "YOLO0n · FireSmockDetect",
          "title": "Humo forestal",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "thermal-fire",
          "name": "YOLO0 · Thermal Fire",
          "title": "Fuego térmico",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "bird-photo",
          "name": "ConvNeXt · European Birds",
          "title": "Aves europeas",
          "topics": [
            "fauna"
          ],
          "video": false,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "yolo0m-bambi",
          "name": "BAMBI · térmico",
          "title": "Fauna en térmica",
          "topics": [
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        }
      ],
      "card": {
        "id": "yolo0n-coco",
        "name": "YOLO0n · RGB",
        "title": "Fauna y entorno",
        "good": "Personas, animales y vehículos en el vídeo en color. El primero que conviene probar.",
        "bad": "No dice qué especie es. Con cámara térmica no sirve.",
        "video": true,
        "classes": [
          "persona",
          "vehículo",
          "animal"
        ],
        "more": 0,
        "license": "AGPL-0",
        "publisher": "Hugging Face",
        "file": null,
        "size": 0,
        "state": "missing",
        "inUse": false,
        "watching": false,
        "example": "model/yolo0n-coco",
        "result": null,
        "speed": null,
        "weights": [
          {
            "key": "n",
            "name": "YOLO0n",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "s-fp0",
            "name": "YOLO0s FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "m-fp0",
            "name": "YOLO0m FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "l-fp0",
            "name": "YOLO0l FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "x-fp0",
            "name": "YOLO0x FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "n-fp0",
            "name": "YOLO0n FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "s",
            "name": "YOLO0s",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "m",
            "name": "YOLO0m",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "l",
            "name": "YOLO0l",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "x",
            "name": "YOLO0x",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          }
        ]
      },
      "work": null,
      "blocked": null,
      "warning": null
    },
    {
      "items": [
        {
          "id": "yolo0n-coco",
          "name": "YOLO0n · RGB",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-fire",
          "name": "Fire & Smoke",
          "title": "Fuego y humo",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-crowns",
          "name": "DeepForest",
          "title": "Copas y verdor",
          "topics": [
            "plants"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "tree-photo",
          "name": "DINOv0 · French Trees",
          "title": "Especies de árboles",
          "topics": [
            "plants"
          ],
          "video": false,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "megadetector-mit",
          "name": "MegaDetector V0 MIT",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "rfdetr-medium",
          "name": "RF-DETR Medium",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "wildlife-na",
          "name": "UWyo · Wildlife",
          "title": "Fauna norteamericana",
          "topics": [
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-smoke",
          "name": "YOLO0s · Wildfire Smoke",
          "title": "Humo forestal",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-smoke-nano",
          "name": "YOLO0n · FireSmockDetect",
          "title": "Humo forestal",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "thermal-fire",
          "name": "YOLO0 · Thermal Fire",
          "title": "Fuego térmico",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "bird-photo",
          "name": "ConvNeXt · European Birds",
          "title": "Aves europeas",
          "topics": [
            "fauna"
          ],
          "video": false,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "yolo0m-bambi",
          "name": "BAMBI · térmico",
          "title": "Fauna en térmica",
          "topics": [
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        }
      ],
      "card": {
        "id": "yolo0n-coco",
        "name": "YOLO0n · RGB",
        "title": "Fauna y entorno",
        "good": "Personas, animales y vehículos en el vídeo en color. El primero que conviene probar.",
        "bad": "No dice qué especie es. Con cámara térmica no sirve.",
        "video": true,
        "classes": [
          "persona",
          "vehículo",
          "animal"
        ],
        "more": 0,
        "license": "AGPL-0",
        "publisher": "Hugging Face",
        "file": null,
        "size": 0,
        "state": "missing",
        "inUse": false,
        "watching": false,
        "example": "model/yolo0n-coco",
        "result": null,
        "speed": null,
        "weights": [
          {
            "key": "n",
            "name": "YOLO0n",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "s-fp0",
            "name": "YOLO0s FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "m-fp0",
            "name": "YOLO0m FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "l-fp0",
            "name": "YOLO0l FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "x-fp0",
            "name": "YOLO0x FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "n-fp0",
            "name": "YOLO0n FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "s",
            "name": "YOLO0s",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "m",
            "name": "YOLO0m",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "l",
            "name": "YOLO0l",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "x",
            "name": "YOLO0x",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          }
        ]
      },
      "work": {
        "kind": "gpu",
        "id": "",
        "value": 0,
        "done": 0,
        "of": 0,
        "cancel": true
      },
      "blocked": null,
      "warning": null
    },
    {
      "items": [
        {
          "id": "yolo0n-coco",
          "name": "YOLO0n · RGB",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-fire",
          "name": "Fire & Smoke",
          "title": "Fuego y humo",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-crowns",
          "name": "DeepForest",
          "title": "Copas y verdor",
          "topics": [
            "plants"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "tree-photo",
          "name": "DINOv0 · French Trees",
          "title": "Especies de árboles",
          "topics": [
            "plants"
          ],
          "video": false,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "megadetector-mit",
          "name": "MegaDetector V0 MIT",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "rfdetr-medium",
          "name": "RF-DETR Medium",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "wildlife-na",
          "name": "UWyo · Wildlife",
          "title": "Fauna norteamericana",
          "topics": [
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-smoke",
          "name": "YOLO0s · Wildfire Smoke",
          "title": "Humo forestal",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-smoke-nano",
          "name": "YOLO0n · FireSmockDetect",
          "title": "Humo forestal",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "thermal-fire",
          "name": "YOLO0 · Thermal Fire",
          "title": "Fuego térmico",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "bird-photo",
          "name": "ConvNeXt · European Birds",
          "title": "Aves europeas",
          "topics": [
            "fauna"
          ],
          "video": false,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "yolo0m-bambi",
          "name": "BAMBI · térmico",
          "title": "Fauna en térmica",
          "topics": [
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        }
      ],
      "card": {
        "id": "yolo0n-coco",
        "name": "YOLO0n · RGB",
        "title": "Fauna y entorno",
        "good": "Personas, animales y vehículos en el vídeo en color. El primero que conviene probar.",
        "bad": "No dice qué especie es. Con cámara térmica no sirve.",
        "video": true,
        "classes": [
          "persona",
          "vehículo",
          "animal"
        ],
        "more": 0,
        "license": "AGPL-0",
        "publisher": "Hugging Face",
        "file": null,
        "size": 0,
        "state": "missing",
        "inUse": false,
        "watching": false,
        "example": "model/yolo0n-coco",
        "result": {
          "error": "No se pudo usar el modelo. Compruébalo en Modelos."
        },
        "speed": null,
        "weights": [
          {
            "key": "n",
            "name": "YOLO0n",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "s-fp0",
            "name": "YOLO0s FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "m-fp0",
            "name": "YOLO0m FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "l-fp0",
            "name": "YOLO0l FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "x-fp0",
            "name": "YOLO0x FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "n-fp0",
            "name": "YOLO0n FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "s",
            "name": "YOLO0s",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "m",
            "name": "YOLO0m",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "l",
            "name": "YOLO0l",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "x",
            "name": "YOLO0x",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          }
        ]
      },
      "work": null,
      "blocked": null,
      "warning": null
    },
    {
      "items": [
        {
          "id": "yolo0n-coco",
          "name": "YOLO0n · RGB",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": true,
          "damaged": false,
          "inUse": true,
          "size": 0
        },
        {
          "id": "forest-fire",
          "name": "Fire & Smoke",
          "title": "Fuego y humo",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-crowns",
          "name": "DeepForest",
          "title": "Copas y verdor",
          "topics": [
            "plants"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "tree-photo",
          "name": "DINOv0 · French Trees",
          "title": "Especies de árboles",
          "topics": [
            "plants"
          ],
          "video": false,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "megadetector-mit",
          "name": "MegaDetector V0 MIT",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "rfdetr-medium",
          "name": "RF-DETR Medium",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "wildlife-na",
          "name": "UWyo · Wildlife",
          "title": "Fauna norteamericana",
          "topics": [
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-smoke",
          "name": "YOLO0s · Wildfire Smoke",
          "title": "Humo forestal",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-smoke-nano",
          "name": "YOLO0n · FireSmockDetect",
          "title": "Humo forestal",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "thermal-fire",
          "name": "YOLO0 · Thermal Fire",
          "title": "Fuego térmico",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "bird-photo",
          "name": "ConvNeXt · European Birds",
          "title": "Aves europeas",
          "topics": [
            "fauna"
          ],
          "video": false,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "yolo0m-bambi",
          "name": "BAMBI · térmico",
          "title": "Fauna en térmica",
          "topics": [
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        }
      ],
      "card": {
        "id": "bird-photo",
        "name": "ConvNeXt · European Birds",
        "title": "Aves europeas",
        "good": "El ave de una foto de cerca, entre 0 especies europeas.",
        "bad": "No analiza vídeo y siempre propone algo. Centra el ave en la foto.",
        "video": false,
        "classes": [
          "Chova piquigualda",
          "Aguja colipinta",
          "Lechuza común",
          "Golondrina común",
          "Bigotudo",
          "Zampullín cuellinegro",
          "Pagaza piquirroja",
          "Reyezuelo listado"
        ],
        "more": 0,
        "license": "MIT",
        "publisher": "Hugging Face",
        "file": null,
        "size": 0,
        "state": "missing",
        "inUse": false,
        "watching": false,
        "example": "model/bird-photo",
        "result": null,
        "speed": null,
        "weights": [
          {
            "key": "int0",
            "name": "ConvNeXt INT0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "fp0",
            "name": "ConvNeXt FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          }
        ]
      },
      "work": null,
      "blocked": null,
      "warning": null
    },
    {
      "items": [
        {
          "id": "yolo0n-coco",
          "name": "YOLO0n · RGB",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": true,
          "damaged": false,
          "inUse": true,
          "size": 0
        },
        {
          "id": "forest-fire",
          "name": "Fire & Smoke",
          "title": "Fuego y humo",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-crowns",
          "name": "DeepForest",
          "title": "Copas y verdor",
          "topics": [
            "plants"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "tree-photo",
          "name": "DINOv0 · French Trees",
          "title": "Especies de árboles",
          "topics": [
            "plants"
          ],
          "video": false,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "megadetector-mit",
          "name": "MegaDetector V0 MIT",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "rfdetr-medium",
          "name": "RF-DETR Medium",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "wildlife-na",
          "name": "UWyo · Wildlife",
          "title": "Fauna norteamericana",
          "topics": [
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-smoke",
          "name": "YOLO0s · Wildfire Smoke",
          "title": "Humo forestal",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-smoke-nano",
          "name": "YOLO0n · FireSmockDetect",
          "title": "Humo forestal",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "thermal-fire",
          "name": "YOLO0 · Thermal Fire",
          "title": "Fuego térmico",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "bird-photo",
          "name": "ConvNeXt · European Birds",
          "title": "Aves europeas",
          "topics": [
            "fauna"
          ],
          "video": false,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "yolo0m-bambi",
          "name": "BAMBI · térmico",
          "title": "Fauna en térmica",
          "topics": [
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        }
      ],
      "card": {
        "id": "yolo0n-coco",
        "name": "YOLO0n · RGB",
        "title": "Fauna y entorno",
        "good": "Personas, animales y vehículos en el vídeo en color. El primero que conviene probar.",
        "bad": "No dice qué especie es. Con cámara térmica no sirve.",
        "video": true,
        "classes": [
          "persona",
          "vehículo",
          "animal"
        ],
        "more": 0,
        "license": "AGPL-0",
        "publisher": "Hugging Face",
        "file": null,
        "size": 0,
        "state": "ready",
        "inUse": true,
        "watching": false,
        "example": "model/yolo0n-coco",
        "result": null,
        "speed": null,
        "weights": [
          {
            "key": "n",
            "name": "YOLO0n",
            "size": 0,
            "installed": true,
            "active": true,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "s-fp0",
            "name": "YOLO0s FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "m-fp0",
            "name": "YOLO0m FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "l-fp0",
            "name": "YOLO0l FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "x-fp0",
            "name": "YOLO0x FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "n-fp0",
            "name": "YOLO0n FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "s",
            "name": "YOLO0s",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "m",
            "name": "YOLO0m",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "l",
            "name": "YOLO0l",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "x",
            "name": "YOLO0x",
            "size": 0,
            "installed": true,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          }
        ]
      },
      "work": null,
      "blocked": null,
      "warning": null
    },
    {
      "items": [
        {
          "id": "yolo0n-coco",
          "name": "YOLO0n · RGB",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": true,
          "damaged": false,
          "inUse": true,
          "size": 0
        },
        {
          "id": "forest-fire",
          "name": "Fire & Smoke",
          "title": "Fuego y humo",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-crowns",
          "name": "DeepForest",
          "title": "Copas y verdor",
          "topics": [
            "plants"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "tree-photo",
          "name": "DINOv0 · French Trees",
          "title": "Especies de árboles",
          "topics": [
            "plants"
          ],
          "video": false,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "megadetector-mit",
          "name": "MegaDetector V0 MIT",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "rfdetr-medium",
          "name": "RF-DETR Medium",
          "title": "Fauna y entorno",
          "topics": [
            "people",
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "wildlife-na",
          "name": "UWyo · Wildlife",
          "title": "Fauna norteamericana",
          "topics": [
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-smoke",
          "name": "YOLO0s · Wildfire Smoke",
          "title": "Humo forestal",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "forest-smoke-nano",
          "name": "YOLO0n · FireSmockDetect",
          "title": "Humo forestal",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "thermal-fire",
          "name": "YOLO0 · Thermal Fire",
          "title": "Fuego térmico",
          "topics": [
            "fire"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "bird-photo",
          "name": "ConvNeXt · European Birds",
          "title": "Aves europeas",
          "topics": [
            "fauna"
          ],
          "video": false,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        },
        {
          "id": "yolo0m-bambi",
          "name": "BAMBI · térmico",
          "title": "Fauna en térmica",
          "topics": [
            "fauna"
          ],
          "video": true,
          "installed": false,
          "damaged": false,
          "inUse": false,
          "size": 0
        }
      ],
      "card": {
        "id": "yolo0n-coco",
        "name": "YOLO0n · RGB",
        "title": "Fauna y entorno",
        "good": "Personas, animales y vehículos en el vídeo en color. El primero que conviene probar.",
        "bad": "No dice qué especie es. Con cámara térmica no sirve.",
        "video": true,
        "classes": [
          "persona",
          "vehículo",
          "animal"
        ],
        "more": 0,
        "license": "AGPL-0",
        "publisher": "Hugging Face",
        "file": null,
        "size": 0,
        "state": "ready",
        "inUse": true,
        "watching": true,
        "example": "model/yolo0n-coco",
        "result": null,
        "speed": null,
        "weights": [
          {
            "key": "n",
            "name": "YOLO0n",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "s-fp0",
            "name": "YOLO0s FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "m-fp0",
            "name": "YOLO0m FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "l-fp0",
            "name": "YOLO0l FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "x-fp0",
            "name": "YOLO0x FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "n-fp0",
            "name": "YOLO0n FP0",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "s",
            "name": "YOLO0s",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "m",
            "name": "YOLO0m",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "l",
            "name": "YOLO0l",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          },
          {
            "key": "x",
            "name": "YOLO0x",
            "size": 0,
            "installed": false,
            "active": false,
            "damaged": false,
            "update": false,
            "advice": null
          }
        ]
      },
      "work": null,
      "blocked": null,
      "warning": null
    }
  ],
  "motion": [
    {
      "roll": 0,
      "pitch": 0,
      "heading": 0,
      "height": 0,
      "speed": 0,
      "climb": 0,
      "distance": 0,
      "sticks": [
        0,
        0,
        0,
        0
      ],
      "gimbal": 0,
      "throttle": 0
    },
    {
      "roll": 0,
      "pitch": 0,
      "heading": 0,
      "height": 0,
      "speed": 0,
      "climb": 0,
      "distance": 0,
      "sticks": [
        0,
        0,
        0,
        0
      ],
      "gimbal": 0,
      "throttle": null
    },
    {
      "roll": null,
      "pitch": null,
      "heading": 0,
      "height": null,
      "speed": 0,
      "climb": 0,
      "distance": 0,
      "sticks": [
        0,
        0,
        0,
        0
      ],
      "gimbal": 0,
      "throttle": 0
    },
    {
      "roll": null,
      "pitch": null,
      "heading": null,
      "height": null,
      "speed": null,
      "climb": null,
      "distance": null,
      "sticks": [
        0,
        0,
        0,
        0
      ],
      "gimbal": 0,
      "throttle": null
    },
    {
      "roll": null,
      "pitch": null,
      "heading": null,
      "height": null,
      "speed": null,
      "climb": null,
      "distance": null,
      "sticks": [
        0,
        0,
        0,
        0
      ],
      "gimbal": null,
      "throttle": null
    }
  ],
  "pad": [
    {
      "source": "pad",
      "switch": "Con ELRS se vuela con el mando",
      "axes": [
        "throttle",
        "yaw",
        "pitch",
        "roll"
      ],
      "elrs": true,
      "pads": [],
      "profile": null,
      "linked": "Desconecta el dron para cambiarlo",
      "steam": null,
      "mute": false,
      "windows": false,
      "can_wizard": {
        "label": "Enseñarle mi mando",
        "can": false,
        "why": "Conecta un mando"
      },
      "check": null,
      "can_check": {
        "label": "Comprobar",
        "can": false,
        "why": "Sal del simulador o desconecta el dron para comprobarlo"
      },
      "wizard": null
    },
    {
      "source": "pad",
      "switch": "Pon el seguro antes de cambiar de control",
      "axes": [
        "throttle",
        "yaw",
        "pitch",
        "roll"
      ],
      "elrs": false,
      "pads": [],
      "profile": null,
      "linked": "Desconecta el dron para cambiarlo",
      "steam": null,
      "mute": false,
      "windows": false,
      "can_wizard": {
        "label": "Enseñarle mi mando",
        "can": false,
        "why": "Conecta un mando"
      },
      "check": null,
      "can_check": {
        "label": "Comprobar",
        "can": false,
        "why": "Sal del simulador o desconecta el dron para comprobarlo"
      },
      "wizard": null
    },
    {
      "source": "pad",
      "switch": "Pon el seguro y aterriza antes de cambiar de control",
      "axes": [
        "throttle",
        "yaw",
        "pitch",
        "roll"
      ],
      "elrs": false,
      "pads": [],
      "profile": null,
      "linked": null,
      "steam": null,
      "mute": false,
      "windows": false,
      "can_wizard": {
        "label": "Enseñarle mi mando",
        "can": false,
        "why": "Conecta un mando"
      },
      "check": null,
      "can_check": {
        "label": "Comprobar",
        "can": false,
        "why": "Sal del simulador o desconecta el dron para comprobarlo"
      },
      "wizard": null
    },
    {
      "source": "pad",
      "switch": "Sin datos del dron en tierra no se puede cambiar de control",
      "axes": [
        "throttle",
        "yaw",
        "pitch",
        "roll"
      ],
      "elrs": false,
      "pads": [],
      "profile": null,
      "linked": "Desconecta el dron para cambiarlo",
      "steam": null,
      "mute": false,
      "windows": false,
      "can_wizard": {
        "label": "Enseñarle mi mando",
        "can": false,
        "why": "Conecta un mando"
      },
      "check": null,
      "can_check": {
        "label": "Comprobar",
        "can": false,
        "why": "Sal del simulador o desconecta el dron para comprobarlo"
      },
      "wizard": null
    },
    {
      "source": "pad",
      "switch": "Suelta las palancas y las teclas un momento",
      "axes": [
        "throttle",
        "yaw",
        "pitch",
        "roll"
      ],
      "elrs": false,
      "pads": [],
      "profile": null,
      "linked": null,
      "steam": null,
      "mute": false,
      "windows": false,
      "can_wizard": {
        "label": "Enseñarle mi mando",
        "can": false,
        "why": "Conecta un mando"
      },
      "check": null,
      "can_check": {
        "label": "Comprobar",
        "can": false,
        "why": "Sal del simulador o desconecta el dron para comprobarlo"
      },
      "wizard": null
    },
    {
      "source": "pad",
      "switch": "Suelta las palancas y las teclas un momento",
      "axes": [
        "throttle",
        "yaw",
        "pitch",
        "roll"
      ],
      "elrs": false,
      "pads": [],
      "profile": null,
      "linked": null,
      "steam": null,
      "mute": false,
      "windows": false,
      "can_wizard": {
        "label": "Enseñarle mi mando",
        "can": false,
        "why": "Conecta un mando"
      },
      "check": null,
      "can_check": {
        "label": "Comprobar",
        "can": false,
        "why": null
      },
      "wizard": null
    },
    {
      "source": "pad",
      "switch": "Suelta las palancas y las teclas un momento",
      "axes": [
        "throttle",
        "yaw",
        "pitch",
        "roll"
      ],
      "elrs": false,
      "pads": [],
      "profile": null,
      "linked": null,
      "steam": null,
      "mute": false,
      "windows": false,
      "can_wizard": {
        "label": "Enseñarle mi mando",
        "can": false,
        "why": "Conecta un mando"
      },
      "check": {
        "seen": [],
        "elrs": null,
        "total": 0,
        "neutral": false,
        "complete": false
      },
      "can_check": {
        "label": "Comprobar",
        "can": false,
        "why": null
      },
      "wizard": null
    }
  ],
  "pad_live": [
    {
      "pad": null
    },
    {
      "pad": {
        "sticks": [
          0,
          0,
          0,
          0
        ],
        "triggers": [
          0,
          0
        ],
        "held": []
      }
    }
  ],
  "picture": [
    {
      "live": false,
      "map": false,
      "title": "Esperando el vídeo",
      "detail": "El dron ya responde. La imagen tarda unos segundos.",
      "fill": false,
      "inset": null,
      "credit": ""
    },
    {
      "live": false,
      "map": false,
      "title": "Esperando el vídeo",
      "detail": "El dron ya responde. La imagen tarda unos segundos.",
      "fill": false,
      "inset": {
        "label": "HDMI"
      },
      "credit": ""
    },
    {
      "live": false,
      "map": false,
      "title": "No se pudo conectar",
      "detail": "El dron no da dirección de red · Comprueba que está encendido y con la app de DJI cerrada",
      "fill": false,
      "inset": null,
      "credit": ""
    },
    {
      "live": false,
      "map": false,
      "title": "Preparando la escena",
      "detail": "",
      "fill": true,
      "inset": null,
      "credit": ""
    },
    {
      "live": false,
      "map": false,
      "title": "Sin conexión",
      "detail": "Enciende el dron y pulsa Conectar",
      "fill": false,
      "inset": null,
      "credit": ""
    },
    {
      "live": false,
      "map": false,
      "title": "Sin imagen",
      "detail": "Abre la capturadora HDMI para ver la imagen de las gafas.",
      "fill": false,
      "inset": null,
      "credit": ""
    },
    {
      "live": false,
      "map": false,
      "title": "Sin vídeo",
      "detail": "Este equipo no puede abrir el vídeo de ejemplo.",
      "fill": false,
      "inset": null,
      "credit": ""
    },
    {
      "live": false,
      "map": true,
      "title": "Sin imagen",
      "detail": "Abre la capturadora HDMI para ver la imagen de las gafas.",
      "fill": false,
      "inset": null,
      "credit": ""
    },
    {
      "live": false,
      "map": true,
      "title": "Sin imagen",
      "detail": "MAVLink solo trae la telemetría.",
      "fill": false,
      "inset": null,
      "credit": ""
    },
    {
      "live": true,
      "map": false,
      "title": "",
      "detail": "",
      "fill": false,
      "inset": null,
      "credit": ""
    },
    {
      "live": true,
      "map": false,
      "title": "",
      "detail": "",
      "fill": true,
      "inset": null,
      "credit": ""
    },
    {
      "live": true,
      "map": false,
      "title": "",
      "detail": "",
      "fill": true,
      "inset": null,
      "credit": "Obra derivada de PNOA (consulta 0) y MDT0-cob0 0-0 CC-BY 0 scne.es"
    }
  ],
  "pilot": [
    {
      "rooms": null,
      "site": "woods",
      "chart": null,
      "source": "blocked",
      "observed": null,
      "task": "follow",
      "blocked": {
        "why": "Vuelve a la cámara del simulador para practicar.",
        "fix": "camera"
      },
      "plan": {
        "facts": [
          {
            "label": "Recorrido",
            "value": "0 m"
          },
          {
            "label": "Altura",
            "value": "0 m"
          },
          {
            "label": "Duración",
            "value": "0 s"
          }
        ],
        "extent": [
          [
            0,
            0
          ]
        ],
        "warning": null,
        "fix": null,
        "bearing": 0,
        "heading": 0,
        "start": [
          0,
          0
        ],
        "path": [
          [
            0,
            0
          ]
        ],
        "reference": [
          [
            0,
            0
          ]
        ],
        "ring": null,
        "outline": null,
        "mark": null,
        "arrows": [],
        "centre": null,
        "area": null,
        "orbit": null,
        "draw": null
      },
      "review": false
    },
    {
      "rooms": null,
      "site": "woods",
      "chart": null,
      "source": "simulator",
      "observed": null,
      "task": "follow",
      "blocked": null,
      "plan": {
        "facts": [
          {
            "label": "Recorrido",
            "value": "0 m"
          },
          {
            "label": "Altura",
            "value": "0 m"
          },
          {
            "label": "Duración",
            "value": "0 s"
          }
        ],
        "extent": [
          [
            0,
            0
          ]
        ],
        "warning": null,
        "fix": null,
        "bearing": 0,
        "heading": 0,
        "start": [
          0,
          0
        ],
        "path": [
          [
            0,
            0
          ]
        ],
        "reference": [
          [
            0,
            0
          ]
        ],
        "ring": null,
        "outline": null,
        "mark": null,
        "arrows": [],
        "centre": null,
        "area": null,
        "orbit": null,
        "draw": null
      },
      "review": false
    },
    {
      "rooms": null,
      "site": "woods",
      "chart": null,
      "source": "simulator",
      "observed": null,
      "task": "follow",
      "blocked": null,
      "plan": {
        "facts": [
          {
            "label": "Recorrido",
            "value": "0 m"
          },
          {
            "label": "Altura",
            "value": "0 m"
          },
          {
            "label": "Duración",
            "value": "0 s"
          }
        ],
        "extent": [
          [
            0,
            0
          ]
        ],
        "warning": null,
        "fix": null,
        "bearing": 0,
        "heading": 0,
        "start": [
          0,
          0
        ],
        "path": [
          [
            0,
            0
          ]
        ],
        "reference": [
          [
            0,
            0
          ]
        ],
        "ring": null,
        "outline": null,
        "mark": null,
        "arrows": [],
        "centre": null,
        "area": null,
        "orbit": null,
        "draw": null
      },
      "review": true
    },
    {
      "rooms": null,
      "site": "woods",
      "chart": null,
      "source": "simulator",
      "observed": null,
      "task": "orbit",
      "blocked": null,
      "plan": {
        "facts": [
          {
            "label": "Recorrido",
            "value": "0 m"
          },
          {
            "label": "Altura",
            "value": "0 m"
          },
          {
            "label": "Tarda unos",
            "value": "0 s"
          }
        ],
        "extent": [
          [
            0,
            0
          ]
        ],
        "warning": null,
        "fix": null,
        "bearing": 0,
        "heading": 0,
        "start": [
          0,
          0
        ],
        "path": [
          [
            0,
            0
          ]
        ],
        "reference": [],
        "ring": [
          [
            0,
            0
          ]
        ],
        "outline": null,
        "mark": null,
        "arrows": [
          [
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          [
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          [
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          [
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ]
        ],
        "centre": [
          0,
          0
        ],
        "area": null,
        "orbit": {
          "radius": 0,
          "radii": [
            0,
            0,
            0
          ],
          "clockwise": true
        },
        "draw": null
      },
      "review": true
    },
    {
      "rooms": null,
      "site": "woods",
      "chart": null,
      "source": "simulator",
      "observed": null,
      "task": "search",
      "blocked": null,
      "plan": {
        "facts": [
          {
            "label": "Superficie",
            "value": "0 m²"
          },
          {
            "label": "Pasadas",
            "value": "0"
          },
          {
            "label": "Tarda unos",
            "value": "0 s"
          },
          {
            "label": "Altura",
            "value": "0 m"
          }
        ],
        "extent": [
          [
            0,
            0
          ],
          [
            0,
            0
          ],
          [
            0,
            0
          ],
          [
            0,
            0
          ]
        ],
        "warning": null,
        "fix": null,
        "bearing": 0,
        "heading": 0,
        "start": [
          0,
          0
        ],
        "path": [
          [
            0,
            0
          ]
        ],
        "reference": [],
        "ring": null,
        "outline": [
          [
            0,
            0
          ],
          [
            0,
            0
          ],
          [
            0,
            0
          ],
          [
            0,
            0
          ],
          [
            0,
            0
          ]
        ],
        "mark": null,
        "arrows": [],
        "centre": null,
        "area": {
          "label": "0 × 0 m",
          "sizes": [
            {
              "value": "0x0",
              "label": "0 × 0"
            },
            {
              "value": "0x0",
              "label": "0 × 0"
            },
            {
              "value": "0x0",
              "label": "0 × 0"
            }
          ],
          "size": "0x0",
          "rect": {
            "width": 0,
            "depth": 0
          },
          "handles": [
            {
              "edge": "width",
              "at": [
                0,
                0
              ]
            },
            {
              "edge": "depth",
              "at": [
                0,
                0
              ]
            },
            {
              "edge": "corner",
              "at": [
                0,
                0
              ]
            }
          ]
        },
        "orbit": null,
        "draw": null
      },
      "review": true
    },
    {
      "rooms": null,
      "site": "woods",
      "chart": null,
      "source": "simulator",
      "observed": null,
      "task": "watch",
      "blocked": null,
      "plan": {
        "facts": [
          {
            "label": "Altura",
            "value": "0 m"
          },
          {
            "label": "El cruce empieza",
            "value": "a los 0 s"
          },
          {
            "label": "Duración",
            "value": "0 s"
          }
        ],
        "extent": [
          [
            0,
            0
          ]
        ],
        "warning": null,
        "fix": null,
        "bearing": 0,
        "heading": 0,
        "start": [
          0,
          0
        ],
        "path": [
          [
            0,
            0
          ]
        ],
        "reference": [
          [
            0,
            0
          ],
          [
            0,
            0
          ]
        ],
        "ring": [
          [
            0,
            0
          ]
        ],
        "outline": null,
        "mark": null,
        "arrows": [],
        "centre": null,
        "area": null,
        "orbit": null,
        "draw": null
      },
      "review": true
    },
    {
      "rooms": {
        "selected": "room",
        "loft": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ]
          ]
        ],
        "museum": [
          [
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "garage": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "room": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ]
      },
      "site": "woods",
      "chart": null,
      "source": "simulator",
      "observed": null,
      "task": "follow",
      "blocked": null,
      "plan": {
        "facts": [
          {
            "label": "Recorrido",
            "value": "0 m"
          },
          {
            "label": "Altura",
            "value": "0 m"
          },
          {
            "label": "Duración",
            "value": "0 s"
          }
        ],
        "extent": [
          [
            0,
            0
          ]
        ],
        "warning": null,
        "fix": null,
        "bearing": 0,
        "heading": 0,
        "start": [
          0,
          0
        ],
        "path": [
          [
            0,
            0
          ]
        ],
        "reference": [
          [
            0,
            0
          ]
        ],
        "ring": null,
        "outline": null,
        "mark": null,
        "arrows": [],
        "centre": null,
        "area": null,
        "orbit": null,
        "draw": null
      },
      "review": false
    },
    {
      "rooms": {
        "selected": null,
        "loft": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ]
          ]
        ],
        "museum": [
          [
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "garage": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "room": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ]
      },
      "site": "woods",
      "chart": null,
      "source": "blocked",
      "observed": null,
      "task": "follow",
      "blocked": {
        "why": "Estas maniobras se hacen con el perfil asistido.",
        "fix": "profile"
      },
      "plan": {
        "facts": [
          {
            "label": "Recorrido",
            "value": "0 m"
          },
          {
            "label": "Altura",
            "value": "0 m"
          },
          {
            "label": "Duración",
            "value": "0 s"
          }
        ],
        "extent": [
          [
            0,
            0
          ]
        ],
        "warning": null,
        "fix": null,
        "bearing": 0,
        "heading": 0,
        "start": [
          0,
          0
        ],
        "path": [
          [
            0,
            0
          ]
        ],
        "reference": [
          [
            0,
            0
          ]
        ],
        "ring": null,
        "outline": null,
        "mark": null,
        "arrows": [],
        "centre": null,
        "area": null,
        "orbit": null,
        "draw": null
      },
      "review": false
    },
    {
      "rooms": {
        "selected": null,
        "loft": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ]
          ]
        ],
        "museum": [
          [
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "garage": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "room": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ]
      },
      "site": "woods",
      "chart": null,
      "source": "offline",
      "observed": null,
      "task": "drill",
      "blocked": null,
      "plan": {
        "facts": [
          {
            "label": "Tiempo",
            "value": "0 s"
          },
          {
            "label": "Última vez",
            "value": "0/0"
          }
        ],
        "warning": null,
        "fix": null,
        "bearing": 0,
        "heading": 0,
        "start": [
          0,
          0
        ],
        "path": [
          [
            0,
            0
          ],
          [
            0,
            0
          ]
        ],
        "reference": [],
        "ring": [
          [
            0,
            0
          ]
        ],
        "extent": [
          [
            0,
            0
          ]
        ],
        "outline": null,
        "mark": [
          0,
          0
        ],
        "arrows": [],
        "centre": null,
        "area": null,
        "orbit": null,
        "draw": null
      },
      "review": false
    },
    {
      "rooms": {
        "selected": null,
        "loft": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ]
          ]
        ],
        "museum": [
          [
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "garage": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "room": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ]
      },
      "site": "woods",
      "chart": null,
      "source": "offline",
      "observed": null,
      "task": "follow",
      "blocked": null,
      "plan": {
        "facts": [
          {
            "label": "Recorrido",
            "value": "0 m"
          },
          {
            "label": "Altura",
            "value": "0 m"
          },
          {
            "label": "Duración",
            "value": "0 s"
          }
        ],
        "extent": [
          [
            0,
            0
          ]
        ],
        "warning": null,
        "fix": null,
        "bearing": 0,
        "heading": 0,
        "start": [
          0,
          0
        ],
        "path": [
          [
            0,
            0
          ]
        ],
        "reference": [
          [
            0,
            0
          ]
        ],
        "ring": null,
        "outline": null,
        "mark": null,
        "arrows": [],
        "centre": null,
        "area": null,
        "orbit": null,
        "draw": null
      },
      "review": false
    },
    {
      "rooms": {
        "selected": null,
        "loft": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ]
          ]
        ],
        "museum": [
          [
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "garage": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "room": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ]
      },
      "site": "woods",
      "chart": null,
      "source": "offline",
      "observed": null,
      "task": "orbit",
      "blocked": null,
      "plan": {
        "facts": [
          {
            "label": "Recorrido",
            "value": "0 m"
          },
          {
            "label": "Altura",
            "value": "0 m"
          },
          {
            "label": "Tarda unos",
            "value": "0 s"
          }
        ],
        "extent": [
          [
            0,
            0
          ]
        ],
        "warning": null,
        "fix": null,
        "bearing": 0,
        "heading": 0,
        "start": [
          0,
          0
        ],
        "path": [
          [
            0,
            0
          ]
        ],
        "reference": [],
        "ring": [
          [
            0,
            0
          ]
        ],
        "outline": null,
        "mark": null,
        "arrows": [
          [
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          [
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          [
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          [
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ]
        ],
        "centre": [
          0,
          0
        ],
        "area": null,
        "orbit": {
          "radius": 0,
          "radii": [
            0,
            0,
            0
          ],
          "clockwise": true
        },
        "draw": null
      },
      "review": false
    },
    {
      "rooms": {
        "selected": null,
        "loft": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ]
          ]
        ],
        "museum": [
          [
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "garage": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "room": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ]
      },
      "site": "woods",
      "chart": null,
      "source": "offline",
      "observed": null,
      "task": "search",
      "blocked": null,
      "plan": {
        "facts": [
          {
            "label": "Superficie",
            "value": "0 m²"
          },
          {
            "label": "Pasadas",
            "value": "0"
          },
          {
            "label": "Tarda unos",
            "value": "0 s"
          },
          {
            "label": "Altura",
            "value": "0 m"
          }
        ],
        "extent": [
          [
            0,
            0
          ],
          [
            0,
            0
          ],
          [
            0,
            0
          ],
          [
            0,
            0
          ]
        ],
        "warning": null,
        "fix": null,
        "bearing": 0,
        "heading": 0,
        "start": [
          0,
          0
        ],
        "path": [
          [
            0,
            0
          ]
        ],
        "reference": [],
        "ring": null,
        "outline": [
          [
            0,
            0
          ],
          [
            0,
            0
          ],
          [
            0,
            0
          ],
          [
            0,
            0
          ],
          [
            0,
            0
          ]
        ],
        "mark": null,
        "arrows": [],
        "centre": null,
        "area": {
          "label": "0 × 0 m",
          "sizes": [
            {
              "value": "0x0",
              "label": "0 × 0"
            },
            {
              "value": "0x0",
              "label": "0 × 0"
            },
            {
              "value": "0x0",
              "label": "0 × 0"
            }
          ],
          "size": "0x0",
          "rect": {
            "width": 0,
            "depth": 0
          },
          "handles": [
            {
              "edge": "width",
              "at": [
                0,
                0
              ]
            },
            {
              "edge": "depth",
              "at": [
                0,
                0
              ]
            },
            {
              "edge": "corner",
              "at": [
                0,
                0
              ]
            }
          ]
        },
        "orbit": null,
        "draw": {
          "grid": [
            [
              [
                0,
                0
              ],
              [
                0,
                0
              ]
            ]
          ],
          "vertices": [
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          "cursor": [
            0,
            0
          ],
          "at": [
            0,
            0
          ],
          "status": "Ahí ya está el vértice 0",
          "tone": "warn",
          "badEdges": [
            [
              [
                0,
                0
              ],
              [
                0,
                0
              ]
            ],
            [
              [
                0,
                0
              ],
              [
                0,
                0
              ]
            ]
          ],
          "badPoints": [
            0
          ],
          "strips": [],
          "valid": false
        }
      },
      "review": false
    },
    {
      "rooms": {
        "selected": null,
        "loft": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ]
          ]
        ],
        "museum": [
          [
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "garage": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "room": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ]
      },
      "site": "woods",
      "chart": null,
      "source": "offline",
      "observed": null,
      "task": "search",
      "blocked": null,
      "plan": {
        "facts": [
          {
            "label": "Superficie",
            "value": "0 m²"
          },
          {
            "label": "Pasadas",
            "value": "0"
          },
          {
            "label": "Tarda unos",
            "value": "0 s"
          },
          {
            "label": "Altura",
            "value": "0 m"
          }
        ],
        "extent": [
          [
            0,
            0
          ],
          [
            0,
            0
          ],
          [
            0,
            0
          ],
          [
            0,
            0
          ]
        ],
        "warning": null,
        "fix": null,
        "bearing": 0,
        "heading": 0,
        "start": [
          0,
          0
        ],
        "path": [
          [
            0,
            0
          ]
        ],
        "reference": [],
        "ring": null,
        "outline": [
          [
            0,
            0
          ],
          [
            0,
            0
          ],
          [
            0,
            0
          ],
          [
            0,
            0
          ],
          [
            0,
            0
          ]
        ],
        "mark": null,
        "arrows": [],
        "centre": null,
        "area": {
          "label": "0 × 0 m",
          "sizes": [
            {
              "value": "0x0",
              "label": "0 × 0"
            },
            {
              "value": "0x0",
              "label": "0 × 0"
            },
            {
              "value": "0x0",
              "label": "0 × 0"
            }
          ],
          "size": "0x0",
          "rect": {
            "width": 0,
            "depth": 0
          },
          "handles": [
            {
              "edge": "width",
              "at": [
                0,
                0
              ]
            },
            {
              "edge": "depth",
              "at": [
                0,
                0
              ]
            },
            {
              "edge": "corner",
              "at": [
                0,
                0
              ]
            }
          ]
        },
        "orbit": null,
        "draw": {
          "grid": [
            [
              [
                0,
                0
              ],
              [
                0,
                0
              ]
            ]
          ],
          "vertices": [
            [
              0,
              0
            ],
            [
              0,
              0
            ],
            [
              0,
              0
            ]
          ],
          "cursor": [
            0,
            0
          ],
          "at": [
            0,
            0
          ],
          "status": "0 m², pasadas: 0",
          "tone": "ok",
          "badEdges": [],
          "badPoints": [],
          "strips": [
            [
              [
                0,
                0
              ],
              [
                0,
                0
              ]
            ],
            [
              [
                0,
                0
              ],
              [
                0,
                0
              ]
            ]
          ],
          "valid": true
        }
      },
      "review": false
    },
    {
      "rooms": {
        "selected": null,
        "loft": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ]
          ]
        ],
        "museum": [
          [
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "garage": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "room": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ]
      },
      "site": "woods",
      "chart": null,
      "source": "offline",
      "observed": null,
      "task": "watch",
      "blocked": null,
      "plan": {
        "facts": [
          {
            "label": "Altura",
            "value": "0 m"
          },
          {
            "label": "El cruce empieza",
            "value": "a los 0 s"
          },
          {
            "label": "Duración",
            "value": "0 s"
          }
        ],
        "extent": [
          [
            0,
            0
          ]
        ],
        "warning": null,
        "fix": null,
        "bearing": 0,
        "heading": 0,
        "start": [
          0,
          0
        ],
        "path": [
          [
            0,
            0
          ]
        ],
        "reference": [
          [
            0,
            0
          ],
          [
            0,
            0
          ]
        ],
        "ring": [
          [
            0,
            0
          ]
        ],
        "outline": null,
        "mark": null,
        "arrows": [],
        "centre": null,
        "area": null,
        "orbit": null,
        "draw": null
      },
      "review": false
    },
    {
      "rooms": {
        "selected": null,
        "loft": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ]
          ]
        ],
        "museum": [
          [
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "garage": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ],
        "room": [
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ],
          [
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ],
            [
              0,
              0,
              0
            ]
          ]
        ]
      },
      "site": "woods",
      "chart": null,
      "source": "simulator",
      "observed": null,
      "task": "follow",
      "blocked": null,
      "plan": {
        "facts": [
          {
            "label": "Recorrido",
            "value": "0 m"
          },
          {
            "label": "Altura",
            "value": "0 m"
          },
          {
            "label": "Duración",
            "value": "0 s"
          }
        ],
        "extent": [
          [
            0,
            0
          ]
        ],
        "warning": null,
        "fix": null,
        "bearing": 0,
        "heading": 0,
        "start": [
          0,
          0
        ],
        "path": [
          [
            0,
            0
          ]
        ],
        "reference": [
          [
            0,
            0
          ]
        ],
        "ring": null,
        "outline": null,
        "mark": null,
        "arrows": [],
        "centre": null,
        "area": null,
        "orbit": null,
        "draw": null
      },
      "review": false
    },
    {
      "source": "connected",
      "observed": {
        "picture": false,
        "rows": [
          {
            "label": "Vídeo",
            "text": "Sin vídeo",
            "tone": "warn"
          },
          {
            "label": "GPS",
            "text": "Con posición",
            "tone": "ok"
          },
          {
            "label": "Visión",
            "text": "Falta un modelo",
            "tone": "warn"
          }
        ],
        "seen": null,
        "needsModel": true
      },
      "task": "follow",
      "blocked": null,
      "plan": null,
      "review": false
    },
    {
      "source": "connected",
      "observed": {
        "picture": false,
        "rows": [
          {
            "label": "Vídeo",
            "text": "Sin vídeo",
            "tone": "warn"
          },
          {
            "label": "GPS",
            "text": "Sin posición",
            "tone": "warn"
          },
          {
            "label": "Visión",
            "text": "Falta un modelo",
            "tone": "warn"
          }
        ],
        "seen": null,
        "needsModel": true
      },
      "task": "follow",
      "blocked": null,
      "plan": null,
      "review": false
    }
  ],
  "plan": [
    {
      "rev": 0,
      "id": "plan",
      "name": "Misión 0",
      "count": 0,
      "distance": 0,
      "seconds": 0,
      "highest": 0,
      "speed": 0,
      "alt": 0,
      "margin": 0,
      "spacing": 0,
      "heading": 0,
      "selected": null,
      "dirty": false,
      "saved": false,
      "ask": null,
      "plans": [],
      "terrain": "empty",
      "terrainRev": 0,
      "surveyRev": 0,
      "low": 0,
      "worst": null,
      "fromHome": false,
      "upload": "other",
      "review": null
    },
    {
      "rev": 0,
      "id": "plan",
      "name": "Misión 0",
      "count": 0,
      "distance": 0,
      "seconds": 0,
      "highest": 0,
      "speed": 0,
      "alt": 0,
      "margin": 0,
      "spacing": 0,
      "heading": 0,
      "selected": null,
      "dirty": false,
      "saved": false,
      "ask": null,
      "plans": [],
      "terrain": "empty",
      "terrainRev": 0,
      "surveyRev": 0,
      "low": 0,
      "worst": null,
      "fromHome": true,
      "upload": "other",
      "review": null
    },
    {
      "rev": 0,
      "id": "plan",
      "name": "Misión 0",
      "count": 0,
      "distance": 0,
      "seconds": 0,
      "highest": 0,
      "speed": 0,
      "alt": 0,
      "margin": 0,
      "spacing": 0,
      "heading": 0,
      "selected": null,
      "dirty": false,
      "saved": true,
      "ask": null,
      "plans": [
        {
          "id": "plan",
          "name": "Misión 0",
          "count": 0
        }
      ],
      "terrain": "none",
      "terrainRev": 0,
      "surveyRev": 0,
      "low": 0,
      "worst": null,
      "fromHome": false,
      "upload": "other",
      "review": {
        "id": 0,
        "zones": {
          "state": "Sin comprobar",
          "tone": "idle",
          "names": [],
          "more": 0,
          "age": null
        },
        "photos": 0,
        "fence": {
          "out": 0,
          "far": 0,
          "high": 0,
          "lands": false
        }
      }
    },
    {
      "rev": 0,
      "id": "plan",
      "name": "Misión 0",
      "count": 0,
      "distance": 0,
      "seconds": 0,
      "highest": 0,
      "speed": 0,
      "alt": 0,
      "margin": 0,
      "spacing": 0,
      "heading": 0,
      "selected": null,
      "dirty": true,
      "saved": false,
      "ask": "clear",
      "plans": [],
      "terrain": "computing",
      "terrainRev": 0,
      "surveyRev": 0,
      "low": 0,
      "worst": null,
      "fromHome": false,
      "upload": "other",
      "review": null
    }
  ],
  "playhead": [
    null,
    {
      "at": 0,
      "playing": false,
      "speed": 0,
      "drone": [
        0,
        0
      ],
      "heading": 0,
      "reference": [
        0,
        0
      ],
      "visitor": [
        0,
        0
      ],
      "now": "A 0 m del punto"
    },
    {
      "at": 0,
      "playing": false,
      "speed": 0,
      "drone": [
        0,
        0
      ],
      "heading": 0,
      "reference": [
        0,
        0
      ],
      "visitor": null,
      "now": "A 0 m del piloto virtual"
    },
    {
      "at": 0,
      "playing": false,
      "speed": 0,
      "drone": [
        0,
        0
      ],
      "heading": 0,
      "reference": [
        0,
        0
      ],
      "visitor": null,
      "now": "A 0 m del punto"
    },
    {
      "at": 0,
      "playing": false,
      "speed": 0,
      "drone": [
        0,
        0
      ],
      "heading": 0,
      "reference": null,
      "visitor": null,
      "now": "0 de 0 pasadas"
    }
  ],
  "pose": [
    null,
    {
      "at": [
        0,
        0,
        0
      ],
      "f": [
        0,
        0,
        0
      ],
      "r": [
        0,
        0,
        0
      ],
      "u": [
        0,
        0,
        0
      ],
      "tan": 0,
      "drone": [
        0,
        0,
        0
      ],
      "observer": null,
      "walker": [
        0,
        0,
        0,
        0
      ],
      "workshop": false,
      "interior": "room",
      "site": "woods",
      "whoop": false,
      "wind": true,
      "air": [
        0,
        0,
        0
      ],
      "time": 0,
      "preflight": 0,
      "epoch": 0,
      "seq": 0,
      "gesture": null
    },
    {
      "at": [
        0,
        0,
        0
      ],
      "f": [
        0,
        0,
        0
      ],
      "r": [
        0,
        0,
        0
      ],
      "u": [
        0,
        0,
        0
      ],
      "tan": 0,
      "drone": [
        0,
        0,
        0
      ],
      "observer": null,
      "walker": null,
      "workshop": false,
      "interior": "room",
      "site": "woods",
      "whoop": false,
      "wind": true,
      "air": [
        0,
        0,
        0
      ],
      "time": 0,
      "preflight": 0,
      "epoch": 0,
      "seq": 0,
      "gesture": null
    },
    {
      "at": [
        0,
        0,
        0
      ],
      "f": [
        0,
        0,
        0
      ],
      "r": [
        0,
        0,
        0
      ],
      "u": [
        0,
        0,
        0
      ],
      "tan": 0,
      "drone": [
        0,
        0,
        0
      ],
      "observer": null,
      "walker": null,
      "workshop": false,
      "interior": "room",
      "site": "woods",
      "whoop": true,
      "wind": true,
      "air": [
        0,
        0,
        0
      ],
      "time": 0,
      "preflight": 0,
      "epoch": 0,
      "seq": 0,
      "gesture": null
    },
    {
      "at": [
        0,
        0,
        0
      ],
      "f": [
        0,
        0,
        0
      ],
      "r": [
        0,
        0,
        0
      ],
      "u": [
        0,
        0,
        0
      ],
      "tan": 0,
      "drone": [
        0,
        0,
        0
      ],
      "observer": null,
      "walker": null,
      "workshop": true,
      "interior": "room",
      "site": "woods",
      "whoop": false,
      "wind": false,
      "air": [
        0,
        0,
        0
      ],
      "time": 0,
      "preflight": 0,
      "epoch": 0,
      "seq": 0,
      "gesture": null
    }
  ],
  "practice": [
    null,
    {
      "paused": false,
      "clip": null,
      "scene": "El Encinar",
      "workshop": false,
      "observer": null,
      "challenge": null,
      "lesson": null,
      "drill": null,
      "crashed": false
    },
    {
      "paused": false,
      "clip": null,
      "scene": "El Encinar",
      "workshop": false,
      "observer": null,
      "challenge": null,
      "lesson": null,
      "drill": {
        "step": 0,
        "label": "Mantén posición",
        "detail": "WASD y flechas · Q/E cámara",
        "time": "0 s",
        "progress": 0,
        "done": false
      },
      "crashed": false
    },
    {
      "paused": false,
      "clip": null,
      "scene": "El Encinar",
      "workshop": false,
      "observer": null,
      "challenge": null,
      "lesson": {
        "state": "ended",
        "title": "Buscar",
        "status": "Control manual",
        "detail": "0 s, pasadas 0 de 0",
        "tone": "info",
        "start": null
      },
      "drill": null,
      "crashed": false
    },
    {
      "paused": false,
      "clip": null,
      "scene": "El Encinar",
      "workshop": false,
      "observer": null,
      "challenge": null,
      "lesson": {
        "state": "ended",
        "title": "Sígueme",
        "status": "Maniobra detenida",
        "detail": "0 s",
        "tone": "info",
        "start": null
      },
      "drill": null,
      "crashed": false
    },
    {
      "paused": false,
      "clip": null,
      "scene": "El Encinar",
      "workshop": false,
      "observer": null,
      "challenge": null,
      "lesson": {
        "state": "ended",
        "title": "Sígueme",
        "status": "Referencia perdida",
        "detail": "0 s",
        "tone": "warn",
        "start": null
      },
      "drill": null,
      "crashed": false
    },
    {
      "paused": false,
      "clip": null,
      "scene": "El Encinar",
      "workshop": false,
      "observer": null,
      "challenge": null,
      "lesson": {
        "state": "ended",
        "title": "Vigilar",
        "status": "Referencia perdida",
        "detail": "0 s",
        "tone": "warn",
        "start": null
      },
      "drill": null,
      "crashed": false
    },
    {
      "paused": false,
      "clip": null,
      "scene": "El Encinar",
      "workshop": false,
      "observer": null,
      "challenge": null,
      "lesson": {
        "state": "ended",
        "title": "Órbita",
        "status": "Control manual",
        "detail": "0 s, cuartos de vuelta 0 de 0",
        "tone": "info",
        "start": null
      },
      "drill": null,
      "crashed": false
    },
    {
      "paused": false,
      "clip": null,
      "scene": "El Encinar",
      "workshop": false,
      "observer": null,
      "challenge": null,
      "lesson": {
        "state": "ready",
        "title": "Buscar",
        "status": "Simulación local",
        "detail": "0 × 0 m",
        "tone": "info",
        "start": {
          "label": "Iniciar simulación",
          "can": true,
          "why": null
        }
      },
      "drill": null,
      "crashed": false
    },
    {
      "paused": false,
      "clip": null,
      "scene": "El Encinar",
      "workshop": false,
      "observer": null,
      "challenge": null,
      "lesson": {
        "state": "running",
        "title": "Sígueme",
        "status": "Simulación local",
        "detail": "0 s",
        "tone": "info",
        "start": null
      },
      "drill": null,
      "crashed": false
    },
    {
      "paused": false,
      "clip": null,
      "scene": "El Encinar",
      "workshop": false,
      "observer": null,
      "challenge": null,
      "lesson": {
        "state": "running",
        "title": "Vigilar",
        "status": "Simulación local",
        "detail": "0 s",
        "tone": "info",
        "start": null
      },
      "drill": null,
      "crashed": false
    },
    {
      "paused": false,
      "clip": null,
      "scene": "El Encinar",
      "workshop": false,
      "observer": null,
      "challenge": {
        "kind": "walk",
        "quarter": false,
        "wind": true,
        "practice": false,
        "canReview": false,
        "section": false,
        "phase": "follow",
        "progress": 0,
        "elapsed": 0,
        "framed": null,
        "distance": 0,
        "centered": true,
        "point": [
          0,
          0
        ],
        "spot": [
          0,
          0,
          0
        ],
        "figure": {
          "point": [
            0,
            0
          ],
          "height": 0,
          "steps": 0
        },
        "cue": "WASD y flechas · Q/E cámara",
        "review": null
      },
      "lesson": null,
      "drill": null,
      "crashed": false
    },
    {
      "paused": false,
      "clip": null,
      "scene": "Taller",
      "workshop": true,
      "observer": null,
      "challenge": null,
      "lesson": null,
      "drill": null,
      "crashed": false
    },
    {
      "paused": false,
      "clip": {
        "paused": false,
        "chapter": 0,
        "chapters": [
          "Bosque",
          "Fauna",
          "Incendio"
        ],
        "at": 0,
        "length": 0
      },
      "scene": "El Encinar",
      "workshop": false,
      "observer": null,
      "challenge": null,
      "lesson": null,
      "drill": null,
      "crashed": false
    },
    {
      "paused": true,
      "clip": null,
      "scene": "El Encinar",
      "workshop": false,
      "observer": null,
      "challenge": {
        "kind": "oak",
        "quarter": false,
        "wind": true,
        "practice": false,
        "canReview": false,
        "section": false,
        "phase": "home",
        "progress": 0,
        "elapsed": 0,
        "framed": null,
        "distance": 0,
        "centered": false,
        "point": null,
        "spot": null,
        "figure": null,
        "cue": "",
        "review": {
          "path": [
            [
              0,
              0,
              0
            ]
          ],
          "events": [
            [
              0,
              0,
              0,
              0,
              0
            ]
          ],
          "sections": [],
          "reference": [
            [
              0,
              0
            ]
          ],
          "ghost": [
            [
              0,
              0
            ]
          ],
          "result": {
            "complete": true,
            "title": "Reto completado",
            "framed": 0,
            "error": 0,
            "contacts": 0
          },
          "previous": {
            "complete": true,
            "title": "Reto completado",
            "framed": 0,
            "error": 0,
            "contacts": 0
          },
          "best": {
            "complete": true,
            "title": "Reto completado",
            "framed": 0,
            "error": 0,
            "contacts": 0
          }
        }
      },
      "lesson": null,
      "drill": null,
      "crashed": false
    }
  ],
  "review": [
    {
      "state": "failed",
      "message": "El CSV está vacío o no tiene el formato esperado"
    },
    {
      "state": "loading"
    },
    {
      "state": "ready",
      "data": "flight/0/data.json",
      "report": false,
      "exporting": false,
      "saving": false,
      "saved": "cometa-review.json"
    },
    {
      "state": "ready",
      "data": "flight/0/data.json",
      "report": false,
      "exporting": false,
      "saving": false,
      "saved": null
    }
  ],
  "rotors": [
    null,
    {
      "load": 0,
      "air": 0,
      "impact": 0,
      "material": 0,
      "contacts": 0,
      "epoch": 0,
      "distance": 0,
      "closing": 0,
      "pan": 0,
      "shafts": [
        0,
        0,
        0,
        0
      ],
      "whoop": true,
      "inside": false,
      "interior": "room",
      "acoustics": null,
      "volume": 0
    },
    {
      "load": 0,
      "air": 0,
      "impact": 0,
      "material": 0,
      "contacts": 0,
      "epoch": 0,
      "distance": 0,
      "closing": 0,
      "pan": 0,
      "shafts": null,
      "whoop": false,
      "inside": false,
      "interior": "room",
      "acoustics": null,
      "volume": 0
    },
    {
      "load": 0,
      "air": 0,
      "impact": 0,
      "material": 0,
      "contacts": 0,
      "epoch": 0,
      "distance": 0,
      "closing": 0,
      "pan": 0,
      "shafts": null,
      "whoop": false,
      "inside": true,
      "interior": "room",
      "acoustics": null,
      "volume": 0
    }
  ],
  "safety": [
    {
      "no_gps": false,
      "batteries": [],
      "battery_locked": false,
      "demo": false
    },
    {
      "no_gps": false,
      "batteries": [],
      "battery_locked": false,
      "demo": true
    },
    {
      "no_gps": false,
      "batteries": [],
      "battery_locked": true,
      "demo": false
    },
    {
      "no_gps": false,
      "batteries": [
        {
          "id": "scene",
          "name": "Neo 0",
          "cells": 0,
          "mah": 0,
          "cycles": 0,
          "chemistry": "unknown",
          "charge": "unknown",
          "reminder": false,
          "min_cell": null,
          "health": "Bien",
          "resistance": null,
          "runs": [],
          "measurements": [],
          "tone": "ok",
          "active": false
        }
      ],
      "battery_locked": false,
      "demo": true
    }
  ],
  "scene": [
    null,
    {
      "version": "0",
      "site": "woods",
      "quality": 0,
      "readback": false,
      "fast": false,
      "rest": 0
    }
  ],
  "settings": [
    {
      "values": {
        "gain": 0,
        "expo": 0,
        "deadzone": 0,
        "mode": 0,
        "invert_throttle": false,
        "invert_yaw": false,
        "invert_pitch": false,
        "invert_roll": false,
        "batt_land_soc": 0,
        "geofence_alt_m": 0,
        "geofence_dist_m": 0,
        "geofence_land": false,
        "gps_takeoff_min": 0,
        "gps_stable_s": 0,
        "alert_sound": true,
        "sound_volume": 0,
        "hud": true,
        "video_fill": false,
        "performance": "balanced",
        "fast_render": false,
        "capture_link": false,
        "reduced_motion": false,
        "ui_zoom": 0,
        "check_updates": false,
        "detect_conf": 0,
        "detect_mode": "Surveillance",
        "detect_sound": true,
        "detect_vibration": true,
        "enaire_show": true,
        "enaire_aero": true,
        "enaire_urbano": true,
        "enaire_infra": true,
        "weather_enabled": false,
        "weather_block_takeoff": false,
        "traffic_enabled": false
      },
      "limits": {
        "gain": [
          0,
          0,
          0
        ],
        "expo": [
          0,
          0,
          0
        ],
        "deadzone": [
          0,
          0,
          0
        ],
        "batt_land_soc": [
          0,
          0,
          0
        ],
        "geofence_alt_m": [
          0,
          0,
          0
        ],
        "geofence_dist_m": [
          0,
          0,
          0
        ],
        "gps_takeoff_min": [
          0,
          0,
          0
        ],
        "gps_stable_s": [
          0,
          0,
          0
        ],
        "detect_conf": [
          0,
          0,
          0
        ],
        "sound_volume": [
          0,
          0,
          0
        ],
        "ui_zoom": [
          0,
          0,
          0
        ]
      }
    }
  ],
  "sim_setup": [
    {
      "running": false,
      "start": {
        "label": "Volar en el simulador",
        "can": false,
        "why": "Desconecta el dron para abrir el simulador"
      },
      "craft": "neo",
      "crafts": [
        {
          "id": "neo",
          "name": "Neo, estable"
        },
        {
          "id": "gas",
          "name": "Meteor0, gas manual"
        },
        {
          "id": "angle",
          "name": "Meteor0, Angle"
        },
        {
          "id": "acro",
          "name": "Meteor0, Acro"
        }
      ],
      "detail": "Vuelo estabilizado por GPS con la cámara nivelada",
      "workshop": false,
      "interior": "room",
      "site": "woods",
      "woodsCredit": "Obra derivada de PNOA (consulta 0) y MDT0-cob0 0-0 CC-BY 0 scne.es",
      "sound": true,
      "wind": true,
      "attempt": false,
      "meteor": null,
      "camera": null,
      "quality": 0,
      "video": null,
      "external": false,
      "guide": null
    },
    {
      "running": false,
      "start": {
        "label": "Volar en el simulador",
        "can": true,
        "why": null
      },
      "craft": "neo",
      "crafts": [
        {
          "id": "neo",
          "name": "Neo, estable"
        },
        {
          "id": "gas",
          "name": "Meteor0, gas manual"
        },
        {
          "id": "angle",
          "name": "Meteor0, Angle"
        },
        {
          "id": "acro",
          "name": "Meteor0, Acro"
        }
      ],
      "detail": "Vuelo estabilizado por GPS con la cámara nivelada",
      "workshop": false,
      "interior": "room",
      "site": "woods",
      "woodsCredit": "Obra derivada de PNOA (consulta 0) y MDT0-cob0 0-0 CC-BY 0 scne.es",
      "sound": true,
      "wind": true,
      "attempt": false,
      "meteor": null,
      "camera": null,
      "quality": 0,
      "video": null,
      "external": false,
      "guide": null
    },
    {
      "running": true,
      "start": {
        "label": "Volar en el simulador",
        "can": true,
        "why": null
      },
      "craft": "angle",
      "crafts": [
        {
          "id": "neo",
          "name": "Neo, estable"
        },
        {
          "id": "gas",
          "name": "Meteor0, gas manual"
        },
        {
          "id": "angle",
          "name": "Meteor0, Angle"
        },
        {
          "id": "acro",
          "name": "Meteor0, Acro"
        }
      ],
      "detail": "Gas asistido, con la inclinación limitada a 0°",
      "workshop": false,
      "interior": "room",
      "site": "woods",
      "woodsCredit": "Obra derivada de PNOA (consulta 0) y MDT0-cob0 0-0 CC-BY 0 scne.es",
      "sound": true,
      "wind": true,
      "attempt": false,
      "meteor": null,
      "camera": {
        "tilt": 0,
        "fov": 0
      },
      "quality": 0,
      "video": null,
      "external": false,
      "guide": null
    },
    {
      "running": true,
      "start": {
        "label": "Volar en el simulador",
        "can": true,
        "why": null
      },
      "craft": "neo",
      "crafts": [
        {
          "id": "neo",
          "name": "Neo, estable"
        },
        {
          "id": "gas",
          "name": "Meteor0, gas manual"
        },
        {
          "id": "angle",
          "name": "Meteor0, Angle"
        },
        {
          "id": "acro",
          "name": "Meteor0, Acro"
        }
      ],
      "detail": "Vuelo estabilizado por GPS con la cámara nivelada",
      "workshop": false,
      "interior": "room",
      "site": "woods",
      "woodsCredit": "Obra derivada de PNOA (consulta 0) y MDT0-cob0 0-0 CC-BY 0 scne.es",
      "sound": true,
      "wind": true,
      "attempt": false,
      "meteor": null,
      "camera": null,
      "quality": 0,
      "video": null,
      "external": false,
      "guide": null
    },
    {
      "running": true,
      "start": {
        "label": "Volar en el simulador",
        "can": true,
        "why": null
      },
      "craft": "neo",
      "crafts": [
        {
          "id": "neo",
          "name": "Neo, estable"
        },
        {
          "id": "gas",
          "name": "Meteor0, gas manual"
        },
        {
          "id": "angle",
          "name": "Meteor0, Angle"
        },
        {
          "id": "acro",
          "name": "Meteor0, Acro"
        }
      ],
      "detail": "Vuelo estabilizado por GPS con la cámara nivelada",
      "workshop": false,
      "interior": "room",
      "site": "woods",
      "woodsCredit": "Obra derivada de PNOA (consulta 0) y MDT0-cob0 0-0 CC-BY 0 scne.es",
      "sound": true,
      "wind": true,
      "attempt": false,
      "meteor": null,
      "camera": null,
      "quality": 0,
      "video": null,
      "external": true,
      "guide": true
    },
    {
      "running": true,
      "start": {
        "label": "Volar en el simulador",
        "can": true,
        "why": null
      },
      "craft": "neo",
      "crafts": [
        {
          "id": "neo",
          "name": "Neo, estable"
        },
        {
          "id": "gas",
          "name": "Meteor0, gas manual"
        },
        {
          "id": "angle",
          "name": "Meteor0, Angle"
        },
        {
          "id": "acro",
          "name": "Meteor0, Acro"
        }
      ],
      "detail": "Vuelo estabilizado por GPS con la cámara nivelada",
      "workshop": false,
      "interior": "room",
      "site": "woods",
      "woodsCredit": "Obra derivada de PNOA (consulta 0) y MDT0-cob0 0-0 CC-BY 0 scne.es",
      "sound": true,
      "wind": true,
      "attempt": true,
      "meteor": null,
      "camera": null,
      "quality": 0,
      "video": null,
      "external": false,
      "guide": null
    },
    {
      "running": true,
      "start": {
        "label": "Volar en el simulador",
        "can": true,
        "why": null
      },
      "craft": "neo",
      "crafts": [
        {
          "id": "neo",
          "name": "Neo, estable"
        },
        {
          "id": "gas",
          "name": "Meteor0, gas manual"
        },
        {
          "id": "angle",
          "name": "Meteor0, Angle"
        },
        {
          "id": "acro",
          "name": "Meteor0, Acro"
        }
      ],
      "detail": "Vuelo estabilizado por GPS con la cámara nivelada",
      "workshop": true,
      "interior": "room",
      "site": "woods",
      "woodsCredit": "Obra derivada de PNOA (consulta 0) y MDT0-cob0 0-0 CC-BY 0 scne.es",
      "sound": true,
      "wind": false,
      "attempt": false,
      "meteor": null,
      "camera": null,
      "quality": 0,
      "video": null,
      "external": false,
      "guide": null
    }
  ],
  "spots": [
    {
      "marks": [],
      "trail": []
    },
    {
      "marks": [
        {
          "kind": "drone",
          "turn": 0,
          "label": "",
          "stale": false,
          "at": [
            0,
            0
          ]
        }
      ],
      "trail": []
    },
    {
      "marks": [
        {
          "kind": "home",
          "turn": null,
          "label": "",
          "stale": false,
          "at": [
            0,
            0
          ]
        },
        {
          "kind": "drone",
          "turn": 0,
          "label": "",
          "stale": false,
          "at": [
            0,
            0
          ]
        }
      ],
      "trail": [
        [
          0,
          0
        ],
        [
          0,
          0
        ]
      ]
    },
    {
      "marks": [
        {
          "kind": "home",
          "turn": null,
          "label": "",
          "stale": false,
          "at": [
            0,
            0
          ]
        },
        {
          "kind": "drone",
          "turn": 0,
          "label": "",
          "stale": false,
          "at": [
            0,
            0
          ]
        }
      ],
      "trail": []
    },
    {
      "marks": [
        {
          "kind": "home",
          "turn": null,
          "label": "",
          "stale": false,
          "at": [
            0,
            0
          ]
        },
        {
          "kind": "pilot",
          "turn": null,
          "label": "0 m NE",
          "stale": false,
          "at": [
            0,
            0
          ]
        },
        {
          "kind": "drone",
          "turn": 0,
          "label": "",
          "stale": false,
          "at": [
            0,
            0
          ]
        }
      ],
      "trail": []
    },
    {
      "marks": [
        {
          "kind": "home",
          "turn": null,
          "label": "",
          "stale": false,
          "at": [
            0,
            0
          ]
        },
        {
          "kind": "pilot",
          "turn": null,
          "label": "0 m S",
          "stale": false,
          "at": [
            0,
            0
          ]
        },
        {
          "kind": "drone",
          "turn": 0,
          "label": "",
          "stale": false,
          "at": [
            0,
            0
          ]
        }
      ],
      "trail": []
    },
    {
      "marks": [
        {
          "kind": "home",
          "turn": null,
          "label": "",
          "stale": false,
          "at": [
            0,
            0
          ]
        }
      ],
      "trail": []
    },
    {
      "marks": [
        {
          "kind": "last",
          "turn": null,
          "label": "",
          "stale": true,
          "at": [
            0,
            0
          ],
          "when": 0
        }
      ],
      "trail": []
    },
    {
      "marks": [
        {
          "kind": "traffic",
          "turn": 0,
          "label": "DEMO, 0 m, 0 m · baro",
          "stale": false,
          "at": [
            0,
            0
          ]
        },
        {
          "kind": "home",
          "turn": null,
          "label": "",
          "stale": false,
          "at": [
            0,
            0
          ]
        },
        {
          "kind": "pilot",
          "turn": null,
          "label": "0 m NE",
          "stale": false,
          "at": [
            0,
            0
          ]
        },
        {
          "kind": "drone",
          "turn": 0,
          "label": "",
          "stale": false,
          "at": [
            0,
            0
          ]
        }
      ],
      "trail": []
    }
  ],
  "sticks": [
    null,
    {
      "pad": null
    },
    {
      "pad": {
        "left": [
          0,
          0
        ],
        "right": [
          0,
          0
        ],
        "axes": [
          {
            "name": "Alabeo",
            "plain": 0,
            "angle": 0
          },
          {
            "name": "Cabeceo",
            "plain": 0,
            "angle": 0
          },
          {
            "name": "Guiñada",
            "plain": 0,
            "angle": 0
          }
        ],
        "lb": false,
        "rb": false
      }
    }
  ],
  "stream": [
    {
      "step": "edit",
      "interrupted": false,
      "rehearsal": false,
      "error": null,
      "server": "rtmp://0:0/live",
      "keySet": false,
      "size": 0,
      "rate": 0,
      "rates": [
        0,
        0,
        0,
        0
      ],
      "elapsed": 0,
      "cuts": 0,
      "flying": false,
      "video": false,
      "link": null,
      "metrics": null
    },
    {
      "step": "edit",
      "interrupted": false,
      "rehearsal": false,
      "error": null,
      "server": "rtmp://0:0/live",
      "keySet": false,
      "size": 0,
      "rate": 0,
      "rates": [
        0,
        0,
        0,
        0
      ],
      "elapsed": 0,
      "cuts": 0,
      "flying": false,
      "video": true,
      "link": null,
      "metrics": null
    },
    {
      "step": "edit",
      "interrupted": false,
      "rehearsal": false,
      "error": null,
      "server": "rtmp://0:0/live",
      "keySet": false,
      "size": 0,
      "rate": 0,
      "rates": [
        0,
        0,
        0,
        0
      ],
      "elapsed": 0,
      "cuts": 0,
      "flying": true,
      "video": false,
      "link": null,
      "metrics": null
    },
    {
      "step": "edit",
      "interrupted": false,
      "rehearsal": true,
      "error": null,
      "server": "rtmp://0:0/live",
      "keySet": false,
      "size": 0,
      "rate": 0,
      "rates": [
        0,
        0,
        0,
        0
      ],
      "elapsed": 0,
      "cuts": 0,
      "flying": false,
      "video": true,
      "link": null,
      "metrics": null
    },
    {
      "step": "failed",
      "interrupted": false,
      "rehearsal": false,
      "error": "x",
      "server": "rtmp://0:0/live",
      "keySet": false,
      "size": 0,
      "rate": 0,
      "rates": [
        0,
        0,
        0,
        0
      ],
      "elapsed": 0,
      "cuts": 0,
      "flying": false,
      "video": false,
      "link": null,
      "metrics": null
    },
    {
      "step": "live",
      "interrupted": false,
      "rehearsal": false,
      "error": null,
      "server": "rtmp://0:0/live",
      "keySet": false,
      "size": 0,
      "rate": 0,
      "rates": [
        0,
        0,
        0,
        0
      ],
      "elapsed": 0,
      "cuts": 0,
      "flying": false,
      "video": false,
      "link": "connecting",
      "metrics": {
        "kbps": 0,
        "fps": 0,
        "retries": 0,
        "dropped": 0,
        "invalid": 0,
        "why": null
      }
    }
  ],
  "system": [
    {
      "language": "system",
      "version": "0",
      "update": {
        "stage": "idle",
        "version": null,
        "detail": null,
        "blocker": "Cierra el banco USB antes de actualizar.",
        "installs": false,
        "from_source": false,
        "guide": false
      },
      "motion_forced": false
    },
    {
      "language": "system",
      "version": "0",
      "update": {
        "stage": "idle",
        "version": null,
        "detail": null,
        "blocker": "Cierra el vídeo externo antes de actualizar.",
        "installs": false,
        "from_source": false,
        "guide": false
      },
      "motion_forced": false
    },
    {
      "language": "system",
      "version": "0",
      "update": {
        "stage": "idle",
        "version": null,
        "detail": null,
        "blocker": "Desconecta el dron para actualizar: el reinicio corta el enlace.",
        "installs": false,
        "from_source": false,
        "guide": false
      },
      "motion_forced": false
    },
    {
      "language": "system",
      "version": "0",
      "update": {
        "stage": "idle",
        "version": null,
        "detail": null,
        "blocker": "Detén la grabación antes de actualizar.",
        "installs": false,
        "from_source": false,
        "guide": false
      },
      "motion_forced": false
    },
    {
      "language": "system",
      "version": "0",
      "update": {
        "stage": "idle",
        "version": null,
        "detail": null,
        "blocker": "Guarda el plan antes de actualizar.",
        "installs": false,
        "from_source": false,
        "guide": false
      },
      "motion_forced": false
    },
    {
      "language": "system",
      "version": "0",
      "update": {
        "stage": "idle",
        "version": null,
        "detail": null,
        "blocker": "Salir del simulador",
        "installs": false,
        "from_source": false,
        "guide": false
      },
      "motion_forced": false
    },
    {
      "language": "system",
      "version": "0",
      "update": {
        "stage": "idle",
        "version": null,
        "detail": null,
        "blocker": null,
        "installs": false,
        "from_source": false,
        "guide": false
      },
      "motion_forced": false
    }
  ],
  "trace": [
    {
      "heights": [
        0,
        0
      ],
      "top": 0,
      "photos": [
        0
      ],
      "takes": [
        [
          0,
          0
        ]
      ]
    },
    {
      "heights": [],
      "top": 0,
      "photos": [],
      "takes": []
    }
  ],
  "traffic": [
    null,
    {
      "seen": [
        {
          "id": "de0",
          "at": [
            0,
            0
          ],
          "turn": 0,
          "name": "DEMO",
          "height": "+0 m",
          "distance": "0 m",
          "near": true
        }
      ],
      "total": 0
    }
  ],
  "video_setup": [
    {
      "parts": [
        {
          "id": "heading",
          "name": "Rumbo",
          "x": 0,
          "y": 0,
          "on": true
        },
        {
          "id": "horizon",
          "name": "Horizonte",
          "x": 0,
          "y": 0,
          "on": true
        },
        {
          "id": "speed",
          "name": "Velocidad",
          "x": 0,
          "y": 0,
          "on": true
        },
        {
          "id": "height",
          "name": "Altura",
          "x": 0,
          "y": 0,
          "on": true
        },
        {
          "id": "battery",
          "name": "Batería",
          "x": 0,
          "y": 0,
          "on": true
        },
        {
          "id": "summary",
          "name": "Resumen",
          "x": 0,
          "y": 0,
          "on": true
        },
        {
          "id": "link",
          "name": "Vídeo",
          "x": 0,
          "y": 0,
          "on": true
        },
        {
          "id": "map",
          "name": "Mapa",
          "x": 0,
          "y": 0,
          "on": true
        }
      ],
      "dual": false,
      "csv": false,
      "drops": null,
      "viewer": {
        "label": "Ver a pantalla completa",
        "can": false,
        "why": "Esperando señal de vídeo"
      }
    },
    {
      "parts": [
        {
          "id": "heading",
          "name": "Rumbo",
          "x": 0,
          "y": 0,
          "on": true
        },
        {
          "id": "horizon",
          "name": "Horizonte",
          "x": 0,
          "y": 0,
          "on": true
        },
        {
          "id": "speed",
          "name": "Velocidad",
          "x": 0,
          "y": 0,
          "on": true
        },
        {
          "id": "height",
          "name": "Altura",
          "x": 0,
          "y": 0,
          "on": true
        },
        {
          "id": "battery",
          "name": "Batería",
          "x": 0,
          "y": 0,
          "on": true
        },
        {
          "id": "summary",
          "name": "Resumen",
          "x": 0,
          "y": 0,
          "on": true
        },
        {
          "id": "link",
          "name": "Vídeo",
          "x": 0,
          "y": 0,
          "on": true
        },
        {
          "id": "map",
          "name": "Mapa",
          "x": 0,
          "y": 0,
          "on": true
        }
      ],
      "dual": false,
      "csv": false,
      "drops": null,
      "viewer": {
        "label": "Ver a pantalla completa",
        "can": true,
        "why": null
      }
    }
  ],
  "view": [
    {
      "page": "autopilot",
      "at": null,
      "legion_space": null,
      "lang": "es",
      "viewer": false,
      "hud": true,
      "fullscreen": false,
      "parts": [
        "heading",
        "horizon",
        "speed",
        "height",
        "battery",
        "summary",
        "link",
        "map"
      ],
      "still": false,
      "unseen": 0,
      "update": null,
      "version": "0",
      "os": "mac"
    },
    {
      "page": "connect",
      "at": null,
      "legion_space": null,
      "lang": "es",
      "viewer": false,
      "hud": true,
      "fullscreen": false,
      "parts": [
        "heading",
        "horizon",
        "speed",
        "height",
        "battery",
        "summary",
        "link",
        "map"
      ],
      "still": false,
      "unseen": 0,
      "update": null,
      "version": "0",
      "os": "mac"
    },
    {
      "page": "flights",
      "at": null,
      "legion_space": null,
      "lang": "es",
      "viewer": false,
      "hud": true,
      "fullscreen": false,
      "parts": [
        "heading",
        "horizon",
        "speed",
        "height",
        "battery",
        "summary",
        "link",
        "map"
      ],
      "still": false,
      "unseen": 0,
      "update": null,
      "version": "0",
      "os": "mac"
    },
    {
      "page": "settings",
      "at": "stream",
      "legion_space": null,
      "lang": "es",
      "viewer": false,
      "hud": true,
      "fullscreen": false,
      "parts": [
        "heading",
        "horizon",
        "speed",
        "height",
        "battery",
        "summary",
        "link",
        "map"
      ],
      "still": false,
      "unseen": 0,
      "update": null,
      "version": "0",
      "os": "mac"
    },
    {
      "page": null,
      "at": null,
      "legion_space": null,
      "lang": "es",
      "viewer": false,
      "hud": true,
      "fullscreen": false,
      "parts": [
        "heading",
        "horizon",
        "speed",
        "height",
        "battery",
        "summary",
        "link",
        "map"
      ],
      "still": false,
      "unseen": 0,
      "update": null,
      "version": "0",
      "os": "mac"
    }
  ],
  "vision": [
    {
      "tab": "live",
      "on": false,
      "state": "needs_model",
      "words": "Falta un modelo",
      "tone": "warn",
      "problem": "",
      "mode": "surveillance",
      "modes": [
        {
          "id": "surveillance",
          "label": "Vigilancia",
          "hint": "Para ver qué hay: personas, animales y vehículos."
        },
        {
          "id": "census",
          "label": "Censo",
          "hint": "Para contar árboles desde arriba, mirando las copas."
        },
        {
          "id": "fire",
          "label": "Incendio",
          "hint": "Para buscar humo y llamas en el monte."
        }
      ],
      "confidence": 0,
      "sound": true,
      "muted": false,
      "vibration": true,
      "models": [],
      "gpu": null,
      "others": false,
      "recommended": {
        "id": "yolo0n-coco",
        "name": "YOLO0n · RGB"
      },
      "rate": null,
      "late": 0,
      "seen": [],
      "hidden": [],
      "mark": {
        "label": "Marcar avistamiento",
        "can": false,
        "why": "El simulador no guarda avistamientos"
      },
      "examples": true
    },
    {
      "tab": "live",
      "on": false,
      "state": "needs_model",
      "words": "Falta un modelo",
      "tone": "warn",
      "problem": "",
      "mode": "surveillance",
      "modes": [
        {
          "id": "surveillance",
          "label": "Vigilancia",
          "hint": "Para ver qué hay: personas, animales y vehículos."
        },
        {
          "id": "census",
          "label": "Censo",
          "hint": "Para contar árboles desde arriba, mirando las copas."
        },
        {
          "id": "fire",
          "label": "Incendio",
          "hint": "Para buscar humo y llamas en el monte."
        }
      ],
      "confidence": 0,
      "sound": true,
      "muted": false,
      "vibration": true,
      "models": [],
      "gpu": null,
      "others": false,
      "recommended": {
        "id": "yolo0n-coco",
        "name": "YOLO0n · RGB"
      },
      "rate": null,
      "late": 0,
      "seen": [],
      "hidden": [],
      "mark": {
        "label": "Marcar avistamiento",
        "can": false,
        "why": "Requiere vídeo real"
      },
      "examples": false
    },
    {
      "tab": "live",
      "on": false,
      "state": "needs_model",
      "words": "Falta un modelo",
      "tone": "warn",
      "problem": "",
      "mode": "surveillance",
      "modes": [
        {
          "id": "surveillance",
          "label": "Vigilancia",
          "hint": "Para ver qué hay: personas, animales y vehículos."
        },
        {
          "id": "census",
          "label": "Censo",
          "hint": "Para contar árboles desde arriba, mirando las copas."
        },
        {
          "id": "fire",
          "label": "Incendio",
          "hint": "Para buscar humo y llamas en el monte."
        }
      ],
      "confidence": 0,
      "sound": true,
      "muted": false,
      "vibration": true,
      "models": [],
      "gpu": null,
      "others": false,
      "recommended": {
        "id": "yolo0n-coco",
        "name": "YOLO0n · RGB"
      },
      "rate": null,
      "late": 0,
      "seen": [],
      "hidden": [],
      "mark": {
        "label": "Marcar avistamiento",
        "can": false,
        "why": "Requiere vídeo real"
      },
      "examples": true
    },
    {
      "tab": "live",
      "on": false,
      "state": "needs_model",
      "words": "Falta un modelo",
      "tone": "warn",
      "problem": "",
      "mode": "surveillance",
      "modes": [
        {
          "id": "surveillance",
          "label": "Vigilancia",
          "hint": "Para ver qué hay: personas, animales y vehículos."
        },
        {
          "id": "census",
          "label": "Censo",
          "hint": "Para contar árboles desde arriba, mirando las copas."
        },
        {
          "id": "fire",
          "label": "Incendio",
          "hint": "Para buscar humo y llamas en el monte."
        }
      ],
      "confidence": 0,
      "sound": true,
      "muted": false,
      "vibration": true,
      "models": [],
      "gpu": {
        "state": "off",
        "size": 0,
        "work": null,
        "busy": false,
        "blocked": null,
        "restarts": false
      },
      "others": false,
      "recommended": {
        "id": "yolo0n-coco",
        "name": "YOLO0n · RGB"
      },
      "rate": null,
      "late": 0,
      "seen": [],
      "hidden": [],
      "mark": {
        "label": "Marcar avistamiento",
        "can": false,
        "why": "Requiere vídeo real"
      },
      "examples": true
    },
    {
      "tab": "live",
      "on": false,
      "state": "needs_model",
      "words": "Falta un modelo",
      "tone": "warn",
      "problem": "",
      "mode": "surveillance",
      "modes": [
        {
          "id": "surveillance",
          "label": "Vigilancia",
          "hint": "Para ver qué hay: personas, animales y vehículos."
        },
        {
          "id": "census",
          "label": "Censo",
          "hint": "Para contar árboles desde arriba, mirando las copas."
        },
        {
          "id": "fire",
          "label": "Incendio",
          "hint": "Para buscar humo y llamas en el monte."
        }
      ],
      "confidence": 0,
      "sound": true,
      "muted": false,
      "vibration": true,
      "models": [],
      "gpu": {
        "state": "off",
        "size": 0,
        "work": {
          "kind": "gpu",
          "id": "",
          "value": 0,
          "done": 0,
          "of": 0,
          "cancel": true
        },
        "busy": true,
        "blocked": null,
        "restarts": false
      },
      "others": false,
      "recommended": {
        "id": "yolo0n-coco",
        "name": "YOLO0n · RGB"
      },
      "rate": null,
      "late": 0,
      "seen": [],
      "hidden": [],
      "mark": {
        "label": "Marcar avistamiento",
        "can": false,
        "why": "Requiere vídeo real"
      },
      "examples": true
    },
    {
      "tab": "live",
      "on": false,
      "state": "off",
      "words": "Apagada",
      "tone": "idle",
      "problem": "",
      "mode": "surveillance",
      "modes": [
        {
          "id": "surveillance",
          "label": "Vigilancia",
          "hint": "Para ver qué hay: personas, animales y vehículos."
        },
        {
          "id": "census",
          "label": "Censo",
          "hint": "Para contar árboles desde arriba, mirando las copas."
        },
        {
          "id": "fire",
          "label": "Incendio",
          "hint": "Para buscar humo y llamas en el monte."
        }
      ],
      "confidence": 0,
      "sound": true,
      "muted": false,
      "vibration": true,
      "models": [
        {
          "id": "yolo0n-coco",
          "name": "YOLO0n · RGB",
          "on": true,
          "state": "off",
          "detail": ""
        }
      ],
      "gpu": null,
      "others": true,
      "recommended": {
        "id": "yolo0n-coco",
        "name": "YOLO0n · RGB"
      },
      "rate": null,
      "late": 0,
      "seen": [],
      "hidden": [],
      "mark": {
        "label": "Marcar avistamiento",
        "can": false,
        "why": "Requiere vídeo real"
      },
      "examples": true
    },
    {
      "tab": "live",
      "on": true,
      "state": "live",
      "words": "Analizando",
      "tone": "ok",
      "problem": "",
      "mode": "surveillance",
      "modes": [
        {
          "id": "surveillance",
          "label": "Vigilancia",
          "hint": "Para ver qué hay: personas, animales y vehículos."
        },
        {
          "id": "census",
          "label": "Censo",
          "hint": "Para contar árboles desde arriba, mirando las copas."
        },
        {
          "id": "fire",
          "label": "Incendio",
          "hint": "Para buscar humo y llamas en el monte."
        }
      ],
      "confidence": 0,
      "sound": true,
      "muted": false,
      "vibration": true,
      "models": [
        {
          "id": "yolo0n-coco",
          "name": "YOLO0n · RGB",
          "on": true,
          "state": "ready",
          "detail": "CPU"
        }
      ],
      "gpu": null,
      "others": true,
      "recommended": {
        "id": "yolo0n-coco",
        "name": "YOLO0n · RGB"
      },
      "rate": 0,
      "late": 0,
      "seen": [
        {
          "label": "persona",
          "count": 0,
          "conf": 0,
          "sure": true,
          "tone": "danger"
        }
      ],
      "hidden": [],
      "mark": {
        "label": "Marcar avistamiento",
        "can": false,
        "why": "Requiere vídeo real"
      },
      "examples": true
    }
  ]
}

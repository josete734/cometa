import type { Connect, Family } from '../connect/types'
import { t } from '../lib/t'
import { act, has, query } from './words'

const live = has('live')
const connecting = has('connecting')
export const failedLink = has('simerror') || has('simfailed')

const NOTE: Record<Family, string> = {
  neo: 'Enciéndelo y ponlo en el suelo. Cometa se conecta sola.',
  fpv: 'Conecta la radio por USB y enciende el dron.',
  mav: 'Escucha a cualquier dron con ArduPilot o PX4.',
  usb: 'Conecta la placa por USB, sin hélices. La calibración requiere confirmación.',
  sim: 'Elige un dron y vuela con el mando o el teclado.',
}

const PATH: Record<Family, [string, string, string][]> = {
  neo: [
    ['Bluetooth', 'Buscar el dron y pedirle la clave', 'DJI-NEO-4F2A encontrado'],
    ['Wi-Fi', 'Unirse a la red del dron', 'Uniéndose a DJI-NEO-4F2A'],
    ['Vídeo y mandos', '', ''],
  ],
  fpv: [
    ['Radio', 'Abrir el puerto USB', 'CP2102N a 921600 baudios'],
    ['Dron', 'Recibir su telemetría', 'Esperando a Betaflight'],
  ],
  mav: [
    ['Enlace', 'Abrir la dirección UDP', 'Escuchando en el puerto 14550'],
    ['Dron', 'Recibir su primer latido', 'Esperando un latido'],
  ],
  usb: [
    ['Puerto', 'Buscar la placa', 'STM32 en COM4'],
    ['Lectura', 'Leer versión, sensores y batería', 'Leyendo la configuración'],
  ],
  sim: [],
}

export function family(id: Family): Connect {
  const problem = has('problem')
  const page: Connect = {
    family: id,
    stage: connecting ? 'connecting' : live ? 'live' : problem ? 'error' : 'idle',
    note: live ? 'Conectado.' : NOTE[id],
    tone: live ? 'ok' : 'idle',
    go:
      live && id === 'usb'
        ? null
        : act(live ? 'Ir a la cabina' : connecting ? 'Conectando' : id === 'sim' ? 'Volar' : 'Conectar'),
    stop: live ? act('Desconectar') : connecting ? act('Cancelar') : null,
    steps: PATH[id].map(([label, todo, now], i) => ({
      label,
      detail: live ? '' : connecting && i < 2 ? now : todo,
      state: live || (connecting && i === 0) ? 'done' : connecting && i === 1 ? 'now' : 'todo',
    })),
    problem: problem
      ? {
          title: id === 'neo' ? 'No encontramos el dron' : 'No hay respuesta',
          detail:
            id === 'neo'
              ? 'Comprueba que está encendido, a menos de 5 m, y que la app de DJI está cerrada.'
              : 'Comprueba que el dron tiene batería y que el cable USB transmite datos.',
          tone: 'warn',
        }
      : null,
    offers:
      problem && id === 'neo'
        ? [
            { does: 'connect.repair', label: 'Emparejar de nuevo' },
            { does: 'connect.udp', label: 'Ya estoy en su red' },
          ]
        : [],
    neo: { ssid: 'DJI-NEO-4F2A', hasKey: true },
    fpv: {
      ports: [{ value: 'a', label: 'CP2102N, ELRS 2,4 GHz' }],
      port: 'a',
      searching: false,
      channel: '5',
      channels: ['5', '6', '7', '8'].map((n) => ({ value: n, label: `CH${n}` })),
      baud: '921600',
      bauds: [
        { value: '921600', label: '921k' },
        { value: '400000', label: '400k' },
        { value: '115200', label: '115k' },
      ],
      angle: live && id === 'fpv' ? false : null,
      soft: live && id === 'fpv' ? true : null,
      reach: live && id === 'fpv' ? [38.75, 50] : null,
      level: live && id === 'fpv' ? [0.3, -0.2] : null,
    },
    video: {
      devices: [{ value: 'x', label: 'USB3 Video (gafas HD)' }],
      device: 'x',
      open: false,
      can: true,
      note: 'Llega con retraso: para pilotar, usa las gafas.',
      tone: 'idle',
      manual: has('manual') ? '' : null,
    },
    mav: {
      endpoint: 'udpin:0.0.0.0:14550',
      presets: [
        { label: 'DroneBridge', value: 'udpout:192.168.2.1:14550' },
        { label: 'Simulador SITL', value: 'udpin:0.0.0.0:14550' },
      ],
      note: 'Cometa escucha en ese puerto.',
      tone: 'idle',
    },
    usb: {
      open: id === 'usb' && live,
      ports: has('noboard') ? [] : [{ value: 'usb', label: 'usbmodem01 · Betaflight STM32G47x' }],
      port: 'usb',
    },
    sim: {
      craft: 'neo',
      crafts: [
        { value: 'neo', label: 'Neo, estable', detail: 'Se queda quieto al soltar los mandos.' },
        {
          value: 'gas',
          label: 'Meteor75, gas manual',
          detail:
            'Gas progresivo hasta el tope, como en la Legion Go con XInput estándar. En vuelo real con otros mandos, bajar a fondo corta el gas de golpe.',
        },
        {
          value: 'angle',
          label: 'Meteor75, Angle',
          detail: 'Se nivela solo y ayuda a mantener la altura.',
        },
        { value: 'acro', label: 'Meteor75, Acro', detail: 'Sin nivelar: para practicar freestyle.' },
      ],
    },
  }
  if (id === 'sim') {
    if (has('simcut')) {
      page.go = act(
        t('Volar'),
        false,
        t(
          'Simulador bloqueado tras un corte en vuelo. Falta confirmar que el dron está en tierra y desarmado.',
        ),
      )
    } else if (has('simfailed')) {
      page.go = act(t('Volar'), false, t('Desconecta el dron y la capturadora antes de abrir el simulador'))
    }
    if (has('simfailed')) {
      page.offers = [{ does: 'connect.release', label: t('Cerrar la conexión fallida') }]
    } else if (has('simerror') && !has('simcut')) {
      page.offers = [{ does: 'connect.dismiss', label: t('Cerrar el aviso para practicar') }]
    }
  }
  return page
}

export const connect = family((query.get('family') as Family | null) ?? 'neo')

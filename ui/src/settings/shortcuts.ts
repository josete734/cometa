import { msg } from '../lib/t'

/**
 * Every key the core answers to, by the moment it works. A Rust test reads this
 * file and fails if `handle_keys` hears one that is not here.
 */
export interface Shortcut {
  keys: string[]
  does: string
  /** The button of the controller that does the same. */
  pad?: string
}

/** With which drone the buttons count: said wherever they are listed. */
export const PAD_NOTE = msg(
  'Los botones de despegar, aterrizar, cámara y sport son para el DJI Neo y el simulador. Con ELRS, LB y RB a la vez desarman.',
)

export const SHORTCUTS: { when: string; note?: string; rows: Shortcut[] }[] = [
  {
    when: msg('En vuelo'),
    note: PAD_NOTE,
    rows: [
      { keys: ['T'], does: msg('Despegar'), pad: 'Y' },
      { keys: ['L'], does: msg('Aterrizar'), pad: 'B' },
      { keys: ['F'], does: msg('Aterrizar ya (mantener 1 s)'), pad: 'Vista' },
      { keys: ['Home'], does: msg('Volver a casa') },
      { keys: ['W', 'S', 'A', 'D'], does: msg('Palanca izquierda, si vuelas con teclado') },
      { keys: ['↑', '↓', '←', '→'], does: msg('Palanca derecha, si vuelas con teclado') },
      { keys: ['Q', 'E'], does: msg('Bajar y subir la cámara'), pad: 'LB · RB' },
      { keys: ['Tab'], does: msg('Modo sport'), pad: 'Menú' },
      { keys: ['R'], does: msg('Grabar o parar'), pad: 'X' },
      { keys: ['P'], does: msg('Foto'), pad: 'A' },
      { keys: ['K'], does: msg('Pedir una imagen completa del vídeo') },
    ],
  },
  {
    when: msg('Lo que se ve'),
    rows: [
      { keys: ['H'], does: msg('Datos sobre el vídeo') },
      { keys: ['V'], does: msg('Cambiar el vídeo grande por el pequeño') },
      { keys: ['F8'], does: msg('Visor a pantalla completa') },
      { keys: ['F11'], does: msg('Pantalla completa') },
      { keys: ['F12'], does: msg('Hablar con el asistente (mantener)') },
    ],
  },
  {
    when: msg('En los menús'),
    rows: [
      { keys: ['M'], does: msg('Abrir o cerrar el menú') },
      { keys: ['Esc'], does: msg('Cerrar lo que está abierto'), pad: 'B' },
      { keys: ['F1'], does: msg('Conexión') },
      { keys: ['F2'], does: msg('Visión') },
      { keys: ['F3'], does: msg('Registro') },
      { keys: ['F4'], does: msg('Vuelos') },
      { keys: ['F5'], does: msg('Mando') },
      { keys: ['F6'], does: msg('Asistente') },
      { keys: ['F7'], does: msg('Ajustes') },
      { keys: ['F10'], does: msg('Autopilot') },
      { keys: ['Shift', 'M'], does: msg('Mapas') },
      { keys: ['Shift', 'E'], does: msg('Emisión') },
    ],
  },
  {
    when: msg('En el simulador'),
    rows: [
      { keys: ['F9'], does: msg('Entrar o salir del simulador') },
      { keys: ['Esc'], does: msg('Pausa (en el mando, la cruceta arriba)'), pad: '↑' },
      { keys: ['Enter'], does: msg('Volver al claro tras un choque, en vuelo libre'), pad: 'A' },
      { keys: ['C'], does: msg('Alternar entre el dron y la vista desde tierra en vuelo libre') },
      { keys: ['Space'], does: msg('Parar o seguir el vídeo de fondo') },
      { keys: ['1', '2', '3'], does: msg('Bosque, fauna o incendio en el vídeo de fondo') },
      { keys: ['Enter'], does: msg('Empezar la práctica preparada'), pad: 'A' },
      { keys: ['F4'], does: msg('Repasar la última maniobra') },
    ],
  },
]

/** How a key is printed on its cap, when that is not its name. */
export const PRINTED: Record<string, string> = {
  Shift: msg('Mayús'),
  Space: msg('Espacio'),
  Enter: msg('Intro'),
  // The laptops of Apple have no such key.
  Home: /Mac/.test(navigator.platform) ? 'fn ←' : msg('Inicio'),
}

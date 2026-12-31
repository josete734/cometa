import { expect, it } from 'vitest'
import { decodeCsv, decodeCsvFile } from '../src/bench/blackbox-csv'
import { LOG_ROWS, LOG_SESSIONS } from '../src/bench/flightlog'

const table = (...rows: string[]) => new TextEncoder().encode(rows.join('\r\n'))
const csv = (...rows: string[]) => decodeCsv(table(...rows))
const legacy = (...rows: string[]) => decodeCsv(table(...rows), 'legacy')
const controls = 'time,rcCommand[0],rcCommand[1],rcCommand[2],rcCommand[3],gyroADC[2]'
const quaternion = 'imuQuaternion[0],imuQuaternion[1],imuQuaternion[2]'

it('uses the recorded quaternion instead of Euler estimates regardless of command resolution', () => {
  const [log] = csv(
    '"firmwareVersion","2026.12.2"',
    '"blackbox_high_resolution",1',
    `time,${quaternion},heading[0],heading[1],heading[2]`,
    '0,16384,0,0,1,1,1',
    '10000,0,16384,0,1,1,1',
    '20000,0,0,-16384,1,1,1',
  )
  expect(log?.rows).toHaveLength(3)
  expect(log?.rows[0]?.bank).toBeCloseTo(60, 2)
  expect(log?.rows[1]?.tilt).toBeCloseTo(-60, 2)
  expect(log?.rows[2]?.heading).toBeCloseTo(60, 2)
  expect(log?.estimatedAttitude).toBeUndefined()
  expect(log?.needsScale).toBeUndefined()
})

it('accepts quaternion-only logs with reordered columns and flags a bad frame as a gap', () => {
  const [log] = csv(
    'imuQuaternion[2],time (ms),imuQuaternion[0],imuQuaternion[1]',
    '0,0,0,0',
    '0,10,32767,32767',
    '0,20,32767,0',
  )
  expect(log?.skipped).toBe(1)
  expect(log?.rows[0]).toEqual({ t: 0, bank: 0, tilt: 0, heading: 0 })
  expect(log?.rows[1]).toMatchObject({ t: 0.02, gap: true, bank: 180 })
})

it('never fills an invalid, incomplete or duplicated quaternion from simulated angles', () => {
  for (const [names, sample] of [
    [quaternion, '-32768,0,0'],
    [quaternion, '0,0,32768'],
    [quaternion, '0.5,0,0'],
    [quaternion, 'NaN,0,0'],
    [quaternion, '0,,0'],
    [quaternion, '30000,30000,0'],
    ['imuQuaternion[0],imuQuaternion[1]', '0,0'],
    ['imuQuaternion[0],imuQuaternion[1],imuQuaternion[1]', '0,0,0'],
    [`${quaternion},imuQuaternion[2]`, '0,0,0,0'],
  ] as const) {
    for (const angles of ['roll,pitch,heading', 'heading[0],heading[1],heading[2]']) {
      const [log] = csv(
        `time,${names},vbatLatest (V),${angles}`,
        `0,${sample},4,1,2,3`,
        `10000,${sample},4,1,2,3`,
      )
      expect(log).toEqual({
        rows: [
          { t: 0, volts: 4 },
          { t: 0.01, volts: 4 },
        ],
        skipped: 0,
        truncated: false,
      })
    }
  }
})

it('marks only sessions with usable Euler estimates when the quaternion is absent', () => {
  const logs = csv(
    'time,heading[1]',
    '0,0',
    '10000,0.2',
    'time,roll,vbatLatest (V)',
    '0,NaN,4',
    '10000,999,4',
    'time,roll,vbatLatest (V)',
    '0,0,4',
    '10000,0,4',
  )
  expect(logs.map((log) => log.estimatedAttitude)).toEqual([true, undefined, true])
})

it('reads raw vbatLatest as centivolts since Betaflight 4.0 and respects declared units', () => {
  for (const version of ['4.0.0', '4.1.7', '4.2.11']) {
    const [log] = csv(`H Firmware revision:Betaflight ${version}`, 'time,vbatLatest', '0,418', '10000,1590')
    expect(log?.rows).toEqual([
      { t: 0, volts: 4.18 },
      { t: 0.01, volts: 15.9 },
    ])
  }
  expect(csv('"firmwareVersion","3.5.7"', 'time,vbatLatest', '0,42', '10000,41')).toEqual([])
  expect(
    csv('"firmwareVersion","4.2.0"', 'time,vbatLatest (V)', '0,4.2', '10000,4.1')[0]?.rows[0]?.volts,
  ).toBe(4.2)
})

it('decodes 2026.12 raw commands at both resolutions, even with a conflicting manual selection', () => {
  for (const [resolution, first, last] of [
    ['0', '0,500,1000,-250,0,-12', '20000,-500,-1000,250,1000,12'],
    ['1', '0,5000,10000,-2500,0,-120', '20000,-5000,-10000,2500,10000,120'],
  ] as const) {
    const data = table(
      'H Firmware revision:Betaflight 2026.12.2',
      'H rc_command_scale:1000',
      `H blackbox_high_resolution:${resolution}`,
      controls,
      first,
      last,
    )
    const expected = [
      { t: 0, roll: 0.5, pitch: 1, yaw: 0.25, gas: 0, gz: -12 },
      { t: 0.02, roll: -0.5, pitch: -1, yaw: -0.25, gas: 1, gz: 12 },
    ]
    expect(decodeCsv(data)[0]?.rows).toEqual(expected)
    expect(decodeCsv(data, 'legacy')[0]?.rows).toEqual(expected)
  }
})

it('distinguishes raw blackbox_decode headers from the App which already converted the frames', () => {
  const raw = csv(
    'fieldname, fieldvalue',
    'Firmware revision,"Betaflight 2026.12.2"',
    'rc_command_scale,"1000"',
    'blackbox_high_resolution,"0"',
    controls,
    '0,400,-200,-100,350,10',
    '10000,0,0,0,0,0',
  )
  const viewer = csv(
    '"firmwareType",3',
    '"firmwareVersion","2026.12.2"',
    '"rc_command_scale",1000',
    '"blackbox_high_resolution",1',
    controls,
    '0,2000,-1000,-500,13500,100',
    '10000,0,0,0,10000,0',
  )
  expect(raw[0]?.rows[0]).toEqual({ t: 0, roll: 0.4, pitch: -0.2, yaw: 0.1, gas: 0.35, gz: 10 })
  expect(viewer).toEqual(raw)
})

it('retains explicit measurements and requests a scale without guessing from throttle magnitude', () => {
  const bytes = table(
    'time (us),rcCommand[3],gyroADC[0],gyroADC[1] (deg/s),vbatLatest (V),pitch (deg)',
    '0,1500,100,50,4,0',
    '20000,1600,-30,60,4,10',
  )
  expect(decodeCsvFile(bytes)).toEqual({
    needsScale: true,
    logs: [
      {
        needsScale: true,
        estimatedAttitude: true,
        skipped: 0,
        truncated: false,
        rows: [
          { t: 0, gy: 50, volts: 4, tilt: 0 },
          { t: 0.02, gy: 60, volts: 4, tilt: -10 },
        ],
      },
    ],
  })
  expect(decodeCsv(bytes, 'legacy')[0]?.rows[0]).toMatchObject({ gas: 0.5, gx: 100, gy: 50 })
  expect(decodeCsv(bytes, 'scaled10')[0]?.rows[0]).toMatchObject({ gas: 0.15, gx: 10, gy: 50 })
})

it('allows a choice when all measurements need it, but never for corrupt rows or unknown scales', () => {
  const only = table('time,rcCommand[0],rcCommand[3]', '0,250,1500', '10000,125,1200')
  expect(decodeCsvFile(only)).toEqual({ logs: [], needsScale: true })
  expect(decodeCsv(only, 'legacy')[0]?.rows[0]).toEqual({ t: 0, roll: 0.5, gas: 0.5 })
  expect(decodeCsv(only, 'scaled10')[0]?.rows[0]).toEqual({ t: 0, roll: 0.025, gas: 0.15 })
  expect(decodeCsvFile(table('time,rcCommand[3]', '0,=4', '10000,NaN', '20000,999999'))).toEqual({ logs: [] })
  const unsupported = table('H rc_command_scale:777', 'time,rcCommand[0]', '0,100', '10000,200')
  expect(decodeCsvFile(unsupported, 'scaled')).toEqual({ logs: [] })
})

it('fills only the missing part of the command units and never carries metadata into another file', () => {
  const partial = table(
    'H rc_command_scale:1000',
    'time,rcCommand[0],rcCommand[3]',
    '0,800,400',
    '10000,0,1000',
  )
  expect(decodeCsvFile(partial)).toEqual({ logs: [], needsScale: true })
  expect(decodeCsv(partial, 'legacy')[0]?.rows[0]).toEqual({ t: 0, roll: 0.8, gas: 0.4 })
  const mixed = table(
    'H Firmware revision:Betaflight 4.5.3',
    'H blackbox_high_resolution:0',
    'time,rcCommand[3]',
    '0,1500',
    '10000,1100',
    'H blackbox_high_resolution:1',
    'time,rcCommand[3]',
    '0,3000',
    '10000,9000',
  )
  expect(decodeCsvFile(mixed).needsScale).toBe(true)
  expect(decodeCsv(mixed, 'scaled').map((log) => log.rows[0]?.gas)).toEqual([0.5, 0.3])
  const legacyOnly = table('time,rcCommand[0],rcCommand[3]', '0,5000,12500', '10000,0,10000')
  expect(decodeCsv(legacyOnly, 'legacy10')[0]?.rows[0]).toEqual({ t: 0, roll: 1, gas: 0.25 })
})

it('reads Explorer headers, raw Betaflight 4.5 measurements and estimated attitude', () => {
  const [log] = csv(
    '\ufeff"firmwareType",3',
    '"blackbox_high_resolution",1',
    '"firmwareVersion","4.5.3"',
    '"frameIntervalI",32',
    '"rollPID","42,48,27"',
    '"loopIteration","time","rcCommand[0]","rcCommand[1]","rcCommand[2]","rcCommand[3]","gyroADC[0]","gyroADC[1]","gyroADC[2]","heading[0]","heading[1]","heading[2]","vbatLatest","rcCommands[0]","setpoint[3]"',
    '0,500000,2500,-1250,-5000,13500,260,-127,50,1.5707963267948966,-0.5,3.141592653589793,415,800,400',
    '80,510000,0,0,0,10000,NaN,NaN,NaN,NaN,NaN,NaN,399,800,400',
  )
  expect(log?.rows).toHaveLength(2)
  expect(log?.estimatedAttitude).toBe(true)
  expect(log?.rows[0]).toEqual({
    t: 0,
    roll: 0.5,
    pitch: -0.25,
    yaw: 1,
    gas: 0.35,
    gx: 26,
    gy: expect.closeTo(-12.7),
    gz: 5,
    bank: 90,
    tilt: 90 / Math.PI,
    heading: 180,
    volts: 4.15,
  })
  expect(log?.rows[1]).toMatchObject({ roll: 0, pitch: 0, yaw: 0, gas: 0, volts: 3.99 })
  expect(log?.rows[1]?.t).toBeCloseTo(0.01)
  expect(log?.skipped).toBe(0)
  expect(log?.truncated).toBe(false)
})

it('reads blackbox_decode --simulate-imu with or without --include-imu-degrees', () => {
  for (const suffix of ['', ' (deg)']) {
    const [log] = legacy(
      'loopIteration, time (us), rcCommand[0], rcCommand[1], rcCommand[2], rcCommand[3], vbatLatest (V), gyroADC[0] (rad/s), gyroADC[1] (deg/s), gyroADC[2], ' +
        ['roll', 'pitch', 'heading'].map((name) => name + suffix).join(', '),
      '0, 0, -500, 500, 250, 2000, 16.80, 3.141592653589793, 42, -133, 16, 40, 350',
      '160, 20000, 0, 0, 0, 1000, 16.70, 0, 0, 0, 0, 0, 0',
    )
    expect(log?.rows[0]).toEqual({
      t: 0,
      roll: -1,
      pitch: 1,
      yaw: -0.5,
      gas: 1,
      volts: 16.8,
      gx: 180,
      gy: 42,
      gz: -133,
      bank: 16,
      tilt: -40,
      heading: 350,
    })
    expect(log?.rows[1]?.gas).toBe(0)
    expect(log?.estimatedAttitude).toBe(true)
    expect(log?.rows[1]?.t).toBe(0.02)
  }
})

it.each([
  ['4.0.5', 'V', '41.8'],
  ['4.2.11', 'V', '41.80'],
  ['', 'V', '41.8'],
  ['4.5.3', 'mV', '41800'],
  ['', 'mV', '41800'],
])('does not trust ambiguous blackbox_decode voltages with firmware %s in %s', (version, unit, value) => {
  const [log, clean] = csv(
    ...(version ? [`H Firmware revision:Betaflight ${version}`] : []),
    `loopIteration, time (us), vbatLatest (${unit}), gyroADC[0] (deg/s)`,
    `1,100,${value},20`,
    `2,20100,${value},40`,
    'H Firmware revision:Betaflight 4.3.0',
    'loopIteration, time (us), vbatLatest (V)',
    '1,100,16.80',
    '2,20100,16.79',
  )
  expect(log?.rows).toEqual([
    { t: 0, gx: 20 },
    { t: 0.02, gx: 40 },
  ])
  expect(log?.unreliableVoltage).toBe(true)
  expect(clean?.rows[0]?.volts).toBe(16.8)
  expect(clean?.unreliableVoltage).toBeUndefined()
})

it('keeps the declared resolution consistent across missing and corrupt throttle samples', () => {
  const [log] = csv(
    'H Firmware revision:Betaflight 2026.6.2',
    'H blackbox_high_resolution:1',
    'time,rcCommand[3],rcCommand[2],gyroADC[2]',
    '0,14500,1250,-300',
    '10000,20000,-5000,100',
    '20000,,500,1000',
    '30000,2000,2500,20',
  )
  expect(log?.rows).toEqual([
    { t: 0, gas: 0.45, yaw: -0.25, gz: -30 },
    { t: 0.01, gas: 1, yaw: 1, gz: 10 },
    { t: 0.02, yaw: -0.1, gz: 100 },
    { t: 0.03, yaw: -0.5, gz: 2 },
  ])
})

it('handles UTF-16 BOMs, semicolons, decimal commas, quoted fields and embedded separators', () => {
  const text =
    '\ufeffsep=;\r\n"time (ms)";"rcCommand[3]";"vbatLatest (mV)";"ignored"\r\n"0,0";"1150";"4100";"a;""b"""\r\n12,5;1550;4000;'
  for (const littleEndian of [true, false]) {
    const bytes = new Uint8Array(text.length * 2)
    const view = new DataView(bytes.buffer)
    for (let i = 0; i < text.length; i++) view.setUint16(2 * i, text.charCodeAt(i), littleEndian)
    expect(decodeCsv(bytes, 'legacy')[0]?.rows).toEqual([
      { t: 0, gas: 0.15, volts: 4.1 },
      { t: 0.0125, gas: 0.55, volts: 4 },
    ])
  }
})

it('ignores ambiguous units, duplicate channels, setpoints, names and position columns', () => {
  const [log] = legacy(
    'time [s]\trcCommand[0]\trcCommand[0]\tgyroADC[2] (rpm)\trcCommand[3]\trcCommands[1]\tsetpoint[3]\tvbatLatest\tGPS_coord[0]\tPilot',
    '0\t100\t400\t80\t1000\t25\t820\t380\tNaN\tignored',
    '0.1\t400\t100\t90\t1500\t35\t620\t379\tNaN\tignored',
  )
  expect(log).toEqual({
    rows: [
      { t: 0, gas: 0 },
      { t: 0.1, gas: 0.5 },
    ],
    truncated: false,
    skipped: 0,
  })
})

it('retains partial rows without filling missing, out-of-range or non-numeric cells', () => {
  expect(
    legacy(
      'time,rcCommand[0],rcCommand[1],rcCommand[3],vbatLatest (V)',
      '0,,0,1500,NaN',
      '10000,-900,=1+2,1700,',
      '20000,+1.25e2,0x20,0,1e500',
      '30000,NaN,-Infinity,=3,',
      '40000,10ms,,1000,4.0',
    )[0],
  ).toEqual({
    rows: [
      { t: 0, pitch: 0, gas: 0.5 },
      { t: 0.01, gas: 0.7 },
      { t: 0.02, roll: 0.25 },
      { t: 0.04, gap: true, gas: 0, volts: 4 },
    ],
    skipped: 1,
    partial: 2,
    truncated: false,
  })
})

it('skips malformed frames and propagates breaks across decimated samples', () => {
  const [log] = legacy(
    'time (µs),gyroADC[0]',
    '0,5',
    '1000,"open quote',
    '2000,1',
    '10000,2',
    '10000,3',
    '8000,4',
    '20000',
    '30000,2,4',
    'X,12',
    '1e500,0',
    '-1,1',
    ',2',
    '40000,3',
  )
  expect(log?.skipped).toBe(9)
  expect(log?.rows).toEqual([
    { t: 0, gx: 5 },
    { t: 0.01, gx: 2, gap: true },
    { t: 0.04, gx: 3, gap: true },
  ])
})

it('unwraps the microsecond counter, splits on restart and resets settings at new headers', () => {
  const logs = legacy(
    'H Firmware revision:Betaflight 4.5.3',
    'H blackbox_high_resolution:1',
    'loopIteration,time,rcCommand[1],vbatLatest',
    '80,4294957296,2500,400',
    '160,0,1250,389',
    '240,10000,2500,390',
    '0,5000,5000,410',
    '80,15000,0,410',
    'time (s);rcCommand[1];vbatLatest',
    '0;250;300',
    '0.05;500;300',
    '0;100;300',
    '0.25;200;300',
  )
  expect(logs).toHaveLength(4)
  expect(logs[0]?.rows[1]?.t).toBeCloseTo(0.01)
  expect(logs[0]?.rows[1]?.gap).toBeUndefined()
  expect(logs[0]?.rows[2]?.t).toBeCloseTo(0.02)
  expect(logs[1]?.rows[0]).toEqual({ t: 0, pitch: 1, volts: 4.1 })
  expect(logs[2]?.rows[0]).toEqual({ t: 0, pitch: 0.5 })
  expect(logs[3]?.rows[1]).toEqual({ t: 0.25, pitch: 0.4, gap: true })
})

it('distinguishes a late frame from a recorder restart and skips concatenated preambles', () => {
  const logs = legacy(
    'loopIteration,time,gyroADC[0]',
    '80,1980000,10',
    '240,2000000,20',
    '160,1990000,30',
    '320,2010000,40',
    '"Product","Blackbox flight data recorder"',
    '"frameIntervalI",32',
    '"firmwareType",3',
    '"Firmware revision","Betaflight 4.5.3"',
    '"time","vbatLatest"',
    '0,400',
    '10000,410',
  )
  expect(logs).toHaveLength(2)
  expect(logs[0]?.skipped).toBe(1)
  expect(logs[0]?.rows[2]).toMatchObject({ gx: 40, gap: true })
  expect(logs[1]?.rows).toEqual([
    { t: 0, volts: 4 },
    { t: 0.01, volts: 4.1 },
  ])
})

it('rejects unknown files, unsupported clock units, duplicated time, singletons and empty data', () => {
  for (const line of [
    'time,roll,pitch',
    'time,rcCommands[0],setpoint[3]',
    'time (frames),rcCommand[0],gyroADC[1]',
    'time,time (ms),rcCommand[3]',
    'loopIteration,rcCommand[3],rcCommand[2]',
    'time,temperature,pressure',
    'time,rcCommand[0] (%),rcCommand[1] (deg)',
  ])
    expect(csv(line, '0,0,1500', '10000,20,1600')).toEqual([])
  expect(csv('time,rcCommand[0]', '0,125')).toEqual([])
  expect(csv('"firmwareType",4', 'time,rcCommand[0]', '0,1', '10000,2')).toEqual([])
  expect(csv('time,rcCommand[0]', '0,', '10000,NaN')).toEqual([])
  expect(csv('')).toEqual([])
  expect(decodeCsv(Uint8Array.of(0xff, 0x00, 0x04, 0xf0))).toEqual([])
})

it('bounds malformed input and recovers at line breaks and split UTF-8 characters', () => {
  const head = 'time ('
  const split = `${'x'.repeat(65536 - head.length - 3)}\r\n${head}µs),gyroADC[0]`
  const [log] = legacy(split, '0,1', '"'.repeat(200000), ','.repeat(2000), '20000,2')
  expect(log).toEqual({
    rows: [
      { t: 0, gx: 1 },
      { t: 0.02, gap: true, gx: 2 },
    ],
    skipped: 2,
    truncated: false,
  })
  expect(csv(`time,rcCommand[0]${',unknown'.repeat(300)}`, '0,0', '20000,1')).toEqual([])
})

it('limits duration and sessions while retaining a later header after truncation', () => {
  const head = 'time,gyroADC[1]'
  const logs = legacy(
    head,
    ...Array.from({ length: LOG_ROWS + 10 }, (_, i) => `${String(i * 10000)},2`),
    ...Array(12).fill([head, '0,1', '10000,2']).flat(),
  )
  expect(logs).toHaveLength(LOG_SESSIONS)
  expect(logs[0]?.rows).toHaveLength(LOG_ROWS)
  expect(logs[0]?.truncated).toBe(true)
  expect(logs[1]?.rows).toHaveLength(2)
  expect(logs[1]?.truncated).toBe(false)
})

"""Probe BLE bleak en la Legion: el frame de pairing lo emite el binario Rust del
probe (cero dudas de CRC). Comprueba si bleak recibe notificaciones que btleplug no.
Uso: python bleak_probe.py <frame_hex> [segundos_por_fase]"""

import asyncio
import sys
from bleak import BleakClient, BleakScanner

FFF4 = "0000fff4-0000-1000-8000-00805f9b34fb"
FFF5 = "0000fff5-0000-1000-8000-00805f9b34fb"


async def main(frame_hex: str, period: int) -> None:
    frame = bytes.fromhex(frame_hex.replace(" ", "").replace(",", ""))
    print("escaneando...")
    devs = await BleakScanner.discover(timeout=8.0)
    target = next(
        (d for d in devs if d.name and ("DJI" in d.name or "NEO" in d.name)), None
    )
    if target is None:
        print("NO-NEO")
        return
    print("conectando a", target.name, target.address)
    async with BleakClient(target, pair=False, timeout=15.0) as client:
        print("conectado; MTU:", client.mtu_size)
        counter = {"n": 0}

        def on_notify(_c, data: bytearray):
            counter["n"] += 1
            print(f"[notif {counter['n']:>3}] {data.hex(' ')}")

        await client.start_notify(FFF4, on_notify)
        await asyncio.sleep(0.3)

        print(f"frame {len(frame)} B: {frame.hex(' ')}")
        try:
            await client.write_gatt_char(FFF5, frame, response=False)
            print(f"write WOR enviado; escuchando {period}s...")
        except Exception as e:
            print("write WOR falló:", e)
        await asyncio.sleep(period)
        print(f">>> tras sin respuesta: {counter['n']} notificaciones")

        try:
            await client.write_gatt_char(FFF5, frame, response=True)
            print(f"write WWR enviado; escuchando {period}s...")
        except Exception as e:
            print("write WWR falló:", e)
        await asyncio.sleep(period)
        print(f">>> total final: {counter['n']} notificaciones")


if __name__ == "__main__":
    frame_hex = sys.argv[1] if len(sys.argv) > 1 else ""
    secs = int(sys.argv[2]) if len(sys.argv) > 2 else 8
    asyncio.run(main(frame_hex, secs))

"""Reloj del lazo de vuelo.

Con Python 3.12 en Windows, time.monotonic() usa GetTickCount64 y avanza a saltos de 15,6 ms:
las cadencias medidas (sticks a 15,9 Hz en vez de 20, ACK de vídeo a 21,3 Hz en vez de 30)
encajan con esos saltos. Se importa antes que nada en ally_neo para que todo el lazo lo vea.
"""

import sys
import time

COARSE_S = 0.005


def switch(platform: str = sys.platform, clock_info=time.get_clock_info, clock=time) -> bool:
    """Sustituye clock.monotonic por clock.perf_counter si el reloj va a saltos de más de 5 ms en Windows."""
    if platform != "win32" or clock_info("monotonic").resolution <= COARSE_S:
        return False
    # shortcut: alias global (asyncio/bleak también lo ven), sin timeBeginPeriod; retirar si la causa es otra
    clock.monotonic = clock.perf_counter
    return True


BEFORE = time.get_clock_info("monotonic")
SWITCHED = switch()

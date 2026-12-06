"""Tests for Windows 11 hidden-SSID netsh XML profiles, EN/ES netsh parsing, and cred cache."""

from __future__ import annotations

import logging
import struct
import subprocess
import threading
import time
import xml.etree.ElementTree as ET

from ally_neo import wifi
from ally_neo.cred import WifiCredentials, load_credentials, save_credentials
from ally_neo.wifi import (
    build_windows_profile_xml,
    is_netsh_profile_auto,
    parse_netsh_current_ssid,
    parse_netsh_profiles,
)


def test_windows_hidden_ssid_xml_is_valid_and_escaped():
    xml_str = build_windows_profile_xml("DJI-NEO-8499", "pass&word<1>", auth="WPA2PSK", hidden=True)
    root = ET.fromstring(xml_str)
    ns = {"w": "http://www.microsoft.com/networking/WLAN/profile/v1"}
    assert root.findtext("w:name", namespaces=ns) == "DJI-NEO-8499"
    assert root.findtext("w:SSIDConfig/w:nonBroadcast", namespaces=ns) == "true"
    assert root.findtext("w:SSIDConfig/w:SSID/w:hex", namespaces=ns) == b"DJI-NEO-8499".hex().upper()
    assert root.findtext("w:connectionMode", namespaces=ns) == "manual"
    assert root.findtext("w:MSM/w:security/w:authEncryption/w:authentication", namespaces=ns) == "WPA2PSK"
    assert root.findtext("w:MSM/w:security/w:sharedKey/w:keyMaterial", namespaces=ns) == "pass&word<1>"

    xml_wpa3 = build_windows_profile_xml("DJI-NEO-8499", "12345678", auth="WPA3SAE", hidden=True)
    root3 = ET.fromstring(xml_wpa3)
    assert root3.findtext("w:MSM/w:security/w:authEncryption/w:authentication", namespaces=ns) == "WPA3SAE"


def test_netsh_parsers_support_english_and_spanish_windows():
    es_profiles = """
Perfiles en la interfaz Wi-Fi:

Perfiles de directiva de grupo (solo lectura)
---------------------------------
    <Ninguno>

Perfiles de usuario
-------------
    Perfil de todos los usuarios     : MiCasa_5G
    Perfil de todos los usuarios     : DJI-NEO-8499
"""
    assert parse_netsh_profiles(es_profiles) == ["MiCasa_5G", "DJI-NEO-8499"]

    en_profiles = """
Profiles on interface Wi-Fi:

User profiles
-------------
    All User Profile     : HomeWifi
    All User Profile     : Office_5G
"""
    assert parse_netsh_profiles(en_profiles) == ["HomeWifi", "Office_5G"]

    es_ifaces = """
    Nombre                 : Wi-Fi
    Estado                 : conectado
    SSID                   : MiCasa_5G
    BSSID                  : aa:bb:cc:dd:ee:ff
"""
    assert parse_netsh_current_ssid(es_ifaces) == "MiCasa_5G"

    assert is_netsh_profile_auto("    Modo de conexión        : Conectar automáticamente")
    assert not is_netsh_profile_auto("    Modo de conexión        : Conectar manualmente")
    assert is_netsh_profile_auto("    Connection mode         : Connect automatically")
    assert not is_netsh_profile_auto("    Connection mode         : Connect manually")


def test_netsh_add_profile_scopes_to_current_user(monkeypatch):
    """`netsh add profile` sin `user=current` crea el perfil para todos los
    usuarios y requiere elevación: el .exe sin admin fallaría con "Access is
    denied" antes de intentar conectar."""
    calls: list[tuple[str, ...]] = []

    def fake_run(*args: str, timeout: float = 10.0) -> subprocess.CompletedProcess[str]:
        calls.append(args)
        return subprocess.CompletedProcess(["netsh"], 0, "", "")

    monkeypatch.setattr(wifi, "_run_netsh", fake_run)
    conn = wifi.WindowsWifiConnection("DJI-NEO-8499", "secret123")
    conn._add_profile("WPA2PSK")

    assert calls, "no se invocó netsh"
    args = calls[0]
    assert args[0:2] == ("add", "profile")
    assert any(a.startswith("filename=") for a in args)
    assert "user=current" in args


def test_windows_connect_flow_pauses_and_restores_profiles(monkeypatch):
    """Simula el flujo netsh completo: perfil oculto, connect, IP 192.168.2.x
    y restauración de los perfiles de casa en close()."""
    calls: list[tuple[str, ...]] = []
    state = {"connected": False}

    def fake_run(*args: str, timeout: float = 10.0) -> subprocess.CompletedProcess[str]:
        calls.append(args)
        out = ""
        if args == ("show", "interfaces"):
            out = "    SSID                   : MiCasa_5G\n"
        elif args == ("show", "profiles"):
            out = (
                "User profiles\n-------------\n"
                "    All User Profile     : MiCasa_5G\n"
                "    All User Profile     : Trabajo\n"
            )
        elif args[:2] == ("show", "profile"):
            out = "    Connection mode        : Connect automatically\n"
        elif args[:2] == ("add", "profile"):
            pass
        elif args[:1] == ("connect",):
            state["connected"] = True
        return subprocess.CompletedProcess(["netsh"], 0, out, "")

    monkeypatch.setattr(wifi, "_run_netsh", fake_run)
    monkeypatch.setattr(
        wifi,
        "local_drone_subnet_ip",
        lambda *_a, **_k: "192.168.2.20" if state["connected"] else None,
    )
    # El bucle real duerme 1 s entre intentos; acelerarlo.
    monkeypatch.setattr(wifi.time, "sleep", lambda *_a, **_k: None)

    conn = wifi.WindowsWifiConnection("DJI-NEO-8499", "secret123", timeout=5.0)
    assert conn.connect() == "192.168.2.20"
    assert conn.local_ip == "192.168.2.20"

    added = [c for c in calls if c[:2] == ("add", "profile")]
    assert added and all("user=current" in c for c in added)
    paused = [c for c in calls if c[:2] == ("set", "profileparameter") and "connectionmode=manual" in c]
    assert {c[2] for c in paused} == {
        "name=MiCasa_5G",
        "name=Trabajo",
    }, f"perfiles pausados: {paused}"

    conn.close()
    restored = [c for c in calls if c[:2] == ("set", "profileparameter") and "connectionmode=auto" in c]
    assert {c[2] for c in restored} == {"name=MiCasa_5G", "name=Trabajo"}
    reconnected = [c for c in calls if c[0] == "connect" and c[1] == "name=MiCasa_5G"]
    assert reconnected, "close() debe devolver la Wi-Fi de casa"


def test_credentials_cache_roundtrip(tmp_path):
    p = tmp_path / "wifi_creds.json"
    c = WifiCredentials(ssid="DJI-NEO-8499", passphrase="secret", mac="60:60:1F:AA:BB:CC")
    save_credentials(c, p)
    loaded = load_credentials(p)
    assert loaded == c
    assert "secret" not in repr(c)


def test_managed_rf_probe_rejoins_only_after_loss_and_backs_off(monkeypatch):
    ssid = "DJI-NEO-8499"
    conn = wifi.WindowsWifiConnection(ssid, "secret123")
    interfaces = f"SSID : Casa\nSSID : {ssid}\nSignal : 78 %"
    route = None
    active = True
    clock = 50.0
    connects = []

    def netsh(*args, timeout):
        if args == ("show", "interfaces"):
            return subprocess.CompletedProcess(args, 0, interfaces, "")
        connects.append(args)
        return subprocess.CompletedProcess(args, 0, "", "")

    monkeypatch.setattr(wifi, "_IS_WIN", True)
    monkeypatch.setattr(wifi, "_run_netsh", netsh)
    monkeypatch.setattr(wifi.time, "monotonic", lambda: clock)
    monkeypatch.setattr(wifi, "local_drone_subnet_ip", lambda ip: route)

    def probe():
        return wifi.wlan_link_probe(conn, lambda: active)

    assert probe()["signal"] == 78  # The Neo is on the second interface, still waiting for DHCP.
    interfaces = "SSID : Casa"
    route = "192.168.2.22"
    probe()
    route = None
    active = False
    probe()
    wifi.wlan_link_probe()  # Solo UDP only samples the RF link.
    assert not connects
    active = True
    probe()
    clock += 5.0
    probe()
    assert len(connects) == 1
    clock += 5.0
    probe()
    route = "192.168.2.33"
    clock += 20.0
    probe()
    assert connects == [("connect", f"name={ssid}", f"ssid={ssid}")] * 2


def test_closing_while_probe_reads_interfaces_never_rejoins_drone(monkeypatch):
    conn = wifi.WindowsWifiConnection("DJI-NEO", "secret123")
    conn._previous_ssid = "Casa"
    reading = threading.Event()
    finish = threading.Event()
    connects = []

    def netsh(*args, timeout=10.0):
        if args == ("show", "interfaces"):
            reading.set()
            finish.wait(2.0)
        else:
            connects.append(args)
        return subprocess.CompletedProcess(args, 0, "", "")

    monkeypatch.setattr(wifi, "_IS_WIN", True)
    monkeypatch.setattr(wifi, "_run_netsh", netsh)
    monkeypatch.setattr(wifi, "local_drone_subnet_ip", lambda ip: None)
    worker = threading.Thread(target=wifi.wlan_link_probe, args=(conn, lambda: True))
    worker.start()
    try:
        assert reading.wait(1.0)
        conn.close()
    finally:
        finish.set()
        worker.join(timeout=2.0)
    assert not worker.is_alive()
    assert connects == [("connect", "name=Casa", "ssid=Casa")]


def test_netsh_output_is_decoded_with_the_console_oem_codepage(monkeypatch):
    seen: dict = {}
    listing = (
        "Perfiles de usuario\r\n-------------------\r\n"
        "    Perfil de todos los usuarios     : Casa de José\r\n"
        "    Perfil de todos los usuarios     : Neo-1234\r\n"
    )
    raw = listing.encode("cp850")  # lo que escribe netsh en un Windows en español

    def fake_run(cmd, **kw):
        seen.update(kw)
        return subprocess.CompletedProcess(cmd, 0, raw.decode(kw["encoding"], kw["errors"]), "")

    monkeypatch.setattr(wifi, "_NETSH_ENCODING", "cp850")  # = "oem" en esa máquina
    monkeypatch.setattr(wifi.subprocess, "run", fake_run)
    out = wifi._run_netsh("show", "profiles").stdout
    assert wifi.parse_netsh_profiles(out) == ["Casa de José", "Neo-1234"]
    assert seen["errors"] == "replace" and "text" not in seen
    # Regresión: con la ANSI (lo que hacía text=True) el nombre llegaba roto.
    assert "Casa de José" not in raw.decode("cp1252")


def test_close_waits_for_inflight_rejoin_before_restoring_home(monkeypatch):
    conn = wifi.WindowsWifiConnection("DJI-NEO", "secret123")
    conn._previous_ssid = "Casa"
    in_connect = threading.Event()
    release = threading.Event()
    calls = []

    def netsh(*args, timeout=10.0):
        if args == ("show", "interfaces"):
            return subprocess.CompletedProcess(args, 0, "", "")  # sin asociación: reasociar
        calls.append(("inicio", args))
        if args[1] == "name=DJI-NEO":
            in_connect.set()
            release.wait(2.0)
        calls.append(("fin", args))
        return subprocess.CompletedProcess(args, 0, "", "")

    monkeypatch.setattr(wifi, "_IS_WIN", True)
    monkeypatch.setattr(wifi, "_run_netsh", netsh)
    monkeypatch.setattr(wifi, "local_drone_subnet_ip", lambda ip: None)
    probe = threading.Thread(target=wifi.wlan_link_probe, args=(conn, lambda: True))
    probe.start()
    assert in_connect.wait(1.0)
    closer = threading.Thread(target=conn.close)
    closer.start()
    time.sleep(0.1)
    assert closer.is_alive()  # close() espera a que acabe el connect al Neo
    release.set()
    probe.join(2.0)
    closer.join(2.0)
    neo = ("connect", "name=DJI-NEO", "ssid=DJI-NEO")
    home = ("connect", "name=Casa", "ssid=Casa")
    # Si el connect al Neo acabara después, el adaptador se quedaría en el dron.
    assert calls == [("inicio", neo), ("fin", neo), ("inicio", home), ("fin", home)]


def _home_netsh(calls: list[tuple[str, ...]], add_rc: int = 0):
    def fake_run(*args: str, timeout: float = 10.0) -> subprocess.CompletedProcess[str]:
        calls.append(args)
        out, rc = "", 0
        if args == ("show", "interfaces"):
            out = "    SSID                   : MiCasa_5G\n"
        elif args == ("show", "profiles"):
            out = "User profiles\n-------------\n    All User Profile     : MiCasa_5G\n"
        elif args[:2] == ("show", "profile"):
            out = "    Connection mode        : Connect automatically\n"
        elif args[:2] == ("add", "profile"):
            rc = add_rc
        return subprocess.CompletedProcess(["netsh"], rc, out, "")

    return fake_run


def _restored(calls: list[tuple[str, ...]]) -> set[str]:
    return {c[2] for c in calls if c[:2] == ("set", "profileparameter") and "connectionmode=auto" in c}


def test_windows_connect_aborts_when_cancelled_and_restores_home(monkeypatch, tmp_path):
    """Desconectar mientras netsh espera la IP del Neo (hasta 28 s): sale ya y
    devuelve los perfiles de casa a automático."""
    calls: list[tuple[str, ...]] = []
    monkeypatch.setattr(wifi, "_run_netsh", _home_netsh(calls))
    monkeypatch.setattr(wifi, "local_drone_subnet_ip", lambda *_a, **_k: None)
    cancel = threading.Event()
    conn = wifi.WindowsWifiConnection("DJI-NEO-X", "p", paused_file=tmp_path / "paused.json", cancel=cancel)
    threading.Timer(0.2, cancel.set).start()
    t0 = time.monotonic()
    try:
        conn.connect()
        raise AssertionError("connect() debía abortar")
    except RuntimeError as exc:
        assert "cancelada" in str(exc)
    assert time.monotonic() - t0 < 1.0
    assert _restored(calls) == {"name=MiCasa_5G"}


def test_windows_connect_restores_home_when_neo_profile_fails(monkeypatch, tmp_path):
    """Si netsh rechaza el perfil del Neo, los perfiles de casa ya pausados se
    restauran en el acto, no en el siguiente arranque."""
    calls: list[tuple[str, ...]] = []
    monkeypatch.setattr(wifi, "_run_netsh", _home_netsh(calls, add_rc=1))
    monkeypatch.setattr(wifi, "local_drone_subnet_ip", lambda *_a, **_k: None)
    conn = wifi.WindowsWifiConnection("DJI-NEO-X", "p", paused_file=tmp_path / "paused.json")
    try:
        conn.connect()
        raise AssertionError("connect() debía fallar")
    except RuntimeError as exc:
        assert "add profile" in str(exc)
    assert _restored(calls) == {"name=MiCasa_5G"}
    assert not (tmp_path / "paused.json").exists()


def test_windows_connect_cancelled_while_pausing_never_joins_the_neo(monkeypatch, tmp_path):
    """Cancelar mientras se pausan los perfiles de casa: ni perfil ni `netsh
    connect` al Neo (un salto de red inútil); se restaura lo pausado."""
    calls: list[tuple[str, ...]] = []
    cancel = threading.Event()
    base = _home_netsh(calls)

    def fake_run(*args: str, timeout: float = 10.0) -> subprocess.CompletedProcess[str]:
        res = base(*args, timeout=timeout)
        if args[:2] == ("set", "profileparameter") and "connectionmode=manual" in args:
            cancel.set()  # el piloto cancela justo tras pausar la red de casa
        return res

    monkeypatch.setattr(wifi, "_run_netsh", fake_run)
    monkeypatch.setattr(wifi, "local_drone_subnet_ip", lambda *_a, **_k: None)
    conn = wifi.WindowsWifiConnection("DJI-NEO-X", "p", paused_file=tmp_path / "paused.json", cancel=cancel)
    try:
        conn.connect()
        raise AssertionError("connect() debía abortar")
    except RuntimeError as exc:
        assert "cancelada" in str(exc)
    assert not [c for c in calls if c[:2] == ("add", "profile")]
    assert not [c for c in calls if c[0] == "connect" and c[1] == "name=DJI-NEO-X"]
    assert _restored(calls) == {"name=MiCasa_5G"}


class _NoWaitEvent(threading.Event):
    def wait(self, timeout: float | None = None) -> bool:  # sin las esperas de 1 s entre vueltas
        return self.is_set()


def test_windows_connect_cancelled_between_tries_never_rejoins_the_neo(monkeypatch, tmp_path):
    """Cancelar mientras se comprueba la IP: la vuelta siguiente no lanza otro
    `netsh connect` al Neo antes de rendirse."""
    calls: list[tuple[str, ...]] = []
    cancel = _NoWaitEvent()
    checks: list[int] = []

    def fake_ip(*_a, **_k) -> None:
        checks.append(1)
        if len(checks) == 3:  # 1.ª: ¿ya en la subred?; 2.ª y 3.ª: vueltas 0 y 1
            cancel.set()

    monkeypatch.setattr(wifi, "_run_netsh", _home_netsh(calls))
    monkeypatch.setattr(wifi, "local_drone_subnet_ip", fake_ip)
    conn = wifi.WindowsWifiConnection("DJI-NEO-X", "p", paused_file=tmp_path / "paused.json", cancel=cancel)
    try:
        conn.connect()
        raise AssertionError("connect() debía abortar")
    except RuntimeError as exc:
        assert "cancelada" in str(exc)
    # La vuelta 2 tocaría `netsh connect` (vueltas pares): no debe llegar a lanzarlo.
    assert len([c for c in calls if c[:2] == ("connect", "name=DJI-NEO-X")]) == 1
    assert _restored(calls) == {"name=MiCasa_5G"}


def _wlan_list(*ifaces: tuple[bytes, int]) -> bytes:
    """WLAN_INTERFACE_INFO_LIST: cabecera de 8 B y 532 B por interfaz."""
    raw = struct.pack("<II", len(ifaces), 0)
    for guid, state in ifaces:
        raw += guid + bytes(512) + struct.pack("<i", state)
    return raw


_G1, _G2 = bytes(range(16)), bytes(range(16, 32))


def test_connected_wlan_guids_skips_disconnected_interfaces():
    assert wifi._connected_wlan_guids(_wlan_list((_G1, 4), (_G2, 1))) == [_G2]
    assert wifi._connected_wlan_guids(_wlan_list()) == []


class _FakeWlanApi:
    def __init__(self, raw: bytes):
        self.raw = raw
        self.calls: list = []
        self.broken = False

    def open(self):
        self.calls.append("open")
        return "H"

    def close(self, handle) -> None:
        self.calls.append(("close", handle))

    def interfaces(self, handle) -> bytes:
        if self.broken:
            raise OSError(6, "WlanEnumInterfaces")  # ERROR_INVALID_HANDLE
        return self.raw

    def set_bool(self, handle, guid: bytes, opcode: int, value: bool) -> int:
        self.calls.append(("set", guid, opcode, value))
        return 0


def test_low_latency_votes_on_each_probe_and_releases_once():
    """Escaneo de fondo off y streaming on en la interfaz conectada, en cada sondeo
    (Windows los anula al reasociar); un solo handle, cerrado una vez al soltar."""
    api = _FakeWlanApi(_wlan_list((_G1, 1), (_G2, 4)))
    ll = wifi.WlanLowLatency(api_factory=lambda: api)
    ll.apply()
    ll.apply()
    votes = [("set", _G1, 2, False), ("set", _G1, 3, True)]
    assert api.calls == ["open", *votes, *votes]
    ll.release()
    ll.release()
    assert api.calls.count(("close", "H")) == 1
    ll.apply()  # sesión nueva: handle nuevo
    assert api.calls[-3:] == ["open", *votes]


def test_low_latency_failure_is_logged_once_and_never_raises(caplog):
    def broken():
        raise OSError(1062, "WlanOpenHandle")  # servicio WLAN parado

    ll = wifi.WlanLowLatency(api_factory=broken)
    with caplog.at_level(logging.WARNING, logger="ally_neo.wifi"):
        ll.apply()
        ll.apply()
    assert len([r for r in caplog.records if "baja latencia" in r.getMessage()]) == 1
    ll.release()


def test_low_latency_reopens_the_handle_after_it_dies():
    """WlanSvc reiniciado en vuelo: el handle viejo falla para siempre; se cierra y
    la sonda siguiente abre otro y vuelve a votar."""
    api = _FakeWlanApi(_wlan_list((_G1, 1)))
    ll = wifi.WlanLowLatency(api_factory=lambda: api)
    ll.apply()
    api.broken = True
    ll.apply()
    api.broken = False
    ll.apply()
    votes = [("set", _G1, 2, False), ("set", _G1, 3, True)]
    assert api.calls == ["open", *votes, ("close", "H"), "open", *votes]


def test_wlan_selftest_says_ok_only_after_a_neutral_set_interface(monkeypatch):
    monkeypatch.setattr(wifi, "_IS_WIN", True)
    api = _FakeWlanApi(_wlan_list((_G1, 4)))  # Wi-Fi sin conectar: no se llega a votar
    monkeypatch.setattr(wifi, "_WlanApi", lambda: api)
    assert wifi.wlan_selftest().startswith("wlan parcial")
    api.raw = _wlan_list((_G1, 1))
    assert wifi.wlan_selftest() == "wlan ok (1 conectada(s), rc=[0])"
    assert [c for c in api.calls if c[0] == "set"] == [("set", _G1, 2, True)]  # escaneo on
    assert api.calls.count(("close", "H")) == 2


def test_link_probe_votes_low_latency_only_while_the_session_is_live(monkeypatch):
    applied: list[bool] = []
    monkeypatch.setattr(wifi, "_IS_WIN", True)
    monkeypatch.setattr(
        wifi, "_run_netsh", lambda *_a, **_k: subprocess.CompletedProcess(["netsh"], 0, "", "")
    )
    fake = type("LL", (), {"apply": lambda _self: applied.append(True)})()
    monkeypatch.setattr(wifi, "LOW_LATENCY", fake)
    wifi.wlan_link_probe(None, lambda: False)
    assert applied == []
    wifi.wlan_link_probe(None, lambda: True)
    assert applied == [True]


def test_netsh_log_hides_home_networks_and_user_paths(monkeypatch, caplog):
    """El log se comparte para depurar: las redes de casa y las rutas no salen; el dron sí."""

    def fake_run(cmd, **_kw):
        if "name=MiCasa_5G" in cmd:
            return subprocess.CompletedProcess(cmd, 1, 'No se encuentra el perfil "MiCasa_5G".', "")
        return subprocess.CompletedProcess(cmd, 0, "", "")

    monkeypatch.setattr(wifi.subprocess, "run", fake_run)
    with caplog.at_level(logging.DEBUG, logger="ally_neo.wifi"):
        wifi._run_netsh("set", "profileparameter", "name=MiCasa_5G", "connectionmode=manual")
        wifi._run_netsh("add", "profile", r"filename=C:\Users\Usuario\Temp\x.xml", "user=current")
        wifi._run_netsh("connect", "name=DJI-NEO-X", "ssid=DJI-NEO-X")
    text = caplog.text
    assert "MiCasa_5G" not in text and "Usuario" not in text
    assert "name=<red>" in text and "filename=<ruta>" in text and "name=DJI-NEO-X" in text


def test_paused_and_restored_home_profiles_are_logged_as_a_count(monkeypatch, tmp_path, caplog):
    calls: list[tuple[str, ...]] = []
    monkeypatch.setattr(wifi, "_run_netsh", _home_netsh(calls))
    monkeypatch.setattr(wifi, "local_drone_subnet_ip", lambda *_a, **_k: None)
    cancel = threading.Event()
    conn = wifi.WindowsWifiConnection("DJI-NEO-X", "p", paused_file=tmp_path / "paused.json", cancel=cancel)
    threading.Timer(0.2, cancel.set).start()
    with caplog.at_level(logging.DEBUG, logger="ally_neo.wifi"):
        try:
            conn.connect()
        except RuntimeError:
            pass
        wifi._write_paused(tmp_path / "huerfanos.json", ["MiCasa_5G"])
        wifi.restore_orphaned_profiles(tmp_path / "huerfanos.json")
    assert _restored(calls) and "MiCasa_5G" not in caplog.text
    assert "perfiles pausados (auto→manual): 1" in caplog.text

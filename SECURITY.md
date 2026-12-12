# Security policy

[En castellano](#en-castellano)

Cometa accepts software security reports and flight-safety reports through [GitHub private vulnerability reporting](https://github.com/josete734/cometa/security/advisories/new). The latest published version receives fixes.

Use the private form for issues that can cause unexpected aircraft movement, defeat a safety check, leak credentials or install a tampered update. Include the app version (**Ajustes › Sistema › Acerca de**, or **Ajustes › Acerca de** in 0.5.0), what you expected, what happened, and whether you saw it in demo, on a bench or with hardware. Before attaching diagnostics, remove credentials and real flight positions.

The [compatibility guide](docs/COMPATIBILITY.md) describes the scope of hardware checks. Failsafe tests run on a simulated bench. The Windows executable is unsigned. The updater verifies its SHA-256 against the checksum in the same GitHub release.

## En castellano

Cometa es una estación de control de dron: lo que falla aquí puede mover una máquina con hélices. Por eso esta política trata por igual las vulnerabilidades clásicas y los **fallos de seguridad de vuelo**.

## Versiones soportadas

| Versión | Soporte |
|---|---|
| 0.5.x (última publicada) | Sí |
| 0.4.x y anteriores | No: actualiza a la última 0.5.x |

Solo se corrige la última versión publicada. Las correcciones llegan como una nueva release; no se hacen parches a versiones antiguas.

## Cómo informar de un problema

Usa el **informe privado de vulnerabilidades de GitHub**:

1. Abre el repositorio https://github.com/josete734/cometa.
2. Ve a la pestaña **Security**.
3. Pulsa **Report a vulnerability** y describe el problema.

Sirve igual para un fallo de seguridad de vuelo (ver más abajo). No abras un issue público ni publiques el detalle antes de que haya una corrección: el informe privado existe para eso.

Incluye, si puedes:

- Versión de Cometa en **Ajustes › Sistema › Acerca de**. En la versión 0.5.0 publicada encontrarás **Acerca de** directamente en **Ajustes**.
- Qué esperabas que pasara y qué pasó.
- Pasos para reproducirlo, y si fue con dron real, en banco o con `--demo`.
- El diagnóstico de Ajustes › Sistema › Acerca de › COPIAR DIAGNÓSTICO. El diagnóstico ya sustituye la carpeta de usuario por `%USERPROFILE%` (`~` fuera de Windows); revísalo igualmente antes de adjuntarlo.

No incluyas contraseñas Wi-Fi, claves de API ni coordenadas de vuelo reales.

## Qué cuenta como fallo de seguridad de vuelo

Es un fallo de seguridad cualquier comportamiento que pueda hacer que **el dron se mueva sin que el operador lo haya querido**, o que **anule una protección**. En concreto:

- Cometa envía sticks, despega o vuelve a casa estando **SEGURO** activo. Cometa siempre arranca en SEGURO y no recuerda el estado entre sesiones; solo `--demo` (sin dron) arranca sin él. La opción `--dry` no tiene efecto.
- Se salta el interbloqueo de neutral (0,25 s con sticks y botones en reposo tras quitar SEGURO o al conectar/cambiar de mando).
- Se despega saltándose la puerta de GPS o el punto de casa sin la confirmación explícita en pantalla. El botón Y del mando no debe despegar sin GPS.
- Falla o se desactiva un failsafe: enlace perdido, batería baja, geocerca o pérdida del mando.
- Una orden (despegar, aterrizar, volver a casa, aterrizar ya) se emite sin acción del operador, o se ejecuta distinta de lo que muestra la pantalla.
- El modo demo, la pestaña ASISTENTE o la detección de VISIÓN llegan a enviar órdenes de vuelo. Por diseño solo informan y nunca tocan el vuelo.
- El actualizador instala algo que no coincide con su SHA-256, o actualiza con el dron conectado o volando.

También son vulnerabilidades las de siempre: ejecución de código, fuga de credenciales (Wi-Fi del dron, claves de API del ASISTENTE), descarga de actualizaciones desde un origen no previsto, o datos personales en registros o diagnósticos.

## Límites conocidos (no son un secreto)

Para que sepas qué está validado y qué no:

- Solo el **DJI Neo** se ha usado con el dron real (enlace, vídeo y telemetría), y aun así los failsafes se han probado en el banco simulado (`cometa --firefight`) y en pruebas de bucle local, no en vuelo libre.
- **ATERRIZAR** y los descensos automáticos por enlace, batería o geocerca se implementan como un descenso sostenido a gas mínimo (ventana de 15 s), no como una orden de aterrizaje del dron. **ATERRIZAR YA** además envía las órdenes FORCE_LANDING y CONFIRM_LANDING, que no se han probado en vuelo. Cometa no garantiza el aterrizaje. Con enlace perdido, el HUD indica que el dron aplicará su propia acción, sin verificar.
- **ELRS/CRSF** no se ha probado con hardware real. **Betaflight y MAVLink** existen como drivers, pero la interfaz los marca como “En desarrollo” y no se pueden conectar desde la app.
- La detección de VISIÓN es experimental y está desactivada por defecto.

Un informe que muestre que algo de esto falla en la práctica es bienvenido. Detalles de cada driver en [docs/DRIVERS.md](docs/DRIVERS.md).

## Qué esperar tras informar

Cometa lo mantiene una sola persona en su tiempo libre, así que no hay plazos de respuesta garantizados. Lo que sí hago:

- Leer cada informe privado y contestar por el mismo hilo de GitHub.
- Tratar primero los fallos de seguridad de vuelo, ya que pueden causar daños físicos.
- Publicar la corrección como nueva release y anotarla en [CHANGELOG.md](CHANGELOG.md). Si procede, se dará crédito a quien informó, salvo que prefiera no aparecer.

Si el problema es grave, la recomendación mientras tanto es no volar con esa función.

## Integridad de las actualizaciones

Cometa puede buscar e instalar actualizaciones desde GitHub (Ajustes › Sistema › Actualizaciones). Esto es lo que hace y lo que no:

- Consulta la última release de `josete734/cometa` y solo acepta etiquetas de versión `X.Y.Z`. Rechaza las URL de los assets que no empiecen por `https://github.com/josete734/cometa/releases/download/`; las redirecciones de GitHub se siguen sin restringir el destino, y la integridad la da el SHA-256.
- Descarga `cometa.exe.sha256`, descarga `cometa.exe`, calcula el SHA-256 y **aborta si no coincide**. La instalación solo está disponible en Windows.
- Solo se sustituye el ejecutable. Las DLL (FFmpeg, ONNX Runtime, DirectML) y los modelos no se actualizan.
- La app desactiva ACTUALIZAR y REINICIAR AHORA mientras el dron está enlazado o en vuelo.

Límites que debes conocer:

- **El ejecutable no está firmado.** Windows (SmartScreen) puede avisar al ejecutarlo.
- El `.sha256` se publica en la misma release que el `.exe`. Protege contra una descarga corrupta o alterada en tránsito, pero **no** contra una cuenta o una release de GitHub comprometidas. No es una firma.
- La comprobación al arrancar envía tu IP a GitHub. Se puede desactivar con el interruptor "Buscar al arrancar".

Para verificar a mano un `cometa.exe` descargado, compara su SHA-256 con el contenido de `cometa.exe.sha256` de la misma release, por ejemplo con `Get-FileHash .\cometa.exe -Algorithm SHA256` en PowerShell. Si no coincide, no lo ejecutes e infórmame.

## Datos y claves

- La pestaña ASISTENTE no envía nada fuera del equipo si no hay proveedor o si usas Ollama en local (si apuntas Ollama a otra máquina, los datos salen igual). Con cualquier otro proveedor envía a un tercero telemetría (con la posición redondeada a unos 100 m), las primeras 40 líneas del último informe de vuelo tal cual y los últimos avistamientos (posición redondeada). Está sin configurar por defecto.
- La clave de API del ASISTENTE se guarda en texto plano en la carpeta de configuración (`keys/`, permisos `0600` en Unix). También puede darse por variable de entorno, que solo se usa si no hay fichero de clave guardado.
- Las credenciales Wi-Fi del dron se guardan en texto plano (JSON, sin cifrar) en la carpeta de configuración (`%LOCALAPPDATA%\cometa-rs` en Windows, `~/.cometa-rs` en el resto). El argumento `--psk` nunca se escribe en los registros.

Más información en [README.md](README.md) y [docs/uso.md](docs/uso.md).

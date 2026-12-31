# Pruebas de integración sin dron

[Drivers](DRIVERS.md) · [Primer vuelo](primer-vuelo.md)

## Alcance

El vehículo simulado de las pruebas de MAVLink intercambia mensajes por UDP local. Comprueban la telemetría, las respuestas a órdenes, la transferencia de misiones en tierra y el cierre de sesión. Con el seguro puesto, el simulador recibe mensajes de presencia y peticiones de telemetría, pero ni ejes de mando ni peticiones de armado. Otra prueba comprueba que las peticiones de armado respetan las comprobaciones del autopiloto.

El primer mensaje de presencia válido fija dirección IP, puerto, sistema y componente para esa sesión. El componente 68 de DroneBridge no cuenta como vehículo. Los mensajes salientes pasan por una lista blanca. La geocerca no se sube. Las pruebas mezclan emisores locales y respuestas ajenas, simulan una pérdida y comprueban el cierre durante una transferencia. Tras perder la presencia se descartan las muestras y las operaciones pendientes, salvo aterrizar y desarmar, y la sesión vuelve al seguro. Con `udpout`, la estación anuncia su puerto local al destino.

Este filtro no autentica al emisor. Una respuesta sin identificador de transacción puede ser ambigua si se repite la misma operación. Una transferencia aceptada no demuestra que el vehículo haya ejecutado la misión.

Las pruebas de CRSF usan un módulo simulado y las del banco USB, una placa simulada y capturas. Nada de esto valida un equipo físico.

## Ejecución local

```
cargo test -p cometa-core mavlink
cargo test -p cometa-core betaflight
cargo test -p cometa-core --test integration crsf_sim::
```

Los failsafes del motor del DJI Neo tienen su propio banco (`cometa --firefight`), explicado en [primer-vuelo.md](primer-vuelo.md#comprobar-los-failsafes-sin-dron).

## Con ArduPilot y PX4 de verdad

`crates/core/tests/sitl.rs` prueba el driver con los programas oficiales de los dos autopilotos. Hay trece casos con ArduCopter 4.7.3 y siete con PX4 1.18.0. Despega, se mueve, aterriza, abre un menú en el aire, pone el seguro, agota la batería, se sale de la geocerca, corta el enlace, cancela un despegue, provoca otro rechazado y sube y vuela un plan. Los siete de PX4 pasan también con la 1.17, que devuelve el mando de otra manera.

Dos casos de ArduCopter empiezan con una vuelta a casa ordenada desde una segunda estación. Tras confirmar RTL, la prueba hace coincidir batería baja y salida de la geocerca. En uno, el vehículo debe volver y desarmar sin que Cometa envíe `NAV_LAND`. En el otro, la segunda estación interrumpe el retorno con Loiter y Cometa debe volver a pedir el aterrizaje. Se comprueba el tráfico MAVLink y el estado del vehículo. Estas pruebas no validan los umbrales de una batería real.

Hace falta Linux x86-64. Cada vuelo dura uno o dos minutos.

1. Para ArduCopter, una carpeta con [`arducopter`](https://firmware.ardupilot.org/Copter/stable/SITL_x86_64_linux_gnu/arducopter), con permiso de ejecución, y [`copter.parm`](https://github.com/ArduPilot/ardupilot/blob/master/Tools/autotest/default_params/copter.parm).
2. Para PX4, la carpeta `/opt/px4` de la imagen `px4io/px4-sitl:v1.18.0-amd64`.

```
export COMETA_SITL=/ruta/ardupilot COMETA_PX4=/ruta/px4/bin
cargo test -p cometa-core --no-default-features --test integration -- --ignored --test-threads=4 sitl::
```

Para probar la conexión a mano con un simulador SITL: **Conexión › MAVLink › Simulador SITL** (`udpin:0.0.0.0:14550`).

# Control manual y avisos · resultados locales

**Estado del incidente comunicado** · Abierto. Se reprodujeron fallos que pueden explicar parte de los síntomas. La captura no identifica el modelo, la compilación, la plataforma, la causa del sonido ni el primer punto de divergencia. Los ensayos se hicieron con eventos de interfaz, un receptor UDP en la misma máquina y audio de prueba. No se conectó ninguna aeronave.

[Volver al plan](README.md#p0-control-manual-por-teclado) · [Registro en el manual](../uso.md#teclas-y-registro)

## Qué cambió

| Caso | Antes o fallo inducido | Resultado exigido en la prueba |
| --- | --- | --- |
| Derecha, soltar, foco en botón y derecha de nuevo | La segunda pulsación devolvía 0. | El eje de la interfaz sigue la secuencia 1 → 0 → 1. El foco de edición de texto sí inhibe el control. |
| Salir del menú con la dirección mantenida | La dirección volvía a 1 sin una nueva pulsación. | 1 → 0 → 0 hasta soltar y volver a pulsar. Se cubren también mapa, foco, edición, cambio de mando y pérdida de autoridad. |
| Entrada del teclado caducada o cambio de fuente | Podía continuar una intención anterior. | Al caducar la muestra de teclado a los 250 ms se invalida la dirección anterior. Dos direcciones opuestas no cuentan como soltar todas las teclas. |
| Temporizadores del Neo vencidos a la vez | Con un hueco ya ocupado, seis mensajes periódicos agotaban la ventana. La orden de teclado devolvía `WindowFull`. | La primera trama recibida es la orden del piloto. La cámara mantiene las tres tramas por turnos y el mantenimiento deja tres huecos libres. |
| Se pierde una orden a la derecha con tráfico de vídeo | El receptor local deja de confirmar a partir del paquete perdido, aunque reciba los siguientes. | La misma secuencia se repara en neutro. Llega una nueva orden a la izquierda sin aumentar el contador de descartes del piloto. |
| Se solicita una imagen de referencia con la ventana ocupada | La petición manual podía esperar hasta medio segundo en el hilo de sesión. | Las peticiones pendientes se agrupan. Las tres muestras siguientes conservan su sitio y el receptor recibe una sola petición al volver a confirmar. |
| Vídeo entrante mientras se detiene el progreso del envío | Se fuerza la saturación de la cola del emisor local. | Llegan seis paquetes de vídeo sintético. De siete intentos de control, seis salen y uno se descarta. El indicador registra la cola llena. Recuperar el progreso no reactiva la dirección mantenida. |
| El receptor descarta paquetes fuera de orden y confirma uno por uno | Cada confirmación parcial dejaba entrar otra muestra y la cola volvía a llenarse indefinidamente. | El receptor acepta en orden las retransmisiones, la petición de vídeo pendiente y cuatro muestras posteriores de control. Una confirmación parcial permite enviar el aterrizaje sin recuperar la tecla mantenida. |
| Indicador de mandos tras un error | El pie trataba la última muestra como un envío válido incluso al rechazarla. | El pie y el visor comparten el motivo. Durante un fallo o una muestra vencida se dejan de dibujar ejes antiguos. Abrir F3 conserva tanto el motivo como el contexto del menú. |
| Retransmisión pendiente | Una muestra de control anterior podía repetirse después de soltar. | El receptor local recibe una muestra neutra en el reintento. El aterrizaje conserva su contenido. El despegue tiene un tratamiento específico. |
| Esc y otra tecla en el mismo ciclo | Al cerrar un diálogo con Esc y L, se encolaba también un aterrizaje. | Esc consume la acción de cierre en ambos órdenes. Se comprueban también F, T y Tab en capas distintas. |
| Despegue con origen ausente o GPS inestable | Algunas rutas del motor aceptaban el umbral mínimo aunque faltase el configurado. | Se comprueban origen, número de satélites y tiempo estable al encolar, al procesar y en los reintentos. La excepción sin GPS requiere confirmación específica en pantalla. El mando por sí solo no la concede. |
| Permiso de teclado interrumpido | El despegue podía seguir pendiente después de perder el foco. | En 14 casos se comprueban la muestra reciente, la ventana, las teclas físicas y su liberación antes del primer envío y durante los reintentos. Una interrupción exige repetir la confirmación. |
| Cancelación con una entrega aún pendiente en UDP | Un receptor sintético recibió otra orden de despegue después de perder el origen. | En el mismo escenario pasa de una repetición a cero. Si la ventana está llena se vuelve a revisar el estado antes de enviar. Para reparar el hueco de secuencia se usa una consulta de vídeo. |
| Datos de otra sesión o progreso antiguo | Un paquete ajeno podía renovar la antigüedad del enlace. | Se ignora sin modificar el reloj de recepción. Se prueban la primera secuencia, el desbordamiento del contador y las colas mixtas. |
| Calidad oscilante y pitidos | El vídeo podía degradar el indicador combinado de enlace. | Se registran motivos distintos para vídeo, enlace degradado y falta de respuesta. Las oscilaciones breves no reinician el sonido de forma continua. La pérdida de respuesta tiene prioridad. |

Las pruebas de transporte inspeccionan los datagramas en el receptor local. Cancelar un intento impide envíos posteriores de la aplicación. Un datagrama que ya ha salido puede estar en tránsito. Sigue pendiente determinar cómo trata cada firmware las retransmisiones con la misma secuencia. Ni el progreso del transporte ni un envío local demuestran ejecución física.

## Cómo interpretar F3

**Control y avisos** reúne hasta 128 cambios de control y 64 solicitudes de audio. Los tiempos se miden desde el inicio de la aplicación. La cabina y F8 muestran las interrupciones detectadas. Copiar o guardar el resumen permite comparar los dos grupos de eventos por su tiempo relativo.

- La entrada recoge la fuente, el foco, el bloqueo y si hay actividad en la interfaz y en el motor. Un cambio de ventana, menú o fuente puede obligar a soltar las teclas.
- El envío registra intentos, envíos aceptados por el sistema, descartes, errores y reintentos neutros. La antigüedad de la telemetría y la del último fotograma se registran por separado. La ejecución permanece como `execution=unknown`.
- El audio indica el motivo y el resultado de la solicitud, incluido si se silenció o falló. Una solicitud entregada al sistema no demuestra que sonara por los altavoces.
- Las nuevas trazas omiten pulsaciones concretas, texto libre, identificadores y coordenadas. **Limpiar** elimina el historial de la vista. Los archivos ya exportados se conservan.

## Repetir las comprobaciones sin equipos

Desde la raíz del proyecto, con las dependencias de desarrollo instaladas, ejecuta los siguientes grupos.

```sh
cargo test --locked -p cometa --bin cometa -- app::interaction::controls:: app::alerts::
cargo test --locked -p cometa --bin cometa -- neo_keyboard_takeoff sighting_feedback sightings_require_fresh
cargo test --locked -p cometa-core --lib -- drivers::neo::tests:: swudp::tests::
cargo test --locked -p cometa-core neo_uplink_
cargo test --locked -p cometa-core --test integration e2e_loopback::
cargo test --locked -p cometa-core --lib -- encounters:: frozen_capture
cargo test --locked -p cometa --bin cometa -- lessons:: guide_replay:: hiker_uses
cargo test --locked -p cometa-core --lib -- demo_guide::
```

[Regresiones de interfaz](../../crates/cometa/src/app/interaction/controls.rs) · [Audio](../../crates/cometa/src/app/alerts.rs) · [Motor](../../crates/core/src/drivers/neo.rs) · [Transporte](../../crates/core/src/swudp.rs)

## Interrupción del simulador

Se entregaron 600 pulsaciones de Espacio a egui, 100 por maniobra en dos condiciones. En todos los casos la guía se detuvo durante el mismo ciclo de entrada. Mantener o soltar la tecla no reactivó el ejercicio. Ninguna instancia tenía sesión de control de hardware.

| Condición en macOS, compilación de depuración | p50 | p95 | p99 | Máximo | Sin respuesta |
| --- | ---: | ---: | ---: | ---: | ---: |
| Simulador CPU | 0,028 ms | 0,040 ms | 0,058 ms | 0,120 ms | 0 de 300 |
| Simulador CPU con preprocesado concurrente de Visión | 0,028 ms | 0,052 ms | 0,105 ms | 0,139 ms | 0 de 300 |

El intervalo empieza al entregar el evento a egui y termina al comprobar la retirada de la guía. La segunda ejecución hizo cuatro pasadas de preprocesado sobre imágenes sintéticas RGB de 640 × 360 a 320 × 320. Quedan fuera la cola del sistema operativo, la presentación en pantalla, la inferencia completa, el rendimiento sostenido, la radio y la respuesta física.

### Fallos combinados

Las [pruebas de sesión](../../crates/cometa/src/app/interaction/lessons/seeded.rs) recorren 10.000 secuencias reproducibles en la interfaz, además de las del motor de simulación. Se cubren las 511 combinaciones no vacías de nueve interrupciones, tres ejercicios y seis intervalos. Los fallos incluyen pérdida de foco, cambio de mando, imagen caducada, falta de origen, intervención manual, pausa, menú, telemetría antigua y reloj regresivo.

Dos casos fallaron al incorporarlos. Una imagen reciente podía ocultar la caducidad de la telemetría, y una fecha futura se interpretaba como imagen reciente. Ambos interrumpen la guía. En la repetición de los 10.000 casos hubo cero reanudaciones espontáneas. Pruebas separadas cubren dos sesiones independientes, la recreación de la aplicación y telemetría ausente, negativa o no finita. Siguen fuera el cierre forzoso del proceso, el firmware y las colas de radio.

```sh
cargo test --locked -p cometa --bin cometa repeated_space_takeovers -- --nocapture --test-threads=1
cargo test --locked -p cometa --bin cometa lessons::seeded:: -- --test-threads=1
```

## Movimiento en el escenario local

El [banco de movimiento](../../crates/core/tests/guide_motion.rs) compara 84 casos a intervalos de 25 ms con el viento y las ráfagas del escenario. La cola de entrada del simulador añade 0, 50 o 150 ms. El banco reconstruye el centro de barrido desde la posición simulada, independientemente de lo que dibuja el mapa.

| Ensayo | Casos | Resultado observado |
| --- | ---: | --- |
| Sígueme sin interrupción | 3 | Separación de 7,749 a 8,878 m y desviación máxima de 0,420 m. |
| Sígueme sin respuesta al movimiento | 6 | La separación supera los 12 m tras 3,625 a 3,800 s. La guía termina en la primera lectura que lo detecta. |
| Vigilar | 3 | Desplazamiento máximo de 0,426 m respecto al punto inicial. |
| Buscar en 24 rectángulos | 72 | Desviación máxima de 0,545 m respecto al trazado, cero salidas observadas del centro de barrido y entre uno y tres puntos de batería simulada consumidos. |

En la revisión `34bef77`, el centro del barrido salía del rectángulo en los 72 casos y volvía a entrar. Se contaron 223 salidas, con un exceso máximo de 0,933 m. La guía de práctica ahora anticipa la frenada en los giros con la velocidad del simulador. Los umbrales de aceptación del banco se mantuvieron durante la corrección.

La cifra de cero salidas solo cubre esas 72 combinaciones y ese intervalo de muestreo. En los polígonos, los enlaces entre dos tramos pueden cruzar un entrante. El contorno de práctica no es una geocerca. Se prueban aparte el recorte de franjas, el orden inverso de los vértices, las formas inválidas, los instantes de entrada y salida y la revisión tras interrumpir. Estos ensayos no miden el enlace físico, la cámara ni el firmware de un equipo.

```sh
cargo test --locked -p cometa-core --test integration guide_motion:: -- --nocapture
cargo test --locked -p cometa-core --lib demo_guide::
cargo test --locked -p cometa --test integration guide_isolation::
cargo test --locked -p cometa --bin cometa session_edits
```

El ensayo de aislamiento revisa las rutas directas de la guía, el editor, la repetición y Visión, incluidos sus submódulos. Un cambio de Visión, sonido o interfaz podía volver a aplicar ajustes de pilotaje sin que el usuario los hubiera editado. Las pruebas verifican que la sesión en memoria y el reintento pendiente permanezcan intactos. La revisión de código complementa al receptor local. No cubre todas las llamadas transitivas ni expansiones de macros.

## Vídeo y Visión

Se generaron dos secuencias HEVC de 4 s a 20 imágenes por segundo con el clip de fauna incluido y el modelo YOLO26n RGB verificado. La compilación optimizada para Apple Silicon usó CPU. En los dos casos se preservó el flujo original y se grabaron los 80 pares de imágenes, sin errores de decodificación ni descartes. Los dos ensayos tienen distinta frecuencia de lectura del visor.

| Inicio y lectura del visor | Primera imagen durante la grabación | Pares sin instantánea del visor | Pares con marcas |
| --- | ---: | ---: | ---: |
| En frío, cada 50 ms | 60 ms | 68 de 80 | 10 de 80 |
| Vídeo ya en marcha, cada 16 ms | 24 ms | 0 de 80 | 78 de 80 |

Las imágenes recuperadas sin instantánea del visor no reciben telemetría ni detecciones inventadas. La diferencia entre ambas series no permite atribuirla solo al arranque. Estas comprobaciones son independientes del [ensayo de avisos por escena](../vision.md#ensayo-local-con-el-vídeo-incluido). No reproducen la sesión de campo.

Con el modelo de referencia en una carpeta temporal de modelos y ONNX Runtime disponible, las pruebas se pueden repetir en un entorno aislado.

```sh
(
  set -e
  base=$(mktemp -d)
  export COMETA_NO_AUDIO=1 COMETA_HOME="$base/home" COMETA_FLIGHTS="$base/flights"
  export COMETA_MODELS_DIR="$base/models" ORT_DYLIB_PATH="/ruta/a/onnxruntime"
  mkdir -p "$COMETA_HOME" "$COMETA_FLIGHTS" "$COMETA_MODELS_DIR"
  cp /ruta/a/yolo26n-coco.onnx "$COMETA_MODELS_DIR/"
  cargo test --release --locked -p cometa --bin cometa -- --ignored --nocapture --test-threads=1 rgb_model_on_bison_clip local_hevc_dual_recording
  python3 -B scripts/verify_flight_review.py --seconds 45
)
```

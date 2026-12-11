# Primer vuelo y seguridad

Guía de seguridad y de primer vuelo de Cometa. Describe lo que hace el código de la versión 0.5.0, no lo que se desearía que hiciera.

## Estado real, sin adornos

- El único verificado en campo es el DJI Neo, y solo en banca (dron en el suelo: enlace, vídeo, telemetría); no hay vuelo libre validado.
- **Todavía no hay un vuelo libre validado con Cometa.** Ningún failsafe se ha comprobado en el aire. Los descensos automáticos se han probado en el banco simulado (`--firefight`) y en tests de loopback, no volando.
- ATERRIZAR YA (aterrizaje forzado) está marcado en el código como no probado en vuelo, y la propia app lo dice al soltar el botón antes de tiempo: «no probado en vuelo».
- ELRS/CRSF se puede conectar, pero nunca ha corrido con hardware real. Betaflight y MAVLink figuran como «próximamente» en CONEXIÓN y no se pueden conectar desde la app (los drivers existen en el código, sin cablear). Ver [DRIVERS.md](DRIVERS.md).
- Los failsafes de Cometa son una ayuda, no una garantía. Cuando el enlace se pierde, la propia pantalla avisa: «el dron aplicará su propia acción (sin verificar)».

Si esto no te vale para tu caso, no vueles con Cometa: usa la app oficial del fabricante.

## Aviso legal y sentido común

- Cumple la normativa de drones de tu país y de tu zona (registro, categoría, zonas restringidas, altura máxima, seguros). Cometa no las comprueba por ti.
- Vuela siempre con línea de vista directa, lejos de personas, tráfico, edificios y cableado.
- El piloto es el único responsable del vuelo. Cometa se distribuye bajo GPL-3.0 **sin garantía de ningún tipo** (ver [LICENSE](../LICENSE)).
- Ten a mano el mando o la app oficial del fabricante como plan B. Cometa no los sustituye mientras no haya vuelo validado.
- Cuenta con que la ayuda del dron (frenado, estabilización, retorno propio) es del firmware del fabricante, no de Cometa.

## SEGURO: qué es y por qué siempre arranca activo

SEGURO (también «modo seguro, solo vídeo») significa que **Cometa no envía sticks al dron**. Ves vídeo y telemetría, pero no pilotas.

- Cometa **siempre arranca en SEGURO**, en cualquier modo de conexión. El estado no se recuerda entre sesiones.
- La única excepción es `--demo`, que no tiene dron: arranca sin SEGURO y el chip dice «SIMULADO».
- El flag `--dry` no hace nada (se conserva por compatibilidad); no hay forma de arrancar sin SEGURO por línea de comandos. `--headless` también arranca siempre en SEGURO y nunca manda mandos.
- Con SEGURO puesto: los sticks se sustituyen por neutro, DESPEGAR y VOLVER A CASA se rechazan, y ATERRIZAR / ATERRIZAR YA solo se aceptan si el dron informa de motores en marcha.
- Para armar: toca el botón SEGURO/ARMADO del raíl izquierdo, o desactiva «Modo seguro (solo vídeo)» en AJUSTES › Seguridad.
- Tras armar, el motor espera 0,25 s con los sticks en neutro y sin botones pulsados antes de dejar pasar los mandos. La pantalla muestra «CENTRA STICKS Y SUELTA BOTONES» o, si identifica el culpable, «SUELTA <botón>» / «CENTRA EL STICK …», siempre con «— 0,25 s para activar los controles». Lo mismo ocurre cada vez que el mando se reconecta o cambia de ranura.
- Si lo vuelves a poner en pleno vuelo (motores en marcha), pide confirmación «¿ASEGURAR EN VUELO?». Los sticks pasan a neutro hasta que vuelvas a armar; un aterrizaje en curso continúa.
- Si dejas SEGURO puesto con motores en marcha, el HUD avisa: «SEGURO ACTIVO CON MOTORES EN MARCHA — pulsa ATERRIZAR». Si mueves los sticks con SEGURO puesto, sale el aviso «SEGURO puesto: los sticks no se envían».

## Lista de comprobación antes de despegar

Hazla siempre, con el dron en el suelo y en SEGURO.

**Antes de salir**

1. Batería del dron y del mando cargadas. Hélices en buen estado y bien montadas.
2. Zona abierta, sin gente, con línea de vista y permitida por la normativa local.
3. Versión de Cometa actualizada (AJUSTES › Actualizaciones). No se puede actualizar con el dron conectado.
4. Revisa en AJUSTES › Seguridad los límites (batería, geocerca, GPS). Para un primer vuelo existe el perfil **primer-vuelo** en AJUSTES › Perfiles de vuelo: ganancia 0,35, batería de aterrizaje al 20 %, geocerca de 30 m de altura y 30 m de distancia con descenso al superarla.

**Con la app abierta (indicadores)**

| Qué comprobar | Dónde se ve | Qué esperas |
|---|---|---|
| Estado SEGURO | Chip de la barra superior | «SEGURO» |
| Enlace | Chip de enlace de la barra superior | «EN VIVO» en verde, con latencia/Hz/fps en el subtítulo; sin «ENLACE PERDIDO». Si la calidad es MALA, DESPEGAR se rechaza con «Enlace degradado» |
| Vídeo | HUD | Imagen en directo, sin banda «Vídeo detenido · pulsa K para recuperarlo» |
| GPS | Chip «N sat» y franja inferior | Al menos 12 satélites estables durante 10 s (valores por defecto) |
| Home point | Franja inferior, celda GPS (subtítulo «home»; «sin home» si falta) y el motivo bajo DESPEGAR | Fijado; sin él no hay VOLVER A CASA |
| Batería | Barra superior (% y voltios) | Por encima del límite configurado (12 % por defecto) con margen |
| Mando | Pestaña MANDO (F5) | «Mando conectado · XInput N». Si dice «MANDO MUDO» (franja inferior), abre MENÚ › MANDO: si Steam está abierto aparece CERRAR STEAM. Legion Space hay que cerrarlo a mano |
| Sticks y gimbal | Sticks: bloque inferior izquierdo. Gimbal: control GIMBAL del raíl derecho | Se mueven en pantalla al tocarlos (en SEGURO se ven pero no se envían) |
| Registro | Botón REGISTRO (F3) | Sin errores nuevos |

5. Recuerda dónde está cada acción antes de armar: DESPEGAR (T / Y), ATERRIZAR (L / B), ATERRIZAR YA (mantener F o Vista/Back 1 s, o el botón), REC (R / X), FOTO (P / A), y la tecla K si el vídeo se para.
6. Solo entonces desactiva SEGURO, suelta sticks y botones, espera a que desaparezca el aviso de centrar sticks o soltar botones y pulsa DESPEGAR.

## Despegue: compuerta de GPS y sesión sin GPS

DESPEGAR (botón, tecla T o botón Y del mando) se rechaza en este orden cuando falla algo. Cada rechazo muestra su motivo:

1. SEGURO activo.
2. Mando esperando neutro.
3. Sin enlace o control no listo (Wi-Fi, serie y autoridad concedida, con telemetría de menos de 4 s).
4. Batería igual o por debajo del límite de aterrizaje automático.
5. Sin home point.
6. Menos de 6 satélites, o menos de los mínimos configurados (12 por defecto).
7. GPS no estable durante el tiempo configurado (10 s por defecto).
8. Enlace en calidad MALO («Enlace degradado»).
9. Sin mando: conecta uno XInput o usa el teclado.

Ajustes en AJUSTES › Seguridad: satélites mínimos 0–20 (por defecto 12) y estabilidad 0–120 s (por defecto 10).

**Despegar sin GPS.** Si lo único que falta es GPS o home point, el botón se convierte en «DESPEGAR SIN GPS» y pide confirmación cada vez («¿ACTIVAR VUELO SIN GPS Y DESPEGAR?» la primera, «¿DESPEGAR SIN GPS?» después). El diálogo avisa de lo que pierdes:

- No hay VOLVER A CASA.
- La distancia de la geocerca no protege.
- La confirmación vale solo para esa sesión: nunca se guarda y, al reiniciar, vuelve a pedirse. No existe interruptor en AJUSTES para dejarlo permanente.

El botón Y del mando **nunca** despega sin GPS: responde «sin GPS se despega desde la pantalla».

Matiz: la compuerta de la pantalla es más estricta que la del motor. El texto de AJUSTES dice que de 6 a 11 satélites «solo avisa», pero el botón de pantalla rechaza cualquier cifra por debajo del mínimo configurado. La exigencia del home point está solo en la comprobación de la pantalla. Y el mensaje de rechazo escribe «10 s» fijo aunque cambies la estabilidad.

El motor reintenta la orden de despegue cada 0,6 s durante un máximo de 4 s.

## Failsafes: disparador, acción y valores por defecto

Valores en AJUSTES › Seguridad salvo indicación. Todos los descensos automáticos son un **stick de gas mínimo sostenido** (hasta 15 s), no una orden de aterrizaje del dron ni un retorno. Ninguno se activa con SEGURO puesto.

| Failsafe | Disparador | Acción | Por defecto |
|---|---|---|---|
| Enlace degradado | Más de 4 s sin datos del dron | Sticks a neutro y aviso «ENLACE PERDIDO · sin datos N s — el dron aplicará su propia acción (sin verificar)» | 4 s (fijo) |
| Descenso por enlace | Más de 8 s sin datos, sin SEGURO, sin aterrizaje en curso y sin que el dron conste en tierra | Descenso automático por gas mínimo, hasta 15 s | 8 s (fijo) |
| Batería baja | Carga igual o por debajo del límite, volando, sin SEGURO | Aterrizaje automático. El HUD avisa «BATERÍA N% — ve pensando en volver» 15 puntos por encima del límite y «BATERÍA BAJA N%» 5 puntos por encima. También impide despegar por debajo del límite | 12 % (rango 5–40) |
| Geocerca | Altura o distancia al home por encima del límite | Solo registra «[geo] fuera de límite» en el log, sin aviso en pantalla | 60 m de altura, 60 m de distancia (rangos 10–120 y 10–200) |
| Geocerca con descenso | Interruptor «Descender fuera de la geocerca» activado y límite superado un 20 % (p. ej. 72 m con 60 m) | Descenso automático. La distancia exige GPS y home | Desactivado. Los perfiles primer-vuelo y fauna lo activan; bosque no |
| Pérdida del mando | Gamepad desconectado | Sticks a neutro, aviso «¡MANDO DESCONECTADO!» y vibración. **El teclado sigue activo** como respaldo | Siempre activo |
| Dron mudo en tierra | Motores parados y más de 20 s sin datos | Cierra la sesión: «El dron no responde (¿apagado?)» | 20 s (fijo) |

Reglas comunes de los descensos automáticos:

- **Cancelables por el piloto**: gas por encima de 0,25 cancela y muestra «DESCENSO CANCELADO — throttle arriba».
- Terminan cuando los motores se apagan tras haberlos visto en marcha, o a los 15 s. Si a los 15 s los motores siguen, aparece «DESCENSO SIN TERMINAR — motores en marcha: baja con el stick».
- Si cancelas el aterrizaje por batería, la cancelación caduca cuando la carga cae 4 puntos más o llega al 6 %, y el descenso se rearma.

Limitaciones a tener presentes:

- La pérdida del mando hace sticks a neutro, pero el teclado sigue enviando órdenes. No es un estado seguro por sí mismo.
- La vibración se manda al mando que acaba de desaparecer, así que puede no notarse.
- Con ELRS/CRSF solo hay: sticks al centro y canal ARM abajo con SEGURO, ATERRIZAR (que solo mantiene el gas al mínimo) y corte de sesión si el módulo calla 3 s. No hay geocerca ni aterrizaje por batería. Además, en el código el cambio de SEGURO a mitad de sesión ELRS no llega al driver (la sesión mantiene el valor con el que se creó). Sin verificar con hardware real: no confíes en él.

## ATERRIZAR YA

Aterrizaje forzado. Una sola acción con tres disparadores:

- Mantener 1 s el botón ATERRIZAR YA de la pantalla («MANTENER 1 s»; solo se habilita con motores en marcha).
- Mantener 1 s la tecla **F**.
- Mantener 1 s el botón **Vista/Back** del mando.

Se dibuja un anillo de progreso mientras mantienes. Si sueltas el botón antes, sale «Mantén ATERRIZAR YA 1 s · no probado en vuelo»; con la tecla F, «Mantén F 1 s para aterrizar ya»; con Vista no sale aviso.

Qué hace: envía las órdenes de aterrizaje forzado y confirmación, y empieza el descenso por gas mínimo. No necesita sticks en neutro ni control listo (el botón Vista del mando sí necesita que haya pasado la espera de 0,25 s en neutro y que no haya menú ni diálogo abierto; el botón de pantalla y la tecla F no); sí necesita sesión activa y, con SEGURO puesto, motores en marcha.

Qué no es: no está validado en vuelo (así lo indica el propio código). Trátalo como el último recurso, no como el plan principal. El aterrizaje normal (ATERRIZAR, tecla L o botón B) usa el mismo descenso por gas mínimo sin necesidad de mantener pulsado.

Los botones del mando se ignoran con el menú o un diálogo de confirmación abierto. Si hay un diálogo, ciérralo antes (Esc) o usa el botón de pantalla.

## VOLVER A CASA (RTH)

Solo existe el botón de pantalla; no tiene tecla ni botón de mando. Se rechaza con SEGURO, sin enlace, sin home point o mientras los mandos esperan el neutro (0,25 s). Si se puede, pide confirmar «¿VOLVER A CASA?» («VOLVER Y ATERRIZAR»). Sin GPS no está disponible. Como el resto, no se ha probado en vuelo.

## Banco de pruebas de failsafes: `--firefight`

Comprueba la lógica de los failsafes sin dron, sin Wi-Fi y sin ventana:

```
cometa.exe --firefight
```

Ejecuta 5 casos contra el motor real (ENLACE, BATERÍA, MANDO, VÍDEO y GEOCERCA) con un enlace cerrado y un mando simulado, imprime PASS o FAIL por comprobación y termina con `Resumen: N/5 casos PASS`. Código de salida 0 si todo pasa, 1 si algo falla. En el banco los límites son batería 12 % y geocerca 60/60 m.

Para qué sirve y para qué no:

- Sirve para detectar regresiones de lógica entre versiones. Compruébalo tras actualizar.
- **No es una prueba de vuelo.** No toca radio ni hélices. El caso MANDO no ejercita la vibración real ni el aviso en pantalla. El caso VÍDEO cubre el aviso de vídeo parado (más de 1,5 s) y la petición automática de keyframe, que no es un failsafe de vuelo.
- En Windows el exe es de subsistema GUI: la salida solo se ve redirigiéndola (por ejemplo `Start-Process -Wait -RedirectStandardOutput salida.txt`).

## Pruebas sin riesgo

- `cometa.exe --demo`: sesión simulada sin dron, para aprender la interfaz. Los botones no mandan nada a ningún aparato. No valida el vídeo real ni el decodificador del dron.
- Primer contacto con el dron real: déjalo en SEGURO, en el suelo y sin hélices si es posible. Comprueba enlace, vídeo y telemetría antes de pensar en armar.
- Antes de cualquier vuelo real, acuérdate de que aún no existe un vuelo libre validado.

## Qué hacer si algo va mal

1. Suelta los sticks, mantén la calma y mantén la línea de vista.
2. ATERRIZAR (L / B). Si no responde, ATERRIZAR YA (mantener 1 s).
3. Si pierdes la pantalla o el enlace, usa el mando o la app oficial del fabricante. El dron aplicará su propia acción: Cometa no la controla.
4. Si el vídeo se para, pulsa K. Si sigue parado, no sigas volando a ciegas.
5. Al terminar, guarda el diagnóstico (REGISTRO › GUARDAR o AJUSTES › Acerca de › COPIAR DIAGNÓSTICO) y abre un issue en el repositorio. Revisa antes el texto copiado por si incluye datos que no quieres publicar.

Más información: [README](../README.md), [DRIVERS.md](DRIVERS.md) y [CHANGELOG.md](../CHANGELOG.md).

# Banco USB

Revisa en la mesa una controladora Betaflight por USB, en macOS o Windows. Desde la **2.3.2**, **Conectar** mide el nivel sin escribir en la placa. La única operación que puede modificar la configuración es la [calibración del acelerómetro](#calibrar-el-acelerómetro), con dos confirmaciones. El banco no mueve motores, no borra la memoria ni actualiza el firmware.

> **Quita las hélices, no armes el dron y empieza sin batería.** Cometa no bloquea el armado. Antes, lee las [normas de seguridad de Betaflight](https://betaflight.com/docs/wiki/guides/current/Safety) (en inglés).

Las comprobaciones de perfil comparan la placa con un **Meteor75 Pro P1 / HD** (Betaflight 4.5.3, placa `BETAFPVG473`); otras revisiones pueden ser distintas. El banco se ha probado con datos grabados y placas simuladas. **La calibración solo se ha probado en simulación.** Que no haya nada por revisar no demuestra que el dron esté listo para volar.

![Banco USB con el dibujo de la placa y el resumen de comprobaciones](img/app/bench-es.webp)

## Practicar sin conectar una placa

Abre **Conexión › Simulador › Banco sin placa** antes de iniciar el simulador. Hay cuatro casos ficticios del Meteor75 Pro. Lee el gas antes de perder el enlace, durante la pérdida y al recuperarlo. Decide si la prueba se ha superado en la mesa, ha fallado o ha quedado sin concluir. La explicación indica qué dato permite distinguirlos.

Los casos usan valores fijos que se comprueban con el evaluador de Cometa. El ejercicio no abre puertos, no transmite órdenes y no añade resultados al informe del banco. Los aciertos se olvidan al cerrar. Para comprobar una placa hace falta su propia prueba.

## Conectar

1. Cierra Betaflight Configurator: solo un programa puede usar el puerto.
2. Sal del simulador y desconecta cualquier dron.
3. Quita las hélices, desconecta la batería y apaga la emisora. Deja la placa plana y enchufa solo el cable USB de datos.
4. Ve a **Conexión › Betaflight**, elige la **Placa** y pulsa **Conectar**. La lista no abre ningún puerto.

Cometa pregunta primero si es Betaflight con API MSP 1.46 a 1.49. Si no lo confirma, se para sin leer nada más.

El dibujo de la placa se inclina como la de verdad, con **Cabeceo** (positivo con el morro arriba), **Alabeo** y **Rumbo** debajo. Abajo están las cinco partes. Mientras estás en esta página, los botones de vuelo del mando no actúan. **Desconectar** cierra el puerto y borra las lecturas de la pantalla; lo que hayas guardado sigue en tu ordenador.

## Comprobar el nivel

Apoya el dron en una superficie nivelada. Comprueba que el plano de los motores quede horizontal y que el cable USB no tire de la placa. En **Resumen › Acelerómetro**, deja el dron quieto y espera a que las lecturas sean estables durante dos segundos. Los límites se aplican al valor absoluto de cada eje.

| Alabeo y cabeceo | Qué hacer |
|---|---|
| Menos de 1° en ambos ejes | No hace falta calibrar. |
| De 1° a 3° en al menos un eje, sin superar 3° en ninguno | Repite la medida y comprueba el apoyo antes de decidir si calibras. |
| Más de 3° en cualquiera de los ejes | La calibración queda bloqueada. Revisa el apoyo, el montaje y la orientación de la placa. |

### Si el dron se desvía al soltar las palancas

Anota el alabeo y el cabeceo. Gira el dron media vuelta sobre la misma superficie y repite la medición. Si un eje cambia de signo, comprueba la pendiente y el apoyo. Si conserva el desvío, revisa el chasis, la placa y la referencia del acelerómetro.

## Calibrar el acelerómetro

Solo se admite la placa `BETAFPVG473` (`SG47`) con Betaflight 4.5.3, API 1.46 y MSP v2. La placa debe estar desarmada, sin batería, sin señal de la emisora y con lecturas coherentes del acelerómetro y del giroscopio. Si hay una prueba de ejes, una prueba de failsafe o una descarga de la caja negra en curso, espera a que termine.

1. En **Resumen › Acelerómetro**, marca la casilla solo si has quitado las hélices, desconectado la batería y apagado la emisora. Comprueba el plano de los motores y deja el cable holgado.
2. Pulsa **Calibrar…** y lee el aviso. Betaflight guardará la posición actual como referencia horizontal y pondrá a cero los ajustes finos de alabeo y cabeceo.
3. Para confirmar por segunda vez, pulsa **Calibrar y guardar**. El diálogo caduca a los 30 segundos. Si la ventana pierde el foco o dejan de cumplirse las condiciones, se cancela la confirmación.
4. Mantén el dron quieto y conectado. Cometa cancela el envío si alguno de los ajustes finos ya tiene un valor distinto de cero o no se puede leer. Vuelve a comprobar la identidad de la placa, la alimentación, el estado de armado y los sensores antes de enviar la orden una sola vez. Después espera dos segundos y vuelve a medir el nivel.

**Nivel verificado** significa que ambos ejes se han mantenido por debajo de 1° en la nueva medición. Comprueba los seis movimientos en **Ejes** antes de desconectar. Si persiste el desvío, revisa el apoyo y el montaje. Si Cometa no puede verificar el resultado, la placa podría haber guardado la calibración. Revisa la placa antes de volver a intentarlo. Cometa no repite la orden al reconectar.

## Resumen

Dice cuántas cosas hay que revisar, con la explicación de cada una. Si no hay ninguna, dice una de estas tres:

- **Lo comprobado, bien**: queda algo en **Sin comprobar**, como lo que necesita la emisora, la batería o la prueba de ejes.
- **Todo en orden**: se ha comprobado todo, incluidos los ejes, y está bien.
- **Faltan datos**: la placa no contesta a algo, o el dato es antiguo, y no se puede dar por bueno.

Lo correcto se pliega en **Comprobaciones bien**. Cometa distingue la configuración de failsafe y el resultado de la prueba. Si la prueba queda sin concluir, aparece un aviso aunque la configuración coincida. Si falla, **Fallo anterior sin resolver** se mantiene hasta superarla, incluso si cancelas el siguiente intento. Mientras Cometa siga abierta y pueda identificar la misma placa, también lo recuerda al desenchufar y volver a conectar el USB. Al cerrar Cometa se pierde ese historial. Guarda el informe antes de desconectar.

| Comprobación | Qué se espera |
|---|---|
| Firmware y placa | Betaflight 4.5.3 y `BETAFPVG473` |
| Sensores | Giroscopio y acelerómetro, sin barómetro, brújula ni GPS |
| Ciclo y carga | 280 a 340 µs, carga por debajo del 70 %, sin errores I2C |
| Temperatura del procesador | Por debajo de 70 °C |
| Banderas de armado | En la mesa son normales, entre otras, `RXLOSS` (sin emisora) y `DSHOT_TELEM` (sin batería). `CLI` se quita desenchufando y volviendo a enchufar |
| Reposo | Menos de 1° por eje como referencia de diagnóstico, 1 G y giroscopio quieto |
| Canales del receptor | Entre 885 y 2115 µs, y sin avisos en **Receptor** |
| Señal del receptor | La placa recibe la emisora. Su cifra (RSSI) no es la calidad del enlace: esa es el LQ, que se mira en la emisora |
| Batería | Sin ella, **Sin batería, solo USB**. Con ella, 1S, 3,7 V o más y ningún aviso de la placa |
| Corriente en reposo | Menos de 0,3 A. Solo se mira con la placa desarmada y si tiene medidor |
| ESC y DShot | Contestan todos y pierden como mucho el 1 % de las tramas. Sin batería, si no dan ninguna señal o si la has cambiado sin reiniciar la placa, queda en **Sin comprobar** |
| Caja negra | Lista y con menos del 75 % usado |
| Modos | `ARM` AUX1 1700–2100, `ANGLE` AUX2 900–1300, `HORIZON` AUX2 1300–1700, tortuga AUX3 1700–2100, `BEEPER` AUX4 1700–2100 |
| Receptor y puertos | CRSF en `UART3`, `VCP` para MSP. Avisa si `TELEMETRY` está apagada; falla con `RX_MSP` |
| Failsafe configurado | `DROP` con 1,5 s |

Si cambias la batería con la placa aún encendida, Cometa deja los ESC sin comprobar. Para reiniciarla, desconecta tanto la batería como el USB. Mantén las hélices quitadas durante todo el trabajo de banco.

Con otra placa Betaflight, lo que es propio del perfil pasa a **Sin comprobar**. En **Lecturas**, un guion es un dato que la placa no da.

Si sale **El dron está armado** o **La placa desarmada indica giro de motor**, para y quita la batería sin acercar las manos a las hélices.

- **Guardar el informe** crea un `.md` y un `.json` donde elijas. Guárdalo al acabar las pruebas y antes de desconectar: lleva también lo que se ha visto en **Receptor** y en **Failsafe**, y lo que no. El identificador de la placa y el número de serie USB van enmascarados. Aun así, repásalo antes de compartirlo.
- **Buscar versiones nuevas** consulta GitHub solo al pulsarlo y guarda la respuesta 24 horas.
- Al final, **lecturas pedidas** y **rechazadas**: las rechazadas deben ser 0. Son las que Cometa no deja salir por no estar en su lista de lecturas permitidas.

## Ejes

Comprueba que la placa gira hacia donde toca. Sin batería y con la placa plana, pulsa **Empezar la prueba** y haz los seis movimientos: inclinar a la derecha y a la izquierda, subir y bajar el morro, girar a la derecha y a la izquierda. La silueta naranja indica el movimiento. Inclina unos 25° o gira unos 30° y mantén la posición hasta que se marque el paso. El mínimo es de 18° al inclinar y 20° al girar.

Cuando veas **Vuelve al centro**, deja el dron plano y quieto medio segundo. Entre los dos giros, vuelve también al rumbo inicial siguiendo la indicación azul. Espera al siguiente gesto antes de girar a la izquierda. Los 12 segundos de cada paso empiezan después de esa pausa.

El aro muestra los seis resultados y el arco inferior sigue tu movimiento. A la derecha de cada fila aparece el máximo en el sentido pedido. Si se mueve otro eje o va al revés, debajo del paso verás el eje y el ángulo que se midieron al detectar el problema. Pulsa **Guardar el informe** al terminar para conservar el detalle.

Con la batería puesta no empieza. Si la conectas a medias, o si la placa se arma o deja de contestar, sale **Prueba interrumpida**: mira qué ha pasado y empieza de nuevo.

- **Responde bien**: gira hacia donde toca.
- **Responde al revés** o **Se mueve otro eje**: revisa la orientación de la placa en Configurator antes de volar.
- **Solo se ha movido…** o **No se ha visto claro**: en 12 segundos no se ha visto el movimiento entero. No es un fallo: repite la prueba más despacio.
- **Sin respuesta**: sale al pulsar **No responde, saltar**. Úsalo solo si mueves la placa y el dibujo no cambia.

## Receptor

**Sin confirmar** significa que hay canales, pero la placa aún no indica el estado del enlace. Las barras atenuadas pueden mostrar valores anteriores a una pérdida de señal.

Muestra los canales y las dos palancas. Sin emisora dice **No llega la emisora**, y es normal. Con una enlazada, cada barra tiene que seguir a su palanca o interruptor.

Lleva alabeo, cabeceo y guiñada hasta los topes y suéltalos; el gas, abajo. La línea naranja de cada barra es el recorrido visto. En **Palancas** está de dónde a dónde ha ido cada una, dónde descansa y cuánto tiembla. Solo cuentan las lecturas con enlace, y debajo dice cuántas son.

Cometa avisa si:

- una palanca suelta descansa a más de 10 µs del centro;
- una palanca tiembla 8 µs o más estando quieta;
- el gas, si lo has movido, no vuelve a bajar hasta lo que la placa pide para armar;
- el enlace se corta y vuelve solo.

Si una palanca suelta sigue **sin ver en reposo**, descansa lejos del centro o no para quieta: revísala también.

Los tres primeros avisos se quitan solos al corregirlo en la emisora. **Medir de nuevo** borra todas estas medidas, que son de Cometa y no de la placa, y empieza de cero.

Son medidas en la mesa: no dicen nada del alcance. Para eso, mira en la emisora la [potencia y la calidad de la señal](https://www.expresslrs.org/info/signal-health/) (en inglés), que no son lo mismo.

Para probar un **mando** sin la placa, desconecta el banco y abre **Conexión › BETAFPV › Probar el mando sin transmitir**.

## Failsafe

El resumen dice cómo está configurado el failsafe; esta prueba mira qué hace la placa cuando pierde la emisora. La [guía de Betaflight](https://betaflight.com/docs/wiki/guides/current/Failsafe) (en inglés) explica sus dos fases.

Sin hélices, con la placa desarmada y el gas abajo, pulsa **Empezar la prueba** y sigue los pasos. **No subas el gas en ningún momento.**

1. **Enciende la emisora.** Hay 60 segundos para que llegue el enlace. Si el receptor es ExpressLRS, enciéndela antes de enchufar la placa: tras un minuto sin enlace, abre su Wi-Fi y hay que volver a enchufarla.
2. **Apágala** sin tocar las palancas. La placa tiene 30 segundos para notarlo. Un interruptor de failsafe no vale.
3. **Espera** mientras Cometa mira el gas. Tiene que bajar solo, al menos 50 µs, y quedarse en 1050 µs o menos. Con la palanca abajo también se ve: sin señal, Betaflight lo lleva a 885 µs si no le has puesto otro valor.
4. **Vuelve a encenderla.** Hay 60 segundos para recuperar el enlace.

La prueba termina de una de estas maneras:

- **Superada en la mesa**: se ha visto la pérdida, la bajada del gas y la vuelta del enlace.
- **El failsafe ha fallado**: el gas se queda arriba, o la señal cae a cero y el receptor sigue mandando canales. No vueles hasta arreglarlo y superar la prueba.
- **Sin concluir**: falta algo por ver, y dice qué. No es un aprobado. Pasa, por ejemplo, si el gas ya no puede bajar más, si la placa deja de contestar o si no nota la pérdida. En este último caso, si la emisora estaba apagada, no vueles.

Debajo se marca qué se ha **Visto**, qué queda **Sin ver** y qué está **Mal**. **Motores en vuelo** queda siempre sin ver: desde la mesa no se puede.

Es una prueba en la mesa: no sustituye a probar el failsafe de tu equipo según su fabricante.

## Caja negra

El banco avisa a partir del 75 % ocupado e indica cuánto espacio queda. Con la memoria llena no caben más datos. Descarga y comprueba la copia antes de borrar la memoria en Betaflight. Cometa no la borra.

**Descargar la caja negra** copia la memoria a un archivo `.bbl` de tu ordenador y lo relee para comprobar su SHA-256. La placa no se borra. Durante la descarga no se hacen lecturas en vivo, así que acaba antes la prueba de failsafe. Puedes cancelarla. Al terminar lista los vuelos con fecha (o **Sin fecha**), voltaje y tamaño.

No se puede con la placa armada, con la memoria vacía, con más de 256 MiB usados o con un firmware sin MSP v2. Cometa pregunta a la placa si sigue desarmada al empezar, tras cada bloque y antes de guardar el archivo. Si se arma, no contesta o se desenchufa, para y no guarda nada.

## Comparar registros sin placa

En la versión en desarrollo, sal de F9 y desconecta el equipo. Abre **Conexión › Simulador › Blackbox**. Puedes trabajar con una copia local que tengas permiso para usar. Esta pantalla no abre el puerto USB ni escribe en la placa. Si se cortó un enlace en vuelo, consulta [cuándo se desbloquean las prácticas](autopilot.md#con-un-equipo-conectado).

Con el simulador bloqueado y sin enlace puedes seguir abriendo archivos y recorriendo las gráficas. El ejemplo y **Simular los mandos** desaparecen.

Si el intento de conexión falló, abre **Conexión › Simulador**. **Cerrar el aviso para practicar** retira el aviso si ya no hay una sesión abierta. **Cerrar la conexión fallida** aparece si queda una sesión detenida o en error y no hay indicios de vuelo. Ninguno de los dos botones borra registros ni resuelve un corte pendiente en vuelo.

1. Pulsa **Ejemplo de 12 s** para empezar sin archivo. La línea naranja es un registro sintético con 150 ms de retraso en el movimiento y medio segundo sin lecturas de esos sensores. La azul discontinua es la respuesta del modelo. Pulsa **Alinear** y comprueba que recupera +150 ms. El hueco permanece vacío.
2. Usa **Abrir registro** con el ratón, la pantalla táctil o **Intro** para elegir un `.bbl`, `.bfl` o `.csv` de [Betaflight](https://betaflight.com/) 4 o posterior. Elige la sesión si aparecen varias. Solo se ofrecen los canales disponibles. Mueve el cursor, reproduce a 0,25×, 1× o 2× y pulsa **Ir a la mayor diferencia** para revisar un pico.
3. Para ensayar un tramo con sus mandos, sitúa el cursor al comienzo, elige **Angle** o **Acro** y pulsa **Simular los mandos**. Se necesitan alabeo, cabeceo, guiñada y gas. Si falta un mando o hay un corte, la simulación se detiene. Pulsa **Siguiente tramo con mandos** para situarte después del corte e iniciar otro ensayo. Si hay cortes breves puedes elegir **Mantener el último mando en cortes de hasta 200 ms**. Es una suposición del modelo. El visor indica el tiempo cubierto así y deja huecos en las dos curvas. Si el intervalo supera 200 ms, el ensayo siempre se detiene.
4. Si acabas de [practicar con el Meteor75 en un mapa](mapas.md#meteor75-en-una-calle-guardada), **Último ensayo** abre esa práctica. Con un archivo abierto, **Comparar con el último ensayo** coloca el inicio de la práctica en el cursor. Puedes olvidarla desde la pantalla de entrada.

**Cómo leer la gráfica.** Amplía 15, 5 o 1 segundo alrededor del cursor. Las flechas desplazan la ventana medio tramo. La escala, la diferencia media absoluta y el pico se calculan sobre el tramo visible. Solo se comparan datos comunes. Los huecos quedan fuera y la media se pondera por tiempo. Pulsa **Todo** para recuperar el registro completo.

**Corriente, motores y desarme.** Un `.bbl` o `.bfl` enseña también la corriente, las órdenes máxima y mínima enviadas a los motores y el motivo del desarme. Los porcentajes representan órdenes. Para conocer las revoluciones hay que consultar la telemetría de los motores. El gráfico no mide el empuje. El motivo sale en ámbar si no lo decidió el piloto, por ejemplo por un failsafe o un despegue descontrolado. Si la sesión pasa de 3 minutos puede faltar. Con un CSV no salen: la corriente que exporta `blackbox_decode` no es fiable con Betaflight 4.

**Gas bajo con ejes cerca del centro.** Pulsa **Ir al tramo** para revisar la diferencia sostenida más larga entre órdenes de motor. El lector compara bloques de 100 ms con al menos 20 muestras completas y telemetría de los cuatro motores. Durante al menos cuatro bloques consecutivos, la misma pareja debe recibir las órdenes medias más alta y más baja, separadas por diez puntos porcentuales o más.

El gas tras la curva debe estar por encima de cero y por debajo del 20 %, los tres ejes del mando dentro del 2 % del centro, la velocidad de giro de cada eje dentro de ±20°/s y la aceleración entre 0,8 y 1,2 g. La búsqueda termina al faltar datos de tiempo o superar 2 g. El dron podría seguir apoyado. Estas órdenes por sí solas no indican posición, dirección de deriva ni avería de un motor.

**Primer gas.** En algunos registros binarios de Betaflight 4.5.3, el lector puede estimar una inclinación equivalente antes de la primera subida de gas. Necesita un segundo estable con los mandos centrados, el interruptor de ANGLE activo, señal válida y consignas de giro constantes. También exige el formato sin alta resolución, ganancia de nivel conocida y una diferencia sostenida entre motores durante ese primer tramo a gas bajo. La estimación redondeada no permite conocer la deriva real ni ajustar el trim.

Pulsa **Preparar para el simulador** para conservar en memoria solo los dos ángulos y el número de registro. Abre **F9 › El Encinar › Meteor75, gas manual** y **F7 › Batería del simulador › Control de deriva**. **Usar en tierra** copia los ángulos y marca el inicio en el suelo. Revisa los valores y pulsa **Empezar**. **Quitar** descarta la referencia guardada y **Centro** pone los dos ajustes a cero. Nada se escribe en la placa.

**Motores.** Pulsa **Ir al tramo** para revisar el intervalo marcado. El lector compara las órdenes de cuatro motores con las rpm estimadas a partir de la telemetría DShot bidireccional y los polos declarados. Requiere un registro binario con rango 48–2047, acelerómetro y los cuatro canales de revoluciones. La numeración es la del registro.

- Antes del primer pico superior a 2 g, busca tres bloques consecutivos de 200 ms con movimiento moderado. Exige al menos 10 unidades más de mando en ambas mitades de cada bloque y más de 500 rpm menos de media en la segunda mitad.
- También señala al menos 0,3 s con orden máxima y menos de 10.000 rpm si el mismo motor alcanzó antes 20.000 rpm y ahora está por debajo del 35 % del máximo previo.

Solo se muestra el tramo más largo por motor y tipo de aviso. Son indicios para revisar la grabación. La ausencia de avisos no certifica el estado del equipo. Las lecturas dependen de la carga y de la telemetría. Desconecta la alimentación antes de revisar los motores y las hélices.

**Cortes en los mandos.** Las bandas ámbar marcan los intervalos entre mandos completos cuando faltan muestras o algún canal. Las flechas junto a **Inicio del corte** y **Fin del corte** recorren esos intervalos. Los dos botones llevan el cursor a la última lectura completa anterior y a la primera posterior. Puedes comprobar así qué datos hay a cada lado antes de simular. Un sensor puede seguir registrando datos dentro de la banda.

**Alinear** busca un movimiento compartido en el registro dentro de ±2 s, en pasos de 10 ms. Si la señal es ambigua, no cambia el ajuste. El desfase mueve toda la referencia, incluida la tensión. La correlación indica parecido entre movimientos. No mide la latencia de la radio. **Quitar desfase** restaura el reloj inicial.

**Qué simula.** El modelo del Meteor75 Pro parte de una batería virtual 1S llena, sin viento ni velocidad inicial. Usa los ángulos disponibles o empieza nivelado. Se compara la respuesta a los mandos. El banco mantiene fija la posición y anula la velocidad de traslación en cada paso para evitar caídas y estelas inventadas. La referencia termina cuando la batería virtual llega al 3 %. Los ángulos estimados por un exportador CSV se marcan como tales. Se da prioridad al cuaternión grabado cuando existe.

El modo elegido se aplica a todo el ensayo. Se usan las tasas ACTUAL del modelo, con 50 °/s al centro, exponencial del 45 %, 720 °/s para alabeo y cabeceo, 540 °/s para guiñada y un límite de inclinación de 60° en Angle. El archivo no cambia esos ajustes. Se reproducen las órdenes procesadas `rcCommand`. Si se invirtió la guiñada, las órdenes grabadas no permiten reconstruir hacia qué lado se movió la palanca física. Si cambiaste de modo durante el registro, compara cada tramo por separado.

Se oculta la tensión simulada si el registro supera 4,5 V o no contiene tensión positiva. El margen ayuda a comparar lecturas cercanas a la escala del modelo. No determina el número de celdas ni certifica el estado del dron o de la batería.

**Si el CSV no indica las unidades.** Conserva **Solo datos con unidades** salvo que conozcas el formato. El primer rango del selector corresponde a los tres ejes y el segundo al gas. En el formato clásico son ±500 y 1000–2000. Los datos crudos con `rc_command_scale=1000` usan ±1000 y 0–1000. En alta resolución se multiplican ambos por diez. La [app de Betaflight puede exportar en las unidades clásicas](https://github.com/betaflight/betaflight-app/pull/5739) incluso si el registro binario usa las nuevas. La elección manual solo completa información ausente. Algunas versiones de [blackbox_decode](https://github.com/betaflight/blackbox-tools/blob/master/src/blackbox_decode.c) cambian la escala de la tensión en voltios de registros 4.0–4.2 o de la salida en milivoltios. Cometa omite los valores cuando identifica esa ambigüedad. Para conservar la escala original, abre el binario.

**Límites y privacidad.** Hasta 256 MiB por archivo y 3 minutos por sesión, reducidos a unas 100 muestras por segundo. El visor lee grupos de ocho sesiones y mantiene los números originales al saltarse las que no puede leer. Distingue el límite de tiempo de la ausencia de un final válido. Los mandos que superan ligeramente su extremo se limitan y se cuentan. El formato binario no tiene suma de comprobación por trama. Incluso un registro que parece correcto puede contener errores sin detectar. Los fragmentos demasiado cortos para sincronizarse pueden quedar fuera.

Si un mando supera su límite en hasta cinco puntos porcentuales, el lector lo ajusta al extremo e indica cuántos valores limitó. Para el resto de lecturas fuera de rango, omite solo el canal afectado y cuenta la muestra en el aviso. Si no queda ninguna lectura, la muestra se omite entera. Un aviso de datos sin reconocer tras el cierre de un registro binario puede indicar que falta una cabecera. La lista solo puede contar las sesiones que ha reconocido.

El lector local descarta identificadores, cabeceras y posiciones. Al simulador solo llegan la orientación inicial y los mandos con sus intervalos. Cerrar el visor descarta la copia importada sin modificar el original.

## Si algo falla

- **No aparece la placa**: prueba otro cable. La lista solo enseña puertos USB de controladoras.
- **Puerto ocupado**: cierra Betaflight Configurator.
- **Se desenchufa**: Cometa espera 8 s y reconecta sola. Si no vuelve, desenchúfala y vuelve a enchufarla. Repite la prueba o la descarga que estuviera a medias.
- **La placa no confirma si está armada**: si el aviso no se va, desenchufa el USB y vuelve a enchufarlo. Hasta entonces no se puede hacer ninguna prueba guiada ni copiar la caja negra.

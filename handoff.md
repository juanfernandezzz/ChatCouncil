# HANDOFF PARA EL PRÓXIMO LOTE
(Hechos comprobados en la rama part-046 hasta el commit de este archivo. Lo posterior al merge, como la Release, la versión instalada y el sha del registro, va solo en el informe, según D60.)

## PART-049
- Commits: 5ec1aac (esperas y E-2 provocado), 9b1a255 (arreglo del flood y del reintento) y el de este archivo. Comprobación: git log --oneline 08744b9..HEAD.
- Causa de E-2 (D73), probada: con la cola de la ventana llena, Slint publica el árbol de AccessKit con Timer::single_shot(0) una vuelta más tarde, y UIA no ve «Tu pregunta». Rojo provocado: 3 de 5 (C:\cc-target\corridas49\rojo300) y 4 de 5 con el flood final (corridas49\rojo2).
- Arreglo (D74): Uia::esperar_nodos (lector.rs) espera la condición previa. Sondea cada 50 ms hasta 5000 ms, reintenta si un recorrido falla y la lectura usa ese recorrido. Anota «MEDIDO <n> ms»; al techo, la anotación de PART-048 y « · esperó 5000 ms». Lo usan E-2 (campo_medido), «enviar a todos: lector…», E-5 (pruebainterfaz.rs:854, sin tocar ese archivo) y E-6, que ahora espera «Más…» con alto después de volver al tamaño normal.
- La prueba nueva «E-2 provocado» queda como regresión (pruebaronda 130 comprobaciones). Su flood para en 8000 WM_NULL o al primer rechazo. En 5ec1aac llegaba a la cuota de 10000 (0x80070718) y atrasaba «la sonda no traba la captura» (ABAB en debug, C:\cc-target\b49\abA y abB).
- Uso normal: el campo aparece en UIA a 60-155 ms del cambio de etapa (mediana 133,5 ms; corridas49\temp).
- Pasadas sobre 9b1a255: 60/60 locales (corridas49\final2\resumen.txt, binario sha256 E4D6FB9A…5575) y repeticion.yml 47747372047, 47747399433 y 47747420100, 0 de 20 fallidas cada una. ci 47747332220 y 47747326260 en verde.
- Errores E-2 a E-6: E-2 cerrado por su causa; E-3 a E-6 sin reproducir en 120 pasadas con instrumentación (D71 1A).
- plannable: PART-047 y PART-048 completas como DETENIDAS; PART-049 completa; verify 702/0. El plan PART49 está en formato @PlannablePlan con el texto del lote, porque el formato literal no pasa verify.

## Pendiente
- En E-2 provocado, cuando la app repone la etapa antes de terminar la espera, esa vuelta no prueba el retraso: en gate2-dbg pasó 2 de 5 veces, con «etapa true» y el campo en el primer recorrido. La prueba pasa igual porque sí vio el campo afuera.
- Ramas remotas repeticion/* de PART-047 a PART-049 (incluidas 9b1a255, 9b1a255-b y 9b1a255-c): quedan; las borra Juan.
- Copias de perfiles en C:\cc-target\tmp: se dejan (Juan, «deja»).

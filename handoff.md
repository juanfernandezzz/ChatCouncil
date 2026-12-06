# HANDOFF PARA EL PRÓXIMO LOTE
(Hechos comprobados en la rama part-046 hasta el commit de este archivo. PART-048 queda DETENIDO en el paso 1 por su regla: E-2 no apareció en 60 corridas del runner ni en 45 secuencias locales. Sin merge, sin publicar, sin actualizar.)
- Commits de PART-048: 251889c (plan), 43e90ac (medición de E-2 y E-5), 00ef3f7 (medición de E-6) y el de este archivo. Comprobación: git log --oneline f0b8e27..HEAD.
- PR 33 sigue abierto. main 32fa383. Release 0.2.47. App real 0.2.45 con specs.json y diagnostico.on.

## Lo medido
- repeticion.yml: 43e90ac run 47625476642 20/20; 00ef3f7 run 47634831698 intento 1 20/20 (intento 2 cancelado por Code: chocaba con el artefacto del mismo nombre); 00ef3f7 run 47642820754 (rama repeticion/00ef3f7-b) 20/20. 60/60, todas 129/129, ninguna MEDICIÓN. Artefactos en C:\cc-target\corridas48\rep-*.
- Tanda local release, secuencias completas (autoprueba, pruebainterfaz 1 a 3, pruebaronda): C:\cc-target\corridas48\med (43e90ac) 14 en verde y la 15 con E-6; C:\cc-target\corridas48\med2 (00ef3f7) 30/30. 45 secuencias, ninguna MEDICIÓN.
- E-2 sobre a6ce473 fue 1/20 (run 47519308486); con la instrumentación, 0/60 en el runner y 0/45 locales. Con su tasa previa (1 en 60 en el runner, nunca local), 0 en 60 pasa una vez de cada tres: no es cierre.
- ci, todos en verde: 47625466245, 47625469094, 47625476657 (43e90ac); 47634821556, 47634825961, 47634831761, 47642820733 (00ef3f7); 47652215645 y 47652219471 (568837d, checks del PR 33).

## Errores
- E-2: sin reproducir con la anotación nueva. Lo que se sabe: el campo «Tu pregunta» es un componente condicional (ventana.rs:714, if root.etapa-pregunta && root.ancha). En Slint 1.18.1 (i-slint-backend-winit-1.18.1/accesskit.rs) el árbol de AccessKit se reconstruye con Timer::single_shot(0) (reload_tree y rebuild_tree_of_dirty_nodes), una vuelta después del cambio de propiedad. Eso permite que UIA no vea el campo un instante; el retraso real no está medido.
- E-5: 0 en 45 locales con la anotación nueva.
- E-3: 0 en 45 locales y 60 del runner. E-4 («perfiles», en autoprueba): 0 en 45 locales y en 9 corridas de ci; repeticion.yml no corre autoprueba.
- E-6 (nueva): «FALLA F1, F2 y F3 desde la página: dentro false/true/true; F2 gemini → claude; F1 → gemini; F3 abre el aviso: true» en corridas48\med\15\salida.txt, justo después de volver la ventana de 560 de ancho a su tamaño. No está en PART-046 ni 047. Con su anotación (00ef3f7): 0 en 30 locales y 40 del runner.

## Para seguir
- La instrumentación queda en la rama: si E-2, E-5 o E-6 vuelven, la anotación dice qué listó UIA y a los cuántos ms apareció el nodo, o qué respondió la página.
- Script de tanda: C:\Users\JUANFE~1\AppData\Local\Temp\claude\s\453329795424\scratchpad\tanda48.ps1 (-raiz, -rel, -n; se detiene en la primera falla; mantiene el sistema despierto y lo suelta al terminar). Con barras normales en las rutas si se lanza desde bash.
- Pendiente del paso 2: las 10 mediciones en uso normal del campo en UIA tras llegar a Pregunta.

## Pendiente
- Ramas remotas repeticion/43e90ac, repeticion/00ef3f7 y repeticion/00ef3f7-b: quedan; Juan las borra.
- Copias del perfil bajo C:\cc-target\tmp: se dejan (Juan, «deja»).

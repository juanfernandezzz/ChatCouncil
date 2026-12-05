# HANDOFF PARA EL PRÓXIMO LOTE
(Hechos comprobados en la rama part-046 hasta el commit de este archivo. PART-047 queda DETENIDO por su criterio de cierre: sin merge, sin publicar, sin actualizar.)
- Commits de PART-047: e654011 (plan), 54df570 y f3ebfbd (repeticion.yml), 9e8a50e (E-1), fb054cd (E-5, diagnóstico), 2fd09ec (fila oscura) y el de este handoff. Comprobación: git log --oneline main..HEAD.

## Cerrados
- E-1, caída del renderer: CAUSA de la prueba, no de la app. WebView2 escribe el volcado y recién después avisa ProcessFailed (doc. process-related-events). ABAB 30+30 con y sin GotFocus: de 2,6 a 10,9 s desde Page.crash, 0 tardías en los dos lados; GotFocus con panel oculto 0 veces. Las pruebas esperaban 20 s fijos. ARREGLO (9e8a50e): autoprueba y pruebaronda esperan el aviso con TECHO_EJECUTAR (90 s, ahora pub) y anotan MEDIDO; aserciones iguales. ROJO con el volcado demorado 40 s (procesos hijos de WebView2 suspendidos): autoprueba vieja 66/68, pruebaronda vieja 128/129. VERDE: 68/68 (aviso a 42.802 ms) y 129/129 (43.854 ms). Tanda: 30/30.
- Fila actual en oscuro (2fd09ec): borde 1 px #00FFFF, 13,59:1 contra #1C1C1C medido en la captura; en claro 0 píxeles distintos. Capturas: C:\cc-target\corridas47\tema.

## Sin causa (por esto no hay merge)
- E-2 (foco en publicar: Mayús+F10 «campo None» y «enviar a todos: lector… foco después «»»): repeticion.yml 0/20 sobre 32fa383 (run 47476466911) y 0/20 sobre f3ebfbd (run 47476494731). Tanda local: 30/30 OK en las dos.
- E-3 (Mayús+F10, la app no al frente): la prueba ahora anota quién tenía el frente (lector::quien_al_frente). No se repitió en 30 secuencias release.
- E-4 (autoprueba «perfiles», borrar datos sin respuesta en 90 s): no se repitió en 30 release ni en 60 debug. Borrado: 190 a 6.945 ms (release) y 0,2 a 17 s (debug). En el borrado de 6,9 s Defender (MsMpEng) estaba en 160 % de CPU; en el de 1,6 s, no (44 %); Defender pasa de 100 % en 4 % de las muestras. Correlación, no causa. Sin determinar si a los 90 s el borrado era lento o se perdió el aviso. Registro del evento: nada de Defender ni de disco en la ventana de sec2/rel-02.
- E-5 («Más… lleva el nombre del panel»): mismo título en la falla y en 63 aciertos («Gemini · Por pegar»). La prueba ahora dice qué leyó el lector. No se repitió en 30. Hipótesis sin probar: el lector lee justo después de achicar la ventana de 4000 a 800 px.

## Para medir
- Instrumentación sin commit: C:\cc-target\corridas47\ab3.patch (ab_log con CC_AB_LOG: borrado pedido/completo, que sigue anotando después de los 90 s; ProcessFailed; marcas de perfiles). Tanda: powershell -File tanda47.ps1 (scratchpad de la sesión) escribe resumen.txt y muestras.csv (ms, cpu, disco libre, MsMpEng, webviews).
- Tanda combinada: C:\cc-target\corridas47\t1 (30 secuencias, binario instrumentado sha 8441DB82…).

## Pendiente
- Ramas remotas repeticion/32fa383 y repeticion/f3ebfbd, y el worktree C:\cc-target\wt-32fa383: siguen; borrarlos pide la aprobación de Juan.
- Copias del perfil bajo C:\cc-target\tmp: 108 carpetas, 2.489,7 MB; esperan «borra» o «deja».
- La app real no se actualizó.

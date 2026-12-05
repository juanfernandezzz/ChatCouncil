# HANDOFF PARA EL PRÓXIMO LOTE
(Hechos comprobados en la rama part-046 hasta el commit de este archivo. El cierre de PART-047 queda DETENIDO: E-2 apareció en repeticion.yml sobre el HEAD final. Sin merge, sin publicar, sin actualizar.)
- Commits de PART-047: e654011 (plan), 54df570 y f3ebfbd (repeticion.yml), 9e8a50e (E-1), fb054cd (E-5, diagnóstico), 2fd09ec (fila oscura), 4f596eb (handoff anterior), a6ce473 (comentario SAFETY de quien_al_frente) y el de este archivo. Comprobación: git log --oneline main..HEAD.

## Cierre de PART-047 (D71.5): detenido
- Binario release de a6ce473, sin instrumentación: sha256 C683558761F10DB32ACF6F8DC8C10016FAD33B498FB00063B04E31A64AC55851 (C:\cc-target\b47f\rel).
- repeticion.yml sobre a6ce473 (rama repeticion/a6ce473, run 47519308486): 19/20. La corrida 16 dio 128/129 con E-2.
- Tanda final local con ese binario (C:\cc-target\corridas47\final\resumen.txt): 17 secuencias completas, todas en verde (autoprueba, pruebainterfaz 1 a 3 y pruebaronda con salida 0 y 0 fallas). Se detuvo en la 18 por la regla del lote cuando apareció E-2 en el runner.

## E-2, lo que dice la anotación (pruebaronda-16.txt, artefacto en C:\cc-target\corridas47\rep-a6ce473)
- FALLA «Mayús+F10 y la tecla de menú abren el menú de edición del campo: campo None (error None); Mayús+F10: clic en el campo false, tecla true, menú false; tecla de menú: clic en el campo false, tecla true, menú false».
- El recorrido UIA (Uia::nodos) terminó sin error pero no listó el CAMPO «Tu pregunta». Sin campo no hay clic, así que la tecla llega fuera del campo y no abre el menú.
- La app tenía el frente: la anotación de E-3 («frente: …») no aparece.
- La línea anterior, leída de Slint, dice «campo de la pregunta a la vista». La prueba siguiente (panel_oculto_no_toma_el_teclado), segundos después, sí encontró el campo por UIA en (764, 191).
- Causa según la anotación: en ese instante el árbol de accesibilidad que publica la ventana no tenía el campo que Slint ya mostraba, y la prueba lo busca una sola vez, sin esperar. No está probado si es un retraso del árbol UIA de Slint o un rearmado de la jerarquía; falta anotar los nodos que sí listó (cantidad y nombres) cuando no encuentra el campo. Sin rojo ni arreglo.

## Cerrados en PART-047 (sin cambios)
- E-1, caída del renderer: causa de la prueba (WebView2 escribe el volcado y recién después avisa ProcessFailed); arreglo 9e8a50e; rojo 66/68 y 128/129, verde 68/68 y 129/129.
- Fila actual en oscuro (2fd09ec): borde 1 px #00FFFF, 13,59:1.

## Sin causa todavía
- E-2: arriba. Antes: 0/20 sobre 32fa383 (47476466911) y 0/20 sobre f3ebfbd (47476494731); ahora 1/20 sobre a6ce473.
- E-3, E-4, E-5: no se repitieron (PART-047: 0/30; cierre: 0 en 17 secuencias locales).

## Para medir
- Instrumentación sin commit: C:\cc-target\corridas47\ab3.patch. Tanda: tanda47f.ps1 (scratchpad de la sesión) se detiene en la primera falla.

## Pendiente
- Worktree C:\cc-target\wt-32fa383: borrado (git worktree remove).
- Ramas remotas repeticion/32fa383, repeticion/f3ebfbd y repeticion/a6ce473: siguen; el hook block-dangerous-git bloqueó el borrado. Lo corre Juan: git -C C:\cc-repo push origin --delete repeticion/32fa383 repeticion/f3ebfbd repeticion/a6ce473
- Copias del perfil bajo C:\cc-target\tmp: se dejan (Juan, «deja»).
- La app real sigue en 0.2.45 con specs.json y diagnostico.on.

@PlannablePlan v0.1

ID=PART-049
PH=Paso 1 · corrección
SCN=SCN-049
OUT=Rojo provocado de E-2 y prueba de regresión «E-2 provocado»; esperas de condición previa (techo 5 s, tiempo anotado) en las pruebas de esa clase; 10 mediciones del retraso en uso normal; 60 secuencias locales y 3×20 corridas del runner sin fallas con el binario final.
DEP=[PART-048]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Cerrar E-2 por su causa y E-3 a E-6 como no reproducidos con instrumentación (D71 1A), sin funciones nuevas ni cambios en el código de la app.

CTX:
- SCN: Las pruebas de foco y de lector fallan de forma intermitente en release (E-2 a E-6). Hipótesis D73: leen UIA o el estado de la página justo después de un cambio de la interfaz, antes de que Slint publique el árbol de accesibilidad (Timer::single_shot(0)).
- D71, D73, D74. i-slint-backend-winit 1.18.1 accesskit.rs; crates/app/src/ventana.rs:714; crates/app/src/lector.rs (Uia::esperar_nodos); crates/app/src/pruebaronda.rs.

C:
- Solo cambian crates/app/src/pruebaronda.rs, crates/app/src/lector.rs, plans/PART49_PLAN.ai.md, MASTER_PLAN.md, PLAN_EVIDENCE.md y PLAN_STATE.md. Ninguna aserción cambia. El código de la app fuera del modo pruebaronda no cambia.

F:
- crates/app/src/pruebaronda.rs
- crates/app/src/lector.rs

T:
- pruebaronda debug y release; tanda local de 60 secuencias; repeticion.yml 3×20 en el mismo sha.

AC:
1. Con la provocación y sin espera, la consulta de «Tu pregunta» falla con «campo None (error None)» en al menos 3 de 5 intentos (rojo).
2. Con la espera, el mismo escenario provocado pasa 5 de 5 y anota «MEDIDO <n> ms».
3. Caso de falla: una espera de un nodo inexistente llega al techo y la prueba falla con su mensaje original más «esperó 5000 ms»; no pasa en silencio.
4. El diff de pruebaronda.rs no cambia ninguna aserción: solo antepone la espera a la lectura existente.
5. 10 mediciones en uso normal del retraso del campo en UIA, con mediana y máximo.
6. 60 secuencias locales y 3×20 corridas del runner, mismo sha, 0 fallas.

V:
- cargo fmt --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace; pruebaronda debug y release; tanda local; repeticion.yml.

DONE:
- AC 1 a 6 con su salida en PLAN_EVIDENCE.md; plannable verify sin errores; PR 33 en verde.

S:
- pendiente

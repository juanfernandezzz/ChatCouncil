@PlannablePlan v0.1

ID=PART-063
PH=Paso 1 · verificación formal con Verus · parseo
SCN=SCN-063
OUT=Las primitivas de parseo sobre &[u16] están en crates/verificado, sin pánicos demostrados y con su forma especificada; los vectores de paridad siguen en verde; el costo del parseo está medido.
DEP=[PART-062]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que el texto que devuelven los modelos, sea cual sea, no pueda hacer caer el parseo, y que sus piezas hagan exactamente lo que dicen.

CTX:
- D97.4. parseos.rs trabaja sobre UTF-16 (&[u16]), sin regex. Primitivas: saltar_blancos, trim, buscar, campos, lineas y parrafos (parseos.rs); buscar y partir (revision_pares.rs).

C:
- Solo cambian crates/verificado, crates/nucleo/src/parseos.rs, crates/nucleo/src/revision_pares.rs (buscar y partir), bench/resultados/parseo-63.json, plans/PART63_PLAN.ai.md, MASTER_PLAN.md, PLAN_EVIDENCE.md y PLAN_STATE.md.
- Las mismas funciones: los vectores de tests/vectores no cambian y siguen en verde. Sin assume, admit ni external_body.

F:
- crates/verificado/src/lib.rs
- crates/nucleo/src/parseos.rs
- crates/nucleo/src/revision_pares.rs

T:
- specs; mover una por commit; paridad; medir; revisión.

AC:
1. saltar_blancos y trim: el índice devuelto no pasa del largo; todo lo que saltan es blanco; el resultado de trim es un trozo de la entrada que no empieza ni termina en blanco, y lo que quita es blanco.
2. buscar: si devuelve una posición, la aguja está ahí y no está antes, desde el punto de partida; si no devuelve nada, la aguja no está desde ese punto.
3. partir, lineas y parrafos: las piezas, unidas con sus separadores, rehacen la entrada, y ninguna pieza contiene el separador.
4. campos: su spec dice con exactitud cuándo devuelve Some y que los campos, unidos con sus separadores, rehacen la línea. La spec se escribe a partir del comportamiento de hoy y sus tests, sin cambiarlo.
5. bench/resultados/parseo-63.json: tiempo de parsear_hallazgos y parsear_verificacion sobre los textos de tests/vectores, antes y después, intercalado (D16), en debug, orientativo. Si después es más lento por encima del ruido, lo dices con la causa.
6. La lista de lo que no se movió, con su motivo, y una estimación de lo que costaría verificar parsear_hallazgos y parsear_verificacion enteros.

V:
- El CI con «verus» en verde en cada push; cargo test -p nucleo acotado a parseos, en local.

DONE:
- AC 1 a 6 con su salida real en PLAN_EVIDENCE.md; un AC sin toda su evidencia va PARCIAL.

S:
- S1: si una primitiva no se puede verificar sin cambiar lo que devuelve, se queda en nucleo y va a AC6.
- S2: si el mismo error de Verus vuelve tres veces seguidas, paras y reportas en Serie E.

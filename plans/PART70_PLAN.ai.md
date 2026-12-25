@PlannablePlan v0.1

ID=PART-070
PH=División · etapa 2 · primer arreglo y v0.1.0
SCN=SCN-070
OUT=El motor pregunta antes por el resultado de una operación corta; el PR pasó por los cuatro checks; v0.1.0 está publicado y otra app puede usarlo por su tag.
DEP=[PART-069]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Recuperar el tiempo de pegado y dejar una versión que las apps puedan fijar.

CTX:
- pedir_al_script (panel.rs) consulta el resultado al pedirlo y después cada 100 ms. Con la pausa nueva son más consultas en el primer segundo (unas 24 en lugar de 7 en una operación de medio segundo, simulado) y las mismas en una larga.

C:
- Solo cambia crates/chatcog/src/panel.rs, con T70-1. La otra espera de 100 ms, la de las descargas, no se toca.

F:
- C:\cc-cog\crates\chatcog\src\panel.rs
- plans/PART70_PLAN.ai.md; MASTER_PLAN.md; PLAN_STATE.md; PLAN_EVIDENCE.md; handoff.md

T:
- rojo; verde; push directo rechazado; PR; revisión; fusión; tag; Release; prueba de consumo.

AC:
1. se_pregunta_seguido_al_principio_y_cada_100_ms_en_una_operacion_larga en rojo con 100 ms fijos y en verde con la fórmula, con cargo test -p chatcog --lib.
2. `git -C /c/cc-cog push origin ask-sooner:main` rechazado por el ruleset, con su mensaje.
3. El PR con verus, linux, windows y names en verde, panels 77/77 y library 15/15; fusionado con squash; main en verde; el commit de main con correo noreply.
4. Prueba de consumo, en C:\cc-target\cog-nace\consumo: un crate nuevo con `chatcog = { git = "https://github.com/juanfernandezzz/chatcog", tag = "v0.1.0" }` y el ejemplo del README como src/lib.rs. cargo check en verde con cargo normal; su Cargo.lock nombra el tag y el commit; cargo tree no trae slint ni typst; no hizo falta Verus.
5. Tag v0.1.0 anotado sobre el main verde y Release publicado, sin archivos adjuntos. check_names.pl en 0 con el tag ya creado.

V:
- El rojo y el verde, el rechazo, las URL del PR, de las corridas y del Release, y la salida de la prueba de consumo.

DONE:
- AC 1 a 5 con su salida real en PLAN_EVIDENCE.md; un AC sin toda su evidencia va PARCIAL.

S:
- S1: si una comprobación de panels falla con la pausa nueva, no la aflojas: buscas la causa; si es la pausa, cierras el PR sin fusionar, publicas v0.1.0 sin ese cambio y lo dices.
- S2: si el push directo a main no es rechazado, corriges el ruleset, lo repites y lo dices.
- S3: si el mismo error vuelve tres veces seguidas, paras y reportas en Serie E.

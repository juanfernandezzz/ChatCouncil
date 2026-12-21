@PlannablePlan v0.1

ID=PART-060
PH=Paso 1 · lo que dejó la ronda de control · informe y cierre
SCN=SCN-060
OUT=Los archivos del redactor se capturan y van con el informe; el pegado dice en qué se va su tiempo; vivo; 0.2.53 publicada e instalada tras «actualiza».
DEP=[PART-059]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que el informe final traiga lo que entregó el redactor y que el lote quede publicado.

CTX:
- D94.3f (pedido de Juan sobre los archivos del redactor); D90.7 (tiempos del pegado).
- specs.json: GLM sin «binarios». El informe ya copia los archivos de las respuestas a su subcarpeta (SUBCARPETA_RESPUESTAS, informe.rs).

C:
- Solo cambian crates/nucleo/src (puerta.rs, informe.rs y archivos.rs), crates/informe-pdf/src, crates/app/src (interfaz.rs, diagnostico.rs y pruebaronda.rs), datos/specs.json (GLM), tests/paginas, openspec/specs/informe-final, AGENTS.md (T13), bench/resultados (glm-60.json y vivo-60.json), plans/PART60_PLAN.ai.md, MASTER_PLAN.md, PLAN_EVIDENCE.md, PLAN_STATE.md y handoff.md.
- Solo dependencias que ya están en Cargo.lock, con la misma versión.

F:
- crates/nucleo/src/informe.rs
- crates/informe-pdf/src
- datos/specs.json
- bench/resultados/vivo-60.json

T:
- J1 y GLM; captura del redactor con archivos; informe; tiempos; vivo; publicación; actualiza.

AC:
1. J1: con la respuesta de GLM a T12 en el perfil de prueba, bench/resultados/glm-60.json (sin texto) da los selectores de sus imágenes y descargas, con atributos estables y lo que depende del idioma marcado, y specs.json de GLM lleva «binarios».
2. Capturar al redactor guarda sus archivos como los de un investigador (hechos «archivo» ligados a su respuesta), de cualquier formato, también ZIP. Una página falsa de GLM en tests/paginas con una imagen y un ZIP; pruebaronda los captura.
3. El informe copia los archivos del redactor a la subcarpeta «redactor» («GLM — 1.png», …), agrega T8 en el .md y muestra sus imágenes en el PDF. INV-INF-001 sigue intacto. Prueba en nucleo con un informe con archivos del redactor; la del PDF comprueba que la imagen quedó incrustada.
4. El evento «pegado» del diagnóstico agrega ms_texto y ms_adjuntos. vivo-60.json los trae por panel, y los compara con la línea base de la Unity si bench/ tiene una medida del pegado de E1 o E8 (di qué archivo y qué medida; si no la hay, dilo).
5. Vivo con el binario final en el perfil de prueba, antes de J2: la revisión de pares pegada sin enviar en la ronda bdf286c4 o en 25cae1b6. vivo-60.json trae, por destino: los adjuntos con sus nombres (P5-2.pdf incluido) y los ms del pegado; la fila en «Pegado»; capturas de pantalla del velo con «Ronda…», «Más…» y el diálogo de «Enviar a todos»; y el orden arrastrado que sigue después de reiniciar la app.
6. PR con el CI en verde; merge; publicar en verde con 0.2.53; la app real actualizada tras «actualiza» de Juan, con sus Ajustes y su apariencia.json iguales a los de antes.
7. T11 y T13 literales, comprobados con un script contra el prompt del lote.
8. Las pruebas anteriores siguen en verde.

V:
- fmt; clippy -D warnings; cargo test --workspace; autoprueba; pruebainterfaz; pruebaronda debug y release; el vivo; la revisión independiente.

DONE:
- AC 1 a 8 con su salida real en PLAN_EVIDENCE.md; un AC sin toda su evidencia va PARCIAL; plannable verify sin errores.

S:
- Ninguna propia; las del lote valen.

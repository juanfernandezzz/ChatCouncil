@PlannablePlan v0.1

ID=PART-038
PH=POST_E9_PENDIENTES
SCN=SCN-038
OUT=La etapa 3 es una revisión de pares con búsqueda web, y cada hallazgo lleva el estado de lo que se comprobó
DEP=[PART-037]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- La etapa 3 es una revisión de pares con búsqueda web, y cada hallazgo lleva el estado de lo que se comprobó.

CTX:
- product: ChatCouncil (CONTEXT.md)
- phase: post-E9 (lote PART-037 y PART-038; decisiones D57, D58 y D59)
- prior: PART-037

C:
- pagina.js no cambia; el registro real solo se agrega y el archivo actual no se lee ni se edita; navegador\ no se lee ni se lista; sin envíos; no se tocan las cuentas
- compilar desde C:\cc-repo; git add por ruta; los textos van literales

F:
- datos/prompts/prompt-revision-pares.ts
- crates/nucleo/src/parseos.rs
- crates/nucleo/src/prompts.rs
- crates/nucleo/src/informe.rs
- crates/app/src/pruebaronda.rs

T:
1 Prompt de la etapa 3 con el texto nuevo (E1).
2 Parser de cinco campos con ESTADO (E2).
3 Estado en el registro, la tabla, los archivos del integrador y del redactor y el informe (E3 a E6).
4 Textos de la etapa 3 y ronda completa en pruebaronda (E7, E8).
5 Gates, revisión, evidence, PR, merge y actualización de la app real.

AC:
- el prompt de la etapa 3 (las dos plantillas) tiene el texto literal nuevo
- parsear_hallazgos lee líneas de cinco campos con ESTADO; una línea de cuatro campos queda NO_REVISADO. Caso de falla: una línea de cinco campos, en rojo antes del cambio
- el estado llega al registro, al archivo del integrador, al del redactor y al informe
- la confirmación de envío y los textos de la etapa 3 piden búsqueda web
- una ronda completa en pruebaronda, de la pregunta al informe, con partes elegidas, deja un registro que no contiene «operador» ni «operacion»

V:
- cargo fmt --check; cargo clippy -D warnings; cargo test --workspace; autoprueba, pruebainterfaz y pruebaronda; los gates de .github/workflows

DONE:
- append PLAN_EVIDENCE.md#PART-038: summary+files+checks+notes
- run plannable complete PART-038

S:
- si un gate, un hook o una prueba bloquea, parar esa parte y reportar

@PlannablePlan v0.1

ID=PART-039
PH=POST_E9_PENDIENTES
SCN=SCN-039
OUT=La etapa 3 pide búsqueda web en todos sus textos, la línea de limitación dice cinco campos, el estado de cada hallazgo se lee aunque venga escrito de otra forma, y la página del panel usa todo el alto
DEP=[PART-038]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- La etapa 3 pide búsqueda web en todos sus textos, la línea de limitación dice cinco campos, el estado de cada hallazgo se lee aunque venga escrito de otra forma, y la página del panel usa todo el alto.

CTX:
- product: ChatCouncil (CONTEXT.md)
- phase: post-E9 (correcciones de la auditoría D60 y pedido de Juan D61, antes de la ronda CC-3)
- prior: PART-038

C:
- pagina.js no cambia; el registro real solo se agrega y el archivo viejo no se lee ni se edita; navegador\ no se lee ni se lista; sin envíos; no se tocan las cuentas
- compilar desde C:\cc-repo; git add por ruta; los textos van literales

F:
- crates/nucleo/src/ronda.rs
- datos/prompts/prompt-revision-pares.ts
- crates/nucleo/src/parseos.rs
- AGENTS.md
- crates/app/src/ventana.rs
- crates/app/src/interfaz.rs
- crates/app/src/pruebainterfaz.rs

T:
1 Pista de la etapa 3 con búsqueda web (A).
2 Línea de LIMITACION con cinco campos en las dos plantillas (B).
3 Estado tolerante y línea cortada después del estado (C).
4 AGENTS.md: merge por Code y handoff dentro del PR (D).
5 Sin fila de cabecera sobre la página en la vista ancha (E).
6 Gates, revisión, evidence, PR, merge y actualización de la app real.

AC:
- recordatorio("revision-pares") es el texto literal nuevo y ninguna pista de la guía de la etapa 3 contiene «sin búsqueda web». Caso de falla: la prueba nueva en rojo con el texto viejo
- las dos plantillas de la etapa 3 dicen «tres campos en vez de cinco y no llevan eje ni estado» y ninguna dice «en vez de cuatro»
- parsear_hallazgos lee como estado **VERIFICADO**, Refutado, NO VERIFICABLE, no-revisado y `NO_REVISADO`, y los guarda en forma canónica; VERIFICADA sigue siendo parte de la descripción. Caso de falla: **VERIFICADO**, en rojo antes del cambio
- una línea con eje cuya descripción está vacía o es solo un estado se descarta, con ultima_cortada en verdadero
- AGENTS.md dice que el merge lo hace Code con gh y que handoff.md va dentro del PR
- en la vista ancha, el borde superior de la página está a la misma altura que el de la lista; la acción del panel y «Más…» están en la fila de la guía; el problema del panel se ve en la columna de la frase; el zoom distinto de 100 % se ve en la fila del panel; F4 y F5 llegan a «Más…». Caso de falla: la prueba de alturas en rojo antes del cambio

V:
- cargo fmt --check; cargo clippy --workspace --all-targets -D warnings; cargo test --workspace; autoprueba, pruebainterfaz y pruebaronda; los gates de .github/workflows

DONE:
- append PLAN_EVIDENCE.md#PART-039: summary+files+checks+notes
- run plannable complete PART-039

S:
- si un gate, un hook o una prueba bloquea, parar esa parte y reportar

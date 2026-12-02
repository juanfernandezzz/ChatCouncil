@PlannablePlan v0.1

ID=PART-042
PH=POST_E9_PENDIENTES
SCN=SCN-042
OUT=PART-040 cerrado, causas de los avisos de pegado y de la página sobre el aviso leídas del uso real, causa de las pruebas de foco del CI y cifras de la revisión de pares de CC-3
DEP=[PART-041]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- PART-040 cerrado, causas de los avisos de pegado y de la página sobre el aviso leídas del uso real, causa de las pruebas de foco del CI y cifras de la revisión de pares de CC-3

CTX:
- product: ChatCouncil (CONTEXT.md)
- phase: post-E9 (build grande; D64 a D68)
- prior: [PART-041]

C:
- pagina.js cambia solo en PART-043; el registro real solo se agrega; navegador\ no se lee ni se lista; Code no envía nada; el puerto de depuración solo en el perfil de prueba; ChatGPT nunca en un perfil de prueba
- compilar desde C:\cc-repo; git add por ruta; los textos van literales

F:
- plans/PART40_PLAN.ai.md
- MASTER_PLAN.md
- PLAN_EVIDENCE.md
- bench/resultados/cc3-revision-pares.json
- openspec/specs/datos/spec.md
- crates/nucleo/src/datos.rs
- las pruebas o el código de foco que la causa toque

T:
1 A1 Recuperar plans/PART40_PLAN.ai.md y su entrada; evidencia de PART-040 (rojo de C, D y E en 7591d04, verde en main) y plannable complete PART-040.
2 A2 Leer diagnostico\ de la carpeta real; informar pegado ok falso, area desalineada y clic-fila es_frente falso; escribir causas 3 y 4 o «sin evento en el uso real».
3 A3 Causa de las pruebas de foco del CI con systematic-debugging; 10/10 en local y 2 corridas del CI en verde.
4 A4 Copiar el registro de CC-3 (sha256 antes y después) y escribir bench/resultados/cc3-revision-pares.json solo con conteos y claves.
5 A5 Actualizar sha vigentes en DAT-001 y el comentario de la prueba de Grok («medidos el 2026-12-01»).
6 A6 Gates, revisión, evidencia, handoff.md, PR, merge.

AC:
- PART-040 marcado con evidencia real; las pruebas de C, D y E fallan en 7591d04 y pasan en main
- causas 3 y 4 con líneas de evidencia, o «sin evento en el uso real»
- causa de foco escrita antes de cambiar nada; 10/10 local y 2 CI en verde; si no se reproduce, se dice con lo medido
- JSON de cifras con solo conteos; sha256 del original igual antes y después
- falla: un sha o un original distinto detiene la parte

V:
- cargo fmt --check; cargo clippy --workspace --all-targets -D warnings; cargo test --workspace; autoprueba, pruebainterfaz y pruebaronda; los gates de .github/workflows; lo visible, con clic o tecla reales en release

DONE:
- append PLAN_EVIDENCE.md#PART-042: summary+files+checks+notes
- run plannable complete PART-042

S:
- si un gate, un hook o una prueba bloquea, parar esa parte y reportar
- si una causa exige cambiar algo fuera de F, parar esa parte y reportar con la causa

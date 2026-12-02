@PlannablePlan v0.1

ID=PART-045
PH=POST_E9_PENDIENTES
SCN=SCN-045
OUT=El verificador recibe las respuestas de cada hallazgo, dice qué respuesta sostiene la fuente en las divergencias y tensiones, y no toma un «verificado» de otro sistema como evidencia
DEP=[PART-044]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- El verificador recibe las respuestas de cada hallazgo, dice qué respuesta sostiene la fuente en las divergencias y tensiones, y no toma un «verificado» de otro sistema como evidencia

CTX:
- product: ChatCouncil (CONTEXT.md)
- phase: post-E9 (build grande; D64 a D68)
- prior: [PART-044]

C:
- pagina.js cambia solo en PART-043; el registro real solo se agrega; navegador\ no se lee ni se lista; Code no envía nada; el puerto de depuración solo en el perfil de prueba; ChatGPT nunca en un perfil de prueba
- compilar desde C:\cc-repo; git add por ruta; los textos van literales

F:
- datos/prompts/prompt-verificador.ts
- crates/nucleo/src/prompts.rs
- crates/nucleo/src/parseos.rs
- crates/nucleo/src/informe.rs
- crates/nucleo/src/datos.rs
- las pruebas y vectores que cambien

T:
1 D1 Prompt del verificador: campo respuestas, textos literales, CUATRO REGLAS; confirmar que el texto viejo está exacto.
2 D2 Mismo cambio en prompts.rs y en la guarda de sha; comparación mecánica de literales; marcar ignorada la prueba contra Prompts.json con «R62, PART-045».
3 D3 parsear_verificacion lee un sexto campo opcional (P# o NINGUNA) y lo guarda en sostiene.
4 D4 Informe: « · la fuente sostiene a {P#}» o « · la fuente no sostiene a ninguna».
5 D5 Gates, revisión, evidencia, handoff.md, PR, merge, Release.

AC:
- pruebas del parser: seis campos con P4, con P1,P4, con NINGUNA, con valor inválido (se ignora) y cinco campos como hoy
- cada literal del código igual al texto aprobado, por script
- el informe muestra la línea de sostiene en cada verificación que lo tenga

V:
- cargo fmt --check; cargo clippy --workspace --all-targets -D warnings; cargo test --workspace; autoprueba, pruebainterfaz y pruebaronda; los gates de .github/workflows; lo visible, con clic o tecla reales en release

DONE:
- append PLAN_EVIDENCE.md#PART-045: summary+files+checks+notes
- run plannable complete PART-045

S:
- si un gate, un hook o una prueba bloquea, parar esa parte y reportar
- si una causa exige cambiar algo fuera de F, parar esa parte y reportar con la causa

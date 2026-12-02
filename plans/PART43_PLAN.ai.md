@PlannablePlan v0.1

ID=PART-043
PH=POST_E9_PENDIENTES
SCN=SCN-043
OUT=La app pega aunque el compositor tenga solo la invocación de la skill, los selectores no dependen del idioma de la cuenta, GLM se captura sin mensajes de avance, las fuentes de Gemini y Kimi se leen, y el informe dice qué se pegó a mano
DEP=[PART-042]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- La app pega aunque el compositor tenga solo la invocación de la skill, los selectores no dependen del idioma de la cuenta, GLM se captura sin mensajes de avance, las fuentes de Gemini y Kimi se leen, y el informe dice qué se pegó a mano

CTX:
- product: ChatCouncil (CONTEXT.md)
- phase: post-E9 (build grande; D64 a D68)
- prior: [PART-042]

C:
- pagina.js cambia solo en PART-043; el registro real solo se agrega; navegador\ no se lee ni se lista; Code no envía nada; el puerto de depuración solo en el perfil de prueba; ChatGPT nunca en un perfil de prueba
- compilar desde C:\cc-repo; git add por ruta; los textos van literales

F:
- datos/pagina/pagina.js
- datos/specs.json
- crates/nucleo/src/puerta.rs
- crates/nucleo/src/informe.rs
- crates/nucleo/src/datos.rs
- crates/paneles/src/lib.rs
- crates/app/src/interfaz.rs
- crates/app/src/ventana.rs
- crates/app/src/autoprueba.rs
- crates/app/src/pruebaronda.rs
- crates/app/src/pruebainterfaz.rs

T:
1 B1 pagina.js: conservar la invocación de skill del comienzo, cursor al final, espacio y texto; comprobación final con normal(sin invocaciones(textoFinal)); misma regla en Rust y JS; actualizar la guarda de sha.
2 B2 Selectores sin idioma en specs.json, con alternativa medida o dos variantes de idioma; Qwen primero; nota _notaIdioma2026-12-02 por proveedor que cambie.
3 B3 GLM: la captura lee solo la respuesta final; medir si el código de los SVG está en el DOM.
4 B4 Fuentes de Gemini y Kimi: arreglar el conteo o la extracción de enlaces según A4.
5 B5 Causas 3 y 4 según A2, solo si están probadas.
6 B6 Línea «Pegado a mano en {etapa}: {proveedores}. La app no registró ese pegado.» en «Lo que se pegó».
7 B7 Grok: bloque de código largo con las doce líneas y sin cabecera.
8 B8 Gates, revisión, evidencia, handoff.md, PR, merge.

AC:
- con solo «/research-protocol» o «@research-protocol» en el compositor, el pegado se acepta y la comprobación final pasa; con otro texto previo se rechaza como hoy
- ningún selector necesita un solo idioma; Qwen: selector nuevo da 1 con texto y assistantMessage >= 1 tras el envío de Juan
- texto capturado de GLM antes y después, sin mensajes de avance
- conteos de fuentes de Gemini y Kimi coinciden con las URL del texto capturado
- la línea de pegado a mano aparece solo en etapas sin hecho «pegado»; falla: etapa con hecho no la lleva
- Grok trae doce líneas y no la cabecera del bloque

V:
- cargo fmt --check; cargo clippy --workspace --all-targets -D warnings; cargo test --workspace; autoprueba, pruebainterfaz y pruebaronda; los gates de .github/workflows; lo visible, con clic o tecla reales en release

DONE:
- append PLAN_EVIDENCE.md#PART-043: summary+files+checks+notes
- run plannable complete PART-043

S:
- si un gate, un hook o una prueba bloquea, parar esa parte y reportar
- si una causa exige cambiar algo fuera de F, parar esa parte y reportar con la causa

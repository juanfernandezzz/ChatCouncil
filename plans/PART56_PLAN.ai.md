@PlannablePlan v0.1

ID=PART-056
PH=Paso 1 · lote 3B · cierre: tercer verificador, textos y publicación
SCN=SCN-056
OUT=Un tercer verificador opcional, con Perplexity por defecto, las verificaciones A, B y C y la regla del redactor para dos o tres; los textos de la interfaz y de la documentación al día; merge de PR 34, publicación y actualización de la app real.
DEP=[PART-055]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Esquema 7-1-3-1, con el tercer verificador opcional, y el lote 3B publicado.

CTX:
- SCN: Juan, 2026-12-13: Perplexity «que quede como tercer verificador» (D87). D50.4 y D50.5 ya diseñaron tres verificadores y la regla del redactor para cualquier cantidad; D51.3 los dejó sin efecto porque entonces no se usaban.
- Hoy: RolesElegidos con verificador1 y verificador2 (ronda.rs); ETIQUETAS_DE_ROL (ajustes.rs); anonimizar_verificaciones con A y B (revision_pares.rs); el prompt del redactor describe dos verificaciones (datos/prompts/prompt-redactor.ts); la verificación se pega como texto.
- Perplexity, con el plan gratis, tiene un cupo semanal de archivos sin número publicado, agotado en las pruebas (D82.3).

C:
- Solo cambian crates/nucleo/src (ronda.rs, ajustes.rs, puerta.rs, revision_pares.rs, informe.rs, datos.rs, dominio.rs y prompts.rs), crates/app/src (interfaz.rs, ventana.rs, pruebaronda.rs, pruebainterfaz.rs y autoprueba.rs), datos/prompts/prompt-redactor.ts, datos/specs.json, tests/paginas, openspec/specs, README.md, CONTEXT.md, AGENTS.md (solo la frase del esquema), bench/resultados/perplexity-56.json, plans/PART56_PLAN.ai.md, MASTER_PLAN.md, PLAN_EVIDENCE.md, PLAN_STATE.md y handoff.md.
- Los textos nuevos son los literales del prompt del lote.

F:
- crates/nucleo/src/ronda.rs
- crates/nucleo/src/ajustes.rs
- crates/nucleo/src/revision_pares.rs
- datos/prompts/prompt-redactor.ts
- crates/app/src/ventana.rs

T:
- verificador 3 en roles y Ajustes; verificación con dos o tres; A, B y C; prompt del redactor; Perplexity sin archivos; su compositor medido; textos; pruebas; gates; revisión; merge; publicar; actualiza.

AC:
1. Ajustes trae el selector «Verificador 3: revisa las mismas fuentes por separado; es opcional», con «Ninguno»; por defecto, Perplexity. La selección guarda «verificador3» («» es Ninguno; si falta, cae a su defecto). Los tres verificadores tienen que ser distintos: «Los verificadores tienen que ser proveedores distintos.» Probado con teclado real en la app compilada: elegir, guardar, reabrir y leer, también «Ninguno».
2. La verificación se pega en los dos o tres verificadores y termina cuando están capturados todos; las verificaciones se etiquetan A, B y C, barajadas con la semilla de la ronda; el informe y el archivo del redactor traen todas. pruebaronda recorre una ronda de punta a punta con tres verificadores y otra con «Ninguno».
3. El prompt del redactor lleva los reemplazos literales del paso 13 del prompt del lote, con su sha256 al día en datos.rs.
4. Perplexity: en specs.json, «adjuntos» con maximo 0 y el motivo literal «su plan solo deja subir unos pocos archivos por semana», que el aviso muestra; bench/resultados/perplexity-56.json trae cuánto acepta su compositor pegado como texto (100.000 caracteres, sin enviar), en cuánto tiempo y si lo convierte en un adjunto.
5. Los textos literales del paso 13 en la interfaz, README.md, CONTEXT.md y AGENTS.md, comprobados con un script contra el prompt del lote.
6. Las pruebas anteriores siguen en verde.

V:
- Los gates de PART-054, el vivo de PART-055 y la revisión independiente.

DONE:
- AC 1 a 6 con su salida en PLAN_EVIDENCE.md; evidencia y complete de PART-053, PART-054, PART-055 y PART-056, en ese orden; plannable verify sin errores; PR 34 con el CI en verde a la primera; merge; publicar en verde; app real actualizada tras «actualiza», con los investigadores y operadores por defecto en sus Ajustes y la sesión de MiniMax iniciada por Juan.

S:
- pendiente

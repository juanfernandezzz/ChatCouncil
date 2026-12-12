@PlannablePlan v0.1

ID=PART-053
PH=Paso 1 · lote 3B · archivos a las etapas y publicación
SCN=SCN-053
OUT=Los archivos de cada investigador pasan anónimos a la revisión de pares, la integración, la verificación y la redacción, todos los formatos menos ZIP; la pregunta lleva la línea de formatos; tope y formatos medidos por página; párrafo literal en los cuatro prompts; pegado con sus adjuntos en el registro; comprobación en vivo con el binario final; merge, publicación y actualización de la app real.
DEP=[PART-052]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Cerrar el lote 3B: que cada etapa reciba, anónimos, los archivos de las respuestas que revisa (D80, D81), y publicarlo.

CTX:
- SCN: Juan eligió 1A y 2C sin ZIP, con los formatos siempre explícitos (D80). PART-051 y 052 capturan y guardan; nada pasa todavía a las etapas.
- D80.4 y D81.8 fijan el cómo.

C:
- Solo cambian crates/nucleo/src (archivos.rs, puerta.rs, revision_pares.rs, informe.rs, datos.rs, registro.rs, lib.rs y un módulo nuevo para la anonimización de archivos si hace falta), crates/nucleo/Cargo.toml (solo flate2, que ya está en Cargo.lock), crates/paneles/src/lib.rs, crates/app/src (interfaz.rs, pruebaronda.rs, autoprueba.rs), datos/prompts/*.ts, datos/specs.json, tests/paginas, openspec/specs (captura, revision-pares, integrador, verificadores, redactor), bench/resultados/adjuntos-53.json, bench/resultados/vivo-53.json, plans/PART53_PLAN.ai.md, MASTER_PLAN.md, PLAN_EVIDENCE.md, PLAN_STATE.md, Cargo.lock y handoff.md.
- Nunca se envía nada. Ninguna dependencia que no esté ya en Cargo.lock. JSON sin texto de las respuestas.

F:
- crates/nucleo/src/archivos.rs
- crates/paneles/src/lib.rs
- crates/app/src/interfaz.rs
- datos/prompts/prompt-revision-pares.ts
- datos/specs.json

T:
- pptx; línea de formatos; anonimización; medición de adjuntos; adjuntar varios; párrafo en los prompts; registro del pegado; avisos; pruebas; vivo; gates; revisión; merge; publicar; actualiza.

AC:
1. Un .pptx se clasifica como pptx y pasa; un .zip se captura y no pasa, con «es un ZIP».
2. Al pegar la pregunta de la investigación, termina con la línea de formatos literal, una sola vez aunque se vuelva a pegar; el informe la nombra en «Condiciones de la ronda».
3. Anonimización, con rojo y verde por caso: PNG sin tEXt, iTXt, zTXt, eXIf ni caBX; JPEG sin APP1 a APP15 ni COM; WebP sin EXIF ni XMP; GIF sin comentarios ni extensión XMP; SVG, .md, .txt y .csv con los términos bloqueados tapados como en el texto; PDF con un término bloqueado sin comprimir en Info o XMP tapado en el lugar (mismo largo); PDF con el término comprimido, y .docx, .xlsx o .pptx con el término en sus metadatos, no pasan, con su motivo; un SVG con código nunca pasa.
4. adjuntos-53.json trae, para los once proveedores (siete investigadores y Kimi, Qwen, DeepSeek y GLM), el tope de adjuntos y los formatos que rechaza cada página, medidos con archivos sintéticos y sin enviar; specs.json los lleva en «adjuntos».
5. Cada etapa adjunta los archivos de las respuestas que revisa, renombrados «P{n}-{k}.{ext}» con el identificador que esa etapa usa para esa respuesta, en un solo arrastre, respetando el tope y los formatos de la página; lo que no pasa sale en el aviso literal con su motivo.
6. Los cuatro prompts llevan el párrafo literal solo cuando hay archivos; los controles de citas aceptan [P#-k.ext].
7. El hecho de pegado lleva sus adjuntos (nombre anónimo y sha256).
8. En vivo, con el binario final: tras la recaptura de Juan, vivo-53.json trae por proveedor los archivos guardados y su aviso, y los adjuntos contados en los siete compositores de la revisión de pares, con sus nombres P#-k, sin enviar; la png de Grok y el tercer archivo de Muse guardados, o su motivo medido.
9. Las pruebas anteriores siguen en verde; pruebaronda prueba de punta a punta el paso de archivos a las cuatro etapas con páginas falsas.

V:
- cargo fmt --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace; autoprueba; pruebainterfaz; pruebaronda debug y release.

DONE:
- AC 1 a 9 con su salida en PLAN_EVIDENCE.md; plannable verify sin errores; PR 34 con el CI en verde a la primera; merge; publicar en verde; app real actualizada tras «actualiza».

S:
- Parado antes del merge (2026-12-12): AC4 no se cumple para Perplexity (la cuota de documentos del plan no deja medir tope ni formatos) y AC8 no se cumple para Perplexity (0 adjuntos por el tope 1) ni para ChatGPT (la página reescribió el texto pegado y no se arrastró nada). Sin merge, sin publicar, sin actualizar la app real.

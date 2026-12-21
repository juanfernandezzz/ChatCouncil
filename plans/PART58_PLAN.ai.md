@PlannablePlan v0.1

ID=PART-058
PH=Paso 1 · lo que dejó la ronda de control · anonimato y archivos
SCN=SCN-058
OUT=Qwen recibe sus archivos; el PDF de ChatGPT y el de MiniMax pasan si lo que los nombra es C2PA o un stream sin filtro; la copia por etapa bajo 100 ms por destino con 25 MB; P al azar por ronda; «M4» tapado; «Lo que se pegó» con archivos.
DEP=[PART-057]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que cada archivo que puede pasar anónimo pase, y que el informe diga qué pasó y qué no.

CTX:
- D94 (auditoría de la ronda de control, 2026-12-19); D92.5 (pedido de Juan sobre los P); D90.6 y D90.7; D93.4.
- specs.json: Qwen con adjuntos máximo 5; la ronda 07612700 tiene P7-1.png y P7-3.md en etapas/revision-pares y no P7-2.pdf.

C:
- Solo cambian crates/nucleo/src (anonimizar.rs, puerta.rs, revision_pares.rs, informe.rs, archivos.rs y datos.rs), crates/app/src (interfaz.rs solo para el registro de los archivos que no pasaron), datos/specs.json, openspec/specs (revision-pares, captura, informe-final y datos), bench/resultados (archivos-58.json y pegado-58.json), plans/PART58_PLAN.ai.md, MASTER_PLAN.md, PLAN_EVIDENCE.md y PLAN_STATE.md.
- tests/vectores no se toca. Sin dependencias nuevas.

F:
- crates/nucleo/src/anonimizar.rs
- crates/nucleo/src/puerta.rs
- crates/nucleo/src/revision_pares.rs
- crates/nucleo/src/informe.rs

T:
- diagnósticos; PDF; copia por etapa; P al azar; M4; «Lo que se pegó»; openspec.

AC:
1. bench/resultados/archivos-58.json, sin texto de las respuestas: los «adjuntos» registrados en cada pegado de la verificación de la ronda 07612700 (Qwen, DeepSeek y Perplexity), con cuántos y qué nombres; los eventos del diagnóstico de esos pegados; y la causa de que Qwen no recibiera P7-1.png ni P7-3.md, reproducida en el perfil de prueba adjuntando esos dos archivos en Qwen sin enviar. La causa se arregla, con rojo y verde. Si es que Qwen rechaza una extensión de texto, la copia para esa página va con «.txt» agregado y specs.json registra el rechazo medido.
2. archivos-58.json dice qué frena al PDF de MiniMax (P7-2): el término, la parte del PDF (fuera de los streams, o el stream con su /Filter y su /Subtype), si fue en lo inflado o en lo crudo, y el tramo imprimible que lo rodea.
3. En la copia de un PDF: todo stream con /Subtype /application#2Fc2pa se llena de ceros con el mismo largo, tenga o no /Filter; en un stream sin /Filter cada término se tapa en su lugar con «X», con el mismo largo; un stream comprimido que nombra a un proveedor sigue dejando el archivo sin copia, con su motivo. Rojo y verde: la copia de P5-2.pdf no trae «OpenAI» en ninguna parte (crudo, inflado ni UTF-16), tiene el mismo largo y cada posición del xref sigue apuntando a su «N 0 obj»; el PDF de MiniMax pasa si su nombre estaba en C2PA o en un stream sin /Filter.
4. Reusar la copia por etapa compara su largo y su fecha con los guardados al crearla, y calcula el sha256 solo si difieren. bench/resultados/pegado-58.json, con el arnés y la ronda de pegado-57.json, antes y después intercalados (D16): la mediana por destino, con el binario de 25 MB incluido, bajo 100 ms. la_copia_de_etapa_se_rehace_si_cambian_los_terminos_o_si_fallo_la_lectura sigue en verde.
5. Los P de una ronda nueva salen de una permutación del pool derivada de la semilla de la ronda, distinta de la de los O## del integrador; la escribe el sello (OPE-002), y todo lo que nombra un P en la ronda (cuerpos, archivos P{n}-{k}, informe) la toma del sello o de esa misma función. Una ronda que ya tiene sello conserva sus códigos. Pruebas: dos semillas dan permutaciones distintas para el mismo pool; con la misma semilla, la misma permutación; una ronda con sello en el orden del pool lo conserva; tests/vectores sigue en verde.
6. «M4» está en los «terminos» de MiniMax en specs.json.
7. El hecho «pegado» guarda también los archivos que no pasaron, con su motivo (campo nuevo, solo se agrega), y el informe agrega las líneas de T7. Rojo y verde con un registro que tenga archivos que pasaron y uno que no.
8. Los textos T9 literales, comprobados con un script contra el prompt del lote.
9. Las pruebas anteriores siguen en verde.

V:
- fmt; clippy -D warnings; cargo test --workspace; pruebaronda debug.

DONE:
- AC 1 a 9 con su salida real en PLAN_EVIDENCE.md; un AC sin toda su evidencia va PARCIAL.

S:
- Ninguna propia; las del lote valen.

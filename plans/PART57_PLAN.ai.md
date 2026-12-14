@PlannablePlan v0.1

ID=PART-057
PH=Paso 1 · lote 3B · lo que quedó abierto
SCN=SCN-057
OUT=MiniMax captura sus archivos y está medido; Perplexity recibe la verificación como texto o la decisión va a Juan; P5-2.pdf y los binarios grandes pasan si nada legible nombra a un proveedor; una copia por archivo y etapa, bajo 100 ms por destino; un investigador sin términos tapa su nombre; el vivo de PART-055 completo; publicado como 0.2.52.
DEP=[PART-056]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que la ronda de control de Juan no falle en lo que la auditoría D89 ya encontró.

CTX:
- D89, auditoría del lote 3B (2026-12-14). Juan: «Todos los formatos se capturan y no hay una lista de formatos permitidos. En ese sentido, solo dejaremos la regla de no zip.» (D87.4).
- perplexity-56.json: 100.000 caracteres pegados quedaron en 0 y la página los volvió un adjunto paste.txt. D88.3: si no alcanza, decide Juan (pagar o «Ninguno»).
- pegado-54.json: el binario de 25 MB, 3.028 ms por destino y «nombran a un proveedor» por coincidencias al azar. D86.3: el umbral de 100 ms por destino incluye ese binario. D84.10: sobre el umbral, una copia por archivo y etapa.
- minimax-55.json: sin «binarios», sin recarga ni conversación nueva medidas; T1 recordó.

C:
- Solo cambian crates/nucleo/src (anonimizar.rs, puerta.rs, revision_pares.rs y datos.rs), crates/app/src (interfaz.rs solo si la copia por etapa lo pide, pruebaronda.rs y pruebainterfaz.rs), datos/specs.json, tests/paginas, openspec/specs (captura, revision-pares y escritura-compositor), README.md, AGENTS.md (las dos reglas de T2), datos/pagina/ORIGEN.md, bench/resultados (archivos-57.json, pegado-57.json, perplexity-57.json, minimax-57.json y vivo-57.json), plans/PART57_PLAN.ai.md, MASTER_PLAN.md, PLAN_EVIDENCE.md, PLAN_STATE.md y handoff.md.
- datos/pagina/pagina.js y tests/vectores no se tocan. Sin dependencias nuevas.
- Juan captura y escribe «actualiza»; Code nunca envía.

F:
- crates/nucleo/src/anonimizar.rs
- crates/nucleo/src/puerta.rs
- crates/nucleo/src/revision_pares.rs
- datos/specs.json
- bench/resultados/vivo-57.json

T:
- diagnóstico de P5-2.pdf; regla de los binarios; copia por etapa; fail-safe; Perplexity; MiniMax; textos; gates; vivo; revisión; merge; publicar; actualiza.

AC:
1. archivos-57.json, sin texto de las respuestas, dice qué frena a P5-2.pdf: el término; la parte del PDF (fuera de los streams, o el stream con su /Filter y su /Subtype); si fue en lo inflado o en lo crudo; si apareció solo al quitar los ceros; el largo del tramo imprimible que lo rodea.
2. En un binario desconocido y en los bytes de un stream de PDF (inflado o crudo), un término de 5 caracteres o más cuenta siempre; uno más corto cuenta solo si cae en un tramo de al menos 8 caracteres imprimibles, en ASCII o en UTF-16. El UTF-16 se busca como patrón con sus ceros, en vez de quitar todos los ceros. Lo demás (formatos de texto, lo de fuera de los streams del PDF, metadatos de imágenes) sigue igual. Rojo y verde: «Creado con ChatGPT» en ASCII y en UTF-16LE dentro de un binario no pasa; «ChatGPT» solo, entre bytes no imprimibles, no pasa; «GPT» entre bytes no imprimibles, en un binario y en un stream de imagen de un PDF, pasa; «(ChatGPT) Tj» en un stream de contenido inflado no tiene copia. P5-2.pdf pasa si su coincidencia era de datos binarios; si el nombre está en un texto, sigue sin pasar y archivos-57.json dice dónde.
3. Cada archivo se anonimiza y se copia una vez por etapa, y esa copia sirve a cada destino; la búsqueda recorre los bytes una sola vez. pegado-57.json, con el arnés y la ronda de pegado-54.json, antes y después intercalados (D16): la mediana por destino, con el binario de 25 MB incluido, queda bajo 100 ms; y cuántas coincidencias encuentra la regla nueva en ese binario.
4. Un investigador sin «terminos» en specs.json tapa al menos su nombre visible. Rojo y verde.
5. perplexity-57.json, sin enviar, en el perfil de prueba: el umbral del pegado (el largo mayor que queda como texto, con precisión de 500 caracteres y a lo más 8 pegados); «insertText» y «lineaParrafo» con 100.000 caracteres (cuántos quedan, si aparece un adjunto y los ms hasta que se estabiliza); el largo del prompt de verificador más largo de las rondas reales, medido en la copia del registro. specs.json usa la forma más rápida que deja como texto, sin adjunto, el doble de ese largo; si es «pegado», no cambia. Si ninguna sirve: S1.
6. minimax-57.json, sin texto de las respuestas: «binarios» medido sobre su respuesta en la ronda de prueba (imagen y descargas, con atributos estables y lo que depende del idioma marcado), y el grupo en specs.json; si su conversación vuelve a abrirse al reiniciar la app de prueba (si no: S2); si newConversationUrl abre un chat vacío (compositor y lista vacíos); dónde muestra créditos y cuántos hay, si los muestra (no frena); el nombre de su agente y los de sus modelos, si la página o su respuesta los muestran, con el conteo de cada uno, y los que no son palabras comunes del español van a «terminos»; los enlaces de su respuesta contados por host: si alguno va a una página publicada por su agente, ese host entra a la guarda como su interfaz («dominios» en su spec, leído por Delatores::de_la_ronda), con su prueba.
7. Vivo con el binario de C:\cc-target\b57\final en el perfil de prueba: en una ronda nueva con las respuestas copiadas, Juan recaptura MiniMax y Code pega la revisión de pares sin enviar en los siete. vivo-57.json trae, por proveedor: los archivos guardados y su aviso; los adjuntos contados en el compositor, con sus nombres P#-k; los ms del pegado del panel, de los eventos de diagnóstico de la app (si no existen, se dice, y se mide desde la orden hasta el aviso de la cabecera); el estado en la app. MiniMax guarda su pdf, su md y su imagen; P5-2.pdf, según AC2.
8. Los textos T1 a T6 del prompt del lote, literales, comprobados con un script contra el prompt.
9. Las pruebas anteriores siguen en verde.

V:
- fmt; clippy -D warnings; cargo test --workspace; autoprueba; pruebainterfaz; pruebaronda debug y release; el vivo; la revisión independiente.

DONE:
- AC 1 a 9 con su salida real en PLAN_EVIDENCE.md, y un AC sin toda su evidencia marcado PARCIAL; plannable verify sin errores; PR con el CI en verde; merge; publicar en verde con 0.2.52; app real actualizada tras «actualiza» de Juan, con sus Ajustes iguales a los de antes.

S:
- S1: ninguna forma de escritura sirve en Perplexity. No cambies su spec; termina lo demás, no hagas el merge y reporta las medidas.
- S2: MiniMax no reabre su conversación al reiniciar la app. Para antes del merge y reporta.

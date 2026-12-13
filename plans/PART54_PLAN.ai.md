@PlannablePlan v0.1

ID=PART-054
PH=Paso 1 · lote 3B · cierre: correcciones y archivos sin lista
SCN=SCN-054
OUT=Las correcciones de D82: la comprobación del pegado tolera solo los espacios que la página agrega junto a la puntuación; los JPEG conservan su perfil de color y el de Adobe; E-7; los defectos chicos de la revisión de PART-053; la línea de Juan al final de la pregunta; los archivos pasan sin lista de formatos, todos menos el ZIP y siempre anónimos; y el costo de anonimizar y copiar, medido.
DEP=[PART-053]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Cerrar, con su rojo y su verde, lo que frenó la publicación de PART-053 (D82.3 a D82.6), y aplicar las reglas de archivos de Juan (D83.2, D85 y D87).

CTX:
- SCN: Code paró PART-053 antes del merge (D82). Juan, 2026-12-13: la línea al final de la pregunta es su frase; todos los formatos se capturan y no hay lista de formatos permitidos, solo la regla de no ZIP; el anonimato de D76.4 1A sigue.
- El pegado se comprueba en datos/pagina/pagina.js (escribir) y en crates/nucleo/src/revision_pares.rs (verificar_escritura y verificar_igualdad); el aviso sale de puerta.rs (aviso_texto_cambiado) por interfaz.rs (explicar_fallo).
- La anonimización vive en anonimizar.rs; los tipos, los motivos y la línea, en archivos.rs; lo que pasa a cada etapa, en puerta.rs (archivos_para_etapa y filtrar_para_la_pagina); el estado de la lista, en puerta.rs (estado_de_panel) y ronda.rs (icono_y_palabra).

C:
- Solo cambian crates/nucleo/src (revision_pares.rs, anonimizar.rs, archivos.rs, puerta.rs, ronda.rs, informe.rs y datos.rs), crates/app/src (interfaz.rs, pruebaronda.rs y autoprueba.rs), crates/paneles/src/lib.rs, datos/pagina/pagina.js solo si la causa de E-7 está ahí (con su sha256 en datos.rs), tests/paginas, openspec/specs, bench/resultados/pegado-54.json, plans/PART54_PLAN.ai.md, MASTER_PLAN.md, PLAN_EVIDENCE.md, PLAN_STATE.md y handoff.md.
- tests/vectores no se toca. Ninguna dependencia nueva. Nunca se envía nada. JSON sin texto de las respuestas.

F:
- crates/nucleo/src/revision_pares.rs
- crates/nucleo/src/anonimizar.rs
- crates/nucleo/src/archivos.rs
- crates/nucleo/src/puerta.rs
- crates/app/src/interfaz.rs

T:
- línea de la pregunta; causa 3 y su regla; JPEG; WebP; OOXML; PDF; avisos; E-7; archivos sin lista; costo; pruebas.

AC:
1. Causa 3: en vivo, con el binario sin la corrección, «Volver a pegar en este panel…» de la revisión de pares de ChatGPT en la ronda de prueba de PART-052 da «la página cambió el texto», y todas las diferencias entre lo pegado y lo que quedó son espacios U+0020 agregados junto a un signo de puntuación ASCII. Los eventos «pegado» sin ok de ChatGPT del diagnóstico real, leídos en una copia con su sha256, se clasifican por etapa y por clase de diferencia (solo conteos y clases).
2. Una sola regla, en revision_pares.rs, tolera solo espacios U+0020 agregados junto a un signo de puntuación ASCII y fuera de las marcas [[CC-…]]; la usan verificar_igualdad y la rama «el texto no quedó» de interfaz.rs; pagina.js no cambia por esto. Rojo y verde: «(https://» que queda como «( https://» pasa; una letra cambiada, un espacio quitado, un espacio agregado entre dos letras y un espacio dentro de una marca siguen fallando. En el vivo de PART-055, ChatGPT queda pegado con sus adjuntos, sin enviar.
3. JPEG: se quedan APP0, los APP2 «ICC_PROFILE» (revisados juntos) y el APP14 «Adobe» si no nombran a un proveedor; se van los demás APP, COM y lo que sigue al fin de la imagen. Rojo y verde, y un perfil ICC que nombra a un proveedor se va.
4. Rojo y verde por caso: el ICCP de WebP que nombra a un proveedor se va y se apaga su bandera en VP8X; .docx, .xlsx y .pptx detectan un nombre partido entre trozos de texto de su XML; un stream de PDF con «endstream» dentro de sus datos se lee entero con su /Length directo; el aviso de adjuntos de un panel se borra cuando empieza un pegado nuevo en ese panel y agrupa los archivos por motivo; el motivo del tope dice «1 adjunto» en singular.
5. E-7: con el prompt pegado y sin enviar en el compositor, la lista dice «Pegado, falta que envíes» aunque la página parezca quieta. Causa escrita con su evidencia; rojo en vivo con Muse en la ronda de prueba de PART-052; verde en pruebaronda y en el vivo de PART-055, sin enviar; el sondeo del panel visible sigue bajo 16 ms (mediana de 10).
6. La línea que la app agrega al final de la pregunta es, literal: «Si fueras a entregar archivos, nunca con archivos ZIP.»; va una sola vez aunque se vuelva a pegar, y el informe la nombra en «Condiciones de la ronda».
7. Archivos sin lista (D85, D87): todo archivo capturado pasa a las etapas, anónimo, salvo el ZIP (también lo que por dentro es un ZIP, como un .odt o un .epub: «es un ZIP»), un comprimido reconocido por su firma (gzip, 7z, rar, bzip2 o xz: «no se pudo revisar entero») y un ejecutable de Windows (firma MZ: «es un ejecutable»). El texto UTF-8 de cualquier extensión se tapa como el texto, y un tipo «otro» va como «P{n}-{k}.<ext>.txt»; el SVG con código va como «.svg.txt», tapado; un binario desconocido, o un texto que no es UTF-8, pasa con su extensión si sus bytes no nombran a un proveedor (ASCII y UTF-16), en un arrastre aparte después de los demás. copia_anonima distingue «sus datos internos nombran a un proveedor y no se pueden tapar» de «no se pudo revisar entero». En el informe, un tipo «otro» sigue como .bin. PASAN y MOTIVO_FORMATO salen. Rojo y verde por caso.
8. bench/resultados/pegado-54.json trae lo que cuesta anonimizar y copiar los archivos para cada destino de la revisión de pares y para la integración, y lo que cuesta revisar un binario desconocido de 25 MB (mediana de 3, sobre una copia del registro de prueba con sus archivos). Si la mediana por destino pasa de 100 ms, cada etapa anonimiza y copia una sola vez por archivo, con su prueba y la medición repetida; si no, queda como está.
9. Las pruebas anteriores siguen en verde; las que pedían que un SVG con código o un tipo «otro» no pasaran se cambian a propósito, con su motivo.

V:
- cargo fmt --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace; autoprueba; pruebainterfaz; pruebaronda debug y release.

DONE:
- AC 1 a 9 con su salida en PLAN_EVIDENCE.md; plannable verify sin errores.

S:
- pendiente

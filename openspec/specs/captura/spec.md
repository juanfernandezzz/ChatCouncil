# Captura

Propósito: leer de cada página la respuesta que la persona decidió capturar, guardar el dato crudo y clasificarlo según la etapa que dice el registro, sin adivinar nunca un fallo.

> Extraído de ChatCouncil-Unity (ChatCouncil-main, commit 247f6db) el 2026-11-07. Rutas relativas a ese repo.

## Requisitos

### CAP-001 · Leer la última respuesta con su HTML crudo
- Qué hace: el script de página lee el último mensaje del asistente, y a continuación el canvas y los archivos si los hay; devuelve texto, html crudo del subárbol (dato canónico), mensaje de usuario, conteo de enlaces de fuente, etiqueta de modelo y si genera. Si la spec define `fallaDeCarga` y aparece, error «la página mostró «{texto}» en lugar de la respuesta: recárgala y vuelve a capturar».
- Condición y resultado observable: el hecho Respuesta guarda `Html` con el `outerHTML` del mensaje más el canvas y los archivos.
- Fuente: pagina/src/pagina.ts:386-413
- Prueba: manual — 1. Con un perfil de prueba y el modelo más barato, enviar la pregunta en Mistral con canvas. 2. Capturar. 3. Comprobar en el `.jsonl` que el texto trae el mensaje y el canvas.
- Plataforma: ambas

### CAP-002 · Informe en iframe
- Qué hace: si la respuesta tiene el informe en un iframe del mismo turno, la app lo lee y lo agrega al texto y al html; si no puede, la lectura queda con error.
- Condición y resultado observable: error «el informe de {nombre} está en un iframe ({frameUrl}) que no se pudo leer: la burbuja sola no es la respuesta».
- Fuente: unity/Assets/Interfaz/PantallaRonda.cs:719-756 ; unity/Assets/Panel/Paneles.cs:241-251
- Prueba: manual — 1. Con un perfil de prueba, usar investigación profunda en el proveedor que entrega en iframe. 2. Capturar. 3. Comprobar que el texto incluye el informe.
- Plataforma: ambas

### CAP-003 · Capturar los seleccionados en paralelo
- Qué hace: lee los paneles pedidos a la vez (techo 60 s cada uno), los registra según la etapa y resume.
- Condición y resultado observable: mensaje «Capturados {x} de {n} ({Proveedor caracteres · …} caracteres).» más « Con problema: {nombres}.» y el aviso de prompts si lo hay.
- Fuente: unity/Assets/Interfaz/PantallaRonda.cs:768-791
- Prueba: manual — 1. Con un perfil de prueba, enviar y esperar «Parece terminado» en dos paneles. 2. Tocar «Capturar los que terminaron». 3. Comprobar el mensaje con los largos.
- Plataforma: ambas

### CAP-004 · Umbral mínimo de lectura
- Qué hace: una lectura de menos de 20 caracteres sin error pasa a error «lectura por debajo del umbral ({n} de 20 caracteres): no genero una respuesta observable, no se guarda como valida».
- Condición y resultado observable: una captura de 3 caracteres queda como respuesta con error y el panel «Con problema».
- Fuente: motor/Runtime/Puerta.cs:128-131 ; motor/Runtime/Puerta.cs:339-341
- Prueba: vector — motor/Tests/PuertaPruebas.cs:523 (ElUmbralDeLecturaEsElDeLaVersionElectron)
- Plataforma: ambas

### CAP-005 · Capturar sin ronda abre una con marcador
- Qué hace: sin ronda abierta, capturar abre una con el prompt «(capturado sin ronda de envio: el texto ya estaba en pantalla al presionar Leer/Capturar)»; luego la pregunta se declara.
- Condición y resultado observable: el historial muestra esa ronda como «(capturada sin pegar la pregunta, y sin declararla)» hasta declararla.
- Fuente: motor/Runtime/Puerta.cs:133-134 ; motor/Runtime/Puerta.cs:342 ; unity/Assets/Interfaz/Aplicacion.cs:329
- Prueba: vector — motor/Tests/PuertaPruebas.cs:555 (SinRondaAbiertaLaCapturaAbreUnaConElMarcadorYLaPreguntaSeDeclara)
- Plataforma: ambas

### CAP-006 · Clasificación por etapa
- Qué hace: según la etapa del registro, cada lectura va como respuesta, salida de investigador, informe del integrador, salida de verificador o respuesta del redactor.
- Condición y resultado observable: capturar al integrador en integración escribe un InformeIntegrador, no una Respuesta.
- Fuente: motor/Runtime/Dominio.cs:180-206 ; motor/Runtime/Puerta.cs:345-347
- Prueba: vector — motor/Tests/RondaPruebas.cs:85 (LasLecturasSeClasificanPorEtapa) ; motor/Tests/Referencias.g.cs:356 (Clasificaciones)
- Plataforma: ambas

### CAP-007 · Antes del sello, capturar recaptura la investigación
- Qué hace: en revisión de pares sin sello escrito, capturar un investigador recaptura su respuesta (vale la última).
- Condición y resultado observable: tras recapturar, la respuesta vigente es la nueva.
- Fuente: motor/Runtime/Puerta.cs:348-354
- Prueba: vector — motor/Tests/PuertaPruebas.cs:122 (AntesDeArmarLaOperacionCapturarRecapturaLaInvestigacion)
- Plataforma: ambas

### CAP-008 · Respuesta corta queda señalada
- Qué hace: en investigación, una respuesta válida de menos de 300 caracteres deja un ErrorCaptura «respuesta sospechosamente corta: puede haber quedado fuera de la captura»; no la bloquea.
- Condición y resultado observable: la respuesta se guarda y además queda el error de captura.
- Fuente: motor/Runtime/Puerta.cs:136-137 ; motor/Runtime/Puerta.cs:357-362
- Prueba: vector — motor/Tests/PuertaPruebas.cs:531 (LaCorridaDeNueveLecturasDejaLosMismosHechosQueElTypeScript)
- Plataforma: ambas

### CAP-009 · Un fallo nunca se adivina
- Qué hace: una salida de investigador que no se puede parsear, o un rol cuyo panel no estaba abierto, queda como ErrorCaptura; por ejemplo «el panel del {rol} ({id}) no estaba abierto al capturar».
- Condición y resultado observable: el registro tiene el ErrorCaptura y el panel aparece «Con problema».
- Fuente: motor/Runtime/Puerta.cs:364-384
- Prueba: vector — motor/Tests/PuertaPruebas.cs:74 (UnaCapturaConErrorNoCierraLaInvestigacion)
- Plataforma: ambas

### CAP-010 · Dato crudo y citas al guardar una respuesta
- Qué hace: cada respuesta guarda texto, html, contexto (continuidad confirmada, refutada o indeterminada y tamaño del panel) y las citas derivadas del html; `metodoEscritura` queda nulo.
- Condición y resultado observable: el hecho Respuesta tiene `Citas` derivadas del html y la continuidad del hilo.
- Fuente: motor/Runtime/Puerta.cs:804-832 ; unity/Assets/Interfaz/PantallaRonda.cs:758-766
- Prueba: vector — motor/Tests/RondaPruebas.cs:12 (LasCitasSonLasMismasQueEnTypeScript) ; motor/Tests/Referencias.g.cs:325 (Citas)
- Plataforma: ambas

### CAP-011 · Extracción de citas
- Qué hace: una cita por aparición de enlace, con dónde vive (dentro de un panel de fuentes o en el cuerpo) y los descartes contados.
- Condición y resultado observable: un chip en línea cuenta como cuerpo y la lista de fuentes clave como panel.
- Fuente: motor/Runtime/Citas.cs:90-151
- Prueba: vector — motor/Tests/RondaPruebas.cs:39 (ElChipInlineEsCuerpoYLaListaDeFuentesClaveEsPanel) ; motor/Tests/RondaPruebas.cs:30 (LosCuatroDescartesDeT1)
- Plataforma: ambas

### CAP-012 · Procedencia del fin
- Qué hace: cada respuesta deriva si su fin fue observado o inferido.
- Condición y resultado observable: el informe muestra la condición de cada captura según su procedencia.
- Fuente: motor/Runtime/Dominio.cs:91-106
- Prueba: vector — motor/Tests/DominioPruebas.cs:65 (LaProcedenciaDistingueFinObservadoDeInferido) ; motor/Tests/Referencias.g.cs:689 (Procedencias)
- Plataforma: ambas

### CAP-013 · Aviso de prompts en investigación
- Qué hace: solo en investigación, con al menos dos prompts de usuario leídos, compara normalizados.
- Condición y resultado observable: «⚠ Los prompts de usuario capturados NO coinciden entre proveedores ({n} versiones distintas) — revisar antes de comparar respuestas.» o «Prompt de usuario: coincide en los {n} proveedores donde se pudo leer.»; el primero se anuncia como problema.
- Fuente: motor/Runtime/Puerta.cs:1340-1368 ; unity/Assets/Interfaz/PantallaRonda.cs:786-788
- Prueba: vector — motor/Tests/PuertaPruebas.cs:630 (ElAvisoDePromptsEsElMismoQueEnTypeScript) ; motor/Tests/Referencias.g.cs:605 (AvisosPrompts)
- Plataforma: ambas

### CAP-014 · Estado de generación sin inventar
- Qué hace: cada 1,5 s la app pide `estado` a cada página: generando, largo, quietud, fin «observado» (el control de detener desapareció con texto) o «deducido» (texto quieto la ventana de la spec) y zoom; si la página no responde, se borra el dato en vez de inventarlo.
- Condición y resultado observable: el panel pasa a «Parece terminado» solo con fin observado o deducido; la app avisa y la persona decide cuándo capturar.
- Fuente: pagina/src/pagina.ts:415-446 ; unity/Assets/Interfaz/PantallaRonda.cs:27 ; unity/Assets/Interfaz/PantallaRonda.cs:279-302
- Prueba: manual — 1. Enviar la pregunta en un panel de prueba. 2. Ver «Respondiendo» mientras escribe. 3. Ver «Parece terminado» al terminar.
- Plataforma: ambas

### CAP-015 · Estado de cada panel sale del registro
- Qué hace: el estado es capturado, con problema, respondiendo, parece terminado (observado o deducido), pegado falta enviar o por pegar, calculado del registro y de lo pegado en la sesión; quien no es rol de la etapa figura capturado si dejó su hecho.
- Condición y resultado observable: tras capturar, el panel muestra «Capturado» aunque la página siga generando.
- Fuente: motor/Runtime/Puerta.cs:1288-1338
- Prueba: vector — motor/Tests/PuertaPruebas.cs:472 (ElEstadoDeCadaPanelSaleDelRegistro) ; motor/Tests/PuertaPruebas.cs:498 (ElEstadoDelPanelSigueAlPasoCuandoEmpiezaLaOperacion) ; motor/Tests/PuertaPruebas.cs:408 (EnLasEtapasDeLosRolesLoYaCapturadoSigueCapturado)
- Plataforma: ambas

### CAP-016 · Recapturar integrador o verificadores
- Qué hace: vuelve a leer el integrador o los dos verificadores; una lectura fallida, bajo el umbral o (verificador) sin formato queda como ErrorCaptura y no reemplaza a la buena. Sin informe previo: «No hay un informe de integrador en esta ronda todavía. Usa "Pegar integrador".» / «No hay una verificación en esta ronda todavía. Usa "Pegar verificación".».
- Condición y resultado observable: con éxito, «{nombre}: {rol} recapturado, {n} caracteres ({k} en el registro; se usa el último)»; si falla, «{nombre}: el {rol} no se recapturó ({error})».
- Fuente: motor/Runtime/Puerta.cs:699-732 ; unity/Assets/Interfaz/PantallaRonda.cs:1160-1175
- Prueba: vector — motor/Tests/PuertaPruebas.cs:447 (UnaRecapturaFallidaQuedaComoErrorYNoReemplaza) ; motor/Tests/Referencias.g.cs:584 (MensajeRecaptura)
- Plataforma: ambas

### CAP-017 · Imágenes y archivos de los investigadores
- Qué hace: en la investigación, después de capturar el texto de un investigador cuya spec trae «binarios», guarda las imágenes de 128 × 128 o más y lo que bajan los botones de descarga del turno (pulsa solo lo que nombra la spec; nunca envía). Cada archivo queda en archivos\<rondaId>\<sha256>.<ext> con un hecho «archivo» después de su respuesta, y el informe los copia a la subcarpeta «Archivos de los investigadores» como «{Proveedor} — {n}.{ext}», con la sección "\n\n### Archivos de esta respuesta\n\n- {nombre}: {tipo}, {tamaño}" en la respuesta. Sin la parte de la investigación, ni subcarpeta ni sección. Un proveedor sin «binarios» captura y avisa como antes; fuera de una captura, una descarga sigue como en el navegador. Recapturar a un investigador cuando la etapa ya es la revisión de pares pero su prompt todavía no se armó también busca sus archivos (PART-052, E1 B): gana la última captura.
- Condición y resultado observable: con todo guardado, «De {Proveedor} se guardaron {resumen} de la respuesta. Quedan en el registro y van al informe.»; si falta alguno, «De {Proveedor} se guardaron {g} de {t} archivos de la respuesta. No se guardaron: {lista}. Si los necesitas, pídele que escriba su contenido en el chat y vuelve a capturar.», con los motivos «la página no empezó la descarga en 10 s», «la descarga no terminó en 30 s», «se acabó el tiempo de captura de esta respuesta (90 s)», «pesa más de 25 MB», «pasó el tope de 12 archivos por respuesta» y «la página no entregó el archivo». Techos (PART-052): cada descarga se sigue por su DownloadOperation; se acepta solo mientras espera un candidato y es de ese candidato (las dos de un mismo clic son suyas); la que no empieza en 10 s se corta con su motivo y, durante 5 s después (también tras un pedido de descarga fallido), toda descarga que empiece se cancela, así una tardía no pasa al siguiente; la que no termina en 30 s se cancela; la captura de una respuesta no pasa de 90 s y los candidatos que quedan llevan su motivo. Una imagen que el fetch por defecto no trae se pide otra vez con las cookies de la cuenta (Grok). Un menú que no ofrece el botón de descarga (un artefacto de Perplexity sin archivo) no es falla. ChatGPT: la falla de descargas de PART-051 no se reprodujo en el cuadro de 2 × 2 (bench/resultados/causa-descargas-52.json); el clic queda igual y el techo de 10 s la corta si vuelve. En la carpeta del informe: «{n} archivos de los investigadores, en la subcarpeta "Archivos de los investigadores".» o «{k} de {n} archivos de los investigadores se copiaron a su subcarpeta; faltan: {lista}.».
- Fuente: crates/nucleo/src/archivos.rs ; crates/nucleo/src/puerta.rs (registrar_archivos, entregar_carpeta) ; crates/paneles/src/lib.rs (capturar_binarios, seguir_descargas) ; datos/pagina/binarios.js ; crates/app/src/interfaz.rs (capturar)
- Prueba: vector — crates/nucleo/src/archivos.rs (el_tipo_sale_de_los_bytes, avisos_literales, se_guarda_una_vez_con_su_sha256) ; crates/nucleo/src/puerta.rs (los_archivos_de_la_investigacion_quedan_por_sha256_tras_su_respuesta, los_topes_dan_el_aviso_parcial_con_cada_motivo, el_informe_trae_los_archivos_en_su_subcarpeta_y_en_la_seccion, el_informe_nombra_el_archivo_que_no_se_pudo_copiar, sin_la_investigacion_el_informe_no_trae_archivos) ; crates/paneles/src/lib.rs (fuera_de_una_captura_la_descarga_sigue_como_en_el_navegador) ; crates/app/src/pruebaronda.rs («archivos de Grok guardados», con la imagen que pide cookies; «aviso parcial de los archivos de Perplexity», con la descarga tardía cancelada, la siguiente con su propio archivo y el techo de la respuesta; «recapturar antes de la revisión de pares busca los archivos»; «archivos de los investigadores en su subcarpeta»)
- Plataforma: Windows (las descargas se siguen con WebView2)

### CAP-018 · Fuentes que la página muestra aparte
- Qué hace: si la spec del proveedor trae «fuentes», al capturar abre el botón de fuentes del último turno, lee sus enlaces, lo cierra y los agrega al final del texto capturado. Si la página no las da, la respuesta se captura igual.
- Condición y resultado observable: el texto capturado termina en "\n\nFuentes que la página muestra aparte:\n- {texto visible} — {url}", una línea por enlace.
- Fuente: crates/paneles/src/lib.rs (leer) ; datos/pagina/binarios.js (fuentes)
- Prueba: vector — crates/app/src/pruebaronda.rs («fuentes de Grok al final del texto»). Ningún proveedor real la trae todavía: en la medición del 2026-12-08 Gemini no mostró botón de fuentes.
- Plataforma: ambas

### CAP-019 · Formatos de los archivos y línea de formatos
- Qué hace: un .pptx se clasifica como pptx, como docx y xlsx, y pasa a las etapas; un .zip se captura y se guarda, pero no pasa a ninguna etapa, con el motivo «es un ZIP». Al pegar la pregunta de la investigación la app le agrega una sola vez, aunque se vuelva a pegar, la línea «Si fueras a entregar archivos, nunca con archivos ZIP.», y el informe la nombra en «Condiciones de la ronda» (PART-053, PART-054). Desde PART-054 no hay lista de formatos: todo archivo capturado pasa a las etapas, anónimo, salvo el ZIP y lo que por dentro es un ZIP («es un ZIP»), un comprimido reconocido por su firma, gzip, 7z, rar, bzip2 o xz («no se pudo revisar entero»), y un ejecutable de Windows con firma MZ («es un ejecutable»). El texto UTF-8 de cualquier extensión se tapa como el texto y un tipo «otro» va como «P{n}-{k}.<ext>.txt»; un binario desconocido, o un texto que no es UTF-8, pasa con su extensión si sus bytes no nombran a un proveedor en ASCII ni en UTF-16, en un arrastre aparte después de los demás. En el informe, un tipo «otro» sigue como .bin. Cada archivo se revisa y se copia una sola vez por etapa, y esa copia sirve a todos los destinos (PART-057). La copia guardada se reusa si su largo y su fecha no cambiaron; si cambiaron, se compara su sha256 (PART-058).
- Condición y resultado observable: la pregunta pegada en cada investigador termina con esa línea exactamente una vez.
- Fuente: crates/nucleo/src/archivos.rs (tipo, PASAN, LINEA_FORMATOS, con_linea_de_formatos) ; crates/nucleo/src/informe.rs ; crates/app/src/interfaz.rs
- Prueba: vector — crates/nucleo/src/archivos.rs (el_tipo_sale_de_los_bytes, la_pregunta_se_pega_con_la_linea_de_formatos_una_vez) ; crates/nucleo/src/informe.rs (informe_dice_que_la_app_agrego_la_linea_de_formatos) ; crates/app/src/pruebaronda.rs (pregunta_pegada en las comparaciones del compositor)
- Plataforma: ambas

## Invariantes

### INV-CAP-001 · Una lectura fallida nunca reemplaza a la buena
- Qué nunca pasa: una recaptura con error o bajo el umbral se convierte en la salida vigente.
- Fuente: motor/Runtime/Puerta.cs:704-713
- Prueba: vector — motor/Tests/PuertaPruebas.cs:447 (UnaRecapturaFallidaQuedaComoErrorYNoReemplaza)

### INV-CAP-002 · Capturar lo decide la persona
- Qué nunca pasa: la app captura sola al detectar el fin; el estado solo avisa.
- Fuente: pagina/src/pagina.ts:415-421 ; unity/Assets/Interfaz/PantallaRonda.cs:508-516
- Prueba: manual — 1. Enviar la pregunta en un panel de prueba y esperar «Parece terminado». 2. Esperar 1 minuto sin tocar nada. 3. Comprobar que el registro no tiene la Respuesta.

### INV-CAP-003 · Sin dato de la página no se inventa estado
- Qué nunca pasa: el sondeo deja un estado viejo o supuesto cuando la página no respondió.
- Fuente: unity/Assets/Interfaz/PantallaRonda.cs:294-297
- Prueba: manual — 1. Recargar un panel durante el sondeo. 2. Comprobar que su estado vuelve a «Pegado, falta que envíes» o «Por pegar» y no queda «Respondiendo».

### INV-CAP-004 · Un archivo se guarda una vez y por su contenido
- Qué nunca pasa: un archivo de un investigador queda con un nombre que dio la página, se escribe dos veces o se sobrescribe; la misma imagen por fetch y por su botón de descarga cuenta dos veces. El nombre es su sha256 y el tipo sale de los bytes, no de la extensión.
- Fuente: crates/nucleo/src/archivos.rs (guardar, tipo) ; crates/nucleo/src/puerta.rs (registrar_archivos) ; crates/paneles/src/lib.rs (al_empezar_descarga)
- Prueba: vector — crates/nucleo/src/archivos.rs (se_guarda_una_vez_con_su_sha256, el_tipo_sale_de_los_bytes) ; crates/nucleo/src/puerta.rs (los_archivos_de_la_investigacion_quedan_por_sha256_tras_su_respuesta)

### INV-CAP-005 · Un SVG con código activo nunca se entrega como imagen
- Qué nunca pasa: un SVG con «<script», «javascript:», «<foreignObject» o un atributo que empieza con «on» seguido de «=» llega al informe como .svg. Se guarda como texto en archivos\<rondaId>\<sha256>.svg.txt y en la subcarpeta del informe va como «{Proveedor} — {n}.svg.txt», con el tipo «imagen SVG con código, guardada como texto». Uno sin código sigue como .svg (PART-052).
- Fuente: crates/nucleo/src/archivos.rs (tipo, tiene_codigo, extension, etiqueta) ; crates/nucleo/src/puerta.rs (entregar_carpeta)
- Prueba: vector — crates/nucleo/src/archivos.rs (el_tipo_sale_de_los_bytes) ; crates/nucleo/src/puerta.rs (el_svg_con_codigo_va_como_texto_en_el_informe)

### INV-CAP-006 · Ninguna copia para las etapas nombra a un proveedor en sus datos internos
- Qué nunca pasa: llega a una etapa una copia cuyos datos internos nombran a un proveedor. PNG sin tEXt, iTXt, zTXt, eXIf, caBX ni un iCCP que nombre; JPEG sin APP1 a APP15, COM ni lo que sigue al fin de la imagen; WebP sin EXIF ni XMP; GIF sin comentarios ni XMP; SVG, .md, .txt y .csv con los términos tapados como en el texto de las respuestas; PDF tapado en el lugar y con el mismo largo fuera de los streams, y sin copia si el término está en un stream, comprimido o crudo, o en hex; .docx, .xlsx y .pptx sin copia si un nombre o un contenido de su ZIP nombra; el ZIP nunca; el SVG con código va como «.svg.txt», tapado (PART-054). JPEG: se quedan APP0, los APP2 «ICC_PROFILE», revisados juntos, y el APP14 «Adobe» si no nombran a un proveedor; el ICCP de WebP que nombra se va y se apaga su bandera en VP8X (PART-054). Lo inflado y lo sin comprimir no pasan de 64 MiB por archivo ni de 4096 entradas; lo que pasa el techo no tiene copia. Lo que se ve en los píxeles no se revisa (PART-053). En un binario desconocido y en los bytes de un stream de PDF, inflado o crudo, un término de 5 caracteres o más cuenta siempre, y uno más corto solo si cae en un tramo de al menos 8 caracteres imprimibles, en ASCII o en UTF-16; el UTF-16 se busca como patrón con sus ceros. Tres letras entre bytes no imprimibles no delatan a nadie (PART-057). En un PDF, cada término de un stream sin /Filter se tapa en su lugar, con el mismo largo, y un stream /Subtype /application#2Fc2pa se llena de ceros, con el mismo largo, tenga o no filtro: las credenciales C2PA nunca pasan, igual que en PNG (caBX) y JPEG (APP11) (PART-058).
- Fuente: crates/nucleo/src/anonimizar.rs (copia_anonima)
- Prueba: vector — crates/nucleo/src/anonimizar.rs (png_sin_metadatos_ni_credenciales, png_sin_el_perfil_de_color_que_nombra, jpg_sin_app1_ni_comentarios, jpg_sin_appn_ni_lo_que_sigue_al_fin, webp_sin_exif_ni_xmp_con_tamano_y_banderas_al_dia, gif_sin_comentarios_ni_xmp_con_bucle, texto_tapado_como_las_respuestas, pdf_tapa_sin_cambiar_el_largo, pdf_que_nombra_dentro_de_lo_comprimido_o_en_hex_no_tiene_copia, pdf_con_un_stream_sin_comprimir_que_nombra_no_tiene_copia, ooxml_limpio_pasa_tal_cual_y_el_que_nombra_no, ooxml_con_demasiadas_entradas_no_tiene_copia, ooxml_que_pasa_el_techo_sin_comprimir_no_tiene_copia, zip_y_desconocidos_no_tienen_copia)

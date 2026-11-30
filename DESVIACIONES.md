# Desviaciones respecto de ChatCouncil-Unity

Cada cambio de este archivo se aparta a propósito del comportamiento de la Unity, con evidencia, y la prueba de paridad correspondiente deja de ser el criterio.

## PART-022 (D35 a D38)

- Los prompts de operación (`prompt-operacion.ts`), del integrador (`prompt-integrador.ts`) y del redactor (`prompt-redactor.ts`) cambian respecto de la Unity (pasos B1 a B6). Los hashes DAT-002 de esos tres se actualizaron en `crates/nucleo/src/datos.rs`.
- El integrador lee la tabla de hallazgos desde un archivo adjunto con marcas (B4), como el redactor.
- Tres pruebas de paridad contra vectores de la Unity quedan `#[ignore]` con este motivo, hasta regenerar los vectores desde la app:
  - `operacion_los_prompts_de_operacion_son_los_de_la_unity`
  - `prompts_los_de_los_roles_en_la_corrida_son_los_de_la_unity`
  - `ronda_entera_deja_los_mismos_hechos_que_la_unity`
- `operacion_la_corrida_de_la_unity_da_los_mismos_sellos_y_prompts` sigue activa: conserva los siete sellos byte a byte y deja de comparar los prompts.
- El texto de control de lectura (R32) cambió también en los vectores `Controles.json` e `InformeDeRonda.json`.
- Cubren lo cambiado: `operacion_el_prompt_lleva_la_cantidad_de_respuestas_de_la_ronda` y la prueba de roles de `prompts.rs`.
- El aviso de prompts de captura (R18) compara cada mensaje con la pregunta pegada y nombra los paneles que no coinciden: cambió `CorridaAviso.json` y se quitó la prueba con `AvisosPrompts.json`.
- Las filas iguales de un mismo operador se juntan en la tabla (R14) y el nombre del archivo de operación ya no lleva el código estable (R27).

## CC-2 (2026-11-26): excepción a ADR-0011, solo para este lote

- Juan, verbatim: «quiero sobreescribir esa regla para este lote, envía los mensajes de prueba tú» y «en la parte 3 enviar a todos y "si" hazlos tú también». En este lote Code pulsa «Enviar a todos» y «Sí» en la ronda CC-2 (y envió los mensajes de prueba de Muse). Contradice AGENTS.md y ADR-0011; vale solo para este lote y vuelve a regir después.

> **REVOCADA (2026-11-26, Juan: «ahora sí esos los haré yo, ignora la excepción de antes»).** Lo escrito arriba sobre que Code pulse «Enviar a todos» y «Sí» YA NO APLICA: los pulsa Juan. Rige ADR-0011.

## PART-031 (2026-11-27)

- El prompt prohibía ampliar la guarda de anonimato más allá de lo que fija; Juan levantó esa regla para `/help` con «E1B E2A» (E2 A): `www.kimi.ai/help/features/<id>` es una página pública de ayuda y dejaba «Pegar la operación» en 0 de 7. `/helpx`, `/en/helper` y las rutas con `..`, `.` o `%2e` siguen siendo fuga.
- Muse (solo panel) es elegible como integrador o redactor desde esta build («E1 B»): se adelantó la elegibilidad al orden del prompt, que la probaba antes (T1 y T2). Nunca investigador ni verificador; los roles por defecto (RON-002) no cambian y CONOCIDOS sigue en 10. Que Muse sea integrador de la app real solo ocurre si T1 y T2 aprueban.
- La versión sale de publicar.yml (0.2.<run_number>): no hay un parche que subir a mano en Cargo.toml.
- PENDIENTE (pedido de Juan, 2026-11-27, aún sin hacer): (1) volver a pegar la Operación. Si una etapa ya se pegó y Juan debe cambiar de cuenta de Google por límite de uso, la app debe dejarle volver a pegar esa etapa; hoy no lo permite (causa sin diagnosticar). Falta diagnosticarlo en una copia y decidir la regla (p. ej. repetir el pegado solo de los paneles sin respuesta capturada). (2) Quitar «Nueva» de ChatCouncilNueva: exe, carpeta de instalación (Programs\ChatCouncilNueva), instalador (ChatCouncilNueva.iss), actualizador y su asset, textos y rutas. Toca el mecanismo de actualización: va en un lote propio, con decisión de Juan; si la carpeta de datos también cambia, con migración.

## PART-032 y PART-033 (2026-11-28)

- nucleo tiene su primera dependencia de ejecución: sha2 0.11.1 (antes solo de pruebas), para el sha256 del archivo que se pega.
- Los hechos nuevos «pegado» y «aviso-captura» se suman a los dieciséis de la Unity; el registro sigue append-only y los vectores reales de la Unity no cambian.
- «Volver a pegar» en un rol continúa con los demás paneles si uno falla; el pegado normal se detiene en el primer fallo. En la verificación, olvidar el pegado de un solo panel no quita el del otro (el prompt es uno para los dos).
- Redactor: el orden «capturado quita» no puede darse, porque la etapa avanza al capturar.
- B1 cambió los vectores y los sha256 de PROMPT_INTEGRADOR (11d55335…) y PROMPT_REDACTOR (1f648419…).
- A7: el doble clic en un rol sin página no se pudo reproducir en rojo en pruebaronda (crear_panel termina en el mismo turno); la guarda es defensiva. Sin verificar con ratón real.
- B2: el conteo de mensajes mira todas las coincidencias de userMessage sin respetar `exclude` y no mira dentro de iframes (límite conocido). pagina.js sin cambio (sha256 39b048ce…).
- Pendiente, no medido: bytes del integrador y el redactor de la ronda 0e319605… sobre la copia de CC-2.

## PART-034 (2026-11-28)

- El binario es ChatCouncil.exe y la carpeta Programs\ChatCouncil. El instalador no reutiliza la carpeta anterior (UsePreviousAppDir=no) y borra Programs\ChatCouncilNueva solo si ChatCouncilNueva.exe se puede borrar (espera hasta 10 s); si no, la instalación sigue y la carpeta vieja queda con su desinstalador huérfano. Un instalador silencioso no puede avisarlo en pantalla.
- El Release publica ChatCouncil-instalador.exe y una copia con el nombre ChatCouncilNueva-instalador.exe para que las versiones instaladas (0.2.29 y anteriores) se actualicen. Tras el primer Release con este cambio, el asset con el nombre viejo ya instala la carpeta nueva: el job migracion del CI avisa y sale en vez de probar una migración que ya no existe con ese asset.
- Caso rojo del job migracion (corre en cada CI): con /DSinUsePreviousAppDir=1 el instalador nuevo cae en Programs\ChatCouncilNueva (confirmado en la PR #15).
- Respaldo del instalador 0.2.29: C:\cc-target\respaldo\0.2.29\ChatCouncilNueva-instalador.exe, sha256 C2D8F0DC187E44B8A6783454EB561B4C63824FFBEC75F605F4432B011A06941B.
- Los registros históricos (PLAN_EVIDENCE.md, planes cerrados, bench/resultados, docs/revisiones, handoff anterior) conservan el nombre viejo.

## PART-035 (2026-11-28)

- «Muse (Meta)» pasa a «Muse» en specs.json, dominio.rs y pruebainterfaz.rs; el id «muse» no cambia. El sha256 de specs.json cambió a f7554ff9f1451a57379b46f6f2915f6b05229b001bdce22121fce064af6405a2 (prueba specs_json_coincide_con_dat_001).
- Rojo antes del cambio: pruebainterfaz fase 2 dio 9/10 al buscar «Muse».
- Hallazgos de la revisión de PART-034 que quedan abiertos (fuera de alcance, para Juan): UsePreviousAppDir=no vale para todas las actualizaciones futuras; si ChatCouncilNueva.exe sigue vivo, la carpeta vieja queda; bench/medir.ps1 usa el mismo nombre de proceso que la Unity (la guarda de la línea 347 aborta si hay otra abierta).


## Correcciones al cierre del Paso 1 (2026-11-28)
- PLAN_EVIDENCE (PART-035) decía «Revisión ponytail: diff mínimo, sin hallazgos» antes de que corriera la revisión. Corrida al cierre sobre 7f22361..ef903d1: sin hallazgos. PLAN_EVIDENCE es append-only; esta nota es la corrección.
- PLAN_EVIDENCE (PART-032) sobrestimó la revisión aplicada. No se aplicaron: exclude en el contador userMessage; fallo a medias de registrar_pegado en difundir; sonda de captura en serie sin tiempo límite (toca rendimiento); clave abriendo sin guarda Drop; seccion_pegados con las specs embebidas; aviso «N mensajes tuyos» sin nombre de proveedor (texto literal del prompt).
- C6: tras 0.2.30 Programs\ChatCouncilNueva quedó vacía hasta la instalación de 0.2.31 (~40 min). Se reporta como carpeta que no se pudo borrar.
- C4: restos de ChatCouncilNueva en ci.yml, probar-migracion.ps1 y actualizador.rs:242, además de los tres sitios del prompt.
- Versión en Ayuda confirmada en pantalla solo para 0.2.31.

## PART-036 (2026-11-28)

- Rojo de A2: con la sonda en serie y un cuelgue finito de 5 s en un panel, la captura tardó 5.4 s, no el techo de 90 s; el parche de medición vive fuera del repo (C:\cc-target\medicion). Verde: con TECHO_SONDA de 2 s y sondas en paralelo la captura queda a menos de 3 s más que sin el panel colgado.
- La Puerta no tenía las specs en uso: se agregó el campo specs (usar_specs) y hilo.rs lo llena con specs_en_uso(datos). El informe usa esas specs para «Lo que se pegó».
- El prompt decía seccion-proveedores.json; el código usa seleccion-proveedores.json.
- A5: la prueba que falla el segundo anotado usa un registro de solo lectura de Windows; en Linux con root no falla y la prueba no vale ahí (CI corre en Windows).
- B3: parada por falta de datos, como pide el prompt. La ronda 0e319605… de la copia tiene 0 salidas vigentes de operadores y 0 hallazgos (la ronda quedó antes de la etapa Operación), así que la tabla del integrador va sin filas: el archivo del integrador mide 55 bytes UTF-8 (2 líneas, sha256 0375030e…401b), solo encabezado. El pool sale como en la app (pool_de_investigadores de los roles). El redactor no se arma: falta un hecho informe-integrador de esa ronda (informe_vigente, puerta.rs); lo que alimenta la tabla y falta son salida-operador y hallazgo (para_tabla y salidas_vigentes_de_ronda). La copia no cambió (sha256 294b4909… antes y después). GLM no tiene limiteArchivoBytes en specs.json: sin porcentaje (referencia: DeepSeek 90000). La primera versión de la prueba armaba el pool con sellos, que CC-2 no tiene; se corrigió y da el mismo número.
- B2 no se ejecutó. En la etapa Investigación un rol no aparece en la lista sin página: mostrar_rol lo agrega a roles_mostrados después de crear_panel_de, y una falla va a falla_al_abrir, que seleccionar excluye (interfaz.rs, mostrar_rol y seleccionar). «Mostrar los paneles de los roles» abre los tres roles de una vez (6 a 9 documentos en agent-desktop). Lo que se probó con ratón real no ejercita la ruta sin página, así que no cuenta como B2. La guarda de A7 queda cubierta solo por su prueba unitaria.
- Hallazgo de la revisión que no se aplicó: si registrar_intentos falla después de abrir_ronda, el aviso dice «no se pudo abrir la ronda» con la ronda ya abierta (interfaz.rs, cierre de pedir). A5 cubre solo el fallo al anotar el pegado.
- B1: capturas de «Volver a pegar en este panel…» y «Volver a pegar toda la etapa…» hechas con «Cancelar» en cada una, en C:\cc-target\tmp (b1-volver-panel.png, b1-volver-etapa.png). ChatGPT se quitó de la selección del perfil de prueba. Las páginas simuladas no tienen compositor en 5 de 6 paneles, así que «Pegada en 1 de 6».
- ponytail:ponytail-review se corrió como agente de solo lectura sobre git diff origin/main -- crates (ver el informe).

## PART-037 (2026-11-29)

- CC-2 (D59): bench/resultados/cc2-archivos.json reemplaza el de PART-036. Con la copia del registro real (sha256 antes y después f9f3c2f9…5e67, igual al del registro real): 7 salidas vigentes de investigadores y 339 hallazgos en la tabla. Archivo del integrador 77.747 bytes (486 líneas, 86,4 % del límite de DeepSeek de 90.000); del redactor 245.827 bytes (1.804 líneas, 273,1 %). Solo DeepSeek tiene limiteArchivoBytes. Roles de la medición: por defecto (GLM integra y redacta); los reales son Muse y GLM.
- Rojo guardado antes del verde: A11, B3 y D1 (ver PLAN_EVIDENCE). El rojo de C5 (ventana de partes) no se guardó: la prueba nueva se escribió junto con el código; queda solo su verde en pruebaronda 119/119.
- Revisión (rust-reviewer y ponytail-review) aplicada: se quitó Partes::a_claves sin uso y un comentario viejo. No aplicada, para Juan: (1) Esc o clic en el fondo del diálogo de partes guarda lo marcado y, al armar, arma el informe solo con el informe final (es el texto literal del diálogo); (2) si hay otra acción en curso, «Guardar» se cierra sin guardar ni avisar (en_accion); (3) la comprobación de capa abierta en dialogo_partes va antes del await; (4) elegir «revisión de pares» sin salidas vigentes no crea la subcarpeta ni dice por qué; (5) armar repite el cálculo de secciones que luego descarta y la subcarpeta de revisiones duplica el bloque de respuestas; (6) con intentos sin anotar y todos pegados el aviso aún invita a «Enviar a todos»; (7) las conversaciones .jsonl anteriores ya no se listan (D59, intencional) y se borraron los módulos de medición de tests anteriores.

## PART-038 (2026-11-29)

- E1: el texto viejo de las dos frases y del tramo «QUE TIENES QUE HACER» estaba exacto. Rojo de E2: la prueba de cinco campos no compilaba (E0609: no field estado on type Hallazgo). Hashes de los prompts en datos.rs: revisión de pares f03fc8b8… → bae760cd…; integrador 0c03135d… → 00e2d32c…; redactor c5def77e… → e2fd8cfb…; verificador sin cambio.
- Vectores cambiados (se agregó el campo estado): ParaTabla, HallazgosIntegrador, Tabla, HallazgosParseados, RegistroLineas, RegistroVigentes, Vigentes, CorridaRevisionParesLineas, ArchivosRedactor (encabezado y filas), InformesFinales e InformeDeRonda (línea «Estado: No revisado.»). Antes sin estado; después con él (los de entrada con valores variados; los que salen de líneas de cuatro campos, NO_REVISADO).
- E3: ninguna guarda de anonimato revisa las descripciones de los hallazgos (fugas_de_proveedor_en_urls corre sobre las respuestas). Se agregó una prueba: una dirección pública de fuente pasa y una de chat (chatgpt.com/c/…) sigue siendo fuga.
- E4: las dos líneas nuevas del integrador no traen CONFIRMA, CONTRADICE, NO_ENCONTRADA, «ARCHIVO:», «TITULO:» ni «[H» (prueba en datos.rs). También se agregó estado a HallazgoParaIntegrador y filaDe en prompt-integrador.ts.
- E8: pruebaronda 121/121; el grep del registro .v2.jsonl de la prueba da 0 para «operador» y 0 para «operacion»; el informe trae una línea «Estado:» por hallazgo.
- Fuera de la lista, no cambiado: ronda.rs:324 (pista del paso) aún dice «activa el razonamiento, sin búsqueda web» para la revisión de pares, ahora contradictorio con E7; la frase de las plantillas «CUANDO NO PUEDAS REGISTRAR…» sigue diciendo que las líneas LIMITACION llevan «tres campos en vez de cuatro» (el prompt manda no cambiar el resto).
- Revisión (rust-reviewer y ponytail-review): aplicado el estado por defecto NO_REVISADO en para_tabla. No aplicado: (1) el cuarto campo se compara exacto, por lo que «Verificado» o «**VERIFICADO**» caen a cuatro campos y NO_REVISADO sin avisar (es lo que pide E2); (2) una línea cortada justo tras el estado entra como hallazgo con descripción igual al estado; (3) estado como Texto y no enum, y pruebas de plantillas con aserciones repetidas.

## PART-039
- Cambios de guarda fuera de la lista de archivos, permitidos por LÍMITES (guarda de lo que cambia): el sha256 de PROMPT_REVISION_PARES en crates/nucleo/src/datos.rs (prompts_coinciden_con_dat_002, de bae760cd… a 954772e0…); crates/nucleo/src/revision_pares.rs (prueba nueva de B); crates/app/src/pruebaronda.rs (la prueba del foco tras el menú buscaba el botón «Más…» por nombre; ahora su nombre accesible es «Más acciones del panel …», y se agregó la comprobación de que F4 llega a «Más…»). tests/vectores/CorridaRevisionParesLineas.json guarda prompts grabados con la línea vieja: es dato registrado (solo se parsean sus salidas), no se tocó.
- C: «verificado» en minúsculas ahora es estado (cambio a propósito de parseos_un_cuarto_campo_que_no_es_estado_es_parte_de_la_descripcion, D60.3). Una descripción de cuatro campos que sea exactamente una palabra de estado se descarta como cortada.
- E: la comprobación de foco «Más…» va en pruebaronda y no en pruebainterfaz: en pruebainterfaz el foco de UIA no estaba en la app (otra ventana al frente) y la prueba era frágil. En pruebainterfaz se comprueba el nombre accesible de «Más…» y su presencia junto a «Ronda…». La fila quitada llevaba también el icono de estado del panel (Icono); en la vista ancha ya no se ve, el estado queda en la fila de la lista. Ronda.pagina pasó a pub(crate) para que la prueba ponga el zoom.
- Revisión (rust-reviewer y ponytail-review). No aplicado, fuera del alcance o decidido por el lote: (1) Tab llega a «Más…» antes de la lista, pero F4/F5 siguen guia → lista → cabecera → página; el lote fija el orden con enfocar("cabecera"). (2) El nombre accesible de «Más…» lleva el título con la palabra de estado y el zoom, que cambia con el sondeo; es la forma que pide el lote. (3) La prueba de «Más…» no compara posiciones y la de líneas cortadas no cubre «**» como descripción ni LIMITACION. (4) El problema del panel se verifica con reintentos porque el sondeo de la Ronda lo reescribe cada 1,5 s; la lectura negativa («vacío») es débil por eso.

## PART-040
- Rojo de C, D y E: las pruebas se escribieron junto con el código; no hay un rojo registrado para esas tres partes ni para la bandera de F (solo su verde); sí para A.
- El clic físico de A no tiene prueba automática: habría que simular el clic. Se comprobó con agent-desktop en la release (clic, F1, doble clic, Enter y Espacio).
- B no se reprodujo: la prueba con aviso de 0, 1 y 2 líneas dio verde a la primera. Queda el arreglo defensivo (changed area-x/area-y) y los eventos «area» del diagnóstico para verlo en la app real.
- «Abrir la carpeta del archivo adjunto» escribe en <datos>\adjuntos aunque no haya diagnostico.on (es una acción del usuario, no del diagnóstico). Sin revisión vigente en ese panel la arma como «Volver a pegar» (revision_pares_pegada) para que la captura espere ese mismo archivo; no anota ningún hecho «pegado».
- La posición de la primera diferencia cuenta caracteres Unicode sobre el texto normalizado como pagina.js; «escritos» y «presentes» vienen de pagina.js en unidades UTF-16: con emojis no coinciden entre sí.
- explicar_fallo reconoce los errores por el prefijo de pagina.js («el texto no quedó», «el compositor ya tenía texto»); no hay prueba que ate ambos lados porque pagina.js no cambia en este lote.
- El diagnóstico guarda texto_pegado y texto_final completos y sin tope; el escritor vive en un static y no se vacía al cerrar. leer_compositor tras un fallo puede sumar hasta ESPERA_LEER (60 s) por panel si la página está colgada.
- part-040c: tras el merge de PART-040, publicar falló tres veces seguidas (124/126: «Mayús+F10 … menú de edición» con campo None y «enviar a todos … el foco vuelve al botón»; ambas por UIA) mientras en local pasaban. Se quitó changed area-x/area-y, la única novedad en la ruta caliente; la prueba de B sigue en 24/24 sin él.
- part-040d (diagnóstico, no arreglo): publicar siguió fallando con 040c; esta rama revierte focus-on-click: false de FilaPanel para ver si CI pasa. Si pasa, el arreglo de A (D63) queda sin hacer y hay que buscar otro.
- Revisión (rust-reviewer y ponytail-review): aplicados el envoltorio de avisos completos en los tres sitios de resultado y el rechazo de nombres con «.» o «:» en escribir_adjunto. area-cambio puede dispararse 2 a 4 veces por movimiento (sin medición; no se coalesció).

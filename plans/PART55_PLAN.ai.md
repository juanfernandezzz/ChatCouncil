@PlannablePlan v0.1

ID=PART-055
PH=Paso 1 · lote 3B · cierre: investigadores y operadores
SCN=SCN-055
OUT=Siete proveedores solo investigan y cinco solo operan; MiniMax, en su web, investiga en lugar de Perplexity, medido en el perfil de prueba con la cuenta de Juan; lo que se tapa y la guarda de fugas salen de los investigadores de cada ronda; comprobación en vivo con el binario final en una ronda nueva con los siete investigadores.
DEP=[PART-054]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que solo ChatGPT, Gemini, Claude, Grok, Mistral, Muse y MiniMax puedan investigar, que solo Kimi, Qwen, DeepSeek, Perplexity y GLM puedan operar, y que lo tapado siga a los investigadores.

CTX:
- SCN: Juan, 2026-12-13: «Sacamos Perplexity y metemos Minimax en su versión web.» (D83.1). Después: «saquemos totalmente a Perplexity de los investigadores, pero que quede como tercer verificador. Es importante que solo los 7 pueden ser investigadores y los otros 5 solo pueden ser operadores.» Y los nombres tapados siguen a los investigadores: si Perplexity no investiga, su nombre sale del filtro (D87).
- Hoy TERMINOS_BLOQUEADOS, CONOCIDOS y DOMINIOS_PROPIOS son constantes heredadas de la Unity (revision_pares.rs); tests/vectores es su oráculo.
- Precedentes: Muse (D47.4 y PART-030: spec medida en el perfil de prueba y aislamiento T1; PART-044 C3: términos y guarda); Grok (D64.3: selectores medidos, no supuestos).
- Consultado por Claude el 2026-12-13, a medir: la web oficial es agent.minimax.io; funciona con créditos y los gratis vencen; acepta archivos; el agente se llama Mavis desde mayo de 2026.

C:
- Solo cambian datos/specs.json, crates/nucleo/src (ronda.rs, ajustes.rs, revision_pares.rs, anonimizar.rs, puerta.rs, dominio.rs y datos.rs), crates/app/src (interfaz.rs, ventana.rs, pruebaronda.rs, pruebainterfaz.rs y autoprueba.rs), tests/paginas, openspec/specs, bench/resultados (minimax-55.json, adjuntos-53.json y vivo-55.json), plans/PART55_PLAN.ai.md, MASTER_PLAN.md, PLAN_EVIDENCE.md, PLAN_STATE.md y handoff.md.
- tests/vectores no se toca. Juan inicia sesión, envía y captura; Code nunca envía, nunca escribe credenciales y no cambia la configuración de la cuenta de MiniMax. El puerto de depuración, solo en el perfil de prueba y solo mientras Code mide.

F:
- datos/specs.json
- crates/nucleo/src/ronda.rs
- crates/nucleo/src/revision_pares.rs
- crates/nucleo/src/ajustes.rs
- bench/resultados/vivo-55.json

T:
- medir MiniMax; T1; adjuntos; binarios; clases; lo tapado y la guarda por ronda; MiniMax en el código; investigadores por defecto; vivo; pruebas.

AC:
1. bench/resultados/minimax-55.json, sin texto de las respuestas, trae: la dirección final de la página y si abre desde Chile; el método con que Juan inició sesión (solo su nombre); los selectores de compositor (con su tipo de escritura), envío, mensaje del usuario, mensaje del asistente, raíz y conversación nueva; si la conversación vuelve a abrirse al recargar; cómo se ve el fin de una respuesta (indicador o quietud) con su tiempo medido; cuánto acepta el compositor (100.000 caracteres pegados sin enviar: cuántos quedan y en cuánto tiempo); si «/» abre una lista de skills; si la página muestra el modelo; los créditos antes y después de cada respuesta, si la página los muestra.
2. Aislamiento (T1): un chat guarda la palabra «farol-83» y un chat nuevo pregunta por ella; minimax-55.json dice si la recordó. Si la recuerda, no frena: va al informe como riesgo.
3. El tope de adjuntos y los formatos que rechaza MiniMax, medidos con los 12 archivos sintéticos y 30 png, sin enviar, en specs.json («adjuntos») y en adjuntos-53.json, que además corrige la ruta del perfil.
4. Las imágenes y descargas de MiniMax («binarios»), medidas sobre su respuesta a la pregunta de muestra, con atributos estables y lo que depende del idioma marcado; si no entrega archivos, se dice y no lleva el grupo.
5. Clases: specs.json lleva «clase» en cada proveedor: «investigador» en chatgpt, gemini, claude, grok, mistral, muse y minimax; «operador» en kimi, qwen, deepseek, perplexity y glm. Ajustes ofrece en cada lista solo los de su clase; al guardar, uno fuera de su clase se rechaza con «{nombre} solo puede ser investigador.» o «{nombre} solo puede ser operador.»; al leer una selección guardada, uno fuera de su clase se descarta como un id desconocido (RON-005). Rojo y verde, y con teclado real en la app compilada.
6. Lo tapado y la guarda por ronda: specs.json lleva «terminos» en cada proveedor; lo que se tapa y lo que la guarda de URL bloquea sale de los investigadores de la ronda: sus términos, su id y el host de su newConversationUrl. Vale igual en la revisión de pares, las verificaciones, los archivos y la guarda. Rojo y verde: en una ronda sin Perplexity, «Perplexity» y «Sonar» no se tapan y «MiniMax» sí; una URL de la interfaz de un operador no frena la etapa y la de un investigador sí; las pruebas con tests/vectores siguen pasando con las listas de la Unity como dato de la prueba.
7. MiniMax en el código: specs.json trae «minimax» completo; dominio lo nombra «MiniMax»; sus términos son «MiniMax» y los otros nombres con que se presenta en su respuesta medida (ninguna palabra común del español). Rojo y verde: en el cuerpo anónimo para los demás no queda nada que delate a MiniMax (su nombre, un enlace a su interfaz y, si la medición lo muestra, un enlace a una página que publica su agente); sus páginas públicas (su documentación y las que publica su agente) se tratan como las de los demás proveedores, sin frenar la etapa.
8. Los siete investigadores por defecto son chatgpt, gemini, claude, grok, mistral, muse y minimax (RON-002).
9. Vivo con el binario final: en la ronda nueva del perfil de prueba, con los siete investigadores y la pregunta de muestra (con la línea de Juan una sola vez), Juan captura los siete y Code pega la revisión de pares sin enviar. vivo-55.json trae, por proveedor, los archivos guardados y su aviso, los adjuntos contados en los siete compositores con sus nombres P#-k y el tiempo del pegado por panel. ChatGPT y MiniMax reciben sus adjuntos; la png de Grok y el tercer archivo de Muse, guardados o con su motivo medido.
10. Las pruebas anteriores siguen en verde; las que usaban a Perplexity como investigador pasan a otro de su clase.

V:
- Los gates de PART-054, el vivo y la revisión independiente.

DONE:
- AC 1 a 10 con su salida en PLAN_EVIDENCE.md; plannable verify sin errores.

S:
- pendiente

# HANDOFF PARA EL PRÓXIMO LOTE
(Hechos comprobados en la rama part-050 hasta el commit de este archivo. PART-050 no cambia código de la app ni publica nada. Lo posterior al merge va solo en el informe, según D60.)

## PART-050 · medición del lote 3B
- Rama part-050 desde origin/main 08ec34d; PR en borrador, sin merge (sigue abierta para PART-051). Comprobación: git log --oneline 08ec34d..HEAD.
- Ronda de muestra de Juan: 07612700-e75c-4488-9f75-6395a366f302, única con el prompt «Prueba de formato para ChatCouncil» (bench/resultados/archivos-3b.json, rondaMuestra).
- Copia: un solo *.v2.jsonl en la carpeta real, aacbf12c-93be-4ae4-bb21-d70881225c57.v2.jsonl, en C:\cc-target\muestra50. sha256 b3603c859c22233a893ac5e101d1768d80ca213b02b5d10bfc1663fb91d645b1 en el origen antes, en el origen después y en la copia (sha256sum).
- Medidor fuera del repo: Python 3.14 con html.parser de la biblioteca estándar. El árbol se arma con los eventos del parser; no hay regex sobre el HTML. Caso de falla: 1/1/1, y 0/0/0 con el html vacío. La ruta está en el informe.
- Investigadores medidos: chatgpt, gemini, claude, grok, mistral, perplexity y muse, los siete capturados. Operadores: kimi (integrador registrado), qwen, deepseek y glm, sin hecho «respuesta» en la ronda (archivos-3b.json, operadores y operadoresConRespuesta = []).

## Lo medido, por proveedor (archivos-3b.json, porProveedor)
| proveedor | htmlBytes | img (https/blob/data/otro) | enlaces · externos · .pdf | aDownload | iframe | tarjetas | botones de archivo | fuentesHref |
|---|---|---|---|---|---|---|---|---|
| chatgpt | 129818 | 4 (3/0/1/0) | 3 · 3 · 1 | 0 | 0 | 3 span.truncate | «Abrir vista previa de <archivo.ext>» ×3, «Descargar archivo» ×3 | 3 |
| gemini | 1300 | 0 | 3 · 3 · 3 | 0 | 0 | 0 | ninguno | 3 |
| claude | 4285 | 0 | 0 | 0 | 0 | 0 | ninguno | 0 |
| grok | 53646 | 6 (5/0/1/0) | 3 · 3 · 0 | 0 | 0 | 2 span.grok-3r3qe3 | «Abrir <archivo.ext>» ×2, «Descargar <archivo.ext>» ×2, «Descargar», «/home/workdir/artifacts/<archivo.ext>» | 3 |
| mistral | 5840 | 1 (1/0/0/0) | 2 · 2 · 0 | 0 | 0 | 0 | ninguno | 2 |
| perplexity | 10417 | 0 | 3 · 3 · 3 | 0 | 0 | 2 p.my-2 | ninguno | 3 |
| muse | 68570 | 3 (0/1/0/2) | 6 · 6 · 0 | 0 | 0 | 0 | «Abrir imagen generada <texto>» (img blob dentro de button.hatch-chat-groupable-bubble); 2 botones con data-testid hatch-chat-file-card-<hex de la ruta del archivo> | 3 |
- img.conTamano = 0 en los siete: ninguna imagen trae width o height de 128 o más en un atributo o un estilo en línea.
- Hosts de img: chatgpt www.google.com; grok assets.grok.com y www.google.com; mistral chat.mistral.ai; muse sin host (1 blob y 2 src relativos).
- canvas: solo muse, 1. iframe: 0 en todos. pre/code: 0 en todos.
- Ningún proveedor entrega un archivo como <a download> ni como enlace blob o sandbox. Las descargas de chatgpt, grok y muse son botones.
- En muse, el data-testid de la tarjeta de archivo codifica en hex una ruta de la forma workspace/your_files/<carpeta>/<archivo.pdf|.md>.

## CC-3, redactor GLM (archivos-3b.json, cc3RedactorGlm)
- «<svg» en html 18, en textoCrudo 0. html: pre 11, svg 18, img 0, iframe 0.
- Los 18 svg están dentro de botones (svgFueraDeBotones 0); «&lt;svg» escapado 0; pre que empiezan con <svg 0.
- El html registrado no trae bloques SVG. Con el registro, R63 no se puede atribuir al paso de html a texto.

## Pendiente
- Kimi, Qwen, DeepSeek y GLM no se midieron como investigadores en esta ronda porque eran operadores. Tampoco se midió el iframe de archivos de Kimi.
- El registro no muestra qué entrega un botón de descarga al pulsarlo (blob, URL o diálogo). Medirlo pide interactuar con la página, y eso queda fuera de este lote.
- Gemini (1300 bytes) y Claude (4285 bytes, 0 enlaces) no traen imágenes ni archivos en el nodo capturado. Si la página los muestra, viven fuera de ese nodo, y el html no permite medirlo.
- Ramas remotas repeticion/* y part-046: las borra Juan. Copias de perfiles en C:\cc-target\tmp: se dejan.

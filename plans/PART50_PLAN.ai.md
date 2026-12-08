@PlannablePlan v0.1

ID=PART-050
PH=Paso 1 · lote 3B · medición
SCN=SCN-050
OUT=Medición, por proveedor, de cómo entrega cada página sus imágenes, archivos y fuentes en una respuesta capturada, y de si la captura del redactor GLM pierde los bloques SVG; resultado en bench/resultados/archivos-3b.json, sin cambios en el código de la app.
DEP=[PART-049]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Medir antes de diseñar la captura de imágenes y archivos (D76), para que PART-051 use selectores medidos.

CTX:
- SCN: Juan pidió capturar las imágenes y archivos (PDF, imágenes, .md) de cada investigador y pasarlos a las etapas como adjuntos (D68.1 3B, D76). Hoy solo se capturan como texto los archivos de Kimi y el canvas de Mistral (pagina.js, leerArchivos y leerCanvas); las fuentes de Gemini piden un clic (D69.1); la captura del redactor GLM perdía los bloques SVG en CC-3 (R63).
- El registro guarda el html de cada respuesta capturada (registro.rs). La medición se hace sobre una copia, con una ronda de muestra que hace Juan en su app real.

C:
- Solo cambian plans/PART50_PLAN.ai.md, MASTER_PLAN.md, PLAN_EVIDENCE.md, PLAN_STATE.md, bench/resultados/archivos-3b.json, docs/SEGUNDA-PASADA.md y handoff.md. El código de la app no cambia.
- Datos reales: solo copias, con sha256 antes y después; la salida trae conteos, atributos estructurales y hosts, nunca texto de las respuestas.

F:
- bench/resultados/archivos-3b.json
- docs/SEGUNDA-PASADA.md

T:
- Ronda de muestra de Juan; copia del registro; medición por proveedor; medición de GLM en CC-3.

AC:
1. Copia del registro con el mismo sha256 en el origen antes y después, y en la copia.
2. Para cada uno de los siete investigadores de la ronda de muestra, archivos-3b.json trae las claves de la medición (o «sinRespuesta» si no hay respuesta capturada).
3. Para el redactor GLM de CC-3: cuántos «<svg» hay en el html y cuántos en el texto capturado.
4. Ningún valor de texto de las respuestas en archivos-3b.json: comprobado con una búsqueda de los primeros 40 caracteres de cada textoOriginal en el JSON, con 0 coincidencias.
5. Caso de falla: con un html de prueba que trae una imagen, un enlace a un .pdf y un enlace con download, el medidor cuenta 1, 1 y 1; con un html vacío, cuenta 0, 0 y 0.

V:
- sha256 antes y después; el medidor sobre el html de prueba; la búsqueda del AC4.

DONE:
- AC 1 a 5 con su salida en PLAN_EVIDENCE.md; plannable verify sin errores; PR en borrador con el CI en verde.

S:
- pendiente

# HANDOFF PARA EL PRÓXIMO LOTE
(Hechos comprobados hasta antes del merge de PART-041; lo posterior al merge va en el informe.)
- Rama part-041 sobre main d94865f. Comprobación: git log --oneline -3.
- Grok: assistantMessage.selector = [data-testid="assistant-message"] [data-response-markdown] (pick last); exclusión de la cabecera del bloque de código = [data-code-card] > div:not(:has(pre)). El selector viejo (div.relative.response-content-markdown) daba 0. Comprobación: cargo test -p nucleo grok_lee y specs_json_coincide (sha256 de datos/specs.json: f1e7ffada62fb2b1cc69b9cfdf528399890061e3a8dbded1a0885558c84d12df; antes f7554ff9…05a2).
- Medido por CDP en el perfil de prueba (solo lectura): con 1 y 2 respuestas, 1 y 2 coincidencias y 0 en mensajes del usuario; en la conversación real de la revisión de pares, 1 segmento por mensaje, 5654 caracteres, 5 enlaces de fuente; en vivo el nodo existe desde el inicio, crece y queda fijo.
- Diagnóstico de selectores de la app de prueba con el specs.json nuevo (lo pulsó Juan): assistantMessage 2, userMessage 2, exclude 2, composer 1, modelLabel 1. Captura de la app en el perfil de prueba: texto de la última respuesta, sin cabecera «Texto».
- Abierto: bloque de código largo (varias líneas) no medido en vivo; responseRoot «main» da 0 en Grok (la página usa [role=main]) y ningún código lo lee; chatVacio usa el mismo selector del asistente.
- specs.json y diagnostico.on quedan en la carpeta de datos real hasta que una versión publicada traiga el arreglo; entonces se quitan (specs.json de la carpeta reemplaza al compilado: ARR-004).
- Perfil de prueba: C:\cc-target\perfil-prueba (sin specs.json; Grok con sesión). Puerto de depuración solo con WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=…--remote-debugging-port=9222 en ese proceso.

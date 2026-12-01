@PlannablePlan v0.1

ID=PART-041
PH=POST_E9_PENDIENTES
SCN=SCN-041
OUT=La app vuelve a leer la respuesta de Grok con un selector medido en su página actual
DEP=[PART-039]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- La app vuelve a leer la respuesta de Grok con un selector medido en su página actual.

CTX:
- product: ChatCouncil (CONTEXT.md)
- phase: post-E9 (ronda real CC-3; D64)
- prior: PART-040 (incompleto)

C:
- pagina.js no cambia; sin envíos; el puerto de depuración solo en el perfil de prueba; la carpeta de datos real: solo specs.json y diagnostico.on
- compilar desde C:\cc-repo; git add por ruta

F:
- datos/specs.json

T:
1 Medir en el perfil de prueba el selector de la respuesta de Grok, con su exclusión.
2 Cambiar datos/specs.json y sus guardas.
3 Comprobar con la app en el perfil de prueba que la respuesta se lee completa.
4 PR, merge; specs.json y diagnostico.on en la carpeta real.

AC:
- en la página actual de Grok, el selector nuevo encuentra cada mensaje del asistente y ningún mensaje del usuario; con pick last, el texto leído es la última respuesta completa. Caso de falla: el selector viejo, 0 coincidencias
- la exclusión sigue quitando la cabecera de los bloques de código, o se reemplaza por una medida
- «Diagnóstico de selectores» de la app, con el specs.json nuevo, da assistantMessage ≥ 1 en Grok

V:
- cargo test --workspace (incluidas las guardas de specs); fmt; clippy -D warnings; la medición en la página real del perfil de prueba

DONE:
- append PLAN_EVIDENCE.md#PART-041: summary+files+checks+notes
- run plannable complete PART-041

S:
- si el selector no se puede medir sin enviar desde Code, o si exige cambiar pagina.js, parar y reportar

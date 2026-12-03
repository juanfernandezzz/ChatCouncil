# HANDOFF PARA EL PRÓXIMO LOTE
(Hechos comprobados hasta antes del merge de PART-045; lo posterior al merge va en el informe.)
- Rama part-045 sobre main 521d39b (PART-044, PR #31). Antes: PART-043 e36d785 (PR #30), PART-042 39147aa (PR #29). Comprobación: git log --oneline -12.

## PART-045 (el verificador)
- Cada hallazgo llega al verificador como H##|CATEGORIA|EJE|P#,P#|DESCRIPCION («—» sin respuestas). Textos nuevos literales; «CUATRO REGLAS». sha de prompt-verificador.ts ede23af3…e7930.
- Sexto campo opcional en CONFIRMA y CONTRADICE (P# o NINGUNA). El parser mira la forma; el informe descarta el valor entero si alguna P# no está en «Condiciones de la ronda» (la lista de P# válidas no llega al parser sin tocar puerta.rs).
- Informe: « · la fuente sostiene a P1,P3» o « · la fuente no sostiene a ninguna», al final de la primera línea del ítem. El archivo del redactor ya lleva la salida cruda del verificador (anonimizar_verificaciones), con el sexto campo: no se cambió.
- La prueba contra Prompts.json del verificador quedó ignorada («R62, PART-045»). Una línea de cinco campos sin comillas que termine en «| P1» se lee como sexto campo.
- Casos raros que dejan texto de más en la cita sin perder nada (revisión del delta): un valor inválido con barra de cierre, un valor entre comillas y una cita sin comillas envolventes con una comilla suelta.
- SIN VER: la línea en un informe de una ronda real con un verificador que escriba el sexto campo.

## Sigue abierto de PART-044
- publicar del merge 521d39b FALLÓ (run 47093896002): pruebaronda 125/127 en el CI, y no salió Release para esa versión (0.2.48); ci del mismo merge, en verde. Fallaron «Mayús+F10 y la tecla de menú abren el menú de edición del campo» (clic en el campo false) y «enviar a todos: lector, Esc es «No» y el foco vuelve al botón» (foco después vacío). Las dos son de foco; la causa no se investigó. No se relanzó ni se tocó el gate. Comprobación: gh run view 47093896002 --log-failed.
- Muse: sin medir la forma de la URL de una conversación y de un enlace compartido (pide login), ni el compositor en vivo, ni si Enviar se deshabilita vacío. muse.ai (host) y la query con muse, muse.ai o muse-* sí cuentan como fuga.
- En tema claro #00FFFF contra el fondo da 1,25:1 (WCAG 1.4.11 pide 3:1) y la fila actual casi no se ve. Siguen con el acento de Windows la selección en LineEdit/TextEdit estándar y la barra del desplegable.
- La migración de seleccion-proveedores.json puede dejar fuera un octavo investigador, y la ronda CC-2 pausada en etapa 3 podría fallar con «el sello ya persistido ... no coincide». validar_consejo acepta un operador vacío si specs.json no trajera el de por defecto.
- Texto de Ayuda «Investigadores: los proveedores sin rol…» inexacto; _notaSkills de muse contradice el README.

## Sigue abierto de PART-042 y PART-043
- Fuentes de Gemini (B4): sin cumplir; las URL de los chips piden un clic. La respuesta de Kimi de CC-3 no trae href, causa no conocida.
- Causas 3 y 4 sin eventos suficientes (3: ninguno; 4: 2 de 9). Pruebas de foco intermitentes en local (última corrida completa de PART-045: 127/127).
- Selectores sin alternativa sin idioma: submit de Gemini y Perplexity, modelLabel de Mistral y Qwen, canvas.cerrar de Mistral, completion de GLM y Claude. GLM lee solo el último .chat-markdown.
- Captura de imágenes y archivos: fuera de esta build (3B).
- openspec desactualizado: DAT-001, DAT-002, VER-001, IFZ-022.
- Pendiente de Juan en memoria: botón para mostrar los paneles de los roles.

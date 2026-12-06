@PlannablePlan v0.1

ID=PART-048
PH=POST_E9_PENDIENTES
SCN=SCN-048
OUT=E-2 y E-5 cerrados por su causa y E-3 y E-4 como no reproducidos, con 60 secuencias locales y 60 corridas en el runner sin fallas
DEP=[PART-047]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- E-2 y E-5 cerrados por su causa y E-3 y E-4 como no reproducidos, con 60 secuencias locales y 60 corridas en el runner sin fallas

CTX:
- product: ChatCouncil (CONTEXT.md)
- phase: post-E9; lote solo de correccion (D70, D72)
- prior: [PART-047] detenido; E-2 volvio en repeticion.yml sobre a6ce473 (run 47519308486, corrida 16 de 20): «campo None (error None)»; el recorrido UIA no listo el campo «Tu pregunta»
- hipotesis sin probar: el arbol UIA se actualiza despues de lo que Slint muestra y la prueba mira en ese intervalo

C:
- D70: sin funciones nuevas; relanzar hasta que pase no es arreglo; no se cambia lo que la prueba comprueba
- esperar la condicion previa con un techo es legitimo
- compilar desde C:\cc-repo; git add por ruta; los textos van literales
- navegador\ no se lee ni se lista; Code no envia nada; el puerto de depuracion solo en el perfil de prueba; ChatGPT nunca en un perfil de prueba
- ningun commit directo a main; no se relanza un CI, repeticion.yml o publicar fallido sin un cambio que ataque su causa

F:
- crates/app/src/pruebaronda.rs
- crates/app/src/pruebainterfaz.rs
- crates/app/src/lector.rs
- crates/app/src/ventana.rs o crates/app/src/interfaz.rs, solo si la causa es un defecto de la app

T:
1 Medicion de E-2: cuando falta el nodo UIA esperado, anotar cuantos nodos listo UIA y sus tipos y nombres (max 60) y consultar cada 50 ms hasta 5 s; reproducir con repeticion.yml (veces=20) y tanda local de pruebaronda en release.
2 Causa: retraso del arbol UIA (con el retraso medido y la explicacion de Slint 1.18.1) o defecto del arbol de accesibilidad de la app; 10 mediciones en uso normal del tiempo del campo en UIA tras llegar a Pregunta.
3 Arreglo: ayudante de espera de la condicion previa con techo de 5 s y linea MEDIDO, o arreglo en la app con su prueba; rojo y verde.
4 E-5: si su anotacion muestra la misma forma, entra en el arreglo con rojo y verde; si no, queda para la tanda.
5 Tanda final con release del HEAD final sin instrumentacion: sha256; 60 secuencias locales seguidas; repeticion.yml 3x20 sobre ese sha; gates, revision, evidencia, handoff.md, PR 33, merge y publicar.

AC:
- E-2: causa con el retraso medido y los nodos que faltaban; rojo (corrida 16 del run 47519308486 y uno provocado si se logra); arreglo; verde con MEDIDO
- E-5: igual si su anotacion muestra la misma forma; si no, no reproducido con la tanda
- E-3 y E-4: no reproducidos con instrumentacion (D71.5), con la tanda
- tanda final 60/60 local sin ninguna falla (C:\cc-target\corridas48\final\resumen.txt) y repeticion.yml 60/60 en tres corridas de 20 sobre el mismo sha
- falla: cualquier falla de cualquier prueba detiene la parte, con su anotacion, sin merge

V:
- cargo fmt --check; cargo clippy --workspace --all-targets -D warnings; cargo test --workspace; pruebaronda, pruebainterfaz y autoprueba en release; repeticion.yml

DONE:
- append PLAN_EVIDENCE.md#PART-048: summary+files+checks+notes
- run plannable complete PART-048

S:
- si en 60 corridas del runner y 30 locales E-2 no aparece, parar y reportar lo medido
- si el campo no aparece en 5 s: defecto de la app; parar antes de tocar la prueba, con lo encontrado
- si un gate, un hook o una prueba bloquea, parar y reportar

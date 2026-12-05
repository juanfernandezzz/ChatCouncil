@PlannablePlan v0.1

ID=PART-047
PH=POST_E9_PENDIENTES
SCN=SCN-047
OUT=E-1 a E-5 cerrados por su causa y la fila actual del tema oscuro con 3:1, con 60 secuencias seguidas sin fallas
DEP=[PART-046]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- E-1 a E-5 cerrados por su causa y la fila actual del tema oscuro con 3:1, con 60 secuencias seguidas sin fallas

CTX:
- product: ChatCouncil (CONTEXT.md)
- phase: post-E9; lote solo de correccion (D70)
- prior: [PART-046]; PR 33 en rojo por la caida del renderer (run 47370334291)

C:
- D70: sin funciones nuevas; relanzar hasta que pase no es arreglo; no se cambian aserciones para que pasen
- compilar desde C:\cc-repo; git add por ruta; los textos van literales
- navegador\ no se lee ni se lista; Code no envia nada; el puerto de depuracion solo en el perfil de prueba; ChatGPT nunca en un perfil de prueba
- ningun commit directo a main; no se relanza un CI o publicar fallido sin un cambio que ataque su causa

F:
- crates/paneles/src/lib.rs
- crates/app/src/*.rs
- crates/app/src/ventana.rs
- .github/workflows/repeticion.yml
- .github/workflows/ci.yml
- las pruebas (autoprueba, pruebainterfaz, pruebaronda)

T:
1 E-1 caida del renderer: tiempos del log de 47370334291 y de sec4/rel-04; A/B ABAB 30+30 con el manejador GotFocus encendido y apagado; causa; rojo; arreglo; 30/30.
2 E-4 borrado del perfil: A/B 30+30 de la prueba «perfiles»; causa; rojo; arreglo; 30/30.
3 E-2 foco en publicar: repeticion.yml (workflow_dispatch, commit y veces=20, release en windows-latest, pruebaronda, resumen como artefacto); correr sobre 32fa383 y HEAD.
4 E-3 Mayus+F10: anotar proceso y titulo de la ventana al frente cuando la app no lo tiene; reproducir en tanda; causa; rojo; arreglo; verde.
5 E-5 «Mas… lleva el nombre del panel»: causa con evidencia; rojo; arreglo; verde.
6 Fila actual en tema oscuro: borde 1 px #00FFFF; contraste medido >= 3:1; capturas antes y despues.
7 Tanda final de 60 secuencias seguidas (autoprueba, pruebainterfaz, pruebaronda) en release de HEAD; repeticion.yml 20/20 en HEAD; gates, revision, evidencia, handoff.md, PR, merge y publicar solo con E-1 a E-5 cerrados.

AC:
- E-1: A/B 30+30 intercalado con conteo de avisos tardios o ausentes; causa escrita; prueba en rojo por esa causa; 30/30 con el arreglo; «un panel oculto no se queda con el teclado» en verde
- E-4: A/B 30+30; causa; rojo; 30/30
- E-2: run ids de repeticion.yml sobre 32fa383 y HEAD con el conteo de fallas de las dos pruebas
- E-3: la ventana que tenia el frente; causa; rojo; verde
- E-5: causa; rojo; verde
- fila oscura: contraste >= 3:1 medido contra el fondo real; capturas antes y despues; tema claro sin cambio
- tanda final 60/60 sin ninguna falla; repeticion.yml 20/20 en HEAD
- falla: un error sin causa despues de medirlo, gate o hook bloqueando detienen la parte, sin merge

V:
- cargo fmt --check; cargo clippy --workspace --all-targets -D warnings; cargo test --workspace; autoprueba, pruebainterfaz y pruebaronda en debug y release

DONE:
- append PLAN_EVIDENCE.md#PART-047: summary+files+checks+notes
- run plannable complete PART-047

S:
- si un error no tiene causa despues de medirlo, parar y reportar con lo medido, sin merge
- si un gate, un hook o una prueba bloquea, parar esa parte y reportar

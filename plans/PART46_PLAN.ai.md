@PlannablePlan v0.1

ID=PART-046
PH=POST_E9_PENDIENTES
SCN=SCN-046
OUT=Las pruebas de foco pasan en release por su causa, un panel oculto no se queda con el foco, cada PR prueba con release, y PART-044 queda corregido
DEP=[PART-045]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Las pruebas de foco pasan en release por su causa, un panel oculto no se queda con el foco, cada PR prueba con release, y PART-044 queda corregido

CTX:
- product: ChatCouncil (CONTEXT.md)
- phase: post-E9 (build grande; D64 a D69)
- prior: [PART-045]; publicar fallo en 521d39b y 32fa383

C:
- D63: lo visible con clic o tecla reales sobre release; rojo antes que verde; no se cambian aserciones para que pasen
- compilar desde C:\cc-repo; git add por ruta; los textos van literales
- navegador\ no se lee ni se lista; Code no envia nada; el puerto de depuracion solo en el perfil de prueba; ChatGPT nunca en un perfil de prueba
- ningun commit directo a main; si publicar falla, primero la causa

F:
- crates/app/src/pruebaronda.rs
- crates/app/src/interfaz.rs
- crates/app/src/ventana.rs
- crates/paneles/src/lib.rs
- .github/workflows/ci.yml
- datos/specs.json
- el archivo de la guarda de fugas
- crates/nucleo/src/informe.rs
- openspec/specs/

T:
1 Causa de las dos pruebas de foco: 20 corridas release y 20 debug de 32fa383; en cada falla el elemento enfocado con sus ancestros UIA, el panel y el tiempo de carga; causa escrita antes de arreglar.
2 Arreglo: un panel que no es el visible no se queda con el foco del teclado; prueba automatica en rojo antes.
3 ci.yml corre pruebaronda tambien con target\release\ChatCouncil.exe.
4 PART-044: borde 1 px #006B6B en tema claro (primarios y fila actual), texto de Ayuda, nota de Muse, formas de URL de Muse en la guarda de fugas.
5 openspec DAT-001, DAT-002, VER-001, IFZ-022; informe.rs calcula los P# validos una vez.
6 Copias del perfil bajo C:\cc-target\tmp: mostrar rutas y tamano; borrar solo con «borra».
7 Gates, revision, evidencia, handoff.md, PR, merge, publicar.

AC:
- causa con evidencia; release 20/20 y debug 5/5 en las dos pruebas; tecla real en «Tu pregunta» con un panel oculto cargando no llega a esa pagina
- el paso nuevo de ci.yml corre en el PR
- contraste del borde >= 3:1 medido; capturas antes y despues en claro y oscuro; textos comparados con script; URL de Muse con rojo y verde
- informe.rs con la misma salida
- falla: causa fuera de F, texto viejo no exacto, gate o hook bloqueando detienen la parte

V:
- cargo fmt --check; cargo clippy --workspace --all-targets -D warnings; cargo test --workspace; autoprueba, pruebainterfaz y pruebaronda en debug y release

DONE:
- append PLAN_EVIDENCE.md#PART-046: summary+files+checks+notes
- run plannable complete PART-046

S:
- si un gate, un hook o una prueba bloquea, parar esa parte y reportar
- si una causa exige cambiar algo fuera de F, parar esa parte y reportar con la causa

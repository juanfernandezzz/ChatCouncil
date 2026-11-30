@PlannablePlan v0.1

ID=PART-040
PH=POST_E9_PENDIENTES
SCN=SCN-040
OUT=Modo diagnóstico en la app real; un clic en la lista muestra el panel; la página se reacomoda cuando cambia la guía; un pegado fallido dice qué pasó y deja adjuntar el archivo a mano
DEP=[PART-039]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Modo diagnóstico en la app real; un clic en la lista muestra el panel; la página se reacomoda cuando cambia la guía; un pegado fallido dice qué pasó y deja adjuntar el archivo a mano.

CTX:
- product: ChatCouncil (CONTEXT.md)
- phase: post-E9 (errores de la ronda real CC-3; D63 y D64)
- prior: PART-039

C:
- pagina.js no cambia; el registro real solo se agrega; navegador\ no se lee ni se lista; sin envíos; ChatGPT nunca en un perfil de prueba; sin puerto de depuración en el perfil real
- la app real no se toca hasta que Juan escribe «actualiza»
- compilar desde C:\cc-repo; git add por ruta; los textos van literales

F:
- crates/app/src/diagnostico.rs (nuevo)
- crates/app/src/main.rs
- crates/app/src/ventana.rs
- crates/app/src/interfaz.rs
- crates/nucleo/src/puerta.rs
- crates/paneles/src/lib.rs
- crates/app/src/pruebainterfaz.rs
- crates/app/src/pruebaronda.rs

T:
1 Modo diagnóstico con archivo-bandera y registro JSONL (F).
2 Clic en la lista: causa y arreglo, con clic físico (A).
3 Página reacomodada cuando cambia el alto de la guía (B).
4 Aviso de pegado con la diferencia exacta (C).
5 Aviso de compositor ocupado con su contenido y qué hacer (D).
6 «Abrir la carpeta del archivo adjunto» en «Más…» (E).
7 Gates, revisión, evidence, PR, merge; actualización, diagnóstico real y causa del error de ChatGPT, con lo que Juan autorice.

AC:
- con diagnostico.on en la carpeta de datos, la app escribe una línea JSON por evento en diagnostico\AAAA-MM-DD.jsonl; sin el archivo no escribe nada ni lo abre. Caso de falla: sin la bandera, ningún archivo nuevo
- con un mouse-click físico en otra fila, esa página queda al frente y en el área (es_frente verdadero y su rectángulo igual al de pagina). Caso de falla: el mismo clic en rojo antes del arreglo
- con el aviso del panel en dos líneas, el rectángulo de la página nativa coincide con pagina (±1 px). Caso de falla: en rojo antes del arreglo
- si pagina.js devuelve que el texto no quedó, el aviso dice dónde está la primera diferencia y qué caracteres llegaron
- si el compositor ya tenía texto, el aviso dice cuál era (hasta 40 caracteres) y qué hacer
- «Más…» ofrece «Abrir la carpeta del archivo adjunto» en la revisión de pares con archivo, escribe el archivo de ese panel y abre la carpeta con él seleccionado

V:
- cargo fmt --check; cargo clippy --workspace --all-targets -D warnings; cargo test --workspace; autoprueba, pruebainterfaz y pruebaronda; los gates de .github/workflows; clic físico con agent-desktop en release

DONE:
- append PLAN_EVIDENCE.md#PART-040: summary+files+checks+notes
- run plannable complete PART-040

S:
- si un gate, un hook o una prueba bloquea, parar esa parte y reportar
- si la causa de un error exige cambiar pagina.js o algo fuera de F, parar esa parte y reportar con la causa

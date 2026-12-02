@PlannablePlan v0.1

ID=PART-044
PH=POST_E9_PENDIENTES
SCN=SCN-044
OUT=Ajustes elige investigadores y operadores, Muse investiga y Kimi integra por defecto, la app usa #00FFFF como énfasis, las páginas reciben tema oscuro, y la app tiene su ícono y su logo en Windows
DEP=[PART-043]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Ajustes elige investigadores y operadores, Muse investiga y Kimi integra por defecto, la app usa #00FFFF como énfasis, las páginas reciben tema oscuro, y la app tiene su ícono y su logo en Windows

CTX:
- product: ChatCouncil (CONTEXT.md)
- phase: post-E9 (build grande; D64 a D68)
- prior: [PART-043]

C:
- pagina.js cambia solo en PART-043; el registro real solo se agrega; navegador\ no se lee ni se lista; Code no envía nada; el puerto de depuración solo en el perfil de prueba; ChatGPT nunca en un perfil de prueba
- compilar desde C:\cc-repo; git add por ruta; los textos van literales

F:
- crates/app/src/ventana.rs
- crates/app/src/interfaz.rs
- crates/nucleo/src/ronda.rs
- crates/nucleo/src/datos.rs
- crates/nucleo/src/revision_pares.rs
- el archivo de la guarda de fugas
- datos/specs.json
- crates/paneles/src/lib.rs
- crates/app/build.rs
- crates/app/Cargo.toml
- instalador/ChatCouncil.iss
- marca/
- README.md
- CONTEXT.md
- las pruebas que cambien

T:
1 C1 Ajustes: bloques «Investigadores» (siete Elegir) y «Operadores» (cuatro Elegir), validación y migración de seleccion-proveedores.json con "investigadores".
2 C2 Por defecto RON-002: investigadores ChatGPT, Gemini, Claude, Grok, Mistral, Muse, Perplexity; integrador Kimi; verificadores Qwen y DeepSeek; redactor GLM; Muse sin enLaRonda false.
3 C3 TERMINOS_BLOQUEADOS suma «Muse» y «Meta AI»; URL de Muse en la guarda de fugas.
4 C4 Énfasis #00FFFF con texto #000000 y contraste >= 4,5:1.
5 C5 Tema oscuro en cada WebView2.
6 C6 Carpeta marca\ con cuatro SVG y sus sha256, ico, png, imagen del instalador, ícono del .exe y de la ventana, logo en Ayuda.
7 C7 README.md literal y CONTEXT.md.
8 C8 Gates, revisión con ecc:accessibility, evidencia, handoff.md, PR, merge.

AC:
- Ajustes valida «Elige al menos dos investigadores.» y proveedor duplicado; el formato viejo migra a "investigadores"
- por defecto como RON-002, con pruebas
- las páginas dan matchMedia dark true en dos paneles
- los cuatro sha256 de los SVG coinciden; si no, parar
- capturas del .exe, barra de tareas y Ayuda en release; contrastes medidos

V:
- cargo fmt --check; cargo clippy --workspace --all-targets -D warnings; cargo test --workspace; autoprueba, pruebainterfaz y pruebaronda; los gates de .github/workflows; lo visible, con clic o tecla reales en release

DONE:
- append PLAN_EVIDENCE.md#PART-044: summary+files+checks+notes
- run plannable complete PART-044

S:
- si un gate, un hook o una prueba bloquea, parar esa parte y reportar
- si una causa exige cambiar algo fuera de F, parar esa parte y reportar con la causa

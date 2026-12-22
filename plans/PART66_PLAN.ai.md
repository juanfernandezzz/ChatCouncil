@PlannablePlan v0.1

ID=PART-066
PH=División · etapa 1 · el corte
SCN=SCN-066
OUT=crates/chatcog tiene lo que maneja las páginas, con nombres públicos en inglés, errores con código y sin nada de la app; compila sin Slint, sin Verus y para Android lo que no toca una página; la app hace lo mismo sobre él.
DEP=[PART-065]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que el motor exista por separado antes de cambiarle nada.

CTX:
- D101 y D102. Es un movimiento: el código cambia de lugar y de nombre, no de comportamiento.

C:
- Cambian Cargo.toml, Cargo.lock, crates/chatcog y crates/chatcog-verified (nuevos), crates/paneles (sale), crates/nucleo, crates/app, crates/informe-pdf y crates/verificacion (los nombres y lo que pasa al motor), datos/, .github/workflows/ci.yml, bench/resultados/corte-68.json y los archivos de plannable.
- Los textos que ve la persona no cambian en una letra. tests/vectores no se toca en esta parte.
- El código movido conserva su manejo de errores y sus comentarios de seguridad (SAFETY).
- Los métodos de Panel que leen, escriben, adjuntan o envían siguen públicos y con su nombre de hoy hasta PART-067.

F:
- crates/chatcog/src/lib.rs
- crates/chatcog-verified/src/lib.rs
- crates/app/src/del_motor.rs
- datos/proveedores.json

T:
- crate demostrado; texto y json; scripts y specs; paneles; wry; errores; proveedores; trabajo motor.

AC:
1. crates/chatcog-verified con T66-1 y T66-1b, literales, y el trabajo verus lo verifica: 4 verificadas, 0 errores.
2. crates/chatcog con los nombres de T66-2. wry, webview2-com y windows son dependencias solo de Windows, y ahí wry es 0.58.2. Lo que abre páginas va con cfg(windows).
3. crates/paneles ya no existe, y nucleo ya no tiene texto.rs ni json.rs. nucleo, app, informe-pdf y verificacion usan los tipos del motor con sus nombres nuevos, sin alias.
4. BrowserOptions según T67-1: la app da la carpeta navegador de sus datos (la misma de hoy), el título de las emergentes (el de hoy), las teclas F1 a F5 y, en las pruebas, la carpeta de páginas.
5. Los errores del motor son un tipo Error con una variante por causa y sus datos (URL, segundos, mensaje del sistema), con Display en inglés. Ningún texto en español para la persona queda en crates/chatcog, tampoco en sus scripts, cuyas fallas vuelven con un código; sus eprintln! van en inglés. crates/app/src/del_motor.rs pasa cada error, lectura y archivo del motor a los textos y tipos de la app; una prueba compara cada variante con su texto de main, escrito literal en la prueba, incluido «Fuentes que la página muestra aparte».
6. specs.json del motor sin clase, terminos, dominios ni enLaRonda, que quedan en datos/proveedores.json con sus notas. Una prueba exige que cada proveedor de specs.json tenga su clase y al menos un término.
7. Las mismas pruebas: todo nombre de "antes" en corte-68.json sigue y está en verde, en el crate que corresponda. Las 335 de nucleo y las 18 de paneles se reparten entre nucleo y el motor; cada una va con su función.
8. Trabajo motor en ci.yml, en ubuntu-latest, con needs: verus: cargo test -p chatcog -p chatcog-verified; cargo check -p chatcog --target aarch64-linux-android; falla si cargo tree -p chatcog -e normal,build,dev --target all trae slint, typst, nucleo, app, informe-pdf, verificacion o verificado; y falla si el nombre de la app aparece en crates/chatcog o crates/chatcog-verified, en contenido o en nombres de archivo, sin escribirlo: el paso lo guarda al revés y lo invierte.
9. Rojo y verde del trabajo motor: la URL de una corrida con slint agregado a las dependencias del motor (A5) y la del verde después del revert.
10. autoprueba, pruebainterfaz y pruebaronda (debug y release) en verde, con los números de "antes".

V:
- Las URL de las corridas; la salida de cargo tree; la comparación de nombres contra "antes".

DONE:
- AC 1 a 10 con su salida real en PLAN_EVIDENCE.md; un AC sin toda su evidencia va PARCIAL.

S:
- S1: si algo que pasa con wry 0.57.2 falla con 0.58.2, lo aíslas con las dos versiones; si la causa es wry, pruebas 0.57.4, usas la más nueva que pase y lo reportas.
- S2: si el mismo error vuelve tres veces seguidas, paras y reportas en Serie E.

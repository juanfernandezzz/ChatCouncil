@PlannablePlan v0.1

ID=PART-051
PH=Paso 1 · lote 3B · captura
SCN=SCN-051
OUT=Medición en vivo de los siete investigadores de la ronda de muestra (ChatGPT incluido), grupo «binarios» en specs.json, captura de imágenes y archivos en la investigación con guardado por sha256, hecho «archivo» en el registro, subcarpeta y sección en el informe, avisos literales, fuentes de Gemini si se miden, y los dos arrastres de PART-049.
DEP=[PART-050]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que la investigación guarde las imágenes y archivos que entrega cada investigador, trazables en el registro y en el informe (D68.1 3B, D76, D77, D78), sin cambiar nada para los proveedores sin grupo «binarios».

CTX:
- SCN: Juan pidió capturar las imágenes y archivos de cada investigador. PART-050 midió en el registro dónde están (archivos-3b.json). Pasarlos a las otras etapas es PART-052.
- D77.4 y D78.4 fijan el cómo; wry 0.57.2 trae los manejadores de descarga.

C:
- Solo cambian datos/pagina/binarios.js (nuevo), datos/pagina/ORIGEN.md, datos/specs.json, crates/paneles/src/lib.rs, crates/nucleo/src (registro.rs, puerta.rs, informe.rs, lib.rs y un módulo nuevo si hace falta), crates/app/src (interfaz.rs, pruebaronda.rs, autoprueba.rs, lector.rs), tests/paginas (páginas nuevas o ampliadas), openspec/specs/captura/spec.md, bench/resultados/binarios-3b.json, plans/PART51_PLAN.ai.md, MASTER_PLAN.md, PLAN_EVIDENCE.md, PLAN_STATE.md y handoff.md.
- pagina.js no cambia. Sin dependencias nuevas. Nunca se envía nada. El nombre que da la página nunca forma una ruta: los archivos se nombran por su sha256.

F:
- datos/pagina/binarios.js
- crates/paneles/src/lib.rs
- crates/nucleo/src/registro.rs
- crates/nucleo/src/puerta.rs
- crates/app/src/interfaz.rs
- datos/specs.json

T:
- Medición en vivo; specs; binarios.js; manejador de descargas; guardado y registro; informe; avisos; fuentes; pruebas con páginas falsas; arrastres; gates; revisión.

AC:
1. binarios-3b.json trae, para cada uno de los siete, la medición en vivo o el motivo por el que no se pudo.
2. Cada proveedor con al menos una imagen de 128 × 128 o más o una descarga medida tiene su grupo «binarios»; los selectores que dependen del idioma o de clases con hash quedan nombrados en dependeDelIdioma o en su nota.
3. Con la página falsa, rojo antes y verde después: la imagen grande y el PDF quedan en archivos\<rondaId>\<sha256>.<ext>, el ícono chico no, hay dos hechos «archivo» y sale el aviso de éxito literal.
4. Caso de falla: una descarga que no termina da el aviso parcial con «la descarga no terminó en 30 s»; un archivo de más de 25 MB, «pesa más de 25 MB»; el decimotercer candidato, «pasó el tope de 12 archivos por respuesta».
5. El tipo sale de los bytes: una prueba por tipo (png, jpg, webp, gif, svg, pdf, md, txt, csv, zip, docx, xlsx, otro), más un PNG con nombre .pdf que queda como png.
6. Informe: la subcarpeta y la sección con sus textos literales; sin la parte de investigación, ni subcarpeta ni sección.
7. Un proveedor sin grupo «binarios» captura y avisa igual que hoy.
8. Fuera de una captura, una descarga sigue como en el navegador.
9. binarios.js en las siete conversaciones de muestra encuentra lo que contó la medición en vivo, con el tiempo por proveedor.
10. Los arrastres de PART-049: el caso del techo corrido con el código actual, y «E-2 provocado» anota cuántas vueltas probaron el retraso, sin fallar por eso.

V:
- cargo fmt --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace; autoprueba; pruebainterfaz; pruebaronda debug y release.

DONE:
- AC 1 a 10 con su salida en PLAN_EVIDENCE.md; plannable verify sin errores; PR 34 con el CI en verde, sin merge.

S:
- pendiente

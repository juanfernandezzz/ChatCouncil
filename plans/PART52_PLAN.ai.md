@PlannablePlan v0.1

ID=PART-052
PH=Paso 1 · lote 3B · corrección de la captura
SCN=SCN-052
OUT=Causa medida de las descargas fallidas de ChatGPT y de la imagen de Grok, con su arreglo; cada descarga seguida por su DownloadOperation y cancelada al vencer; techos de 10 s, 30 s y 90 s; SVG con código activo como texto en el informe; archivos de Muse y Perplexity; prueba de punta a punta con una ronda real en el perfil de prueba.
DEP=[PART-051]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que la captura de archivos funcione en la app real con los siete investigadores, ChatGPT incluido (D78), sin congelar la captura, antes de publicar (D79).

CTX:
- SCN: en PART-051, ChatGPT bajó 3 de 3 con clic de DevTools y 0 de 3 con el clic del script que usa la app; la imagen de Grok no bajó; el atajo asigna descargas por orden de llegada y no cancela; con 12 candidatos la captura podía esperar 6 minutos.
- D79.3 y D79.4 fijan el cómo.

C:
- Solo cambian datos/pagina/binarios.js, datos/pagina/ORIGEN.md, datos/specs.json, crates/paneles/src/lib.rs, crates/nucleo/src (archivos.rs, puerta.rs, informe.rs, datos.rs solo por el sha de specs.json), crates/app/src (interfaz.rs, pruebaronda.rs, autoprueba.rs), tests/paginas, openspec/specs/captura/spec.md, bench/resultados/causa-descargas-52.json, bench/resultados/punta-a-punta-52.json, plans/PART52_PLAN.ai.md, MASTER_PLAN.md, PLAN_EVIDENCE.md, PLAN_STATE.md y handoff.md.
- Nunca se envía nada. Sin dependencias nuevas. Sin texto de las respuestas en los JSON.

F:
- crates/paneles/src/lib.rs
- datos/pagina/binarios.js
- crates/nucleo/src/archivos.rs
- datos/specs.json

T:
- Cuadro de 2 × 2; arreglo por causa; DownloadOperation y techos; SVG; Muse y Perplexity; pruebas; punta a punta; gates; revisión.

AC:
1. causa-descargas-52.json trae el cuadro de 2 × 2 de ChatGPT (archivo viejo o nuevo, clic del script o de DevTools) y lo medido de la imagen de Grok, con la causa escrita.
2. Rojo y verde de la causa con una página falsa que la reproduce.
3. Una descarga que empieza tarde no se asigna al candidato siguiente: se cancela con «la página no empezó la descarga en 10 s» y el siguiente recibe su propio archivo.
4. Con candidatos que no terminan, la captura de una respuesta no pasa de 90 s, y los que quedan llevan «se acabó el tiempo de captura de esta respuesta (90 s)».
5. Un SVG con código activo llega al informe como «{Proveedor} — {n}.svg.txt», con su tipo literal; uno sin código, como .svg.
6. Muse y Perplexity tienen sus descargas en «binarios», medidas en vivo.
7. Punta a punta: en la ronda real del perfil de prueba, cada investigador cuya página ofreció imágenes o archivos tiene al menos un hecho «archivo», ChatGPT incluido, con el aviso literal y el tiempo de captura por proveedor.
8. Los proveedores sin «binarios» y las pruebas anteriores siguen en verde.

V:
- cargo fmt --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace; autoprueba; pruebainterfaz; pruebaronda debug y release.

DONE:
- AC 1 a 8 con su salida en PLAN_EVIDENCE.md; plannable verify sin errores; PR 34 con el CI en verde, sin merge.

S:
- pendiente

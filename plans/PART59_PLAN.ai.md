@PlannablePlan v0.1

ID=PART-059
PH=Paso 1 · lo que dejó la ronda de control · interfaz
SCN=SCN-059
OUT=Cuatro estados sin sondeo; cada verificador se captura solo; el botón de captura dice la fase; la página velada detrás de menús, diálogos y cajón; arrastrar para reordenar; Muse despierta antes de enviar; MiniMax envía.
DEP=[PART-058]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que la interfaz diga solo lo que la app sabe y que ningún menú o diálogo quede escondido detrás de una página.

CTX:
- D94.3 a, b, c y e (notas de Juan); D92.2, D92.3, D92.6 y D92.7; D90.7.
- estado_de_panel (puerta.rs) recibe generando y fin del sondeo (sondear, interfaz.rs); al_capturar (interfaz.rs) captura a todos los roles de la etapa (VER-003); ubicar_ronda esconde las páginas con una capa abierta, pero un clic puede volver a traer la página al frente con la capa abierta (diagnóstico real del 2026-12-18: «clic-fila» con «es_frente» true mientras el menú «Ronda…» seguía abierto).

C:
- Solo cambian crates/app/src (interfaz.rs, ventana.rs, pruebaronda.rs y pruebainterfaz.rs), crates/paneles/src (la captura de la página y el frente), crates/nucleo/src (puerta.rs, ronda.rs y ajustes.rs), datos/specs.json (Muse y MiniMax), datos/pagina/enviar.js (solo «antesDeEnviar»), tests/paginas, openspec/specs (paneles-sesiones, captura, interfaz, verificadores y escritura-compositor), bench/resultados (sondeo-59.json, velo-59.json, muse-59.json, minimax-59.json y envio-59.json), plans/PART59_PLAN.ai.md, MASTER_PLAN.md, PLAN_EVIDENCE.md y PLAN_STATE.md.
- datos/pagina/pagina.js no cambia. Solo dependencias que ya están en Cargo.lock, con la misma versión.

F:
- crates/app/src/interfaz.rs
- crates/app/src/ventana.rs
- crates/nucleo/src/puerta.rs
- crates/nucleo/src/ronda.rs

T:
- estados; verificadores; botón con la fase; velo; arrastre; Muse; MiniMax; J2; openspec.

AC:
1. estado_de_panel devuelve solo «por-pegar», «pegado», «capturado» o «con-problema», y deja de recibir generando y fin. Del sondeo sale la consulta de `estado` de generación y fin a cada página; lo demás que haga el sondeo se queda, y si queda vacío se borra. Palabras, contadores, paso y textos de T1 a T6. «Capturar todos ({n})» captura a los pegados sin capturar de la etapa; en las etapas de los roles, el paso se habilita con el rol pegado o con problema. «Enviar a todos» sigue enviando solo donde el texto sigue tal como se pegó. bench/resultados/sondeo-59.json (orientativo, D16): CPU de la app con siete paneles abiertos y quietos, antes y después.
2. «Capturar este panel» en un verificador registra solo su salida; «Capturar todos» registra la de todos los verificadores pegados; el paso a la redacción espera a que estén capturados todos los verificadores de la ronda. Sale el mensaje «Falta que termine …: las verificaciones se capturan juntas.». Rojo y verde en pruebaronda.
3. El botón de captura dice la fase en que se registra la captura: antes de pegar la revisión de pares, «Capturar este panel (Investigación)». Rojo y verde.
4. Al abrir «Más…», «Ronda…», un diálogo o el cajón con una página a la vista, la app toma una captura de esa página (CapturePreview de WebView2), la esconde y muestra la captura reducida a 1/6 de su ancho, estirada a su área con filtro suave, bajo un velo negro de opacidad 0,55, sin animación; al cerrar, la página vuelve y la captura se libera. Mientras hay un menú, un diálogo o el cajón abierto, ningún camino del código trae una página al frente; un clic en la lista o en el velo cierra la capa primero. Si la captura tarda, la capa se abre ya sobre el velo solo y la captura entra cuando llega. bench/resultados/velo-59.json: del clic a la capa visible, mediana y p95, y lo que ocupa la captura en memoria; mediana bajo 100 ms. pruebaronda: con un panel a la vista, cada menú, cada diálogo (también el de «Enviar a todos») y el cajón quedan visibles y reciben el clic, y ningún panel está al frente («es_frente» false).
5. Mantener el clic izquierdo sobre una fila de la lista de paneles y moverla más de 6 px la arrastra; al soltarla queda en su nuevo lugar; un clic corto sigue seleccionando. El orden se guarda en apariencia.json (un campo nuevo, solo se agrega; los demás campos no cambian) y vale para todas las rondas; un proveedor que no está en el orden va al final. No cambia el pool, la semilla ni los códigos. pruebainterfaz: arrastrar una fila, reabrir y comprobar el orden; un clic corto selecciona.
6. bench/resultados/muse-59.json, sin enviar, en el perfil de prueba, sin texto de la página: después de pegar, el estado del botón de enviar de Muse y qué cambia al hacer clic en su avatar (atributos o elementos, por nombre), y el selector medido del avatar. specs.json de Muse lleva «antesDeEnviar» con ese selector, porque Juan observó que sin ese clic no envía (D94.3a), y enviar.js hace ese clic antes de enviar, para cualquier spec que lo traiga.
7. bench/resultados/minimax-59.json, sin enviar: el selector de enviar de «MiniMax Code» (que exista, que sea único y que se habilite tras pegar) y su spec al día.
8. J2 con el binario final, en el perfil de prueba: los Ajustes de prueba con Muse y MiniMax como investigadores; la app pega la pregunta de J2 en los dos; Juan pulsa «Enviar a todos» y «Sí»; bench/resultados/envio-59.json dice, por página, si el mensaje del usuario quedó enviado (conteo de mensajes del usuario, sin texto). Después, los Ajustes de prueba vuelven a como estaban.
9. Los textos T1 a T6 y T10 literales, comprobados con un script contra el prompt del lote.
10. Las pruebas anteriores siguen en verde; las que nombran estados que ya no existen se pasan a los nuevos.

V:
- fmt; clippy -D warnings; cargo test --workspace; autoprueba; pruebainterfaz; pruebaronda debug y release; capturas de pantalla del velo con el binario final.

DONE:
- AC 1 a 10 con su salida real en PLAN_EVIDENCE.md; un AC sin toda su evidencia va PARCIAL.

S:
- S1: si CapturePreview no se puede usar con lo que ya está en Cargo.lock, el velo va sin captura (negro 0,55 sobre el fondo de la app), lo demás de AC4 se hace igual y lo reportas. No frena el merge.
- S2: si en J2 Muse o MiniMax no envían, lo reportas con lo medido. No frena el merge: no es peor que hoy.

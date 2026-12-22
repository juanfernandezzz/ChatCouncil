@PlannablePlan v0.1

ID=PART-068
PH=División · etapa 1 · el motor se prueba solo
SCN=SCN-068
OUT=El motor pasa sus pruebas en una ventana sin Slint; una DLL de ejemplo lo usa con una llamada por cuadro y se descarga sin dejar nada vivo; salen las pruebas de la Unity; el corte está medido contra la 0.2.54.
DEP=[PART-067]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que el motor se pueda llevar a su repo sin nada de la app, y que esté demostrado que la app no perdió nada.

CTX:
- 11 de los 13 grupos de autoprueba prueban paneles y hoy corren en una ventana de Slint: panel, escritura, lectura, iframe de otro origen, adjuntar, compositor recortado, perfiles, techo externo, surrogate suelto, sondeo y caída del renderer.
- PocketParty cargará el motor en una DLL desde Unity. La 0.57.3 de wry arregló ahí su clase de ventana; nuestro código tiene tres puntos iguales (HANDOFF).

C:
- Cambian crates/chatcog, crates/chatcog-verified, crates/app, crates/nucleo, crates/informe-pdf, tests/, herramientas/, docs/adr/, AGENTS.md, bench/, .github/workflows/ci.yml y scripts/gates.ps1 si una prueba nueva o una ruta lo pide, y los archivos de plannable.
- Las pruebas del motor no usan nada de la app. La ventana de prueba es Win32, con el crate windows que ya está. Los envíos de prueba son solo en TEST_HOSTS.

F:
- crates/chatcog/tests/panels.rs
- crates/chatcog/tests/library.rs
- crates/chatcog/examples/library.rs
- crates/app/src/autoprueba.rs
- bench/resultados/corte-68.json

T:
- ventana de prueba; grupos; turnos; DLL; autoprueba corta; textos; medición; borrado.

AC:
1. crates/chatcog/tests/panels.rs, con harness = false: su ventana Win32 y su bucle (mensajes y Tasks::tick) corren los 11 grupos, cada comprobación con su nombre de hoy, y el proceso sale con error si una falla; en otro sistema sale con 0 y lo dice. Sus páginas van en crates/chatcog/tests/pages; las que usa la app siguen en tests/paginas.
2. Grupo «turnos», con tres paneles y una página local con compositor, botón de enviar, mensajes y respuestas:
   - tres textos distintos pegados a la vez; sin confirmar, ninguna página tiene mensajes; soltar el PendingSend tampoco envía;
   - con confirmed_by_person, cada página recibe el suyo una sola vez;
   - answered es falso antes de la respuesta nueva y verdadero al terminar; read trae la nueva, y join las une en el orden pedido;
   - segundo turno en el mismo chat: Ongoing envía y New responde AlreadySent;
   - un mensaje enviado a mano entre el pegado y el «Sí» da AlreadySent o EmptyComposer; un texto cambiado, TextChanged; un panel cerrado, PanelClosed; el mismo id no se envía dos veces sin pegar de nuevo.
3. La autoprueba de la app conserva entorno, escala de la ventana, esquema oscuro, pdf, núcleo y carpeta temporal borrada, y gana una comprobación: el motor abre, ubica, enfoca y lee un panel dentro de la ventana de Slint. Entre las dos no falta ningún nombre de "antes".
4. crates/chatcog/examples/library.rs, cdylib, con start(ventana), tick(), yes() y stop(): usa el motor como lo haría un programa que no es Rust.
5. crates/chatcog/tests/library.rs, con harness = false y también solo para Windows: crea su ventana, carga la DLL, llama a tick una vez por cuadro hasta que la página cargó y el texto quedó pegado, llama a stop, descarga la DLL, sigue procesando mensajes y clics en su ventana durante 2 s, y repite todo una segunda vez. Rojo antes de arreglar los tres puntos, con lo que pasó; verde después. Mides el peor tick con una página cargada.
6. T68-2, T68-3 y T68-4 en sus archivos, literales. docs/agents y CONTEXT.md no cambian.
7. bench/resultados/corte-68.json, clave "medicion": el ChatCouncil.exe guardado en PART-065 contra el del último CI verde de este PR (artefacto ChatCouncil-exe), intercalados, tres corridas de cada uno, con -paginasdeprueba y una carpeta -datos nueva por corrida, en la máquina en reposo según las reglas de AGENTS.md: arranque hasta el reposo, memoria y CPU de la app y del árbol en 60 s (las mismas medidas M1a y M2 de bench/medir.ps1), el pegado de una pregunta de 30.000 caracteres en los siete paneles locales (ms_texto del diagnóstico) y el tamaño del .exe. Si algo empeora por encima del ruido, dices la causa.
8. T68-1 aplicado como último commit de código, con el CI en verde antes y después. Después: ninguna prueba nombra a la Unity, tests/vectores y herramientas no existen, y las pruebas que quedan son las de "antes" menos las de T68-1.
9. El PR queda en borrador, con el CI en verde y sin fusionar.

V:
- La salida de las dos pruebas del motor y de la autoprueba; la comparación de nombres; la tabla de la medición.

DONE:
- AC 1 a 9 con su salida real en PLAN_EVIDENCE.md; un AC sin toda su evidencia va PARCIAL.

S:
- S1: si la segunda carga de la DLL falla por algo de wry o de WebView2 y no del motor, lo demuestras con el caso mínimo, dejas AC5 PARCIAL y sigues.
- S2: si el mismo error vuelve tres veces seguidas, paras y reportas en Serie E.

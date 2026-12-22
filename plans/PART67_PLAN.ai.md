@PlannablePlan v0.1

ID=PART-067
PH=División · etapa 1 · coordinación, «Sí» y turnos
SCN=SCN-067
OUT=El motor abre, pega, envía, vigila y captura en varias IA a la vez, sin interfaz; no puede enviar sin un «Sí»; admite turnos en el mismo chat; y la app hace todo eso solo a través de él.
DEP=[PART-066]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que una segunda app pueda usar el motor sin escribir de nuevo la coordinación y sin poder enviar por accidente.

CTX:
- D101 (E4: A y E8: B) y D102. T67-1 es la API; lo que no dice se resuelve con el comportamiento de hoy de las funciones del HANDOFF.
- Hoy cada panel corre en su tarea con slint::spawn_local y la función los espera en orden. En el motor, los paneles avanzan juntos dentro de un mismo futuro, con la biblioteca estándar y sin ejecutor propio.
- La app conserva la ronda, el registro, los textos, los diálogos y el orden de las etapas.

C:
- Cambian crates/chatcog, crates/nucleo (solo lo que pasa al motor o lo usa: solo_espacios_junto_a_puntuacion y cuerpo_de), crates/app, tests/paginas si una prueba nueva lo pide, y los archivos de plannable.
- El único cambio de comportamiento de la app es AC6.
- Ningún préstamo de RefCell cruza un await. Sin traits ni capas para otras plataformas: Android no entra aquí.

F:
- crates/chatcog/src/gateway.rs
- crates/chatcog/src/tasks.rs
- crates/chatcog/page/enviar.js
- crates/app/src/interfaz.rs

T:
- Tasks; Gateway; scripts; PendingSend; app sobre Gateway; guardas; join.

AC:
1. La API de T67-1 completa, con sus reglas. Las pruebas de Tasks (crates/chatcog/tests/tasks.rs) no usan páginas: siete tareas despertadas desde otro hilo terminan con llamadas a tick, una tarea dormida no se sondea y una tarea puede crear otra.
2. En interfaz.rs, las funciones del HANDOFF llaman a Gateway, y Ronda ya no guarda paneles, pegados, pulsados ni el estado de la página. Los paneles de las cuentas usan otro Gateway sobre el mismo Browser.
3. Leer, escribir, adjuntar y enviar en un Panel son pub(crate). run_script, devtools y forget_everything en una página real dan TestPagesOnly, y navigate rechaza lo que no sea https: o about:blank: cada uno con su prueba.
4. Guarda del motor: una prueba lee el código del crate y comprueba que enviar.js se pide en un solo lugar, dentro de confirmed_by_person, y que PendingSend no tiene Clone ni constructor público. Guarda de la app: otra comprueba que confirmed_by_person aparece una sola vez en crates/app/src, en el camino del botón «Sí, enviar». Las dos reemplazan a la_app_envia_solo_con_confirmacion y a la_app_solo_pide_operaciones_permitidas, sin perder nada de lo que comprueban. Rojo: una segunda llamada, en cada una.
5. pruebaronda y pruebainterfaz siguen en verde con los mismos nombres y números, incluidas «Sí, enviar» y «No, todavía no» en cada etapa.
6. Lo que se compara al enviar es lo que quedó en el compositor al pegar, y la tolerancia de espacios junto a la puntuación, que hoy vale solo en la revisión de pares y los roles, vale en todo pegado. Rojo antes: con una página de prueba que agrega un espacio después de «(», hoy el pegado se acepta y el envío responde compositor-distinto. Verde después: envía.
7. Turnos: Chat::Ongoing y answered según T67-1, probados con páginas en PART-068. La app usa siempre Chat::New.
8. join usa chatcog-verified, conserva los surrogates sueltos, y revision_pares::cuerpo_de lo usa: el mismo texto de hoy, comprobado con las pruebas que ya existen.
9. Las descripciones de los proveedores se leen una vez por Gateway, no en cada llamada.

V:
- Las guardas en rojo y en verde; el CI en verde; la lista de lo que quedó en interfaz.rs de cada función del HANDOFF, con su cantidad de líneas antes y después.

DONE:
- AC 1 a 9 con su salida real en PLAN_EVIDENCE.md; un AC sin toda su evidencia va PARCIAL.

S:
- S1: si un comportamiento de la app no se puede conservar con esta API, paras y lo traes en Serie E con el caso concreto.
- S2: si el mismo error vuelve tres veces seguidas, paras y reportas en Serie E.

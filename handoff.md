HANDOFF PARA EL PRÓXIMO LOTE · División · etapas 0 a 2 cerradas (PART-065 a PART-070)

Estado
- ChatCOG ya vive en https://github.com/juanfernandezzz/chatcog, público: main en 00cddba, tag y Release v0.1.0. Una app lo usa con chatcog = { git = "https://github.com/juanfernandezzz/chatcog", tag = "v0.1.0" }; probado desde un crate aparte, sin Verus.
- Copia local: C:\cc-cog. Siempre git -C /c/cc-cog y gh -R juanfernandezzz/chatcog; se compila con CARGO_TARGET_DIR=C:\cc-target\cog. A main solo se entra por PR, con verus, linux, windows y names en verde; los tags v* no se mueven ni se borran.
- Para fusionar ahí: gh pr merge con --author-email 229016333+juanfernandezzz@users.noreply.github.com. Después de cada push se esperan ci y names a mano; antes, perl scripts/check_names.pl.
- crates/chatcog de esta rama es la copia anterior: conserva las notas de specs.json y la pausa fija de 100 ms. Esta app todavía no usa el repo nuevo.
- Rama part-065 desde 2a476ee, PR 38 en borrador y sin fusionar. main y el Release (0.2.54) no cambiaron. El repo de la app, que falta, nace de esta rama. PART-064 sigue reservado.
- Respaldo fuera de GitHub: %USERPROFILE%\Respaldos\2026-12-22-division (LEEME.txt dice cómo se restaura).
- El motor: crates/chatcog y crates/chatcog-verified. Reglas en ADR-0012 y en «Motor y app» de AGENTS.md. API: Gateway y PendingSend (abrir, pegar, enviar con el «Sí», vigilar, leer), Panel (la ventana), Tasks::tick (una llamada por cuadro) y shutdown.
- Para una DLL: crates/chatcog/examples/library.rs. Orden de cierre: soltar tareas y Gateway, seguir procesando mensajes y llamar a shutdown. Peor tick medido: 1,22 ms.
- wry quedó en 0.58.2; la app ya no guarda paneles, pegados ni pulsados.
- Pruebas: panels 77, library 15 y tasks 4 en el motor; autoprueba 7, pruebainterfaz 21, 12 y 25, pruebaronda 163 en la app. cargo test: 399 nombres.
- Las pruebas de paridad con la Unity salieron (T68-1). Los datos que quedan están en tests/datos.

Lo que queda abierto
1. Repartir al nacer el repo de la app: openspec/, CONTEXT.md (líneas 6 y 16 viejas), docs/adr/0010 línea 16 y openspec, que nombran crates/paneles y los hosts de prueba viejos; datos/pagina/ORIGEN.md línea 21.
2. Comentarios viejos fuera de las listas C: crates/verificado/src/lib.rs línea 59 dice que una prueba de paridad vigila el orden de barajar; esa prueba salió, y queda barajar_indices_da_lo_mismo_que_la_version_f64. crates/verificacion/src/lib.rs línea 509 nombra a la Unity.
3. Pegado de 30.000 caracteres: +16,5 ms (2,7 %) en nueve corridas por lado. La causa que señaló D103, la pausa fija de 100 ms entre consultas, está arreglada en ChatCOG v0.1.0 (PART-070). Falta medirlo en la app, en la etapa 3, con el arnés de C:\cc-target\b68.
4. Motor, sin cambio y con su motivo en el informe: llamar a sleep después de shutdown vuelve a crear el hilo; shutdown desde una alarma se esperaría a sí mismo; una tarea que entra en pánico en Tasks::tick pierde las demás.
5. Al reabrir la app, un pegado al que la página le agregó espacios sigue dando «compositor-distinto»: solo se recuerda el texto original.
6. Un specs.json en la carpeta de datos reemplaza entero al del motor, sin mezclarse.
7. licencias.txt no tiene algunos crates de cargo tree -p app; viene de antes de este lote.
8. nucleo::dominio::estado_de_sesion y ajustes::REINTENTO_COMPOSITOR_MS no los usa la app; quedan.
9. Con -paginasdeprueba y los specs reales no se puede pegar: las páginas locales no tienen esos selectores, y informe.html no tiene compositor. Medir el pegado pide un specs.json propio.
10. Del handoff anterior siguen abiertos sus puntos 1 a 3, 6 y 7. El hook «[node]» de los plugins sigue sin terminar a tiempo a veces; repetir la llamada funciona.
11. C:\cc-target\b65\ChatCouncil.exe es el «antes» de la medición: no se borra mientras haya que comparar. C:\cc-target\b68 guarda el arnés y el «después».
12. ChatCOG, sin cambio y para decidir: falta brand/icon-512.png (resvg no está instalado); la prueba de la pausa cubre la función, no que el loop la use; tras-push.ps1 vigila solo ci, no names, y no reconoce git -C; check_names.pl da 0 si se corre fuera de un repo; names se vio en rojo solo en local, no en el CI.

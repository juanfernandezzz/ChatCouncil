HANDOFF PARA EL PRÓXIMO LOTE · División · etapas 0 y 1 cerradas (PART-065 a PART-068)

Estado
- Rama part-065 desde 2a476ee, PR 38 en borrador y sin fusionar. main y el Release (0.2.54) no cambiaron. Los dos repos nuevos nacen de esta rama. PART-064 sigue reservado.
- Respaldo fuera de GitHub: %USERPROFILE%\Respaldos\2026-12-22-division (LEEME.txt dice cómo se restaura).
- El motor: crates/chatcog y crates/chatcog-verified. Reglas en ADR-0012 y en «Motor y app» de AGENTS.md. API: Gateway y PendingSend (abrir, pegar, enviar con el «Sí», vigilar, leer), Panel (la ventana), Tasks::tick (una llamada por cuadro) y shutdown.
- Para una DLL: crates/chatcog/examples/library.rs. Orden de cierre: soltar tareas y Gateway, seguir procesando mensajes y llamar a shutdown. Peor tick medido: 1,22 ms.
- wry quedó en 0.58.2; la app ya no guarda paneles, pegados ni pulsados.
- Pruebas: panels 77, library 15 y tasks 4 en el motor; autoprueba 7, pruebainterfaz 21, 12 y 25, pruebaronda 163 en la app. cargo test: 399 nombres.
- Las pruebas de paridad con la Unity salieron (T68-1). Los datos que quedan están en tests/datos.

Lo que queda abierto
1. Repartir en los repos nuevos: openspec/, CONTEXT.md (líneas 6 y 16 viejas), docs/adr/0010 línea 16 y openspec, que nombran crates/paneles y los hosts de prueba viejos; datos/pagina/ORIGEN.md línea 21.
2. Comentarios viejos fuera de las listas C: crates/verificado/src/lib.rs línea 59 dice que una prueba de paridad vigila el orden de barajar; esa prueba salió, y queda barajar_indices_da_lo_mismo_que_la_version_f64. crates/verificacion/src/lib.rs línea 509 nombra a la Unity.
3. Pegado de 30.000 caracteres: +16,5 ms (2,7 %) en nueve corridas por lado; causa probable, sin aislar.
4. Motor, sin cambio y con su motivo en el informe: llamar a sleep después de shutdown vuelve a crear el hilo; shutdown desde una alarma se esperaría a sí mismo; una tarea que entra en pánico en Tasks::tick pierde las demás.
5. Al reabrir la app, un pegado al que la página le agregó espacios sigue dando «compositor-distinto»: solo se recuerda el texto original.
6. Un specs.json en la carpeta de datos reemplaza entero al del motor, sin mezclarse.
7. licencias.txt no tiene algunos crates de cargo tree -p app; viene de antes de este lote.
8. nucleo::dominio::estado_de_sesion y ajustes::REINTENTO_COMPOSITOR_MS no los usa la app; quedan.
9. Con -paginasdeprueba y los specs reales no se puede pegar: las páginas locales no tienen esos selectores, y informe.html no tiene compositor. Medir el pegado pide un specs.json propio.
10. Del handoff anterior siguen abiertos sus puntos 1 a 3, 6 y 7. El hook «[node]» de los plugins sigue sin terminar a tiempo a veces; repetir la llamada funciona.
11. C:\cc-target\b65\ChatCouncil.exe es el «antes» de la medición: no se borra mientras haya que comparar. C:\cc-target\b68 guarda el arnés y el «después».

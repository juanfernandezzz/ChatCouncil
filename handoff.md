HANDOFF PARA EL PRÓXIMO LOTE · División · etapas 0 a 3 cerradas (PART-065 a PART-073)

Estado
- ResearchCouncil ya vive en https://github.com/juanfernandezzz/ResearchCouncil, público, sobre ChatCOG v0.1.0 por su tag: main en 4233465. Sus descargas están en https://github.com/juanfernandezzz/ResearchCouncil-releases, con v0.3.1 y v0.3.2.
- Copia local: C:\cc-rc, compilación en C:\cc-target\rc. Siempre git -C /c/cc-rc y gh -R juanfernandezzz/ResearchCouncil. Quedó en la rama pendientes, y su main local va detrás de origin/main: antes de trabajar, git fetch y rama nueva desde origin/main.
- A main solo se entra por PR, con verus, rapido, interfaz, release y names en verde (ruleset 30406605, sin excepciones). Para fusionar: gh pr merge con --author-email 229016333+juanfernandezzz@users.noreply.github.com. Después de cada push se esperan las corridas a mano. El nombre viejo no entra en ningún archivo, commit, rama ni PR: antes, perl scripts/check_names.pl.
- Versión nueva: con publicar en verde en main, C:\cc-rc\scripts\publicar.ps1. La versión es 0.3.<número de corrida de publicar>.
- En el PC de Juan está instalada ResearchCouncil 0.3.2, actualizada desde su Ayuda, con el consejo por defecto y sin ninguna cuenta abierta. La app anterior (0.2.53) y sus datos siguen igual.
- ChatCOG: https://github.com/juanfernandezzz/chatcog, main en 00cddba, copia local C:\cc-cog.
- Rama part-065, PR 38 en borrador y sin fusionar. main de este repo (2a476ee) y su Release (0.2.54) no cambiaron. PART-064 sigue reservado.
- Rendimiento (bench/resultados/division-73.json): la pausa nueva se queda. Pegado de 30.000 caracteres, C contra B: -18 ms (p 0,134) y -31 ms (p 0,003). Contra antes de la división: -25 ms y +1 ms, orientativo, porque ese lado pasó del 10 % de dispersión en las dos series.
- Los 17 procesos de PART-068 no volvieron: 14 en las 18 corridas completas.

Lo que queda abierto
1. Los cuatro pendientes de ResearchCouncil están en su docs/SEGUNDA-PASADA.md, cada uno con lo que lo cierra: licencias completas, specs contra el código, reabrir a mitad de ronda (PART-064) y las listas de Ajustes por accesibilidad.
2. En ResearchCouncil, sin corregir: Cargo.toml línea 11 nombra scripts/motor-local.ps1, que no existe; openspec/specs/datos/spec.md línea 24 (DAT-003) nombra la prueba specs_json_coincide_con_dat_001, que salió.
3. datos/prompts/prompt-redactor.ts línea 11 y las notas de proveedores.json mencionan una conversación real de Juan por un identificador corto. No hay credenciales y ya era público en el repo anterior. Juan decide si sale.
4. Actualización: cerca de un minuto después de publicar, la app todavía dijo que la 0.3.1 era la última; dos minutos después ofreció la 0.3.2. Causa sin probar.
5. La carpeta de datos de ResearchCouncil y su Ayuda aparecen recién al terminar la bienvenida.
6. Motor, sin cambio: llamar a sleep después de shutdown vuelve a crear el hilo; shutdown desde una alarma se esperaría a sí mismo; una tarea que entra en pánico en Tasks::tick pierde las demás.
7. Al reabrir la app, un pegado al que la página le agregó espacios sigue dando «compositor-distinto»: solo se recuerda el texto original.
8. Un specs.json en la carpeta de datos reemplaza entero al del motor, sin mezclarse.
9. nucleo::dominio::estado_de_sesion y ajustes::REINTENTO_COMPOSITOR_MS no los usa la app; quedan.
10. Medir el pegado pide un specs.json propio, y informe.html no tiene compositor: se miden 6 de 7 paneles. El arranque dispersa del 6 al 55 % con tres corridas por lado, y así no distingue entre lados.
11. Arnés de tres lados: C:\cc-target\b73 (medir-corte.ps1 y serie2.ps1, que espera a que el PC quede libre). C:\cc-target\b65 y b68 guardan los lados A y B: no se borran mientras haya que comparar.
12. ChatCOG, para decidir: falta brand/icon-512.png; la prueba de la pausa cubre la función, no que el loop la use; tras-push.ps1 vigila solo ci y no reconoce git -C; check_names.pl da 0 si se corre fuera de un repo.
13. Siguen abiertos los puntos 1 a 3, 6 y 7 del handoff del commit d7e362e.
14. Hooks: block-dangerous-git.sh frena un push o un texto que lleve ciertas opciones después de la palabra push; el hook «[node]» de los plugins no termina a tiempo con la CPU cargada, y repetir la llamada funciona.

HANDOFF PARA EL PRÓXIMO LOTE · Paso 1 · PART-058 a PART-061 cerrados (lo que dejó la ronda de control, D94; el CI confirma lo local, D95)

Estado
- Rama part-058 desde 7a69690, PR 36. PART-058, 059, 060 y 061 completos en plannable.
- Gates locales (scripts/gates.ps1) en verde en 715388f: rapido 2,7 min; interfaz 9,1 min con pruebaronda 163/163. CI 50798039128 verde en rapido, interfaz y release.
- J1 (GLM, glm-60.json) y J2 (Muse y MiniMax envían, envio-59.json) los hizo Code en el perfil de prueba (A6, solo este lote).
- Mediciones: velo-59 (capa visible en 13 ms de mediana), sondeo-59 (orientativo, dentro del ruido), pegado-58 (35,9 ms por destino con 25 MB, en debug), vivo-60 (ms_texto y ms_adjuntos por panel).

Lo que queda abierto
1. vivo-60 PARCIAL: P5-2.pdf no está en 25cae1b6 y bdf286c4 no se reabre desde el Historial (solo lista).
2. P7-2.pdf de MiniMax sigue sin copia: «Google» en el perfil ICC comprimido que imprime Skia. Decisión de Juan: tapar el perfil ICC, o dejarlo así.
3. Revisión, sin aplicar (fuera del alcance o de diseño): los P se rehacen por rango del sello (fallaría si el pool cambia a mitad de ronda); la copia por etapa no relee el contenido con el mismo largo y fecha (AC4); el PDF queda sin imágenes si una del redactor está corrupta, sin decirlo; la delimitación del diccionario en anonimizar::pdf busca el último «obj»; las acciones del CI van por etiqueta y no por SHA, y choco instala Inno Setup sin checksum; la migración ya no corre en el CI cuando solo cambia la app.
4. En la página de ChatGPT, un aviso («Chat y Work…») hizo que el arrastre abriera 4 ventanas de archivos mientras la app reportaba «ok».
5. Al reiniciar la app, las filas vuelven a «Por pegar» aunque las páginas tengan el texto; los borradores viejos de las páginas (≈7.000 caracteres) bloquean el pegado hasta vaciarlos.
6. MiniMax: créditos bajo 1.000 en la cuenta de prueba. La sesión de Muse en el perfil de prueba había caducado (Juan entró de nuevo).
7. En Ajustes, elegir una opción de la lista por accesibilidad (agent-desktop) no la aplica: los Ajustes de prueba de J2 se cambiaron en el archivo con la app cerrada.
8. Desvío de alcance de PART-061: techos de prueba de las descargas a 2 s y 20 s en crates/paneles/src/lib.rs.
9. El hook «[node]» de los plugins ecc y claude-seo no termina a tiempo de vez en cuando y niega la llamada.
10. Pendiente de Juan: el pedido de Verus (workflow, specs, regla de gh run watch, hook y cómo proteger main).

# HANDOFF PARA EL PRÓXIMO LOTE
(Hechos comprobados hasta antes del merge de PART-040; lo posterior al merge va en el informe.)
- Rama part-040 sobre main 9e2d1d4. Comprobación: git log --oneline -4.
- Modo diagnóstico: con <datos>\diagnostico.on la app escribe <datos>\diagnostico\AAAA-MM-DD.jsonl (inicio, clic-fila, tecla-panel, area, pegado, compositor-ocupado, adjunto) y el adjunto de cada pegado con archivo en <datos>\adjuntos. Sin el archivo no se crea nada. Comprobación: cargo test -p app diagnostico (4).
- Clic en la lista (D63): el FocusScope de la fila consumía el primer clic; ahora focus-on-click: false. Comprobación en la release: tres mouse-click físicos con agent-desktop en Claude, Mistral y Kimi dejan clic-fila con es_frente true y rect nativo igual al pedido; F2 sigue dando tecla-panel. Con la ventana sin foco real (otra encima) los clics no llegaron; se usó focus-window antes.
- Página reacomodada (B): no se reprodujo. -pruebainterfaz fase 3 compara pagina y nativa con aviso de 0, 1 y 2 líneas (24/24). El arreglo defensivo changed area-x/area-y se quitó en part-040c (con él, publicar fallaba en la pruebaronda del release en CI); la prueba da 24/24 sin él. La causa real de B sigue sin probar.
- Avisos: «la página cambió el texto» con la primera diferencia y U+XXXX, y «el compositor ya tenía …» (con el caso de solo la invocación de una skill). Comprobación: cargo test -p nucleo pruebas_p40 (8).
- «Más…» → «Abrir la carpeta del archivo adjunto» (solo revisión de pares con archivo): escribe cuerpo_archivo en <datos>\adjuntos y abre explorer /select; no anota «pegado». Comprobación: ChatCouncil.exe -pruebaronda salida -datos carpeta (125/125).
- Gates: fmt, clippy -D warnings, cargo test --workspace; autoprueba 67/67; pruebainterfaz 16+10+24; pruebaronda 125/125.
- Registro: d4fc7e58….jsonl sha256 esperado F9F3C2F9BABB2BE4C54B7148F0B4520799A710E58E65C1BFD66259AAE6BE5E67; seleccion-proveedores.json 7E83DD94211F63014DDC4B1E23B4E5790BDBEBAE054040278C55F9A024F45FD0 (no se midieron en esta sesión: la app real no se tocó).
- Abierto (DESVIACIONES.md, PART-040): sin rojo registrado para C, D y E; B sin causa; prefijos de pagina.js atados por texto; diagnóstico sin tope de tamaño.
- Tras el merge: actualizar la app real solo cuando Juan escriba «actualiza»; diagnostico.on queda activo en la carpeta real hasta que Juan pida borrarlo.

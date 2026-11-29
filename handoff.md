# HANDOFF PARA EL PRÓXIMO LOTE
- main en 39c28ee; versión 0.2.34 instalada. Comprobación: git log --oneline -1; Ayuda en la app.
- Registro de ronda: conversaciones/<id>.v2.jsonl; el .jsonl anterior queda intacto. Comprobación: sha256 d4fc7e58….jsonl = F9F3C2F9…5E67.
- Estado del hallazgo: VERIFICADO, REFUTADO, NO_VERIFICABLE o NO_REVISADO. Comprobación: cargo test -p nucleo parseos_.
- CC-2: bench/resultados/cc2-archivos.json.
- Release #18 con 2 pruebas de foco rojas en el runner: gh run view 46237952172 --log | grep FALLA.
- Abierto: ronda.rs:324. Para desplazar la app con agent-desktop: mouse-wheel --x 700 --y 400 --headed --dy=-30; Esc cierra el menú tras un mouse-click físico en la app.
- Comandos del handoff con pruebas reales: cargo test -p nucleo parseos_ (24), prompts_ (20), el_registro_de_antes (1).

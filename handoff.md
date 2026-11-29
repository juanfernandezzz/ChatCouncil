# HANDOFF PARA EL PRÓXIMO LOTE

Hechos comprobados al cierre de PART-038 (la actualización de la app real y las capturas van en el informe de cierre).

- PART-037 mergeado: PR #18, merge 786210d. Comprobación: gh pr checks 18 (rust y migracion en verde), git log --oneline -2 en main.
- Registro nuevo: conversaciones/<id>.v2.jsonl; el .jsonl anterior no se lee ni se toca. Comprobación: crates/nucleo/src/puerta.rs, prueba el_registro_de_antes_no_se_lee_ni_se_toca.
- Estado del hallazgo: VERIFICADO, REFUTADO, NO_VERIFICABLE o NO_REVISADO; cuarto campo exacto, si no, NO_REVISADO. Comprobación: cargo test -p nucleo parseos_.
- Archivo del integrador de siete campos y del redactor con ESTADO. Comprobación: cargo test -p nucleo prompts_.
- Medición CC-2: bench/resultados/cc2-archivos.json (integrador 77.747 bytes, redactor 245.827 bytes, 339 hallazgos, sha256 de la copia sin cambios).
- pruebaronda 121/121, autoprueba y pruebainterfaz fases 1 a 3 con exit 0 en part-038. Comprobación: ChatCouncil.exe -pruebaronda salida -datos DIR.
- Abierto, fuera de alcance (DESVIACIONES.md): pista del paso en crates/nucleo/src/ronda.rs:324 dice «sin búsqueda web»; Esc en el diálogo de partes guarda y arma; «Guardar» sin guardar si hay otra acción en curso.

HANDOFF PARA EL PRÓXIMO LOTE · Paso 1 · PART-062 y PART-063 cerrados (D97: Verus en el CI, antes de compilar)

Estado
- Rama part-062 desde 37eed12, PR 37. PART-062 y PART-063 completos en plannable.
- crates/verificado, verificado con Verus solo en el CI (release 0.2026.12.20.7c69201, toolchain 1.100.1, vstd =0.0.0-2026-12-20-0236). Funciones: mulberry32, barajar_indices, libres, van_al_destino (PART-062); es_blanco, saltar_blancos, trim, buscar, partir, lineas, parrafos, campos (PART-063). Sin assume, admit ni external_body; el gate lo comprueba.
- main exige el check «verus» (ruleset 30193815, sin bypass). ChatCouncil es público; los demás repos quedaron como estaban (E2 = A).
- Hooks: tras-push.ps1 espera la corrida de cada push y devuelve solo el resumen si falla; al-cerrar.ps1 no deja cerrar con la rama en rojo.
- Mediciones: ci-62 (total 15,49 → 17,98 min, casi todo por verus; ChatCouncil.exe +162.816 bytes), parseo-63 (parsear_hallazgos -3,6 % y parsear_verificacion -3,8 %, dentro del ruido).

Lo que queda abierto
1. AC6 de PART-063: verificar parsear_hallazgos y parsear_verificacion enteros costaría de 4 a 6 lotes (unas 7.000 líneas de spec y prueba). Un paso intermedio, «sin pánicos y los rangos dentro de la entrada», costaría 1 o 2. La spec funcional del formato es decisión de Juan.
2. registro::es_blanco(char) y verificado::es_blanco(u16) coexisten; unificarlas requiere un lote que incluya registro.rs.
3. Revisión de PART-062: 8 hallazgos rechazados con su motivo (en el informe del lote). Revisión de PART-063: sin aplicar, el Vec de un elemento del separador de lineas (vstd no especifica los literales de arreglo).
4. handoff.md va en el PR por D60, aunque no estaba en las listas C.
5. El hook «[node]» de los plugins sigue sin terminar a tiempo de vez en cuando y niega la llamada; reintentarla sola funciona.
6. Siguen del handoff anterior: vivo-60 PARCIAL (P5-2.pdf, bdf286c4 sin reabrir); P7-2.pdf de MiniMax con «Google» en el perfil ICC (decisión de Juan); la revisión de PART-058 a 061 sin aplicar; el aviso de ChatGPT que abrió 4 ventanas en el arrastre; las filas que vuelven a «Por pegar» al reiniciar; créditos bajos de MiniMax en la cuenta de prueba; Ajustes que no aplica una opción elegida por accesibilidad; los techos de prueba de las descargas de PART-061.
7. C:\cc-target\b63 guarda las copias y los binarios de la medición de parseo-63; se puede borrar.

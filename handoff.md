# HANDOFF PARA EL PRÓXIMO LOTE
(Hechos comprobados hasta antes del merge de PART-039; lo posterior al merge va en el informe.)
- Rama part-039 sobre main fdb920d. Comprobación: git log --oneline -3.
- Recordatorio de la etapa 3 con búsqueda web; las pistas del integrador y del redactor siguen «sin búsqueda web» a propósito. Comprobación: cargo test -p nucleo ronda_cada_etapa.
- LIMITACION: «tres campos en vez de cinco y no llevan eje ni estado» en las dos plantillas. Comprobación: cargo test -p nucleo revision_pares_la_limitacion; el sha256 del .ts está en datos.rs (prompts_coinciden_con_dat_002).
- Estado del hallazgo: se lee en minúsculas, entre ** o `, con espacio o guion; con eje, descripción vacía o solo un estado = línea cortada. Comprobación: cargo test -p nucleo parseos_ (26) y cargo test -p nucleo (232).
- Cabecera del panel: sin fila sobre la página en la vista ancha; «Más…» y la acción del panel en la fila de la guía; problema en la columna de la frase; zoom en el estado de la fila. Comprobación: ChatCouncil.exe -pruebainterfaz salida -datos carpeta -fase 3 (20/20, diferencia página-lista 0 px; antes 52 px) y -pruebaronda (123/123; autoprueba 67/67).
- «Más…» se llama por UIA «Más acciones del panel <título>»; F4/F5 siguen guia → lista → cabecera → página. Comprobación: la salida de -pruebaronda (123/123) trae «OK F4 llega a «Más…»» y «OK F5 llega a «Más…»».
- Registro: conversaciones/<id>.v2.jsonl; el d4fc7e58….jsonl viejo queda intacto, sha256 F9F3C2F9BABB2BE4C54B7148F0B4520799A710E58E65C1BFD66259AAE6BE5E67.
- Comprobado en esta sesión (Get-FileHash): d4fc7e58-7def-419a-9ab5-f500a5415376.jsonl = F9F3C2F9…5E67; seleccion-proveedores.json real = 7E83DD94211F63014DDC4B1E23B4E5790BDBEBAE054040278C55F9A024F45FD0.
- Abierto (DESVIACIONES.md, PART-039; comprobación: grep -n "## PART-039" DESVIACIONES.md): orden de Tab vs F4/F5, nombre accesible con estado y zoom, pruebas de posición de «Más…».
- Mantener despierto: powershell -File C:\cc-target\tmp\despierto.ps1 (un hilo con SetThreadExecutionState; se suelta al terminar).

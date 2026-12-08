# HANDOFF PARA EL PRÓXIMO LOTE
(Hechos comprobados en la rama part-050 hasta el commit de este archivo. PART-051 sigue en la PR 34, en borrador: sin merge y sin publicar, según D77.5.)

## PART-051 · captura de imágenes y archivos de los investigadores (lote 3B, parte 2)
- Núcleo:
  - crates/nucleo/src/archivos.rs: el tipo sale de los bytes, con 13 tipos; tope de 25 MB; los avisos literales; guardado en archivos/<rondaId>/<sha256>.<ext> con create_new. Un archivo truncado con ese sha se reescribe.
  - puerta.rs, registrar_archivos: escribe los hechos «archivo» (campo tipoArchivo; «tipo» chocaba con la clave del hecho) y luego el aviso-captura con el campo «archivos». Tope de 12 por respuesta. Al terminar borra .parcial sin recursión.
- Informe: subcarpeta «Archivos de los investigadores», con nombres «{Proveedor} — {n}.{ext}», y la sección «### Archivos de esta respuesta» en la respuesta. Sin la parte de investigación no aparece ninguna de las dos.
- Paneles (crates/paneles/src/lib.rs):
  - binarios.js (sha 6835bc4e…) tiene tres operaciones: listar, entregar y fuentes.
  - seguir_descargas usa el DownloadStarting de webview2-com, en lugar del manejador de wry. Fuera de una captura no toca la descarga (AC8): el navegador la guarda y la muestra como siempre.
  - permitir_descargas concede MULTIPLE_AUTOMATIC_DOWNLOADS solo durante una captura, sin guardarlo en el perfil.
- Interfaz: la captura de binarios corre solo en la investigación y solo si la spec trae «binarios». Solo el aviso parcial marca al panel como «Con problema».
- specs.json: «binarios» en chatgpt, gemini, claude, grok, perplexity y muse. Mistral no tiene grupo. Ningún proveedor real trae «fuentes»: Gemini no mostró ese botón en la medición.
- openspec captura: CAP-017, CAP-018 e INV-CAP-004.

## Lo que queda abierto
- AC9 en vivo, en la app 0.2.50 por DevTools:
  - ChatGPT: 0 de 3. El clic pide el archivo y recibe 200, pero nunca empieza una descarga. Causa no determinada; en la medición de la mañana sí funcionó.
  - Imagen de Grok: el fetch falla y su botón abre emergentes.
  - Las dos fallas deben revisarse con la build nueva, que tiene el manejador propio.
- Hay atajos (shortcut) marcados en capturar_binarios:
  - Cada descarga se asigna en orden de llegada.
  - Una descarga que pasa el techo de 30 s no se cancela.
  - Si una página baja dos archivos por clic, se corre la asignación.
- Descargas se comparte entre el panel y sus emergentes. La captura corre en secuencia.
- Arrastres de PART-049:
  - Techo con nodo inexistente: corrido y revertido, «esperó 5000 ms».
  - «E-2 provocado»: anota «vueltas que probaron el retraso: 5 de 5».

## Comprobación
- fmt y clippy limpios. cargo test: 265, 29 y 18 passed.
- autoprueba 68/68. pruebainterfaz 20/20, 10/10 y 24/24.
- pruebaronda debug 134/134 y release 134/134.
- plannable verify: 744 checks, 0 failed.

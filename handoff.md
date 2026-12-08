# Handoff · PART-052 (cerrado, sin merge)

Rama part-050, PR 34. Paso 1 del lote 3B: corrección de la captura de imágenes y archivos.

## Hecho
- Causa medida (bench/resultados/causa-descargas-52.json): ChatGPT no se reprodujo en el cuadro de 2 × 2 (10 de 10 celdas completas); la imagen de Grok pedía cookies (403 sin ellas) y se reintenta con credentials include.
- Cada descarga se sigue por su DownloadOperation: techos de 10, 30 y 90 s, y una cuarentena de 5 s para que una descarga tardía no pase al candidato siguiente. Un SVG con código va como .svg.txt en los datos y en el informe. Muse y Perplexity tienen descargas en specs.json.
- E1 B: recapturar a un investigador antes de armar la revisión de pares también busca sus archivos (CAP-017).
- Revisiones (rust-reviewer, security-reviewer, ponytail) aplicadas:
  - cancelar sin el préstamo tomado y referencias sueltas al cerrar;
  - si seguir una descarga falla, se cancela;
  - la cuarentena también corre tras un pedido fallido;
  - detector de SVG con código más estricto;
  - el motivo de vencido se calcula en un solo lugar.
- Gates locales en verde: fmt, clippy, cargo test, autoprueba 68/68, pruebainterfaz 20/10/24, pruebaronda debug y release 135/135.

## Abierto, sin verificar en vivo
- Grok: la png de la ronda real quedó «la página no entregó el archivo»; el reintento con cookies solo está probado con la página falsa.
- Muse: «archivo 3» sin entregar.
- Desde las 08:52 del 2026-12-08, las descargas por DevTools se cancelan en esta app; la entrega se comprueba solo por la app.
- Quedan como están: el tope de 25 MB se mira al terminar cada descarga, no mientras baja (la acotan los techos de 30 y 90 s), y el reintento con cookies de binarios.js no filtra por host.

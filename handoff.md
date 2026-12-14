HANDOFF PARA EL PRÓXIMO LOTE · Paso 1 · PART-057 cerrado (lo que quedó abierto del 3B, D89)

Estado
- Rama part-057 desde a309a83. PART-057 completo en plannable (verify 845/0).
- Gates locales en verde: fmt; clippy -D warnings; cargo test --workspace (nucleo 310); autoprueba 68/68; pruebainterfaz 21/21, 10/10 y 24/24; pruebaronda debug 153/153 y release 153/153.
- Vivo en el perfil de prueba (bench/resultados/vivo-57.json): Juan recapturó MiniMax (imagen, PDF y .md guardados) y la revisión de pares quedó pegada sin enviar en 7 de 7, con los archivos de MiniMax adjuntos en los otros seis.
- Binarios: un término de 5 o más cuenta siempre; uno corto solo en un tramo de 8 imprimibles (con tab, CR y LF). Los streams ASCII85 se decodifican. Una copia por archivo y etapa: mediana por destino 12,8 ms (antes 1376 ms).

Lo que queda abierto
1. P5-2.pdf de ChatGPT sigue sin pasar: «OpenAI» está legible en sus credenciales C2PA incrustadas (archivos-57.json). Decisión de Juan: quitar el EmbeddedFile application/c2pa de la copia, o dejarlo sin copia.
2. Perplexity: el umbral del pegado está entre 25.000 y 50.000, sin la precisión de 500 (perplexity-57.json). «pegado» por tramos de 1000 deja 100.000 como texto en 32,8 s; insertText y lineaParrafo pierden caracteres.
3. MiniMax: créditos bajo 1.000 en la cuenta de prueba; memoria que cruza los chats (T1 en el README).
4. Al abrir la app, Gemini, Claude, Mistral y ChatGPT restauran el borrador de la sesión anterior; hubo que vaciarlos antes de pegar.
5. El botón «Capturar este panel (revisión de pares)» recaptura la respuesta de la investigación: el texto confunde.
6. Fuera del alcance, sin tocar: en binarios un término pegado a letras o números («ChatGPT4») no cuenta, igual que en main; los «dominios» solo se buscan en el texto, no en binarios ni PDF; un término de 5 letras común («Mavis») puede dejar sin copia un binario por azar; openspec/specs/datos/spec.md documenta el sha viejo de specs.json.

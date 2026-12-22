Desde PART-066 los cuatro scripts y specs.json viven en el motor (crates/chatcog/page y crates/chatcog/specs.json), que los mantiene: ya no se comparan con un sha256 de origen. Lo que sigue es su historia; las rutas y los nombres `__cc…` son los de entonces.

# Origen de pagina.js (DAT-003)

- Repo: ChatCouncil-Unity (ChatCouncil-main), tag `referencia-port-chatcouncil`, commit 953fbbc (ADR-0009).
- Fuente: `pagina/src/pagina.ts` (sha256 fd9e6333e00402ee29c2e90da0e5c21b0ce87e77c107fb30e8e3e2a375d44aa1) con `pagina/tsconfig.json`.
- En la Unity, `pagina.js` no se versiona (D57): `scripts/unity/compilar-app.ps1` lo genera en `unity/Assets/StreamingAssets/pagina.js` y `Paneles.cs` lo lee de ahí (`Nativo.LeerStreamingAsset("pagina.js")`) y lo ejecuta con `ExecuteScript` cuando la página no lo tiene, antes de cada operación.
- Compilación, sobre una copia en `C:\cc-target\tmp\pagina-unity` (nunca dentro de ChatCouncil-main), con la versión que fija la Unity, desde la carpeta de la copia:

      npx --yes -p typescript@7.0.2 tsc -p pagina

  (Node v24.16.0; código de salida 0.)
- Resultado: `pagina.js`, 19.301 bytes, saltos LF, sha256 39b048ce1545cf1d6fcb16f3c4e55f65c882d9cd9dc0d1dea261ed8daec15161. Es el mismo sha256 que el `unity/Assets/StreamingAssets/pagina.js` que la Unity compiló en su carpeta.
- Hasta PART-042 no se modificaba. PART-043 (B1, 2026-12-02): se editó a mano, solo `escribir` y `escribirEnCompositor` (más `sinInvocaciones`, la misma regla que `sin_invocaciones_de_skill` de crates/nucleo/src/puerta.rs): un compositor que solo trae la invocación de una skill («/research-protocol», «@research-protocol») ya no se rechaza; se pega a continuación, tras un espacio, y la comprobación final exige la invocación que ya estaba, un espacio y el texto (si la invocación se pierde, el pegado falla). Otro texto previo se rechaza como antes. Ya no es idéntico al de la Unity: sha256 f27ef9f82ac0412910037aa84b7988acc55619cc8084a540c5099953727e2e75. La prueba `pagina_js_es_identico_al_de_la_unity` de crates/paneles compara este sha256 (el nombre queda por historia).
- PART-054 (2026-12-13, E-7): `estadoDeGeneracion` no da por terminada una respuesta mientras el compositor tiene texto (`compositorConTexto`): el prompt todavía no se envió y la respuesta quieta es una de antes. sha256 48eda17f3f0d76034d44d0e1ec416e1a10ecb890f0bdf158ad01c097213f01d6 (antes f27ef9f82ac0412910037aa84b7988acc55619cc8084a540c5099953727e2e75).
- PART-055 (2026-12-14): `leerTexto` ya no descarta una pastilla no editable que trae un enlace: MiniMax convierte cada URL pegada en una pastilla con la URL como texto, y la comprobación del pegado la daba por perdida (medido en su compositor en el perfil de prueba). sha256 303b8021d5a202ca3e9ff54c4ed7ff14e70c74cb5d8d72887b65a07818cd47d8 (antes 48eda17f3f0d76034d44d0e1ec416e1a10ecb890f0bdf158ad01c097213f01d6).

# Origen de enviar.js (ESC-016, ADR-0011)

- Nuevo en este repo, no viene de la Unity: la Unity no envía. Escrito a mano en JavaScript (PART-021, D33).
- Usa las funciones de `pagina.js` (`leerCompositor`, `chatVacio`, `buscar`, `buscarTodos`, `dormir`), que se inyecta antes; sin ellas no envía.
- sha256 1f14adcf851139012ac2785fc3d9e5685e33615720e109f28a84f4510822b938 (PART-021). `crates/paneles` lo incluye con `include_str!`; el instalador no cambia.
- PART-029 (ESC-018): el compositor se compara sin las invocaciones de skill del comienzo (`sinSkill`, acepta el texto tal cual o sin la invocación; la misma regla que `sin_invocaciones_de_skill` de crates/nucleo/src/puerta.rs). sha256 4d0d0f457ad9a5e0f549c52cc699b2949af85fbf889430180f3c775740b2870e.

# Origen de leer-todos.js (PART-030)

- Nuevo en este repo, no viene de la Unity. Escrito a mano en JavaScript. Lo pide `crates/paneles` (`leer_crudo`) en lugar de `leer` solo cuando `assistantMessage.pick` es `todosDesdeUsuario` (Muse responde en varios mensajes): junta los mensajes del asistente posteriores al último mensaje del usuario. No envía nada.
- Usa las funciones de `pagina.js` (`leer`, `buscarTodos`, `textoDelAsistente`), que se inyecta antes. `pagina.js` no se toca.
- sha256 c9a8e7612b2878b5ca2820e2e6dc1ce749748c125e33a2f704f2a1c4faa6a007. `crates/paneles` lo incluye con `include_str!`.

# Origen de binarios.js (PART-051, CAP-017, CAP-018)

- Nuevo en este repo, no viene de la Unity. Escrito a mano en JavaScript. Lo pide `crates/paneles` (`capturar_binarios`, y `leer` para las fuentes) solo cuando la spec del proveedor trae `binarios` o `fuentes`. No usa `pagina.js`, que no cambia.
- Operaciones: `listar` (imágenes de 128 × 128 o más y botones de descarga del turno), `entregar` (una por una: la imagen por fetch, entregada como descarga de la misma página; el botón pulsado, o su menú y luego el elemento) y `fuentes` (abre el botón de fuentes, lee los enlaces y lo cierra). Solo pulsa lo que nombra la spec. No envía nada.
- sha256 6835bc4e7c65172072f1e22cc7deea856fe6c6c3c43ebb799709cf396c197399. `crates/paneles` lo incluye con `include_str!`; la prueba `binarios_js_tiene_el_sha256_de_origen` compara este sha256.
- PART-052: la imagen que el fetch por defecto no trae (o trae con un estado de error) se pide otra vez con `credentials: "include"`, por la causa medida en Grok (assets.grok.com responde 403 sin las cookies de la cuenta). Una descarga con `abrirAntes` puede traer `pasos`: selectores que se pulsan en orden, cada uno esperado hasta 2 s, antes del botón (Muse: «Más acciones»). Si lo abierto no ofrece el botón, `entregar` devuelve `omitir` y el candidato no cuenta como falla (un artefacto de Perplexity sin descarga). sha256 fcc311325c93d450a064d50c8efc0a5f168960ae590c4ca1e709cd24449f103d.

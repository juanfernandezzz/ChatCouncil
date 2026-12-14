HANDOFF PARA EL PRÓXIMO LOTE · Paso 1 · lote 3B cerrado (PART-053 a PART-056)

Estado
- Rama part-050, PR 34. PART-053 a 056 completos en plannable (verify 832/0).
- Gates locales en verde: fmt; clippy -D warnings; cargo test --workspace (nucleo 304); autoprueba 68/68; pruebainterfaz 21/21, 10/10 y 24/24; pruebaronda debug 153/153 y release 153/153.
- Esquema 7-1-3-1. Investigan solo ChatGPT, Gemini, Claude, Grok, Mistral, Muse y MiniMax. Operan solo Kimi, Qwen, DeepSeek, Perplexity y GLM. Perplexity es el tercer verificador, opcional, y no recibe archivos («su plan solo deja subir unos pocos archivos por semana»).
- Vivo con el binario final en el perfil de prueba: la revisión de pares quedó pegada en los siete sin enviar (bench/resultados/vivo-55.json). ChatGPT pasó con 2 espacios tolerados. MiniMax pasó con 4, por las pastillas con enlace.

Lo que queda abierto
1. MiniMax, PART-055 AC1 parcial:
   - No se midió: capacidad de 100.000 caracteres, créditos, método de inicio de sesión, recarga y selector de conversación nueva.
   - AC4 no cumplido: specs.json no lleva grupo «binarios» de MiniMax, aunque su respuesta trae pdf, md e imagen. Hay que medirlo sobre su respuesta en el perfil de prueba.
2. MiniMax recordó entre chats (T1). Es un riesgo para el aislamiento.
3. Muse: el botón «+» de «Chats paralelos» (nuevaConversacion.boton) se pulsa al abrir y al volver a pegar. La página queda en muse.ai/thread/new, pero la lista muestra el chat recién al enviar. Falta confirmar, con un envío real, que la conversación nace como chat paralelo. No se comprobó que el clic llegue antes de que la página hidrate.
4. claude.ai restaura el borrador anterior incluso en una conversación nueva. La app lo detecta y no escribe encima («la conversación nueva no quedó vacía»), pero Juan tiene que vaciar el compositor a mano.
5. Hallazgos de revisión que se dejaron como están:
   - El redactor tapa a los investigadores y a los verificadores, pero no al integrador. INV-RED-001 solo exige los verificadores.
   - Una spec sin «terminos» no tapa nada.
   - El dominio de MiniMax cuenta solo agent.minimax.io.

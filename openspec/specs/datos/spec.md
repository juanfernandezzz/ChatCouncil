# Datos

Propósito: que la app nueva use los mismos datos que ChatCouncil-Unity, sin reescribirlos: los specs de los proveedores y los literales de los prompts.

> Extraído de ChatCouncil-Unity (ChatCouncil-main, commit 247f6db) el 2026-11-07. Rutas relativas a ese repo. Los sha256 son del archivo entero, con saltos LF, iguales al blob de HEAD.

## Requisitos

### DAT-001 · specs.json idéntico
- Qué hace: la app nueva carga packages/providers/src/specs.json con contenido idéntico al de ChatCouncil-Unity.
- Condición y resultado observable: el sha256 del specs.json que trae la app nueva es 23f6142a766d2052bcb7b5ce9bed7ed6b84e1687e9605181e500aa5a442829ba. Desde entonces el archivo de la app creció: PART-030 sumó la entrada «muse», solo panel, con los selectores medidos el 2026-11-26, PART-041 cambió el selector de la respuesta de Grok, medido el 2026-12-01 en su página real, y PART-043 (B2) agregó alternativas sin idioma a los selectores de Claude, Gemini, Mistral, Qwen y GLM, medidas el 2026-12-02 en el perfil de prueba, con una nota `_notaIdioma2026-12-02` por proveedor, y PART-043 (B3) cambió el selector de la respuesta de GLM para leer solo la respuesta final (el último `.chat-markdown`, y el mensaje entero si no trae ninguno), medido el 2026-12-02 en conversaciones de GLM, y sumó una alternativa sin idioma al compositor de Muse. La prueba `specs_json_coincide_con_dat_001` de crates/nucleo guarda el sha256 vigente, 12a1c9efcc6ed87a3f3354a5983395311aef9bbe65c990274e33fea1d0a6c95a (antes de la revisión de PART-043, 47d594657b0363146dafbdf0f4d7fc7e13dba6e85cb8333b89a31f64072e1ea0; antes de B3 de PART-043, 094e771720e54aec8df2ac4de76b509d076a0ff0b2f20e2dfdd55967354d0d04; antes de PART-043, f1e7ffada62fb2b1cc69b9cfdf528399890061e3a8dbded1a0885558c84d12df; antes de PART-041, 66ab423bb1fbaaf62dd585bf27b601793dc14f3e76838e584923dbf570b56936; antes de Muse, 1869de7c…; con Muse sin selectores, f5b40cdc…), y los diez proveedores de la Unity siguen idénticos.
- Fuente: packages/providers/src/specs.json:1-406
- Prueba: nueva (comparación de hash) — calcular el sha256 del specs.json empaquetado en la app nueva y compararlo con el de arriba.
- Plataforma: ambas

### DAT-002 · Literales de los prompts idénticos
- Qué hace: los literales de prompt-revision-pares.ts, prompt-integrador.ts, prompt-verificador.ts y prompt-redactor.ts son idénticos en la app nueva.
- Condición y resultado observable: los sha256 de los cuatro archivos fuente son prompt-revision-pares.ts d633e7551b6d3ff0f0f04efd02e18225a82f907114bc70585faf22c0670b9302, prompt-integrador.ts 838ba7b42d0a317f6d2a8de00da9a02d665da8afb978c14ae5e81c4021708e23, prompt-verificador.ts 615d7b3c527af5d83cdc1cfaffbd6eff98f24ac9427a7a19c0e777fc117a6618 y prompt-redactor.ts c3963ba140cbf07e9419658130071b908bd3b4856aa51b238258a370ac7bb8fb; la app nueva toma sus literales de esos archivos sin cambios.
- Fuente: packages/analysis/src/prompt-revision-pares.ts:1-207 ; packages/analysis/src/prompt-integrador.ts:1-118 ; packages/analysis/src/prompt-verificador.ts:1-104 ; packages/analysis/src/prompt-redactor.ts:1-104
- Prueba: nueva (comparación de hash) — calcular el sha256 de los cuatro archivos de los que la app nueva extrae sus literales y compararlo con los de arriba.
- Plataforma: ambas

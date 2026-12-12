HANDOFF PARA EL PRÓXIMO LOTE · PART-053 (parado antes del merge)

Estado
- Rama part-050, PR 34 abierto, sin merge. No se publicó ninguna versión. La app real no se tocó: ni se abrió ni se instaló nada.
- Código, pruebas y specs de PART-053 completos. Gates locales en verde tras la revisión: fmt, clippy, cargo test --workspace (nucleo 289), autoprueba 68/68, pruebainterfaz 20/20, 10/10 y 24/24, pruebaronda debug y release 145/145.
- plannable: evidencia de AC1 a AC9 registrada. PART-053 no se marcó con complete porque AC4 y AC8 no se cumplen.

Lo que falta para cerrar
1. Perplexity (AC4 y AC8). La cuota de documentos del plan gratis está agotada en las dos cuentas: «Mejora tu plan para analizar más documentos», medido el 2026-12-12 16:02Z. Hace falta una cuota o un plan que deje subir archivos. Con eso: medir tope y formatos con los 12 sintéticos (C:\cc-target\b53\sinteticos), actualizar «adjuntos» de perplexity en datos/specs.json y bench/resultados/adjuntos-53.json, y repetir el vivo.
2. ChatGPT (AC8). Al pegar la revisión de pares, la página reescribió «(https://» como «( https://» en el carácter 4955 (6936 caracteres pegados, 6938 en el compositor). La app dio «Con problema» y no arrastró. Falta diagnosticar si es nuevo o anterior a este lote: en esta ronda no hay otro pegado de revisión de pares en ChatGPT para comparar. La comparación del texto pegado está en interfaz.rs y paneles (escribir); un arreglo probable es tolerar espacios que la página agrega, pero sin medir no se decide.
3. Recaptura con el binario final (AC8). La de Juan fue con el binario inicial del lote. Capturar lo decide Juan.
4. Con 1 a 3 en verde: CI verde a la primera, merge de PR 34, publicar, mensaje del paso 10 y esperar «actualiza».

Datos útiles
- Códigos de esta ronda: gemini P1, claude P2, grok P3, mistral P4, chatgpt P5, perplexity P6, muse P7. En vivo, ninguna página recibió su propio código. El tope descuenta el archivo propio: Gemini 9 = 10 − 1, Mistral 7 = 8 − 1, Perplexity 0 = 1 − 1.
- La lista de la app muestra a Muse como «Parece terminado» aunque su compositor sigue con el prompt sin enviar: la etiqueta es incorrecta.
- Pendiente de la revisión, no aplicado:
  - un CSV, TXT o MD que no es UTF-8 sale con el motivo «nombran a un proveedor», que es falso;
  - cada destino vuelve a anonimizar y copiar todos los archivos (no se midió el costo);
  - el ICCP de WebP no se revisa;
  - un nombre partido en runs de docx no se detecta;
  - un «endstream» dentro de datos comprimidos corta el stream antes;
  - un aviso de adjuntos queda viejo si el pegado vuelve antes.
- El rendimiento del pegado con archivos reales no se midió contra la línea base.

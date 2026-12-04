# HANDOFF PARA EL PRÓXIMO LOTE
(Hechos comprobados hasta antes del merge de PART-046; lo posterior al merge va en el informe.)
- Rama part-046 sobre main 32fa383 (PR #32, PART-045). Commits: 688f18c, 2570799, d558701, c75eb9a y el de evidencia. Comprobación: git log --oneline -8.

## PART-046 (foco, release en cada PR, correcciones de PART-044)
- Causa: wry 0.57.2 le daba el teclado a cada webview al crearlo, también a los paneles ocultos. Que esto explique las dos fallas de publicar es una inferencia: no se reprodujeron en 40 corridas locales de 32fa383.
- Arreglo (crates/paneles): with_focused(false); GotFocus devuelve el teclado a la ventana si el panel no está a la vista; sacar() lo devuelve al sacarlo. La cuenta abierta con «Entrar» pide el teclado (interfaz.rs, abrir_cuenta).
- Pruebas nuevas en pruebaronda: «un panel oculto no se queda con el teclado» y «la página de una cuenta recibe el teclado al abrirse». Total 129. ci.yml la corre en debug y en release.
- Si un panel oculto toma el foco, vuelve a la ventana de la app, no a la página visible (así lo pide el lote). Sin medir: si hoy el script de una página puede tomar el foco del controlador; las emergentes.
- Tema claro: borde #006B6B (6,07:1 contra #FAFAFA). En oscuro la fila actual mide 2,33:1 (WCAG 1.4.11 pide 3:1); no se cambió.
- Muse: conversación https://muse.ai/thread/<uuid>, ya cubierta por la guarda; no ofrece enlace compartido en el hilo. El botón «Invitar» del chat principal no se examinó.

## EXIGENCIA DE JUAN (2026-12-04): primero los errores
«Estos errores deben corregirse sí o sí en vez de seguir solo haciendo las build.» El próximo lote corrige los errores de abajo antes de sumar funciones o publicar otra build.

## PR #33 DETENIDO: CI en rojo, sin merge y sin relanzar
- Run 47370334291 (pull_request, 1dc8e2f): job rust, paso autoprueba, 65/68: tras Page.crash no llegó ProcessFailed en 30 s (fallos.log sin líneas, caídas 0 → 0, el panel no respondió) y la carpeta temporal quedó tomada. El run push del mismo sha (47370322276) pasó entero. Comprobación: gh run view 47370334291 --log-failed.
- Los tiempos medidos hasta Page.crash son parecidos a los del run bueno; el atasco empieza en la caída.
- El panel de esa prueba nunca pasa por frente(): el manejador GotFocus de PART-046 está activo en él (a_la_vista false). Que cause la falla es una HIPÓTESIS sin probar.
- Línea base de código anterior: 14 runs verdes de ci/publicar con la caída en OK; las 22 corridas fallidas revisadas no tienen fallas de caída.

## Intermitentes vistas, sin arreglar (corrige lo dicho antes: no se puede afirmar que sean ajenas a PART-046)
- «la cabecera avisa la caída del renderer»: 1 falla en 122 corridas locales guardadas (corridas46/sec4/rel-04). La corrida duró unos 20 s más; lectura: el ProcessFailed de WebView2 llegó al final de la espera de 20 s.
- «Mayús+F10 y la tecla de menú…»: 1 falla en 33 corridas release del binario final (sec3/rel-13): la app no estaba al frente en el primer intento. No se sabe qué ventana lo tenía. En publicar el síntoma era otro (campo None).
- autoprueba «perfiles»: 1 vez 67/68, «No se pudo borrar los datos del perfil: sin respuesta en 90 s» (sec2/rel-02).
- pruebainterfaz fase 3 «Más… lleva el nombre del panel»: 1 de 10 en una tanda anterior (pubsec).

## Pendiente
- Copias del perfil del navegador bajo C:\cc-target\tmp: 108 carpetas, 2489,7 MB. Nada borrado; falta que Juan escriba «borra» o «deja».
- Actualización de la app real: después del Release, solo con «actualiza».

## Sigue abierto de antes
- La migración de seleccion-proveedores.json puede dejar fuera un octavo investigador, y la ronda CC-2 pausada en etapa 3 podría fallar con «el sello ya persistido ... no coincide». validar_consejo acepta un operador vacío si specs.json no trajera el de por defecto.
- Selección en LineEdit/TextEdit estándar y barra del desplegable siguen con el acento de Windows. Muse: sin medir el compositor en vivo ni si Enviar se deshabilita vacío.
- PART-045: la línea del sexto campo no se vio en un informe de una ronda real; una línea de cinco campos sin comillas terminada en «| P1» se lee como sexto campo; casos raros que dejan texto de más en la cita. La prueba contra Prompts.json del verificador sigue ignorada (R62).
- Fuentes de Gemini (B4): sin cumplir. La respuesta de Kimi de CC-3 no trae href. Causas 3 y 4 de PART-042 sin eventos suficientes.
- Selectores sin alternativa sin idioma: submit de Gemini y Perplexity, modelLabel de Mistral y Qwen, canvas.cerrar de Mistral, completion de GLM y Claude. GLM lee solo el último .chat-markdown.
- Captura de imágenes y archivos: fuera de esta build (3B).
- Pendiente de Juan en memoria: botón para mostrar los paneles de los roles.

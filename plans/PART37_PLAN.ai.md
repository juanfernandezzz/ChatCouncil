@PlannablePlan v0.1

ID=PART-037
PH=POST_E9_PENDIENTES
SCN=SCN-037
OUT=Operador e investigador se distinguen en todo, incluidos el código y el registro; la etapa 3 se llama Revisión de pares; registro nuevo; partes del informe a elección; créditos plegables; arreglo de registrar_intentos; bytes de CC-2
DEP=[PART-036]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Operador e investigador se distinguen en todo, incluidos el código y el registro; la etapa 3 se llama Revisión de pares; registro nuevo; partes del informe a elección; créditos plegables; arreglo de registrar_intentos; bytes de CC-2.

CTX:
- product: ChatCouncil (CONTEXT.md)
- phase: post-E9 (lote PART-037 y PART-038; decisiones D57, D58 y D59)
- prior: PART-036

C:
- pagina.js no cambia; el registro real solo se agrega y el archivo actual no se lee ni se edita; navegador\ no se lee ni se lista; sin envíos; no se tocan las cuentas
- compilar desde C:\cc-repo; git add por ruta; los textos van literales

F:
- crates/app/src/interfaz.rs
- crates/app/src/ventana.rs
- crates/nucleo/src/informe.rs
- crates/nucleo/src/puerta.rs
- bench/resultados/cc2-archivos.json

T:
1 Bytes de CC-2 con el código de dd3982f (paso 2).
2 Terminología y Revisión de pares en todo (A1 a A10).
3 Registro nuevo (A11) y retiro de herramientas del esquema viejo (A12, A13).
4 Créditos plegables (B), partes del informe (C) y arreglo de registrar_intentos (D).
5 Gates, revisión, evidence, PR y merge.

AC:
- el menú «Ronda…» dice «Mostrar los paneles de los operadores» y «Ocultar los paneles de los operadores»
- ningún archivo vivo usa «operador» para un investigador ni «operación» u «operacion» para la etapa 3; un grep lo muestra y lo que queda son registros históricos o palabras con otro sentido, cada caso con su motivo
- con una carpeta de datos de prueba con una copia del registro actual, la app arranca sin errores, la lista de rondas está vacía, el archivo viejo tiene el mismo sha256 y una ronda nueva escribe en el archivo nuevo, solo con claves nuevas
- la primera vez que todos los investigadores de una ronda quedan capturados aparece «¿Qué partes deseas conservar en tu informe final?», con solo «Informe final» marcado; la elección queda en el registro y el informe arma solo esas partes. Caso de falla: con solo el informe final elegido, la prueba que busca «Lectura del integrador» en el informe, en rojo antes del cambio
- una ronda que llega a «Armar el informe» sin elección muestra la ventana antes de armarlo
- Ayuda muestra «Acerca de ChatCouncil», la versión, «Buscar actualizaciones» y el aviso de Slint sin pulsar nada; la lista de licencias está plegada; «Mostrar los créditos» la despliega; al salir de Ayuda vuelve a plegarse. Caso de falla: la prueba que busca la lista plegada, en rojo antes del cambio
- si registrar_intentos falla después de abrir la ronda, la app dice el texto nuevo y no «ronda no abierta»
- bytes y sha256 de los archivos del integrador y del redactor de CC-2, medidos con el código de dd3982f sobre una copia nueva, con el sha del registro real igual antes y después

V:
- cargo fmt --check; cargo clippy -D warnings; cargo test --workspace; autoprueba, pruebainterfaz y pruebaronda; los gates de .github/workflows

DONE:
- append PLAN_EVIDENCE.md#PART-037: summary+files+checks+notes
- run plannable complete PART-037

S:
- si un gate, un hook o una prueba bloquea, parar esa parte y reportar

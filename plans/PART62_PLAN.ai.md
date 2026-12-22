@PlannablePlan v0.1

ID=PART-062
PH=Paso 1 · verificación formal con Verus · armado de rondas
SCN=SCN-062
OUT=crates/verificado verificado con Verus en el CI antes de compilar; barajar en enteros y probado como permutación; el pool disjunto de los roles y ningún investigador con sus propios archivos, verificados; el repo público y main exige el check «verus»; los hooks esperan el CI y devuelven solo el resumen.
DEP=[PART-061]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que lo que decide el anonimato y los roles de una ronda esté demostrado, no solo probado, y que nada se compile ni se fusione sin esa demostración.

CTX:
- D97. Juan (2026-12-21): verificación formal con Verus en GitHub Actions, no en local; solo lógica central; parseo y armado de rondas; el check exigido en main; gh run watch después de cada push; solo el resumen del error al contexto; el repo abierto y los demás privados.
- La guía de cargo verus: el código con anotaciones de Verus compila con un cargo build normal; cargo verus verify verifica sin producir binario.
- barajar usa mulberry32 en f64; codigos_estables da P1..Pn en el orden recibido; orden_de_los_p baraja el pool con la semilla de la ronda y «|p».

C:
- Solo cambian Cargo.toml (miembro nuevo y [workspace.lints.rust]), Cargo.lock, crates/verificado (nuevo), crates/nucleo/Cargo.toml, crates/nucleo/src/revision_pares.rs, crates/nucleo/src/ronda.rs, la función de puerta.rs que elige los archivos de cada destino, .github/workflows (los cuatro), .github/verus-matcher.json (nuevo), scripts/hooks (nuevo), .claude/settings.json (nuevo), .gitignore, CLAUDE.md (T62-1), AGENTS.md (T62-2 a T62-4), bench/resultados/ci-62.json, plans/PART62_PLAN.ai.md, MASTER_PLAN.md, PLAN_EVIDENCE.md y PLAN_STATE.md.
- Las mismas funciones: los vectores de tests/vectores no cambian y siguen en verde.
- Verus no se instala en la máquina de Juan. rust-toolchain.toml no cambia.
- Sin assume, admit ni external_body en crates/verificado.

F:
- crates/verificado/src/lib.rs
- crates/nucleo/src/revision_pares.rs
- crates/nucleo/src/ronda.rs
- .github/workflows/ci.yml
- scripts/hooks/tras-push.ps1
- scripts/hooks/al-cerrar.ps1

T:
- medir antes; fuentes; crate; barajar_indices; pool; archivos propios; paridad; verus rojo y verde; SHA; escaneo; público; ruleset; hooks; textos; revisión; medir después.

AC:
1. crates/verificado existe con vstd fijada exacta a la versión de la release de Verus elegida y verify = true; nucleo depende de él; «rapido», «interfaz» y «release» compilan sin Verus instalado.
2. barajar_indices(n, semilla) en crates/verificado, con mulberry32 en enteros. Requiere n < 2^21. Asegura que el largo es n, que cada valor es menor que n y que no hay repetidos (una permutación de 0..n). barajar y orden_de_los_p la usan, y su resultado es idéntico al de la versión f64 de hoy: un test compara n de 0 a 64 y 10.000 semillas.
3. El pool de investigadores (pool_de_investigadores) sale de una función verificada sobre índices que asegura: ningún índice ocupado por un rol está en el pool, todo índice libre está, y el orden de entrada se conserva.
4. La elección de los archivos de cada destino sale de una función verificada que asegura: ningún archivo de un investigador va a su propio destino, y todo archivo de otro investigador que pasó el anonimato va. Si la función de hoy no se puede separar así sin cambiar su comportamiento, queda PARCIAL con su motivo.
5. Trabajo «verus» en ci.yml, en ubuntu-latest: instala la release fijada de Verus (con su sha256 comprobado) y el toolchain que pide, con caché por versión; corre cargo verus verify sobre crates/verificado; falla si `assume(`, `admit(` o `external_body` aparecen en crates/verificado; las fallas salen como anotaciones con archivo y línea (problem matcher en .github/verus-matcher.json); deja un resumen corto en GITHUB_STEP_SUMMARY. «rapido», «interfaz» y «release» tienen needs: verus. Corre en cada pull_request, sin filtro de rutas, para que el check exigido nunca quede pendiente.
6. Rojo y verde: la URL de la corrida con el ensures falso (verus rojo, con la anotación en el PR, y los otros tres trabajos sin correr) y la del verde después del revert.
7. Las acciones de los cuatro workflows van por SHA, con la etiqueta en un comentario.
8. El escaneo del historial con sus conteos por tipo, archivo y commit, sin valores; si salió limpio, el repo público (leído con gh api) y el ruleset de main con el check «verus» exigido y sin bypass, leído de vuelta con gh api.
9. Hooks: tras-push.ps1 corre solo después de un `git push` que funcionó; busca la corrida del commit subido (hasta 2 min), la espera con gh run watch --exit-status --interval 30 descartando su salida y, si falla, devuelve con exit 2 un resumen de 20 líneas y 2.000 caracteres como máximo: primero las anotaciones de los checks fallidos (archivo, línea y mensaje) y, si no hay, las primeras líneas con «error» de gh run view --log-failed. al-cerrar.ps1, en Stop: si la última corrida del commit subido de la rama falló o sigue corriendo, la espera o devuelve el mismo resumen con exit 2; si stop_hook_active es true, no vuelve a bloquear y solo muestra el resumen. El timeout de cada hook alcanza para una corrida completa, dentro del máximo que permita la documentación.
10. CLAUDE.md con T62-1 y AGENTS.md con T62-2, T62-3 y T62-4, literales.
11. ci-62.json antes y después: minutos de verus (con y sin caché), de cada trabajo y del total, y el tamaño de ChatCouncil.exe.

V:
- Las URL de las corridas roja y verde; la visibilidad y el ruleset leídos con gh api; la salida real de los dos hooks con una falla; cargo test -p nucleo acotado a la paridad, en local.

DONE:
- AC 1 a 11 con su salida real en PLAN_EVIDENCE.md; un AC sin toda su evidencia va PARCIAL.

S:
- S1: si un cargo build normal no compila con vstd en el toolchain estable, paras y reportas en Serie E. No usas RUSTC_BOOTSTRAP ni cambias rust-toolchain.toml.
- S2: si el escaneo encuentra credenciales, tokens, claves, cookies o datos de terceros o clínicos, el repo queda privado, no creas el ruleset y reportas en Serie E con los conteos, sin valores. Sigues con el resto del lote: la regla y los hooks reemplazan la protección hasta que Juan decida. Si GitHub rechaza el ruleset por otro motivo, lo mismo, con el mensaje exacto.
- S3: si el mismo error de Verus vuelve tres veces seguidas, paras y reportas en Serie E.

@PlannablePlan v0.1

ID=PART-061
PH=Paso 1 · el CI confirma, no descubre
SCN=SCN-061
OUT=Los mismos gates corren en local y en el CI con scripts/gates.ps1; una corrida por push, con «rapido» e «interfaz» en paralelo y sus salidas guardadas; la migración corre cuando cambia el instalador; pruebaronda no hace clics fuera de la ventana y una pérdida del frente no encadena fallas; part-058 en verde.
DEP=[]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que cada push llegue al CI ya probado en local, que el CI diga pronto qué falló y que una falla de pruebaronda sea una línea con su causa.

CTX:
- D95. Juan: «Debemos solucionar el tema de los CI ahora YA. Nos está frenando mucho.» Informe intermedio de Code del 2026-12-20: ocho corridas rojas en part-058.
- ci.yml en 69770d4: push a toda rama más pull_request; un trabajo «rust» en serie; clippy sin --all-targets; la migración y el release en cada push; ninguna salida guardada. publicar.yml ya compila el release, corre pruebaronda release y arma el instalador en cada push a main.
- lector::clic solo comprueba que la app tenga el frente. correr encadena cuatro grupos sin recuperar el frente entre ellos.

C:
- Solo cambian .github/workflows/ci.yml, .github/workflows/migracion.yml (nuevo), scripts/gates.ps1 (nuevo), AGENTS.md (T61-1 y T61-2), crates/app/src/lector.rs, crates/app/src/pruebaronda.rs, bench/resultados/ci-61.json, plans/PART61_PLAN.ai.md, MASTER_PLAN.md, PLAN_EVIDENCE.md y PLAN_STATE.md.
- Ningún gate pierde comprobaciones: fmt, clippy, cargo test, autoprueba, pruebainterfaz, pruebaronda debug y release, Inno Setup y la migración siguen; cambia cuándo y dónde corren.
- publicar.yml y repeticion.yml no cambian. Sin dependencias nuevas. El release no se compila en la máquina de Juan.

F:
- .github/workflows/ci.yml
- .github/workflows/migracion.yml
- scripts/gates.ps1
- crates/app/src/lector.rs
- crates/app/src/pruebaronda.rs

T:
- medir antes; clic; velo; aislamiento; gates.ps1; CI; AGENTS.md; verde; medir después.

AC:
1. scripts/gates.ps1 -Nivel rapido corre cargo fmt --all --check, cargo clippy --workspace --all-targets -- -D warnings y cargo test --workspace. -Nivel interfaz compila la app en debug y corre autoprueba, pruebainterfaz (fases 1 a 3) y pruebaronda, con los argumentos de hoy. -Nivel ronda -Exe <ruta> corre solo pruebaronda con ese binario. Para en el primer paso que falla y sale con su código. En local deja las salidas en C:\cc-target\gates\<aaaammdd-hhmmss>, usa CARGO_TARGET_DIR si viene puesto y si no C:\cc-target\target, y se niega a correr fuera de C:\cc-repo (ADR-0002); en el CI usa RUNNER_TEMP.
2. ci.yml corre en push a main, en pull_request y a mano. Su grupo de concurrencia es el número del PR, o la ref en main, con cancel-in-progress. Tres trabajos en windows-latest: «rapido» e «interfaz» en paralelo, cada uno con gates.ps1, y «release» solo en pull_request y a mano: compila release, sube ChatCouncil-exe y corre gates.ps1 -Nivel ronda con el binario release. «interfaz» y «release» suben sus salidas .txt como artefacto, también si fallan.
3. migracion.yml trae el trabajo de migración de hoy (release, Inno Setup con los dos instaladores, el instalador del Release actual, caso rojo y caso verde) y corre en pull_request y en push a main solo si cambia instalador/** o el mismo archivo, y a mano.
4. lector::clic devuelve false sin mover el ratón si la ventana raíz bajo el punto no es la de la app. pruebaronda, en el grupo «secciones, accesibilidad y teclado»: un clic 50 px a la derecha del borde de la ventana devuelve false y el cursor queda donde estaba (GetCursorPos). Rojo y verde.
5. La prueba del velo hace su clic en el centro del área del panel, en las unidades de en_pantalla, y su detalle trae el punto y el rectángulo de la ventana.
6. Antes de cada grupo, correr cierra menú, cajón y diálogo y trae la app al frente, hasta tres intentos; si no puede, anota una sola FALLA con quien_al_frente() y no corre ese grupo. En la prueba del velo, si un clic deja la app sin el frente, lo anota una vez y la trae de vuelta antes del caso siguiente.
7. AGENTS.md con T61-1 y T61-2, literales.
8. part-058 en verde: gates.ps1 rapido e interfaz en verde en local y, después de ese push, una sola corrida del CI con «rapido», «interfaz» y «release» en verde.
9. bench/resultados/ci-61.json: antes (las corridas de part-058 hasta 69770d4) y después; por corrida, evento, conclusión, minutos hasta que termina «rapido» y hasta el final, y el primer paso que falló; y los tiempos locales de gates.ps1 rapido e interfaz.

V:
- gates.ps1 rapido e interfaz en local, con salida real y tiempo; la URL de la corrida verde; el artefacto con las salidas de «interfaz».

DONE:
- AC 1 a 9 con su salida real en PLAN_EVIDENCE.md; un AC sin toda su evidencia va PARCIAL.

S:
- S1: si el CI falla en algo que pasó en local, comparas las dos salidas y arreglas la diferencia (entorno, ruta, pantalla, tiempo); no relanzas para ver si pasa. Si después de dos arreglos sigue distinto, paras y reportas con las dos salidas.
- S2: si main tiene una protección que exige checks con los nombres de hoy («rust», «migracion»), lo reportas en Serie E; no tocas la configuración del repo y sigues con el lote.

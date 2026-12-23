@PlannablePlan v0.1

ID=PART-069
PH=División · etapa 2 · nace ChatCOG
SCN=SCN-069
OUT=El motor vive en github.com/juanfernandezzz/chatcog, público, con un primer commit limpio, sus cuatro checks en verde y main y los tags de versión protegidos; nada en él nombra a la app.
DEP=[PART-068]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que cualquiera pueda usar el motor desde su repo, sin saber de dónde salió.

CTX:
- D100 a D103. Claude ensayó el nacimiento en una copia: 35 pruebas en Linux, clippy para Windows sin avisos (con el ejemplo del README), Android, Verus con 4 verificadas y 0 errores, y check_names.pl en verde ahí y en rojo en el repo de hoy.

C:
- El contenido de crates/ sale solo de nace.sh. Los textos son los del prompt.
- Ninguna dependencia cambia de versión.

F:
- C:\cc-cog entero.
- plans/PART69_PLAN.ai.md; MASTER_PLAN.md; PLAN_STATE.md; PLAN_EVIDENCE.md; handoff.md

T:
- nace.sh; textos; licencia e ícono; comprobar; un commit; crear el repo; CI; rulesets.

AC:
1. Con todo en el índice de C:\cc-cog: `git write-tree --prefix=crates/` da 1eb0f7204305381167cb1b3f49349227d9b5277a, y `git ls-files -s -- .gitattributes .github/workflows/ci.yml .github/workflows/names.yml .gitignore AGENTS.md CLAUDE.md Cargo.toml NOTICE README.md brand/README.md brand/icon.svg docs/adr/0001-el-motor.md rust-toolchain.toml scripts/check_names.pl | LC_ALL=C sort -k4 | sha256sum` da 35aad612fa5ab747a6bedf4d1a13bd8b639a40530348274b2a451439b9f7a4ad. Si alguno difiere, encuentras el archivo y lo corriges contra el prompt; si ya es idéntico al prompt, sigues e informas la diferencia. Si faltó el PNG, brand/README.md es la única diferencia admitida.
2. En C:\cc-cog: cargo check --locked --workspace, cargo test --locked -p chatcog-verified y cargo test --locked -p chatcog --lib --test tasks en verde. Los nombres de esas pruebas son los mismos que en part-065. Cada paquete de Cargo.lock está, con la misma versión, en el Cargo.lock de part-065.
3. `perl scripts/check_names.pl` sale con 0 en C:\cc-cog, y el mismo script, corrido en C:\cc-repo, sale con 1 y dice cuántos lugares encontró. gitleaks sin fugas en C:\cc-cog.
4. El repo es público, con un solo commit en main, autor con correo noreply, descripción, temas y licencia reconocida como Apache-2.0 (gh repo view --json).
5. ci y names en verde en ese commit. Del registro de windows: panels 77/77, library 15/15 y el doctest del README. Del de verus: 4 verificadas, 0 errores. Minutos de cada trabajo.
6. Los dos rulesets activos, sin bypass, leídos de vuelta con gh api.

V:
- Las huellas, la salida de cada comando y las URL de las corridas.

DONE:
- AC 1 a 6 con su salida real en PLAN_EVIDENCE.md; un AC sin toda su evidencia va PARCIAL.

S:
- S1: si juanfernandezzz/chatcog ya existe, paras y reportas.
- S2: si el sanitizer, gitleaks o check_names.pl encuentran algo en C:\cc-cog, no subes: paras y reportas, salvo que sea un falso positivo evidente, que explicas.
- S3: si una prueba que pasa en part-065 falla en el repo nuevo, no la aflojas: buscas la causa. Si el mismo error vuelve tres veces, paras y reportas.

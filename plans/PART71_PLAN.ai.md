@PlannablePlan v0.1

ID=PART-071
PH=División · etapa 3 · nace ResearchCouncil
SCN=SCN-071
OUT=La app vive en github.com/juanfernandezzz/ResearchCouncil, público, con un primer commit limpio, sus checks en verde y main protegido; usa ChatCOG por su tag y nada en ella lleva el nombre viejo.
DEP=[PART-070]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- La misma app, con las mismas funciones, en su propio repo y sobre el motor publicado.

CTX:
- D100 a D108. Claude ensayó el nacimiento completo en una copia.

C:
- El árbol sale solo de nace-app.sh. Ninguna dependencia cambia de versión.

F:
- C:\cc-rc entero.
- plans/PART71_PLAN.ai.md; MASTER_PLAN.md; PLAN_STATE.md; PLAN_EVIDENCE.md; handoff.md

T:
- sha256; nace-app.sh; comprobar; un commit; crear el repo; CI; ruleset.

AC:
1. sha256 de C:\cc-target\cog-nace: etapa3.patch 95bb91e701fb053f643db8a54550b43c40fadfff85c07313bba9dc92d0c32aaa; nace-app.sh 9fd42e741ef77a11c07af3be8ec47a4e1ddb7d47ffe9351264cb5f50e4bb988e; nombre.pl 7a54048207134c1938c3afce59be35e13213f81b81dbcf517d7a4b60e77ed6cb. nace-app.sh termina con «árbol: 3400043aecf9f5cadee14d0ccc6c3c95d2da4b55», y git ls-files cuenta 160 archivos.
2. `perl scripts/check_names.pl` sale con 0 en C:\cc-rc, y el mismo script, corrido en C:\cc-repo, sale con 1. gitleaks sin fugas en C:\cc-rc.
3. El repo es público, con autor noreply, descripción, temas y licencia reconocida como MIT (gh repo view --json).
4. ci, names y publicar en verde en main. Del registro: Verus con 46 verificadas y 0 errores; autoprueba 7; pruebainterfaz 21, 12 y 25; pruebaronda 163, en debug y en release. Si un número cambia, dices qué comprobación entró o salió.
5. Los nombres de cargo test de app, nucleo, informe-pdf, verificacion y verificado son los de part-065 menos tres (el_instalador_no_reutiliza_el_grupo_anterior, revision_pares_medicion_con_las_respuestas_de_la_ronda_2026_11_10, specs_json_coincide_con_dat_001) y más uno (la_actualizacion_sale_del_repo_de_descargas).
6. El ruleset activo, sin bypass y con los cinco checks, leído de vuelta con gh api.

V:
- Las huellas, la salida de cada comando, las URL de las corridas y los minutos de cada trabajo.

DONE:
- AC 1 a 6 con su salida real en PLAN_EVIDENCE.md; un AC sin toda su evidencia va PARCIAL.

S:
- S1: si uno de los dos repos ya existe, o C:\cc-rc ya existe, paras y reportas.
- S2: si una huella no coincide, no sigues: paras y reportas.
- S3: si el sanitizer, gitleaks o check_names.pl encuentran algo, no subes: paras y reportas, salvo que sea un falso positivo evidente, que explicas.
- S4: si una comprobación de la Ayuda falla porque el logo mide 320 y no 253, o porque hay un botón más, ajustas la medida en la prueba y lo dices. Cualquier otra que pasaba en part-065 y falla aquí no se afloja: buscas la causa. Si el mismo error vuelve tres veces, paras y reportas.

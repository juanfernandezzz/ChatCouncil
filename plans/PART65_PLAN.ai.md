@PlannablePlan v0.1

ID=PART-065
PH=División · etapa 0 · respaldo y punto de partida
SCN=SCN-065
OUT=El repo completo está respaldado fuera de GitHub y el respaldo se restauró y se contó; las comprobaciones de hoy están anotadas por nombre; el binario con el código de la 0.2.54 está guardado para medir.
DEP=[PART-063]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que nada se pierda cuando el repo actual se borre, y que se pueda decir qué cambió con el corte.

CTX:
- D101 (E1: A): ResearchCouncil nacerá en un repo nuevo, y el historial, los PR, los releases y los documentos de proceso quedan solo en este respaldo.
- Claude contó en una copia: 355 commits, 19 ramas, 1 tag y 37 refs de PR.

C:
- El respaldo va a %USERPROFILE%\Respaldos\2026-12-22-division, fuera de los repos. En el repo solo cambian plans/, MASTER_PLAN.md, PLAN_STATE.md, PLAN_EVIDENCE.md y bench/resultados/corte-68.json.
- Solo lectura en GitHub. Solo este repo: ChatCouncil-Unity no se respalda (Juan). Ningún token en los archivos.

F:
- bench/resultados/corte-68.json

T:
- mirror y bundle; restaurar y contar; exportar con gh; bajar releases; anotar comprobaciones; guardar el .exe.

AC:
1. git clone --mirror y git bundle create --all. El bundle, clonado con --mirror en una carpeta nueva, da las mismas refs, el mismo git rev-list --all --count y git fsck --full sin errores. Los números se comparan con los de CTX; si difieren, dices por qué.
2. Exportado con gh a JSON, con su cuenta contra la de GitHub: PR con comentarios, revisiones y comentarios de revisión; issues; releases; corridas de Actions con id, sha, rama, conclusión, fechas y URL (sin sus logs, y lo dices); rulesets, ramas y datos del repo.
3. Los archivos de cada release descargados, con el sha256 de cada uno.
4. LEEME.txt con qué hay, cómo se restaura y qué no se guardó, y sha256.txt de toda la carpeta.
5. corte-68.json, clave "antes": de la última corrida verde del CI, el nombre de cada comprobación de autoprueba, pruebainterfaz (tres fases) y pruebaronda, y las pruebas de cargo por crate (cargo test -p <crate> -- --list), con las ignoradas aparte.
6. Un ChatCouncil.exe con el código de la 0.2.54, guardado en C:\cc-target\b65 con su sha256: el artefacto ChatCouncil-exe de la última corrida verde del PR 37. git diff entre ese commit y 2a476ee, sobre crates/ y datos/, sale vacío. No instalas la 0.2.54.

V:
- La salida real de la restauración y de las cuentas.

DONE:
- AC 1 a 6 con su salida real en PLAN_EVIDENCE.md; un AC sin toda su evidencia va PARCIAL.

S:
- S1: si la restauración no da los mismos números, paras y reportas antes de tocar código.

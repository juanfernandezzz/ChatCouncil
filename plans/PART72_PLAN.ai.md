@PlannablePlan v0.1

ID=PART-072
PH=División · etapa 3 · primera versión y actualización
SCN=SCN-072
OUT=ResearchCouncil está instalada en el PC de Juan desde su repo de descargas y se actualizó sola a una segunda versión, sin tocar la app anterior.
DEP=[PART-071]

DICT:
G=goal; CTX=context; C=constraint; F=file; T=task; AC=acceptance; V=verify; DONE=completion; S=stop

G:
- Que Juan solo tenga que abrir la app, iniciar sesión y hacer una ronda.

CTX:
- El instalador, la dirección de descarga y el id son nuevos y no se han visto funcionar: se prueban con el camino real, no con el artefacto.

C:
- En la app instalada solo se abre la Ayuda y se actualiza. No se inicia sesión, no se pega y no se envía nada.
- La app anterior, su carpeta y sus datos no se abren ni se tocan.

F:
- C:\cc-target\cog-nace\descargas\README.md; C:\cc-rc\docs\SEGUNDA-PASADA.md
- plans/PART72_PLAN.ai.md; MASTER_PLAN.md; PLAN_STATE.md; PLAN_EVIDENCE.md; handoff.md

T:
- repo de descargas; publicar; instalar; revisar; PR; publicar otra vez; actualizar.

AC:
1. ResearchCouncil-releases es público y tiene solo README.md en main. check_names.pl da 0 corrido dentro de esa carpeta.
2. publicar.ps1 publica 0.3.N: https://github.com/juanfernandezzz/ResearchCouncil-releases/releases/latest/download/version.txt responde esa versión sin iniciar sesión, y el sha256 del instalador bajado de ahí es el del Release.
3. Instalada: el registro de desinstalación del usuario dice ResearchCouncil 0.3.N; la entrada de la app anterior sigue igual; la ventana se llama ResearchCouncil. En la Ayuda, por snapshot: el logo «ResearchCouncil», la versión 0.3.N, el botón «Hecho con ChatCOG» y el aviso de Slint. «Buscar actualizaciones» dice que no hay una versión nueva. Existe la carpeta %LOCALAPPDATA%\ResearchCouncil.
4. `git -C /c/cc-rc push origin pendientes:main` rechazado por el ruleset, con su mensaje. El PR con verus, rapido, interfaz, release y names en verde, fusionado con squash y correo noreply; main en verde.
5. publicar.ps1 publica 0.3.M, con M mayor que N. En la app instalada, «Buscar actualizaciones» la ofrece, «Actualizar ahora» la instala, la app vuelve a abrirse y la Ayuda dice 0.3.M.

V:
- La salida de publicar.ps1 las dos veces, los textos de los snapshots, el rechazo y las URL del PR, de las corridas y de los Releases.

DONE:
- AC 1 a 5 con su salida real en PLAN_EVIDENCE.md; un AC sin toda su evidencia va PARCIAL.

S:
- S1: si publicar.ps1 se detiene, no publicas a mano: buscas la causa.
- S2: si Windows pide permiso de administrador o SmartScreen bloquea el instalador, paras y reportas.
- S3: si el push directo a main no es rechazado, corriges el ruleset, lo repites y lo dices.
- S4: si la actualización falla, la app queda en 0.3.N y reportas la causa. No la instalas a mano para tapar la falla.

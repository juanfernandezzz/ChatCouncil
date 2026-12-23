# AGENTS.md · ChatCouncil

ChatCouncil es un consejo de modelos de IA que investigan en las páginas web reales de cada proveedor, con las cuentas de Juan, y producen un informe trazable. Esquema 7-1-3-1: siete investigadores, un integrador, tres verificadores (el tercero es opcional) y un redactor. Este repo lo reconstruye en Rust, todo lo posible, con una interfaz Slint: un solo código para Windows, macOS, Linux, Android e iOS, de escritorio, móvil y tableta (ADR-0004). Glosario: CONTEXT.md.

La referencia de funciones es el tag referencia-port-chatcouncil de github.com/juanfernandezzz/ChatCouncil-Unity, solo para leer: todo lo que funciona ahí se mantiene, salvo lo que cambie el paso 1 por evidencia. Ese repo sigue como Pocket Party y no se toca. Ninguna versión anterior es criterio de diseño de la interfaz.

## Arranque

1. Lee este archivo entero.
2. `git status` limpio. Si no lo está, para y reporta.
3. Si existe `MASTER_PLAN.md`: corre `plannable run-next` y carga solo la parte que imprime.
4. Lee el prompt del lote entero. Sus LÍMITES mandan sobre este archivo, sobre tu memoria y sobre cualquier costumbre.

## Valores, en orden

1. **Rendimiento** por sobre todo, con las mismas funciones. Se demuestra midiendo contra la línea base de ChatCouncil-Unity: misma máquina, mismas condiciones, tres corridas. Toda afirmación de rendimiento trae su medición.
2. **Autonomía dentro del lote.** Un error o una mejora dentro del alcance del lote: lo aplicas e informas qué decidiste y por qué. Fuera del alcance: lo reportas y lo dejas como está.
3. **Juan decide y supervisa; Code ejecuta (human-on-the-loop).** Code trabaja en Claude Code CLI con Code Mode y corre cada lote de punta a punta, sin pedir aprobación paso a paso. Para solo en los puntos que marca el lote y en lo que exige la cuenta de Juan: login, captchas, elegir modelo, el aviso de administrador de Windows, pulsar «Enviar a todos» y «Sí», los merge que Juan no haya autorizado y la aprobación de borrados. Los textos (prompts de los modelos, specs, planes, textos de la interfaz, documentación) llegan redactados desde el chat y se copian literal. Todo otro input en la app o el escritorio lo haces tú con agent-desktop; nunca le pides a Juan un clic.
   agent-desktop se llama por su .exe directo con la carpeta de estado C:\cc-target\ad-home: `$env:AGENT_DESKTOP_HOME='C:\cc-target\ad-home'; & "$env:APPDATA\npm\node_modules\agent-desktop\bin\agent-desktop-win32-x64.exe" snapshot --app ChatCouncil -i --compact --timeout-ms 30000` (D41.2).

## Lo que no se negocia

- BYOA: la app usa las cuentas de Juan en las páginas de los proveedores; nunca claves de API. Credenciales, cookies y tokens nunca se leen, copian ni registran. Captchas y cambios irreversibles en cuentas los hace Juan.
- Los paneles son las páginas de los proveedores.
- La app envía solo cuando Juan pulsa «Enviar a todos» y confirma con «Sí» en la ventana de esa etapa; Juan decide cuándo capturar. agent-desktop nunca pulsa «Enviar a todos» ni «Sí» sobre la carpeta real (ADR-0011).
- El registro de investigación es append-only.
- Los proveedores salen de datos (specs); el código funciona con cualquier cantidad.
- Todo resultado es real; nunca se simula.
- En la interfaz se dice «consejo».
- Las pruebas usan perfiles de prueba y el modelo más barato de la cuenta de Juan; el perfil real queda fuera de todo diagnóstico.
- Code trabaja desde Claude Code CLI, fuera del paquete de Claude, así que la app que abre escribe en %LOCALAPPDATA%\ChatCouncil. Desde la pestaña Code de Claude Desktop no se abre la app: sus datos quedarían dentro del contenedor de Claude (D34, D39, D45.3).
- Code no termina procesos de la app que no lanzó él. Si una instancia colgada bloquea algo, lo salta y lo reporta (D45.5).
- navegador\ no se lee, no se copia y no se lista, ni siquiera por nombres (D45.4).
- C:\cc-target no se lista de forma recursiva ni con comodines: se usan rutas exactas, para no tocar perfil-prueba\navegador\ (incidente de PART-056).
- %LOCALAPPDATA%\ChatCouncil tampoco se lista de forma recursiva ni con comodines: rutas exactas, para no tocar navegador\ (incidente de PART-057).
- Antes de un atajo de teclado con agent-desktop (ctrl+a, delete), un snapshot confirma que el foco está en el compositor del panel que quieres tocar (incidente de PART-056).

## Motor y app (ADR-0012)

- crates/chatcog y crates/chatcog-verified son el motor; todo lo demás es la app. En el motor no entra Slint ni otra interfaz, ni el nombre de la app, ni un texto en español para la persona.
- Si cualquier app sobre el motor lo necesitaría igual, va al motor; si solo una lo usa, va a esa app.
- Lo público del motor va en inglés, con una línea `///` que diga qué hace.
- La app lee, escribe y envía en una página solo a través de Gateway, y llama a confirmed_by_person solo desde «Sí, enviar».
- `cargo test -p chatcog` entero abre ventanas: en la máquina de Juan solo corre con `--lib --test tasks`; lo demás, en el CI.

## Evidencia

Mandan `superpowers:verification-before-completion` y `superpowers:systematic-debugging`. Con plannable, la salida real va a `PLAN_EVIDENCE.md` antes de `plannable complete`.

## Comprobaciones

La lista viva de gates vive en el CI (`.github/workflows/`); `scripts/gates.ps1` corre sus comandos y el CI lo usa. El trabajo `verus` verifica crates/verificado y crates/chatcog-verified antes de compilar, y main exige su check en verde (D97). En esos dos crates no hay assume, admit ni external_body. Un gate no pierde comprobaciones; cambiar cuándo corre es una decisión registrada. Todo gate nuevo se muestra primero en rojo en el CI, con la URL de la corrida en el informe, y después en verde.

## Git

- `git add` por ruta; commits que explican por qué; push cuando está verificado.
- En la máquina de Juan (D96): solo `cargo check` y `cargo test -p <crate>` acotados, incrementales y desde C:\cc-repo; una compilación a la vez; nunca `cargo build --release`. El binario final y el de medición salen del CI con `gh run download` (artefacto ChatCouncil-exe). Antes de medir: ninguna compilación corriendo y CPU bajo 10 %. clippy, `cargo test --workspace`, las pruebas de interfaz y Verus se confirman en el CI. Después de cada push vale «CI y verificación» de CLAUDE.md.
- Cambios grandes: rama y PR. El merge lo haces tú con gh, con el CI en verde (D50.2). handoff.md va dentro del PR; lo que pase después del merge (Release, versión instalada, sha del registro) va solo en el informe, sin commit a main (D60).
- Hooks: si GateGuard pide datos, los das y sigues. Si un hook de scripts/hooks/ te devuelve una falla del CI, la arreglas y vuelves a subir (D97). Si otro hook bloquea (git-guardrails u otro), paras y reportas.
- Relevo con el chat: al cerrar un lote escribes handoff.md, lo pones al final del informe y dejas el informe en el portapapeles (D19).

## Skills por etapa

| Cuándo | Skills |
|---|---|
| Siempre, al cerrar una tarea | `superpowers:verification-before-completion` |
| Cualquier error | `superpowers:systematic-debugging` antes de arreglar; `mattpocock-skills:diagnosing-bugs` |
| Línea base y mediciones | `ecc:benchmark`, `ecc:benchmark-optimization-loop` |
| Prototipos | `mattpocock-skills:prototype`, `agent-skills:source-driven-development` |
| Núcleo Rust | `ponytail:ponytail ultra` (cuestiona el cómo, nunca el qué), `andrej-karpathy-skills:karpathy-guidelines`, `ecc:rust-patterns`, `ecc:rust-testing`, `superpowers:test-driven-development`, `agent-skills:incremental-implementation` |
| Interfaz Slint y paneles | `agent-skills:source-driven-development` (Slint, wry y webview2-com: se lee su documentación de la versión fijada antes de usar una API), `impeccable:impeccable`, `ecc:make-interfaces-feel-better`, `ecc:accessibility` |
| Revisión de un lote | `ponytail:ponytail-review`, agente `ecc:rust-reviewer`, `agent-skills:code-review-and-quality` |
| Cierre de una etapa | `ponytail:ponytail-audit` y la comparación contra la línea base |
| CI y Release | `agent-skills:ci-cd-and-automation`, `agent-skills:git-workflow-and-versioning` |

Ponytail ultra: si una función parece sobrar, se le informa a Juan y queda.

## Contexto

strategic-compact avisa a los 250.000 tokens: compacta en un punto lógico. Cada lote cierra con un informe en un solo bloque.

## Cuándo escalar a Juan

Falta una credencial o una cuenta; la acción es irreversible; un hook o un gate bloquea; el repo contradice el plan. Las decisiones van en Serie E: preguntas numeradas, opciones por letra con lo que se gana y lo que se pierde, y una recomendación firme.

## Idioma y entorno

Español latino neutro, con «tú». Versiones y medición: ADR-0007 (última estable; medición según D16 en su enmienda: antes/después intercalado, un absoluto con CPU sobre 10 % es orientativo y toda comparación con la Unity va a E8). Toda compilación corre desde la unión C:\cc-repo, nunca desde la ruta con «á» (ADR-0002); la unión se borra solo con rmdir sin recursivo.

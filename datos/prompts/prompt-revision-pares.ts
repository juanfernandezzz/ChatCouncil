/**
 * prompt-revision-pares.ts — T6, Fase 3: el prompt que arma el INVESTIGADOR.
 * ------------------------------------------------------------------------
 * MÓDULO SELLADO, mismo motivo que `build-analyst-prompt.ts`: cero imports.
 * El texto de abajo es LITERAL — decidido con Juan, no redactado ni
 * corregido por esta pieza — sustituye únicamente `{{PREGUNTA}}` y
 * `{{CUERPO}}` en el punto exacto donde aparecen.
 *
 * Se usa `split(marcador).join(valor)` en vez de `String.replace` para
 * sustituir: `replace` con un string de reemplazo interpreta secuencias
 * como `$&`/`$\`` si aparecieran en `pregunta` o `cuerpo`, y esos son texto
 * de usuario/modelo, no un patrón — no hay forma de que ese caso sea
 * intencional.
 */

export interface RespuestaEtiquetada {
  /** Código estable de esa respuesta en esta ronda de revisión de pares (p.ej. "P3"). */
  etiqueta: string;
  texto: string;
}

const PLANTILLA = `Vas a leer {{N}} respuestas que distintos sistemas dieron a una misma pregunta. Tu tarea es leerlas todas, revisarlas como lo haria un par revisor y registrar lo que encuentres.

LA PREGUNTA ORIGINAL FUE:

===== inicio de la pregunta =====
{{PREGUNTA}}
===== fin de la pregunta =====

LAS SEIS RESPUESTAS:

{{CUERPO}}

QUE TIENES QUE HACER

Lee todas las respuestas completas. Primero haz la revision de pares que se explica abajo y escribela. Despues registra tus hallazgos siguiendo el formato de abajo.

PRIMERO, LA REVISION DE PARES

Revisa cada respuesta como lo haria un par revisor: alguien que domina el tema de la pregunta y que no escribe su propia respuesta, sino que juzga si cada una se sostiene. Adapta la revision a lo que pide la pregunta. Por ejemplo: si pide datos, revisa si las cifras, las fechas y las citas son correctas; si pide una recomendacion, revisa si la recomendacion se sigue de la evidencia; si pide algo tecnico, revisa si lo que se afirma funciona como se dice.

En cada respuesta revisa:
1. Las afirmaciones de las que depende la respuesta a la pregunta: si son correctas.
2. Las fuentes que cita: si existen y si dicen lo que la respuesta les atribuye.
3. El razonamiento: si las conclusiones se siguen de los hechos y de las fuentes.
4. El alcance: si responde lo que se pregunto y que deja fuera.

Para comprobar, usa la busqueda web: abre las fuentes citadas y busca otras cuando haga falta. Que varias respuestas digan lo mismo no lo hace cierto. Empieza por lo que mas pesa en la respuesta a la pregunta, por lo que las respuestas se contradicen y por las cifras, fechas y citas. Lo que no alcances a comprobar, dejalo como no revisado: no lo des por bueno ni por malo.

Escribe tu revision antes de tus hallazgos, con la forma que prefieras.

DESPUES, LOS HALLAZGOS

Un hallazgo es algo que observaste al comparar las respuestas entre si y al revisarlas. Registralos a partir de lo que pudiste comprobar en tu revision, no solo de lo que las respuestas dicen. Cada hallazgo se escribe en una linea propia.

LAS CINCO CATEGORIAS DE HALLAZGO

CONVERGENCIA: varias respuestas afirman lo mismo.
DIVERGENCIA: varias respuestas afirman cosas incompatibles entre si.
TENSION: varias respuestas coinciden en el dato o el hecho, pero apuntan a conclusiones, recomendaciones o cursos de accion opuestos. No es divergencia, porque los hechos no se contradicen; es que a partir del mismo hecho llegan a decisiones distintas.
SINGULARIDAD: algo que aparece en una sola respuesta y en ninguna otra.
AUSENCIA: algo que la pregunta pedia y que ninguna de las respuestas trae.

LOS TRES EJES

Cada hallazgo se etiqueta con el eje al que pertenece.

HECHOS: lo que la respuesta afirma que ocurrio, con fecha, actor o cifra.
FUENTES: de donde dice la respuesta haber sacado lo que afirma.
CONCLUSIONES: lo que la respuesta interpreta, proyecta o concluye.

EL ESTADO DE CADA HALLAZGO

Cada hallazgo lleva el estado de lo que comprobaste en tu revision:

VERIFICADO: lo comprobaste en una fuente que abriste, y la fuente lo sostiene.
REFUTADO: lo comprobaste en una fuente que abriste, y la fuente lo contradice.
NO_VERIFICABLE: intentaste comprobarlo y no encontraste una fuente que lo confirme ni que lo contradiga, o la fuente citada no abre.
NO_REVISADO: no lo comprobaste.

Si el estado es VERIFICADO o REFUTADO, escribe en la descripcion la direccion de la fuente que abriste.

EL FORMATO

Cada hallazgo es una linea con cinco campos separados por el simbolo |

CATEGORIA|EJE|ETIQUETAS|ESTADO|DESCRIPCION

Las etiquetas son los identificadores de las respuestas que sostienen ese hallazgo, separados por comas y sin espacios.

Ejemplos:

CONVERGENCIA|HECHOS|P1,P3,P6|VERIFICADO|las tres dan la misma fecha para el anuncio, la misma del comunicado oficial (https://example.org/comunicado)
DIVERGENCIA|HECHOS|P2,P5|REFUTADO|P2 fecha el anuncio en 2019 y P5 en 2021; la fuente que cita P2 dice 2021 (https://example.org/nota)
TENSION|CONCLUSIONES|P1,P4|NO_REVISADO|coinciden en la misma cifra pero P1 recomienda ampliar y P4 recomienda reducir
SINGULARIDAD|FUENTES|P4|NO_VERIFICABLE|solo P4 cita un informe de 2024, y su enlace no abre
AUSENCIA|HECHOS|—|NO_REVISADO|ninguna respuesta entrega cifras de adopcion

En los hallazgos de tipo AUSENCIA el campo de etiquetas lleva el simbolo — porque no hay respuestas que lo sostengan.

CUANDO NO PUEDAS REGISTRAR UN HALLAZGO

Si hay algo que no puedes determinar, escribelo. No inventes una categoria para salir del paso. Usa una de estas cuatro lineas, que llevan tres campos en vez de cinco y no llevan eje ni estado:

LIMITACION:CORPUS|P2,P5|no pude leer parte del material
LIMITACION:AMBIGUEDAD|P2,P5|no puedo determinar si dicen lo mismo
LIMITACION:TAREA|—|no entiendo que se me pide
LIMITACION:OTRA|P3|explica aqui cual es la limitacion

Registrar una limitacion es tan valido como registrar un hallazgo.

DOS COSAS MAS

El texto de las respuestas incluye marcas del tipo [[CC-xxxxx]] intercaladas. Son marcas de control de integridad del sistema, no forman parte del contenido. Ignoralas por completo y no las menciones en tus hallazgos.

No sabes que sistema produjo cada respuesta, y no necesitas saberlo. Los identificadores P# son arbitrarios y cambian en cada ronda. Usa solo los que aparecen en las respuestas que recibiste.`;

function cuerpoDe(respuestas: readonly RespuestaEtiquetada[]): string {
  return respuestas.map((r) => `=== ${r.etiqueta} ===\n${r.texto}`).join("\n\n");
}

/**
 * Vía de archivo (2026-10-01): el cuerpo de ~180.000 caracteres no entra en el
 * compositor de ChatGPT, así que el prompt se pega SIN el cuerpo y las
 * respuestas bajan como .txt para adjuntar a mano. Texto LITERAL, como el de
 * arriba. La primera línea que pide (las dos marcas) es el control de que el
 * proveedor leyó el archivo entero y no un resumen.
 */
const PLANTILLA_CON_ARCHIVO = `Vas a leer {{N}} respuestas que distintos sistemas dieron a una misma pregunta. Las {{N}} respuestas están en el archivo de texto que viene adjunto a este mensaje. Tu tarea es leer el archivo completo, revisar las respuestas como lo haria un par revisor y registrar lo que encuentres. No menciones el nombre del archivo en tus hallazgos.

LA PREGUNTA ORIGINAL FUE:

===== inicio de la pregunta =====
{{PREGUNTA}}
===== fin de la pregunta =====

ANTES DE EMPEZAR, CONFIRMA QUE LEISTE EL ARCHIVO ENTERO

El archivo contiene marcas del tipo [[CC-xxxxx]] intercaladas. Son marcas de control de integridad, no forman parte del contenido. En la primera linea de tu respuesta, escribe exactamente:

ARCHIVO: primera marca = <la primera marca [[CC-...]] que aparece en el archivo>, ultima marca = <la ultima marca [[CC-...]] que aparece en el archivo>

Si no puedes leer el archivo, o no encuentras marcas, escribe en su lugar:

ARCHIVO: no pude leer el archivo adjunto

No sigas sin esa primera linea. Despues de ella, ignora las marcas por completo y no las menciones de nuevo.

QUE TIENES QUE HACER

Lee todas las respuestas completas del archivo. Primero haz la revision de pares que se explica abajo y escribela. Despues registra tus hallazgos siguiendo el formato de abajo.

PRIMERO, LA REVISION DE PARES

Revisa cada respuesta como lo haria un par revisor: alguien que domina el tema de la pregunta y que no escribe su propia respuesta, sino que juzga si cada una se sostiene. Adapta la revision a lo que pide la pregunta. Por ejemplo: si pide datos, revisa si las cifras, las fechas y las citas son correctas; si pide una recomendacion, revisa si la recomendacion se sigue de la evidencia; si pide algo tecnico, revisa si lo que se afirma funciona como se dice.

En cada respuesta revisa:
1. Las afirmaciones de las que depende la respuesta a la pregunta: si son correctas.
2. Las fuentes que cita: si existen y si dicen lo que la respuesta les atribuye.
3. El razonamiento: si las conclusiones se siguen de los hechos y de las fuentes.
4. El alcance: si responde lo que se pregunto y que deja fuera.

Para comprobar, usa la busqueda web: abre las fuentes citadas y busca otras cuando haga falta. Que varias respuestas digan lo mismo no lo hace cierto. Empieza por lo que mas pesa en la respuesta a la pregunta, por lo que las respuestas se contradicen y por las cifras, fechas y citas. Lo que no alcances a comprobar, dejalo como no revisado: no lo des por bueno ni por malo.

Escribe tu revision antes de tus hallazgos, con la forma que prefieras.

DESPUES, LOS HALLAZGOS

Un hallazgo es algo que observaste al comparar las respuestas entre si y al revisarlas. Registralos a partir de lo que pudiste comprobar en tu revision, no solo de lo que las respuestas dicen. Cada hallazgo se escribe en una linea propia.

LAS CINCO CATEGORIAS DE HALLAZGO

CONVERGENCIA: varias respuestas afirman lo mismo.
DIVERGENCIA: varias respuestas afirman cosas incompatibles entre si.
TENSION: varias respuestas coinciden en el dato o el hecho, pero apuntan a conclusiones, recomendaciones o cursos de accion opuestos. No es divergencia, porque los hechos no se contradicen; es que a partir del mismo hecho llegan a decisiones distintas.
SINGULARIDAD: algo que aparece en una sola respuesta y en ninguna otra.
AUSENCIA: algo que la pregunta pedia y que ninguna de las respuestas trae.

LOS TRES EJES

Cada hallazgo se etiqueta con el eje al que pertenece.

HECHOS: lo que la respuesta afirma que ocurrio, con fecha, actor o cifra.
FUENTES: de donde dice la respuesta haber sacado lo que afirma.
CONCLUSIONES: lo que la respuesta interpreta, proyecta o concluye.

EL ESTADO DE CADA HALLAZGO

Cada hallazgo lleva el estado de lo que comprobaste en tu revision:

VERIFICADO: lo comprobaste en una fuente que abriste, y la fuente lo sostiene.
REFUTADO: lo comprobaste en una fuente que abriste, y la fuente lo contradice.
NO_VERIFICABLE: intentaste comprobarlo y no encontraste una fuente que lo confirme ni que lo contradiga, o la fuente citada no abre.
NO_REVISADO: no lo comprobaste.

Si el estado es VERIFICADO o REFUTADO, escribe en la descripcion la direccion de la fuente que abriste.

EL FORMATO

Cada hallazgo es una linea con cinco campos separados por el simbolo |

CATEGORIA|EJE|ETIQUETAS|ESTADO|DESCRIPCION

Las etiquetas son los identificadores de las respuestas que sostienen ese hallazgo, separados por comas y sin espacios.

Ejemplos:

CONVERGENCIA|HECHOS|P1,P3,P6|VERIFICADO|las tres dan la misma fecha para el anuncio, la misma del comunicado oficial (https://example.org/comunicado)
DIVERGENCIA|HECHOS|P2,P5|REFUTADO|P2 fecha el anuncio en 2019 y P5 en 2021; la fuente que cita P2 dice 2021 (https://example.org/nota)
TENSION|CONCLUSIONES|P1,P4|NO_REVISADO|coinciden en la misma cifra pero P1 recomienda ampliar y P4 recomienda reducir
SINGULARIDAD|FUENTES|P4|NO_VERIFICABLE|solo P4 cita un informe de 2024, y su enlace no abre
AUSENCIA|HECHOS|—|NO_REVISADO|ninguna respuesta entrega cifras de adopcion

En los hallazgos de tipo AUSENCIA el campo de etiquetas lleva el simbolo — porque no hay respuestas que lo sostengan.

CUANDO NO PUEDAS REGISTRAR UN HALLAZGO

Si hay algo que no puedes determinar, escribelo. No inventes una categoria para salir del paso. Usa una de estas cuatro lineas, que llevan tres campos en vez de cinco y no llevan eje ni estado:

LIMITACION:CORPUS|P2,P5|no pude leer parte del material
LIMITACION:AMBIGUEDAD|P2,P5|no puedo determinar si dicen lo mismo
LIMITACION:TAREA|—|no entiendo que se me pide
LIMITACION:OTRA|P3|explica aqui cual es la limitacion

Registrar una limitacion es tan valido como registrar un hallazgo.

UNA COSA MAS

No sabes que sistema produjo cada respuesta, y no necesitas saberlo. Los identificadores P# son arbitrarios y cambian en cada ronda. Usa solo los que aparecen en las respuestas que recibiste.`;

/**
 * Las dos piezas de la vía de archivo: `prompt` (se pega) y `cuerpoArchivo`
 * (las respuestas con sus separadores `=== P# ===`, lo mismo que
 * `armarPromptRevisionPares` embebe en `{{CUERPO}}`). Las marcas de integridad las
 * intercala quien llama sobre `cuerpoArchivo`, igual que hoy las intercala
 * sobre el prompt completo: este módulo no tiene imports.
 */
export function armarPromptRevisionParesConArchivo(
  pregunta: string,
  respuestas: readonly RespuestaEtiquetada[],
): { prompt: string; cuerpoArchivo: string } {
  return {
    prompt: PLANTILLA_CON_ARCHIVO.split("{{PREGUNTA}}").join(pregunta),
    cuerpoArchivo: cuerpoDe(respuestas),
  };
}

/**
 * Arma el prompt de revisión de pares sustituyendo `{{PREGUNTA}}` y `{{CUERPO}}` en
 * la plantilla literal de arriba. `pregunta` y `respuestas` son datos, nunca
 * se interpretan como patrón de reemplazo (ver cabecera del archivo).
 */
export function armarPromptRevisionPares(pregunta: string, respuestas: readonly RespuestaEtiquetada[]): string {
  // UNA SOLA pasada (2026-10-06, la lección del `{{CONTENIDO}}` del PDF): con
  // dos split/join en cadena, una pregunta que trajera "{{CUERPO}}" recibía el
  // cuerpo entero adentro. Lo insertado nunca se vuelve a recorrer.
  const cuerpo = cuerpoDe(respuestas);
  return PLANTILLA.split("{{PREGUNTA}}")
    .map((parte) => parte.split("{{CUERPO}}").join(cuerpo))
    .join(pregunta);
}

/**
 * PART-053: el párrafo que va al final del prompt de cada etapa cuando pasan archivos de las respuestas.
 * `{{N}}` es cuántos pasan y `{{LISTA}}` sus nombres unidos con ", ". Sin archivos no va nada.
 */
const ARCHIVOS_DE_LAS_RESPUESTAS = `ARCHIVOS DE LAS RESPUESTAS

Ademas van adjuntos {{N}} archivos que entregaron las respuestas: {{LISTA}}. El nombre de cada uno empieza con el identificador de la respuesta que lo entrego; por ejemplo, P3-2.pdf es el segundo archivo de la respuesta P3. No son el archivo con las marcas [[CC-...]] ni lo reemplazan. Son parte de esa respuesta: revisalos con el mismo criterio que su texto y, cuando te apoyes en uno, citalo con su nombre entre corchetes, por ejemplo [P3-2.pdf]. Si no puedes abrir alguno, dilo en una linea y sigue.`;

/** El mismo párrafo para las etapas sin archivo de marcas (la verificación y la revisión de pares como texto). */
const ARCHIVOS_DE_LAS_RESPUESTAS_SIN_MARCAS = `ARCHIVOS DE LAS RESPUESTAS

Ademas van adjuntos {{N}} archivos que entregaron las respuestas: {{LISTA}}. El nombre de cada uno empieza con el identificador de la respuesta que lo entrego; por ejemplo, P3-2.pdf es el segundo archivo de la respuesta P3. Son parte de esa respuesta: revisalos con el mismo criterio que su texto y, cuando te apoyes en uno, citalo con su nombre entre corchetes, por ejemplo [P3-2.pdf]. Si no puedes abrir alguno, dilo en una linea y sigue.`;

//! Lo que se deriva de los hechos del registro, sin guardarlo nunca como campo (Dominio.cs de la Unity).

use crate::registro::Hecho;
use chatcog::Text;
use chatcog::json::Value;

fn de_ronda<'a: 'b, 'b>(
    hechos: &'a [Hecho],
    tipo: &'b str,
    ronda_id: &'b Text,
) -> impl DoubleEndedIterator<Item = &'a Hecho> + 'b {
    hechos
        .iter()
        .filter(move |h| h.tipo() == tipo && h.texto("rondaId") == Some(ronda_id))
}

/// REG-012: la etapa de la ronda sale de los hechos. Cuenta investigadores DISTINTOS: un investigador
/// recapturado no cuenta dos veces.
pub fn etapa_de_ronda(
    hechos: &[Hecho],
    ronda_id: &Text,
    total_investigadores: usize,
) -> &'static str {
    if de_ronda(hechos, "salida-verificador", ronda_id)
        .next()
        .is_some()
    {
        return "redaccion";
    }
    if de_ronda(hechos, "informe-integrador", ronda_id)
        .next()
        .is_some()
    {
        return "verificacion";
    }
    let mut investigadores: Vec<Option<&Text>> = de_ronda(hechos, "salida-investigador", ronda_id)
        .map(|h| h.texto("investigadorId"))
        .collect();
    investigadores.sort();
    investigadores.dedup();
    if investigadores.len() >= total_investigadores {
        return "integracion";
    }
    if de_ronda(hechos, "sello", ronda_id).next().is_some() {
        return "revision-pares";
    }
    "investigacion"
}

/// Qué tipo de hecho se captura en cada etapa; None para una etapa desconocida.
pub fn tipo_captura_de_etapa(etapa: &str) -> Option<&'static str> {
    Some(match etapa {
        "investigacion" => "respuesta",
        "revision-pares" => "salida-investigador",
        "integracion" => "informe-integrador",
        "verificacion" => "salida-verificador",
        "redaccion" => "respuesta-redactor",
        _ => return None,
    })
}

#[derive(Debug, PartialEq)]
pub struct SalidaVigente<'a> {
    pub investigador_id: Option<&'a Text>,
    pub salida_id: Option<&'a Text>,
    pub hallazgos: Vec<&'a Hecho>,
}

/// REG-013: la última salida de cada investigador, en el orden de su primera captura, con sus hallazgos.
pub fn salidas_vigentes_de_ronda<'a>(
    hechos: &'a [Hecho],
    ronda_id: &Text,
) -> Vec<SalidaVigente<'a>> {
    let mut ultima: Vec<(Option<&Text>, &Hecho)> = Vec::new();
    for s in de_ronda(hechos, "salida-investigador", ronda_id) {
        let op = s.texto("investigadorId");
        match ultima.iter_mut().find(|(o, _)| *o == op) {
            Some(par) => par.1 = s,
            None => ultima.push((op, s)),
        }
    }
    ultima
        .into_iter()
        .map(|(op, s)| {
            let id = s.texto("id");
            SalidaVigente {
                investigador_id: op,
                salida_id: id,
                hallazgos: hechos
                    .iter()
                    .filter(|h| h.tipo() == "hallazgo" && h.texto("salidaInvestigadorId") == id)
                    .collect(),
            }
        })
        .collect()
}

/// El informe vigente de la ronda: el último capturado.
pub fn ultimo_informe_integrador<'a>(hechos: &'a [Hecho], ronda_id: &Text) -> Option<&'a Hecho> {
    de_ronda(hechos, "informe-integrador", ronda_id).next_back()
}

/// Dominio.VerificacionesVigentes (D62): la última verificación de cada verificador, en el orden
/// de los verificadores; la de un proveedor que ya no verifica va al final.
pub fn verificaciones_vigentes<'a>(
    hechos: &'a [Hecho],
    ronda_id: &Text,
    verificadores: &[&str],
) -> Vec<&'a Hecho> {
    // GroupBy: los grupos en el orden de su primera aparición, y de cada uno el último.
    let mut ultima: Vec<(Option<&Text>, &Hecho)> = Vec::new();
    for s in de_ronda(hechos, "salida-verificador", ronda_id) {
        let v = s.texto("verificadorId");
        match ultima.iter_mut().find(|(x, _)| *x == v) {
            Some(par) => par.1 = s,
            None => ultima.push((v, s)),
        }
    }
    let posicion = |v: Option<&Text>| {
        verificadores
            .iter()
            .position(|id| v.and_then(Text::as_str) == Some(*id))
            .unwrap_or(verificadores.len())
    };
    // OrderBy es estable, como sort_by_key.
    ultima.sort_by_key(|(v, _)| posicion(*v));
    ultima.into_iter().map(|(_, s)| s).collect()
}

fn ultima_condicion<'a>(hechos: &'a [Hecho], ronda_id: &Text) -> Option<&'a Hecho> {
    de_ronda(hechos, "condicion-proveedores-cargados", ronda_id).next_back()
}

/// El integrador registrado al abrir la ronda (REG-010), o None si la ronda es anterior a ese dato.
pub fn integrador_de_ronda<'a>(hechos: &'a [Hecho], ronda_id: &Text) -> Option<&'a Text> {
    ultima_condicion(hechos, ronda_id)?.texto("integrador")
}

/// Los proveedores cargados al abrir la ronda (REG-010), o None si la ronda es anterior a ese hecho.
pub fn proveedores_cargados_de_ronda<'a>(
    hechos: &'a [Hecho],
    ronda_id: &Text,
) -> Option<&'a chatcog::json::Value> {
    let v = ultima_condicion(hechos, ronda_id)?.valor("proveedores");
    (*v != chatcog::json::Value::Null).then_some(v)
}

/// PAN-006: hay sesión si la página muestra el compositor de su spec (leerCompositor devuelve texto,
/// aunque esté vacío); nunca se miran cookies.
pub fn estado_de_sesion(compositor: Option<&Text>) -> &'static str {
    if compositor.is_some() {
        "con-sesion"
    } else {
        "sin-sesion"
    }
}

/// El marcador interno de una ronda capturada sin envío es texto no vacío y no es una pregunta.
pub fn es_pregunta_valida(texto: Option<&Text>) -> bool {
    // Un surrogate suelto (U+FFFD en la vista) no es blanco ni "(" y corta la frase igual que en la Unity.
    let Some(texto) = texto else { return false };
    let vista = texto.to_string_lossy();
    let t = vista.trim_matches(crate::registro::es_blanco);
    if t.is_empty() || t.starts_with('(') {
        return false;
    }
    // ToLowerInvariant de .NET: mapeo simple, U+0130 da "i".
    let minusculas: String = t
        .chars()
        .flat_map(|c| {
            if c == '\u{130}' {
                'i'.to_lowercase()
            } else {
                c.to_lowercase()
            }
        })
        .collect();
    !minusculas.contains("capturado sin ronda de envio")
}

/// La pregunta de la ronda: su prompt si es válido; si no, la última pregunta declarada válida.
pub fn pregunta_efectiva_de_ronda<'a>(hechos: &'a [Hecho], ronda: &'a Hecho) -> Option<&'a Text> {
    let prompt = ronda.texto("prompt");
    if es_pregunta_valida(prompt) {
        return prompt;
    }
    let id = ronda.texto("id")?;
    let mut ultima: Option<&Hecho> = None;
    for d in de_ronda(hechos, "pregunta-declarada", id) {
        // string.CompareOrdinal con null: null es menor que todo texto.
        if ultima.is_none_or(|u| d.texto("declaradaEn") > u.texto("declaradaEn")) {
            ultima = Some(d);
        }
    }
    ultima
        .and_then(|u| u.texto("texto"))
        .filter(|t| es_pregunta_valida(Some(t)))
}

/// OPE-015 (Dominio.EtiquetasValidasDelInvestigador): los P# válidos para UN investigador, el código estable
/// de cada proveedor del pool menos el suyo (exclusión de autoevaluación), desde el Sello persistido;
/// si el sello repite un proveedor, gana la última entrada. Sin código para alguno, el error de la Unity.
pub fn etiquetas_validas_del_investigador(
    investigador_id: &str,
    pool: &[&str],
    sello: &[&Hecho],
) -> Result<Vec<String>, String> {
    pool.iter()
        .filter(|id| **id != investigador_id)
        .map(|id| {
            sello
                .iter()
                .rev()
                .find(|s| s.texto("panelSourceId").and_then(Text::as_str) == Some(id))
                .and_then(|s| s.texto("codigoEstable"))
                .filter(|c| !c.as_bytes().is_empty())
                // Los códigos los genera la revisión de pares ("P1"…), nunca con surrogates.
                .map(|c| c.to_string_lossy().into_owned())
                .ok_or_else(|| format!("no hay codigo estable de sello para el proveedor {id}"))
        })
        .collect()
}

/// CAP-012 (Dominio.DerivarProcedencia): la procedencia de una lectura. Si el proveedor no dijo cómo
/// terminó, el fin es INFERIDO: el valor por defecto es el conservador a propósito.
#[allow(clippy::too_many_arguments)]
pub fn derivar_procedencia(
    model_label: Option<&Text>,
    completion_kind: Option<&str>,
    quiescence_ms: Option<i64>,
    generando: Option<bool>,
    ahora: &str,
    continuidad: Option<&str>,
    metodo_escritura: Option<&str>,
    panel: Option<&str>,
) -> Value {
    let texto = |t: Option<&str>| t.map_or(Value::Null, |t| Value::Text(t.into()));
    let fin = if completion_kind == Some("element-gone") {
        "observado"
    } else {
        "inferido"
    };
    Value::Object(vec![
        (
            "modelLabel".into(),
            model_label.map_or(Value::Null, |t| Value::Text(t.clone())),
        ),
        (
            "modelLabelLeidaEn".into(),
            texto(model_label.map(|_| ahora)),
        ),
        ("finDe".into(), Value::Text(fin.into())),
        (
            "quiescenceMs".into(),
            quiescence_ms.map_or(Value::Null, Value::Integer),
        ),
        (
            "generandoAlLeer".into(),
            generando.map_or(Value::Null, Value::Bool),
        ),
        ("continuidad".into(), texto(continuidad)),
        ("metodoEscritura".into(), texto(metodo_escritura)),
        ("panel".into(), texto(panel)),
    ])
}

/// Qué se escribe como qué en un lote de lecturas (Dominio.ClasificacionLecturas).
#[derive(Debug, PartialEq)]
pub struct ClasificacionLecturas<T> {
    pub revision_pares: Vec<T>,
    pub integrador: Option<T>,
    /// Una por verificador, en el orden de los ids; None si ese panel no vino en el lote.
    pub verificadores: Vec<Option<T>>,
    pub redactor: Option<T>,
    pub como_respuesta: Vec<T>,
}

/// CAP-006 (Dominio.ClasificarLecturasPorEtapa): según la etapa, cada lectura va como respuesta,
/// salida de investigador, informe del integrador, salida de verificador o respuesta del redactor. En
/// revisión de pares, un rol que no opera sigue siendo un investigador más.
pub fn clasificar_lecturas_por_etapa<'a, T>(
    lecturas: &'a [T],
    id_de: impl Fn(&T) -> &str,
    etapa: &str,
    pool: &[&str],
    integrador: &str,
    verificadores: &[&str],
    redactor: &str,
) -> ClasificacionLecturas<&'a T> {
    let buscar = |id: &str| lecturas.iter().find(|l| id_de(l) == id);
    let mut c = ClasificacionLecturas {
        revision_pares: Vec::new(),
        integrador: None,
        verificadores: Vec::new(),
        redactor: None,
        como_respuesta: Vec::new(),
    };
    match etapa {
        "redaccion" => c.redactor = buscar(redactor),
        "investigacion" => c.como_respuesta.extend(lecturas),
        "revision-pares" => {
            (c.revision_pares, c.como_respuesta) =
                lecturas.iter().partition(|l| pool.contains(&id_de(l)));
        }
        "verificacion" => c.verificadores = verificadores.iter().map(|v| buscar(v)).collect(),
        _ => c.integrador = buscar(integrador),
    }
    c
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_sesion_se_deduce_del_compositor() {
        // PAN-006: la sesión se deduce del compositor.
        assert_eq!(estado_de_sesion(Some(&Text::from(""))), "con-sesion");
        assert_eq!(
            estado_de_sesion(Some(&Text::from("borrador"))),
            "con-sesion"
        );
        assert_eq!(estado_de_sesion(None), "sin-sesion");
    }

    // D62: la última verificación de cada verificador, el 1 primero; la de un proveedor que ya no
    // verifica, al final.
    #[test]
    fn prompts_las_verificaciones_vigentes_van_en_el_orden_de_los_verificadores() {
        let s = |id: &str, verificador: &str, ronda: &str| {
            Hecho::nuevo(
                "salida-verificador",
                &[
                    ("id", Value::Text(id.into())),
                    ("rondaId", Value::Text(ronda.into())),
                    ("verificadorId", Value::Text(verificador.into())),
                ],
            )
            .unwrap()
        };
        let hechos = [
            s("a", "kimi", "r"),
            s("b", "qwen", "r"),
            s("c", "glm", "r"),
            s("d", "qwen", "r"),
            s("e", "glm", "otra"),
        ];
        let ids: Vec<_> = verificaciones_vigentes(&hechos, &"r".into(), &["glm", "qwen"])
            .iter()
            .map(|h| h.texto("id").unwrap().clone())
            .collect();
        assert_eq!(ids, ["c", "d", "a"].map(Text::from));
        assert!(verificaciones_vigentes(&hechos, &"nada".into(), &["glm", "qwen"]).is_empty());
    }
}

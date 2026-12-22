//! Datos incrustados en el binario (openspec/specs/datos: DAT-001 y DAT-002). Cómo es la página de cada proveedor lo
//! sabe el motor (chatcog::specs); aquí está lo que la ronda necesita saber de él.

use std::sync::LazyLock;

use chatcog::Text;
use chatcog::json::Value;

const PROVEEDORES_JSON: &str = include_str!("../../../datos/proveedores.json");

/// Las specs del motor con lo que la ronda sabe de cada proveedor (datos/proveedores.json).
pub static SPECS_JSON: LazyLock<String> = LazyLock::new(|| {
    let de_la_ronda = match chatcog::json::parse(PROVEEDORES_JSON) {
        Some(Value::Object(o)) => miembros(&o, "proveedores"),
        _ => Vec::new(),
    };
    let specs = chatcog::specs::all(chatcog::specs::SPECS)
        .into_iter()
        .map(|(id, spec)| match spec {
            Value::Object(mut o) => {
                o.extend(
                    id.as_str()
                        .map_or(Vec::new(), |id| miembros(&de_la_ronda, id)),
                );
                (id, Value::Object(o))
            }
            otra => (id, otra),
        })
        .collect();
    let mut b = Vec::new();
    chatcog::json::write(
        &Value::Object(vec![("specs".into(), Value::Object(specs))]),
        &mut b,
    );
    String::from_utf8(b).unwrap_or_default()
});
/// packages/analysis/src/prompt-*.ts, tal cual: de ahí salen los literales de los prompts.
pub const PROMPT_REVISION_PARES: &str =
    include_str!("../../../datos/prompts/prompt-revision-pares.ts");
pub const PROMPT_INTEGRADOR: &str = include_str!("../../../datos/prompts/prompt-integrador.ts");
pub const PROMPT_VERIFICADOR: &str = include_str!("../../../datos/prompts/prompt-verificador.ts");
pub const PROMPT_REDACTOR: &str = include_str!("../../../datos/prompts/prompt-redactor.ts");

/// El literal `const NOMBRE = `…`;` de un archivo de prompt, sin tocar un carácter.
/// Devuelve None si no está o si el literal trae `\` o `${`, porque entonces su valor en JS no sería el texto crudo.
pub fn plantilla(fuente: &'static str, nombre: &str) -> Option<&'static str> {
    let marca = format!("\nconst {nombre} = `");
    let inicio = fuente.find(&marca)? + marca.len();
    let largo = fuente[inicio..].find('`')?;
    let texto = &fuente[inicio..inicio + largo];
    (!texto.contains('\\') && !texto.contains("${")).then_some(texto)
}

/// Los miembros del objeto que está en {clave}; ninguno si falta o no es un objeto.
fn miembros(o: &[(Text, Value)], clave: &str) -> Vec<(Text, Value)> {
    match o.iter().find(|(k, _)| k.as_str() == Some(clave)) {
        Some((_, Value::Object(m))) => m.clone(),
        _ => Vec::new(),
    }
}

/// Por qué la página de un proveedor no recibe archivos, como lo dice el aviso (PART-056, AC4). El motor da un código.
pub fn motivo_adjuntos_de(specs: &str, id: &str) -> Option<String> {
    let motivo = chatcog::specs::attachments_reason(specs, id)?;
    Some(match motivo.as_str() {
        "weekly-upload-limit" => "su plan solo deja subir unos pocos archivos por semana".into(),
        _ => motivo,
    })
}

fn spec(specs: &str, id: &str) -> Option<Value> {
    chatcog::specs::all(specs)
        .into_iter()
        .find(|(k, _)| k.as_str() == Some(id))
        .map(|(_, v)| v)
}

/// Los proveedores salen de las specs, en el orden del pool (Roles.Conocidos); los que no son de
/// los diez van al final, en el orden del archivo.
pub fn ids_de_specs(specs: &str) -> Vec<String> {
    use crate::revision_pares::CONOCIDOS;
    let ids: Vec<String> = chatcog::specs::all(specs)
        .iter()
        .filter_map(|(k, _)| k.as_str().map(str::to_string))
        .collect();
    let mut v: Vec<String> = CONOCIDOS
        .iter()
        .filter(|c| ids.iter().any(|i| i == *c))
        .map(|c| c.to_string())
        .collect();
    v.extend(ids.into_iter().filter(|i| !CONOCIDOS.contains(&i.as_str())));
    v
}

/// PART-030: una spec con `"enLaRonda": false` es solo un panel (Muse): no entra en la selección, los roles
/// ni el pool de la ronda.
fn en_la_ronda(specs: &str, id: &str) -> bool {
    !matches!(spec(specs, id), Some(Value::Object(o))
        if o.iter().any(|(k, v)| k.as_str() == Some("enLaRonda") && *v == Value::Bool(false)))
}

/// Los proveedores que pueden estar en una ronda: los de las specs menos los que son solo panel.
pub fn ids_de_la_ronda(specs: &str) -> Vec<String> {
    let mut v = ids_de_specs(specs);
    v.retain(|id| en_la_ronda(specs, id));
    v
}

/// PART-044 (C1): los de la ronda en el orden en que están escritos en las specs (los desplegables de Ajustes).
pub fn ids_en_orden_del_archivo(specs: &str) -> Vec<String> {
    chatcog::specs::all(specs)
        .iter()
        .filter_map(|(k, _)| k.as_str().map(str::to_string))
        .filter(|id| en_la_ronda(specs, id))
        .collect()
}

/// PART-055 (AC5): los de la ronda cuya «clase» en las specs es `clase` («investigador» u «operador»), en el orden
/// del pool. Uno sin clase no está en ninguna de las dos: puede ir en cualquier lugar.
pub fn ids_de_clase(specs: &str, clase: &str) -> Vec<String> {
    let mut v = ids_de_la_ronda(specs);
    v.retain(|id| {
        matches!(spec(specs, id), Some(Value::Object(o)) if o.iter().any(|(k, v)| k.as_str() == Some("clase")
            && matches!(v, Value::Text(t) if t.as_str() == Some(clase))))
    });
    v
}

/// Los que son solo panel, en el orden de las specs.
pub fn ids_solo_panel(specs: &str) -> Vec<String> {
    let mut v = ids_de_specs(specs);
    v.retain(|id| !en_la_ronda(specs, id));
    v
}

/// PART-055 (AC6): los «terminos» de su spec, los que lo delatan en un texto.
pub fn terminos_de(specs: &str, id: &str) -> Vec<String> {
    lista_de(specs, id, "terminos")
}

/// PART-057 (AC6): los «dominios» de su spec, los hosts donde publica su agente.
pub fn dominios_de(specs: &str, id: &str) -> Vec<String> {
    lista_de(specs, id, "dominios")
}

fn lista_de(specs: &str, id: &str, clave: &str) -> Vec<String> {
    match spec(specs, id) {
        Some(Value::Object(o)) => o
            .into_iter()
            .find(|(k, _)| k.as_str() == Some(clave))
            .and_then(|(_, v)| match v {
                Value::List(l) => Some(
                    l.iter()
                        .filter_map(|v| match v {
                            Value::Text(t) => t.as_str().map(str::to_string),
                            _ => None,
                        })
                        .collect(),
                ),
                _ => None,
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_proveedores_salen_de_las_specs_en_el_orden_del_pool() {
        // Muse es el proveedor 11; desde PART-044 entra en la ronda como los demás.
        let mut todos = crate::revision_pares::CONOCIDOS.map(String::from).to_vec();
        todos.extend(["muse".into(), "minimax".into()]);
        assert_eq!(ids_de_specs(&SPECS_JSON), todos);
        assert_eq!(ids_de_la_ronda(&SPECS_JSON), todos);
        assert!(ids_solo_panel(&SPECS_JSON).is_empty());
        let panel = r#"{"specs":{"x":{"enLaRonda":false},"glm":{}}}"#;
        assert_eq!(ids_de_la_ronda(panel), ["glm"]);
        assert_eq!(ids_solo_panel(panel), ["x"]);
        let otra = r#"{"specs":{"nuevo":{},"glm":{},"chatgpt":{}}}"#;
        assert_eq!(ids_de_specs(otra), ["chatgpt", "glm", "nuevo"]);
        assert!(ids_de_specs("no").is_empty());
        assert_eq!(
            ids_en_orden_del_archivo(&SPECS_JSON),
            [
                "chatgpt",
                "glm",
                "claude",
                "gemini",
                "grok",
                "mistral",
                "qwen",
                "kimi",
                "deepseek",
                "perplexity",
                "muse",
                "minimax"
            ]
        );
        let panel = r#"{"specs":{"x":{"enLaRonda":false},"nuevo":{},"glm":{}}}"#;
        assert_eq!(ids_en_orden_del_archivo(panel), ["nuevo", "glm"]);
    }

    use serde::de::IgnoredAny;
    use sha2::{Digest, Sha256};
    use std::fs;

    const VECTORES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/vectores");

    fn sha256(texto: &str) -> String {
        Sha256::digest(texto.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn vector(nombre: &str) -> String {
        fs::read_to_string(format!("{VECTORES}/{nombre}.json")).unwrap()
    }

    #[test]
    fn specs_json_coincide_con_dat_001() {
        assert_eq!(
            sha256(chatcog::specs::SPECS),
            "d1cd8384eed35a672ee7e1c39ccb377b3d63abe936410319d9ca840948f05c0e"
        );
    }

    // PART-033 (B1): las dos líneas que piden el texto en el chat no traen palabras que lean los analizadores.
    #[test]
    fn las_lineas_de_texto_en_el_chat_no_traen_palabras_de_los_analizadores() {
        let integrador = "Escribe el informe completo aqui, en este chat, como texto. No lo entregues como archivo (PDF, Word u otro), ni como enlace de descarga, ni lo guardes en un archivo: solo se recoge el texto de tu mensaje.";
        let redactor = "Escribe la respuesta completa aqui, en este chat, como texto. No la entregues como archivo (PDF, Word u otro), ni como enlace de descarga, ni la guardes en un archivo: solo se recoge el texto de tu mensaje.";
        assert!(PROMPT_INTEGRADOR.contains(integrador));
        assert!(PROMPT_REDACTOR.contains(redactor));
        for linea in [integrador, redactor] {
            for palabra in [
                "CONFIRMA",
                "CONTRADICE",
                "NO_ENCONTRADA",
                "CONVERGENCIA",
                "DIVERGENCIA",
                "TENSION",
                "SINGULARIDAD",
                "AUSENCIA",
                "LIMITACION",
                "ARCHIVO:",
                "TITULO:",
                "[H",
            ] {
                assert!(!linea.contains(palabra), "{palabra} en: {linea}");
            }
        }
    }

    #[test]
    fn prompts_coinciden_con_dat_002() {
        for (fuente, esperado) in [
            (
                PROMPT_REVISION_PARES,
                "5a91616d9e6359a0a5855a7b792a780ab38a1fb5d154f304661aace7d940e1e6",
            ),
            (
                PROMPT_INTEGRADOR,
                "00e2d32c00ad8973627e056b068407f5a16dcf5021b55e506f54eced16fc50f9",
            ),
            (
                PROMPT_VERIFICADOR,
                "ede23af3af00f0caeb64853e5714d1341202d615e349b1c91dfc4351728e7930",
            ),
            (
                PROMPT_REDACTOR,
                "75e2480de5441c09e47267ceb98236fcb64438c1fd90c1062d74fbe610323d4f",
            ),
        ] {
            assert_eq!(sha256(fuente), esperado);
        }
    }

    /// PART-038, E1: las dos plantillas piden la revisión de pares y el formato de cinco campos con estado.
    #[test]
    fn plantillas_de_revision_pares_piden_revision_y_estado() {
        for nombre in ["PLANTILLA", "PLANTILLA_CON_ARCHIVO"] {
            let t = plantilla(PROMPT_REVISION_PARES, nombre).expect(nombre);
            for debe in [
                "revisarlas como lo haria un par revisor",
                "revisar las respuestas como lo haria un par revisor",
                "CATEGORIA|EJE|ETIQUETAS|ESTADO|DESCRIPCION",
                "PRIMERO, LA REVISION DE PARES",
                "EL ESTADO DE CADA HALLAZGO",
                "NO_VERIFICABLE: intentaste comprobarlo",
            ] {
                // Cada plantilla trae su propia frase de la tarea; el resto es común.
                let propia = debe.contains("revisarlas") || debe.contains("revisar las");
                if !propia {
                    assert!(t.contains(debe), "{nombre}: {debe}");
                }
            }
            assert!(!t.contains("al compararlas entre si."), "{nombre}");
            assert!(
                !t.contains("CATEGORIA|EJE|ETIQUETAS|DESCRIPCION"),
                "{nombre}"
            );
        }
        assert!(
            plantilla(PROMPT_REVISION_PARES, "PLANTILLA")
                .unwrap()
                .contains("revisarlas como lo haria un par revisor")
        );
        assert!(
            plantilla(PROMPT_REVISION_PARES, "PLANTILLA_CON_ARCHIVO")
                .unwrap()
                .contains("revisar las respuestas como lo haria un par revisor")
        );
    }

    /// PART-038, E4: las dos líneas nuevas del integrador no traen palabras que leen los analizadores.
    #[test]
    fn el_integrador_describe_siete_campos_y_el_estado_sin_palabras_de_analizador() {
        let t = plantilla(PROMPT_INTEGRADOR, "PLANTILLA").unwrap();
        let siete = t
            .lines()
            .find(|l| l.starts_with("Cada linea tiene siete campos"))
            .unwrap();
        let estado = t
            .lines()
            .find(|l| l.starts_with("El estado dice lo que"))
            .unwrap();
        for l in [siete, estado] {
            for p in [
                "CONFIRMA",
                "CONTRADICE",
                "NO_ENCONTRADA",
                "ARCHIVO:",
                "TITULO:",
                "[H",
            ] {
                assert!(!l.contains(p), "{p}: {l}");
            }
        }
        assert!(!t.contains("seis campos"));
    }

    /// PART-022, R33: el bloque de categorías es el mismo en las dos plantillas de revisión de pares.
    #[test]
    fn plantillas_de_revision_pares_comparten_el_bloque_de_categorias() {
        let bloque = |nombre: &str| {
            let t = plantilla(PROMPT_REVISION_PARES, nombre)
                .expect(nombre)
                .to_string();
            let ini = t.find("LAS CINCO CATEGORIAS").expect("inicio");
            let fin = "Registrar una limitacion es tan valido como registrar un hallazgo.";
            let f = t.find(fin).expect("fin") + fin.len();
            t[ini..f].to_string()
        };
        assert_eq!(bloque("PLANTILLA"), bloque("PLANTILLA_CON_ARCHIVO"));
    }

    // PART-058 (AC6): «M4», el modelo con que firma MiniMax, lo delata.
    #[test]
    fn m4_delata_a_minimax() {
        assert!(
            terminos_de(&SPECS_JSON, "minimax")
                .iter()
                .any(|t| t == "M4")
        );
    }

    // PART-053 (AC5): el código que da la spec se dice con el texto de siempre.
    #[test]
    fn el_motivo_de_los_adjuntos_se_dice_en_espanol() {
        assert_eq!(
            motivo_adjuntos_de(&SPECS_JSON, "perplexity").as_deref(),
            Some("su plan solo deja subir unos pocos archivos por semana")
        );
        assert_eq!(motivo_adjuntos_de(&SPECS_JSON, "kimi"), None);
        // Un specs.json de la carpeta de datos puede traer el motivo ya escrito.
        let otra = r#"{"specs":{"x":{"adjuntos":{"motivo":"no acepta archivos"}}}}"#;
        assert_eq!(
            motivo_adjuntos_de(otra, "x").as_deref(),
            Some("no acepta archivos")
        );
    }

    // PART-066 (AC6): lo que la ronda sabe de cada proveedor está aparte de lo que el motor sabe de su página.
    #[test]
    fn cada_proveedor_del_motor_tiene_su_clase_y_sus_terminos() {
        for (id, spec) in chatcog::specs::all(chatcog::specs::SPECS) {
            let id = id.as_str().unwrap();
            let Value::Object(o) = spec else {
                panic!("{id}")
            };
            for clave in ["clase", "terminos", "dominios", "enLaRonda"] {
                assert!(
                    o.iter().all(|(k, _)| k.as_str() != Some(clave)),
                    "{id} trae {clave} en el motor"
                );
            }
            assert!(
                ["investigador", "operador"]
                    .iter()
                    .any(|c| ids_de_clase(&SPECS_JSON, c).iter().any(|i| i == id)),
                "{id} no tiene clase"
            );
            assert!(
                !terminos_de(&SPECS_JSON, id).is_empty(),
                "{id} no tiene términos"
            );
        }
        assert_eq!(
            dominios_de(&SPECS_JSON, "minimax"),
            ["matrix-internal.oss-us-east-1.aliyuncs.com"]
        );
    }

    #[test]
    fn plantillas_se_leen_tal_cual() {
        for (fuente, nombre, inicio) in [
            (
                PROMPT_REVISION_PARES,
                "PLANTILLA",
                "Vas a leer {{N}} respuestas",
            ),
            (
                PROMPT_REVISION_PARES,
                "PLANTILLA_CON_ARCHIVO",
                "Vas a leer {{N}} respuestas",
            ),
            (PROMPT_INTEGRADOR, "PLANTILLA", "Vas a leer una tabla"),
            (PROMPT_VERIFICADOR, "PLANTILLA", "Un grupo de sistemas"),
            (PROMPT_REDACTOR, "PLANTILLA", "Vas a escribir la respuesta"),
        ] {
            let texto = plantilla(fuente, nombre).expect(nombre);
            assert!(texto.starts_with(inicio), "{nombre}");
            assert!(texto.contains("{{PREGUNTA}}"), "{nombre}");
        }
        assert_eq!(plantilla(PROMPT_REVISION_PARES, "NO_EXISTE"), None);
    }

    #[test]
    fn vectores_se_leen_y_cuentan() {
        let fuente: serde_json::Value = serde_json::from_str(&vector("_fuente")).unwrap();
        assert_eq!(
            fuente["sha256"],
            "a0efb0939f967627a88c6694458e73e3737a5df5a61b707d65d25b842bcc2e5b"
        );
        let casos = fuente["casos"].as_object().unwrap();
        assert_eq!(casos.len(), 86);
        let mut total = 0;
        for (nombre, esperados) in casos {
            let texto = vector(nombre);
            // IgnoredAny cuenta sin decodificar: algunos casos traen surrogates solos (\ud800) que String no admite.
            let leidos = if texto.starts_with('[') {
                serde_json::from_str::<Vec<IgnoredAny>>(&texto)
                    .unwrap()
                    .len()
            } else {
                serde_json::from_str::<IgnoredAny>(&texto).unwrap();
                1
            };
            assert_eq!(Some(leidos as u64), esperados.as_u64(), "{nombre}");
            total += leidos;
        }
        assert_eq!(total, 679);
        let semillas: Vec<String> = serde_json::from_str(&vector("Semillas")).unwrap();
        assert_eq!(semillas[3], "ñandú");
        let hashes: Vec<u32> = serde_json::from_str(&vector("HashSemillas")).unwrap();
        assert_eq!(hashes[0], 2166136261);
    }
}

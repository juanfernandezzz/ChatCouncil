//! Datos idénticos a ChatCouncil-Unity, incrustados en el binario (openspec/specs/datos: DAT-001 y DAT-002).

/// packages/providers/src/specs.json, tal cual.
pub const SPECS_JSON: &str = include_str!("../../../datos/specs.json");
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

/// ARR-004: un specs.json de la carpeta de datos que sea un objeto JSON reemplaza al compilado
/// (Aplicacion.cs:70-81); si falta, no se lee o no es JSON, None.
pub fn specs_en_uso(carpeta_datos: &std::path::Path) -> Option<String> {
    let texto = std::fs::read_to_string(carpeta_datos.join("specs.json")).ok()?;
    // File.ReadAllText de la Unity quita la marca de orden de bytes.
    let texto = texto
        .strip_prefix('\u{feff}')
        .map(str::to_string)
        .unwrap_or(texto);
    matches!(
        chatcog::json::parse(&texto),
        Some(chatcog::json::Value::Object(_))
    )
    .then_some(texto)
}

fn specs_de(specs: &str) -> Vec<(chatcog::Text, chatcog::json::Value)> {
    use chatcog::json::Value;
    let Some(Value::Object(o)) = chatcog::json::parse(specs) else {
        return Vec::new();
    };
    o.into_iter()
        .find(|(k, _)| k.as_str() == Some("specs"))
        .and_then(|(_, v)| match v {
            Value::Object(s) => Some(s),
            _ => None,
        })
        .unwrap_or_default()
}

fn spec(specs: &str, id: &str) -> Option<chatcog::json::Value> {
    specs_de(specs)
        .into_iter()
        .find(|(k, _)| k.as_str() == Some(id))
        .map(|(_, v)| v)
}

/// Los proveedores salen de las specs, en el orden del pool (Roles.Conocidos); los que no son de
/// los diez van al final, en el orden del archivo.
pub fn ids_de_specs(specs: &str) -> Vec<String> {
    use crate::revision_pares::CONOCIDOS;
    let ids: Vec<String> = specs_de(specs)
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
    use chatcog::json::Value;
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
    specs_de(specs)
        .iter()
        .filter_map(|(k, _)| k.as_str().map(str::to_string))
        .filter(|id| en_la_ronda(specs, id))
        .collect()
}

/// PART-055 (AC5): los de la ronda cuya «clase» en las specs es `clase` («investigador» u «operador»), en el orden
/// del pool. Uno sin clase no está en ninguna de las dos: puede ir en cualquier lugar.
pub fn ids_de_clase(specs: &str, clase: &str) -> Vec<String> {
    use chatcog::json::Value;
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

/// La spec de un proveedor, tal cual, en JSON compacto.
pub fn spec_de(specs: &str, id: &str) -> Option<String> {
    let mut b = Vec::new();
    chatcog::json::write(&spec(specs, id)?, &mut b);
    String::from_utf8(b).ok()
}

/// PART-053 (AC5): el tope de adjuntos por mensaje y las extensiones que la página no acepta (`adjuntos` de
/// su spec). Sin el campo: sin tope y sin rechazos. PART-058 (AC1): {con_busqueda} suma «rechazaConBusqueda», lo que
/// la página rechaza con su búsqueda web activa.
pub fn adjuntos_de(specs: &str, id: &str, con_busqueda: bool) -> (Option<usize>, Vec<String>) {
    use chatcog::json::Value;
    let campo = |v: &Value, k: &str| match v {
        Value::Object(o) => o
            .iter()
            .find(|(n, _)| n.as_str() == Some(k))
            .map(|(_, v)| v.clone()),
        _ => None,
    };
    let Some(a) = spec(specs, id).and_then(|s| campo(&s, "adjuntos")) else {
        return (None, Vec::new());
    };
    let maximo = match campo(&a, "maximo") {
        Some(Value::Integer(n)) => usize::try_from(n).ok(),
        _ => None,
    };
    let lista = |k: &str| match campo(&a, k) {
        Some(Value::List(l)) => l
            .iter()
            .filter_map(|v| match v {
                Value::Text(t) => t.as_str().map(str::to_string),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let mut rechaza: Vec<String> = lista("rechaza");
    if con_busqueda {
        rechaza.extend(lista("rechazaConBusqueda"));
    }
    (maximo, rechaza)
}

/// PART-056 (AC4): el «motivo» de `adjuntos` de su spec, el que el aviso muestra en lugar del tope.
pub fn motivo_adjuntos_de(specs: &str, id: &str) -> Option<String> {
    use chatcog::json::Value;
    let campo = |v: &Value, k: &str| match v {
        Value::Object(o) => o
            .iter()
            .find(|(n, _)| n.as_str() == Some(k))
            .map(|(_, v)| v.clone()),
        _ => None,
    };
    match spec(specs, id)
        .and_then(|s| campo(&s, "adjuntos"))
        .and_then(|a| campo(&a, "motivo"))
    {
        Some(Value::Text(t)) => t.as_str().map(str::to_string),
        _ => None,
    }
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
    use chatcog::json::Value;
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

/// La página de conversación nueva del proveedor (newConversationUrl).
pub fn url_de(specs: &str, id: &str) -> Option<String> {
    match spec(specs, id)? {
        chatcog::json::Value::Object(o) => o.into_iter().find_map(|(k, v)| match v {
            chatcog::json::Value::Text(t) if k.as_str() == Some("newConversationUrl") => {
                t.as_str().map(str::to_string)
            }
            _ => None,
        }),
        _ => None,
    }
}

/// PART-022, R17: cuántos bytes de archivo adjunto lee el proveedor, si se midió (limiteArchivoBytes).
pub fn limite_archivo_bytes(specs: &str, id: &str) -> Option<usize> {
    match spec(specs, id)? {
        chatcog::json::Value::Object(o) => o.into_iter().find_map(|(k, v)| match v {
            chatcog::json::Value::Integer(n) if k.as_str() == Some("limiteArchivoBytes") => {
                usize::try_from(n).ok()
            }
            _ => None,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_limite_de_archivo_solo_lo_tiene_deepseek() {
        assert_eq!(limite_archivo_bytes(SPECS_JSON, "deepseek"), Some(90000));
        assert_eq!(limite_archivo_bytes(SPECS_JSON, "kimi"), None);
        assert_eq!(limite_archivo_bytes(SPECS_JSON, "no-existe"), None);
    }

    #[test]
    fn los_proveedores_salen_de_las_specs_en_el_orden_del_pool() {
        // Muse es el proveedor 11; desde PART-044 entra en la ronda como los demás.
        let mut todos = crate::revision_pares::CONOCIDOS.map(String::from).to_vec();
        todos.extend(["muse".into(), "minimax".into()]);
        assert_eq!(ids_de_specs(SPECS_JSON), todos);
        assert_eq!(ids_de_la_ronda(SPECS_JSON), todos);
        assert!(ids_solo_panel(SPECS_JSON).is_empty());
        let panel = r#"{"specs":{"x":{"enLaRonda":false},"glm":{}}}"#;
        assert_eq!(ids_de_la_ronda(panel), ["glm"]);
        assert_eq!(ids_solo_panel(panel), ["x"]);
        let otra = r#"{"specs":{"nuevo":{},"glm":{},"chatgpt":{}}}"#;
        assert_eq!(ids_de_specs(otra), ["chatgpt", "glm", "nuevo"]);
        assert!(ids_de_specs("no").is_empty());
        assert_eq!(
            ids_en_orden_del_archivo(SPECS_JSON),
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

    #[test]
    fn la_spec_y_la_url_de_un_proveedor_salen_de_las_specs() {
        let s = r#"{"specs":{"x":{"newConversationUrl":"https://x.test/","a":1}}}"#;
        assert_eq!(
            spec_de(s, "x").as_deref(),
            Some(r#"{"newConversationUrl":"https://x.test/","a":1}"#)
        );
        assert_eq!(url_de(s, "x").as_deref(), Some("https://x.test/"));
        assert_eq!(spec_de(s, "y"), None);
    }

    #[test]
    fn un_specs_json_valido_en_la_carpeta_reemplaza_al_compilado() {
        // ARR-004 (Aplicacion.cs:70-81).
        let d = std::env::temp_dir().join(format!("cc-specs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(specs_en_uso(&d), None);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("specs.json"), "{no es json").unwrap();
        assert_eq!(specs_en_uso(&d), None);
        std::fs::write(d.join("specs.json"), "[1]").unwrap();
        assert_eq!(specs_en_uso(&d), None);
        std::fs::write(d.join("specs.json"), r#"{"specs":{}}"#).unwrap();
        assert_eq!(specs_en_uso(&d).as_deref(), Some(r#"{"specs":{}}"#));
        std::fs::remove_dir_all(&d).unwrap();
    }
    use serde::de::IgnoredAny;
    use serde_json::Value;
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
    fn muse_trae_los_selectores_medidos_en_el_perfil_de_prueba() {
        // PART-030, Parte 2: medidos por CDP el 2026-11-26. Todos por atributos que no dependen del idioma salvo el
        // composer (aria-label=Mensaje, localizado); PART-043 le sumó una alternativa por clases, sin medir en vivo.
        use chatcog::json::Value;
        let muse =
            chatcog::json::parse(&spec_de(SPECS_JSON, "muse").expect("muse está en las specs"))
                .expect("la spec de muse es JSON");
        let texto = |ruta: &[&str]| {
            let mut v = &muse;
            for k in ruta {
                let Value::Object(o) = v else { return None };
                v = &o.iter().find(|(n, _)| n.as_str() == Some(*k))?.1;
            }
            match v {
                Value::Text(t) => t.as_str().map(str::to_string),
                _ => None,
            }
        };
        for (ruta, esperado) in [
            (
                ["composer", "selector"],
                "textarea[aria-label=Mensaje], textarea.text-text-primary.resize-none",
            ),
            (["composer", "kind"], "textarea"),
            (
                ["submit", "selector"],
                "button[data-pel-click=chat_send_message]",
            ),
            (
                ["responseRoot", "selector"],
                "[data-hatch-vt-pane=chat-feed]",
            ),
            (
                ["assistantMessage", "selector"],
                "[data-message-role=assistant]",
            ),
            (["assistantMessage", "pick"], "todosDesdeUsuario"),
            (["userMessage", "selector"], "[data-message-role=user]"),
            (["completion", "kind"], "quiescence"),
        ] {
            assert_eq!(
                texto(&ruta).as_deref(),
                Some(esperado),
                "muse.{}",
                ruta.join(".")
            );
        }
    }

    // PART-041: grok cambió a clases con hash y el selector por clases dio 0 coincidencias (D64).
    // El selector vigente va por atributos estables, medidos el 2026-12-01 en la página real.
    #[test]
    fn grok_lee_la_respuesta_por_atributos_estables() {
        use chatcog::json::Value;
        let grok =
            chatcog::json::parse(&spec_de(SPECS_JSON, "grok").expect("grok está en las specs"))
                .expect("la spec de grok es JSON");
        let objeto = |v: &Value, k: &str| -> Option<Value> {
            let Value::Object(o) = v else { return None };
            o.iter()
                .find(|(n, _)| n.as_str() == Some(k))
                .map(|(_, x)| x.clone())
        };
        let mensaje = objeto(&grok, "assistantMessage").expect("assistantMessage");
        let selector = match objeto(&mensaje, "selector") {
            Some(Value::Text(t)) => t.as_str().unwrap().to_string(),
            _ => panic!("assistantMessage.selector no es texto"),
        };
        assert_eq!(
            selector,
            "[data-testid=\"assistant-message\"] [data-response-markdown]"
        );
        assert!(!selector.contains("response-content-markdown"));
        let Some(Value::List(exclude)) = objeto(&mensaje, "exclude") else {
            panic!("assistantMessage.exclude no es lista")
        };
        let exclude: Vec<_> = exclude
            .iter()
            .filter_map(|v| match v {
                Value::Text(t) => t.as_str().map(str::to_string),
                _ => None,
            })
            .collect();
        assert_eq!(exclude, ["[data-code-card] > div:not(:has(pre))"]);
    }

    #[test]
    fn glm_lee_solo_la_respuesta_final_sin_los_mensajes_de_avance() {
        use chatcog::json::Value;
        let glm = chatcog::json::parse(&spec_de(SPECS_JSON, "glm").expect("glm está en las specs"))
            .expect("la spec de glm es JSON");
        let Value::Object(o) = &glm else {
            panic!("glm no es objeto")
        };
        let mensaje = o
            .iter()
            .find(|(n, _)| n.as_str() == Some("assistantMessage"))
            .map(|(_, x)| x.clone())
            .expect("assistantMessage");
        let Value::Object(m) = &mensaje else {
            panic!("assistantMessage no es objeto")
        };
        let selector = m
            .iter()
            .find(|(n, _)| n.as_str() == Some("selector"))
            .and_then(|(_, x)| match x {
                Value::Text(t) => t.as_str().map(str::to_string),
                _ => None,
            })
            .expect("assistantMessage.selector es texto");
        // Cada mensaje de avance y la respuesta final son un hijo .chat-markdown: se toma el último, no todo .markdown-prose.
        // La segunda parte cubre un mensaje sin hijos .chat-markdown: sin ella se leería la respuesta anterior.
        assert_eq!(
            selector,
            ".chat-assistant .markdown-prose > .chat-markdown, .chat-assistant .markdown-prose:not(:has(> .chat-markdown))"
        );
    }

    #[test]
    fn specs_json_coincide_con_dat_001() {
        assert_eq!(
            sha256(SPECS_JSON),
            "366b9401fbaf435d4c65af75c07e9d24d08b608805a57e9dcf40dcec71a1dcbe"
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
        assert!(terminos_de(SPECS_JSON, "minimax").iter().any(|t| t == "M4"));
    }

    // PART-053 (AC5): el tope y los rechazos de cada página salen de su spec.
    #[test]
    fn los_adjuntos_de_cada_pagina_salen_de_su_spec() {
        assert_eq!(
            adjuntos_de(SPECS_JSON, "kimi", false),
            (Some(10), vec!["webp".to_string()])
        );
        assert_eq!(
            adjuntos_de(SPECS_JSON, "chatgpt", true),
            (Some(20), Vec::new())
        );
        assert_eq!(
            adjuntos_de(SPECS_JSON, "no-existe", true),
            (None, Vec::new())
        );
        assert_eq!(
            adjuntos_de(SPECS_JSON, "perplexity", false),
            (Some(0), Vec::new())
        );
        // PART-058 (AC1): Qwen descarta las imágenes solo con su búsqueda web activa (archivos-58.json).
        assert_eq!(
            adjuntos_de(SPECS_JSON, "qwen", false),
            (Some(5), Vec::new())
        );
        assert_eq!(
            adjuntos_de(SPECS_JSON, "qwen", true).1,
            ["png", "jpg", "gif", "webp"]
        );
        assert_eq!(
            motivo_adjuntos_de(SPECS_JSON, "perplexity").as_deref(),
            Some("su plan solo deja subir unos pocos archivos por semana")
        );
        assert_eq!(motivo_adjuntos_de(SPECS_JSON, "kimi"), None);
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
        let fuente: Value = serde_json::from_str(&vector("_fuente")).unwrap();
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

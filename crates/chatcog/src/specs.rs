//! What the engine knows about each provider's page. A description is data: selectors, limits and the address of a
//! new chat. Every function takes the text of a `specs.json`, either [`SPECS`] or one the app loaded.

use crate::Text;
use crate::json::{self, Value};

/// The descriptions that ship with the engine.
pub const SPECS: &str = include_str!("../specs.json");

/// The `specs.json` of a folder, or None if it is missing, unreadable or not a JSON object.
pub fn from_folder(folder: &std::path::Path) -> Option<String> {
    let texto = std::fs::read_to_string(folder.join("specs.json")).ok()?;
    // Un archivo guardado en Windows puede traer la marca de orden de bytes.
    let texto = texto
        .strip_prefix('\u{feff}')
        .map(str::to_string)
        .unwrap_or(texto);
    matches!(json::parse(&texto), Some(Value::Object(_))).then_some(texto)
}

/// Every description with its id, in the order of the file.
pub fn all(specs: &str) -> Vec<(Text, Value)> {
    match json::parse(specs).as_ref().and_then(|v| campo(v, "specs")) {
        Some(Value::Object(s)) => s.clone(),
        _ => Vec::new(),
    }
}

/// One description as compact JSON.
pub fn page(specs: &str, id: &str) -> Option<String> {
    let mut b = Vec::new();
    json::write(&spec(specs, id)?, &mut b);
    String::from_utf8(b).ok()
}

/// The address that opens a new chat.
pub fn url(specs: &str, id: &str) -> Option<String> {
    texto(campo(&spec(specs, id)?, "newConversationUrl")?)
}

/// How many files a message takes (None: no known limit) and the extensions the page rejects.
/// `with_search` adds the ones it rejects while its web search is on.
pub fn attachments(specs: &str, id: &str, with_search: bool) -> (Option<usize>, Vec<String>) {
    let s = spec(specs, id);
    let Some(a) = s.as_ref().and_then(|s| campo(s, "adjuntos")) else {
        return (None, Vec::new());
    };
    let maximo = match campo(a, "maximo") {
        Some(Value::Integer(n)) => usize::try_from(*n).ok(),
        _ => None,
    };
    let lista = |k: &str| match campo(a, k) {
        Some(Value::List(l)) => l.iter().filter_map(texto).collect(),
        _ => Vec::new(),
    };
    let mut rechaza: Vec<String> = lista("rechaza");
    if with_search {
        rechaza.extend(lista("rechazaConBusqueda"));
    }
    (maximo, rechaza)
}

/// Why the page takes no files, as the code its description gives (`weekly-upload-limit`).
pub fn attachments_reason(specs: &str, id: &str) -> Option<String> {
    texto(campo(campo(&spec(specs, id)?, "adjuntos")?, "motivo")?)
}

/// How many bytes of an attached file the provider reads, if it was measured.
pub fn max_file_bytes(specs: &str, id: &str) -> Option<usize> {
    match campo(&spec(specs, id)?, "limiteArchivoBytes")? {
        Value::Integer(n) => usize::try_from(*n).ok(),
        _ => None,
    }
}

/// A provider's name as people know it; an unknown id gets a capital first letter.
pub fn provider_name(id: &str) -> String {
    let conocido = match id {
        "chatgpt" => "ChatGPT",
        "gemini" => "Gemini",
        "claude" => "Claude",
        "grok" => "Grok",
        "mistral" => "Mistral",
        "glm" => "GLM",
        "kimi" => "Kimi",
        "qwen" => "Qwen",
        "deepseek" => "DeepSeek",
        "muse" => "Muse",
        "minimax" => "MiniMax",
        _ => {
            let mut c = id.chars();
            return c
                .next()
                .map(|p| p.to_uppercase().chain(c).collect())
                .unwrap_or_default();
        }
    };
    conocido.to_string()
}

fn spec(specs: &str, id: &str) -> Option<Value> {
    all(specs)
        .into_iter()
        .find(|(k, _)| k.as_str() == Some(id))
        .map(|(_, v)| v)
}

fn campo<'v>(v: &'v Value, clave: &str) -> Option<&'v Value> {
    match v {
        Value::Object(o) => o
            .iter()
            .find(|(k, _)| k.as_str() == Some(clave))
            .map(|(_, v)| v),
        _ => None,
    }
}

fn texto(v: &Value) -> Option<String> {
    match v {
        Value::Text(t) => t.as_str().map(str::to_string),
        _ => None,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_limite_de_archivo_solo_lo_tiene_deepseek() {
        assert_eq!(max_file_bytes(SPECS, "deepseek"), Some(90000));
        assert_eq!(max_file_bytes(SPECS, "kimi"), None);
        assert_eq!(max_file_bytes(SPECS, "no-existe"), None);
    }

    #[test]
    fn la_spec_y_la_url_de_un_proveedor_salen_de_las_specs() {
        let s = r#"{"specs":{"x":{"newConversationUrl":"https://x.test/","a":1}}}"#;
        assert_eq!(
            page(s, "x").as_deref(),
            Some(r#"{"newConversationUrl":"https://x.test/","a":1}"#)
        );
        assert_eq!(url(s, "x").as_deref(), Some("https://x.test/"));
        assert_eq!(page(s, "y"), None);
    }

    #[test]
    fn un_specs_json_valido_en_la_carpeta_reemplaza_al_compilado() {
        // ARR-004 (Aplicacion.cs:70-81).
        let d = std::env::temp_dir().join(format!("cc-specs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(from_folder(&d), None);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("specs.json"), "{no es json").unwrap();
        assert_eq!(from_folder(&d), None);
        std::fs::write(d.join("specs.json"), "[1]").unwrap();
        assert_eq!(from_folder(&d), None);
        std::fs::write(d.join("specs.json"), r#"{"specs":{}}"#).unwrap();
        assert_eq!(from_folder(&d).as_deref(), Some(r#"{"specs":{}}"#));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn muse_trae_los_selectores_medidos_en_el_perfil_de_prueba() {
        // PART-030, Parte 2: medidos por CDP el 2026-11-26. Todos por atributos que no dependen del idioma salvo el
        // composer (aria-label=Mensaje, localizado); PART-043 le sumó una alternativa por clases, sin medir en vivo.
        let muse = crate::json::parse(&page(SPECS, "muse").expect("muse está en las specs"))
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
        let grok = crate::json::parse(&page(SPECS, "grok").expect("grok está en las specs"))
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
        let glm = crate::json::parse(&page(SPECS, "glm").expect("glm está en las specs"))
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

    // PART-053 (AC5): el tope y los rechazos de cada página salen de su spec.
    #[test]
    fn los_adjuntos_de_cada_pagina_salen_de_su_spec() {
        assert_eq!(
            attachments(SPECS, "kimi", false),
            (Some(10), vec!["webp".to_string()])
        );
        assert_eq!(attachments(SPECS, "chatgpt", true), (Some(20), Vec::new()));
        assert_eq!(attachments(SPECS, "no-existe", true), (None, Vec::new()));
        assert_eq!(
            attachments(SPECS, "perplexity", false),
            (Some(0), Vec::new())
        );
        // PART-058 (AC1): Qwen descarta las imágenes solo con su búsqueda web activa (archivos-58.json).
        assert_eq!(attachments(SPECS, "qwen", false), (Some(5), Vec::new()));
        assert_eq!(
            attachments(SPECS, "qwen", true).1,
            ["png", "jpg", "gif", "webp"]
        );
        assert_eq!(
            attachments_reason(SPECS, "perplexity").as_deref(),
            Some("weekly-upload-limit")
        );
        assert_eq!(attachments_reason(SPECS, "kimi"), None);
    }
}

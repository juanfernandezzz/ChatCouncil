//! What the engine must never do, checked on its own source: only a person's yes sends, and a page is asked only for
//! the allowed operations.

use std::path::Path;

/// El código de cada archivo del motor, sin sus pruebas ni esta guarda.
fn codigo() -> Vec<(String, String)> {
    let carpeta = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut archivos = Vec::new();
    for f in std::fs::read_dir(carpeta).expect("la carpeta").flatten() {
        let ruta = f.path();
        assert!(!ruta.is_dir(), "una carpeta nueva: la guarda no la lee");
        if !ruta.ends_with("guarda.rs") {
            let t = std::fs::read_to_string(&ruta)
                .expect("el archivo")
                .replace("\r\n", "\n");
            let codigo = t.split("#[cfg(test)]\nmod ").next().unwrap_or_default();
            // lib.rs nombra esta guarda antes que lo demás.
            let codigo = if ruta.ends_with("lib.rs") { &t } else { codigo };
            archivos.push((f.file_name().to_string_lossy().into(), codigo.into()));
        }
    }
    // En Linux la carpeta no viene en orden.
    archivos.sort();
    archivos
}

fn de<'a>(codigo: &'a [(String, String)], archivo: &str) -> &'a str {
    &codigo.iter().find(|(n, _)| n == archivo).expect(archivo).1
}

/// Los archivos que nombran el patrón, uno por cada vez.
fn donde<'a>(codigo: &'a [(String, String)], patron: &str) -> Vec<&'a str> {
    codigo
        .iter()
        .flat_map(|(n, f)| f.matches(patron).map(move |_| n.as_str()))
        .collect()
}

/// El cuerpo de un método, hasta la llave que lo cierra.
fn cuerpo<'a>(f: &'a str, firma: &str) -> &'a str {
    let f = &f[f.find(firma).expect(firma)..];
    &f[..f.find("\n    }\n").expect("el final")]
}

#[test]
fn solo_confirmed_by_person_pide_el_envio() {
    let c = codigo();
    let (panel, gateway) = (de(&c, "panel.rs"), de(&c, "gateway.rs"));
    // El script de envío se nombra al declararlo y al pedirlo, y se pide solo en pulsar_enviar.
    assert_eq!(donde(&c, "enviar.js\")"), ["panel.rs"]);
    assert_eq!(donde(&c, "ENVIAR_JS"), ["panel.rs", "panel.rs"]);
    let pulsar = cuerpo(panel, "async fn pulsar_enviar(");
    assert!(pulsar.contains("ENVIAR_JS"));
    // En las pruebas, solo en las páginas de prueba: se mira antes de pedirlo.
    let antes = &pulsar[..pulsar.find("ENVIAR_JS").unwrap()];
    assert!(antes.contains("if self.de_prueba {") && antes.contains("TEST_HOSTS"));
    // Lo pide confirmed_by_person, y nadie más.
    assert_eq!(donde(&c, "pulsar_enviar("), ["gateway.rs", "panel.rs"]);
    assert!(cuerpo(gateway, "pub async fn confirmed_by_person(self)").contains(".pulsar_enviar("));
    assert!(panel.contains("pub(crate) async fn pulsar_enviar("));
    // Nada en el motor contesta «Sí» por la persona.
    assert_eq!(donde(&c, "confirmed_by_person("), ["gateway.rs"]);
}

/// Las funciones que usan algo, en orden y sin repetir.
fn quien<'a>(codigo: &'a [(String, String)], patron: &str) -> Vec<&'a str> {
    let mut nombres: Vec<&str> = Vec::new();
    for (_, f) in codigo {
        for (i, _) in f.match_indices(patron) {
            let antes = &f[..i];
            if !antes.ends_with("fn ") {
                let firma = &antes[antes.rfind("fn ").expect("una función") + 3..];
                nombres.push(firma.split(['(', '<']).next().unwrap_or_default());
            }
        }
    }
    nombres.dedup();
    nombres
}

#[test]
fn solo_estas_funciones_corren_algo_en_una_pagina() {
    let c = codigo();
    assert_eq!(
        quien(&c, "ejecutar("),
        [
            "run_script",
            "pulsar_chat_nuevo",
            "pedir_al_script",
            "adjuntar"
        ]
    );
    assert_eq!(
        quien(&c, "ejecutar_o("),
        [
            "ejecutar",
            "sondear_chat",
            "pulsar_enviar",
            "pedir_al_script"
        ]
    );
    assert_eq!(
        quien(&c, "pedir_a_devtools("),
        ["devtools", "borrar_sitio", "adjuntar"]
    );
    assert_eq!(quien(&c, "evaluate_script"), ["ejecutar_o"]);
    assert_eq!(quien(&c, "ExecuteScript("), ["ejecutar_en_iframe"]);
    assert_eq!(quien(&c, "CallDevToolsProtocolMethod("), ["devtools"]);
    assert_eq!(quien(&c, "SendInput("), ["teclado"]);
}

#[test]
fn un_pending_send_no_se_copia_ni_se_construye_fuera() {
    let c = codigo();
    let gateway = de(&c, "gateway.rs");
    let i = gateway.find("pub struct PendingSend {").unwrap();
    let atributos = &gateway[gateway[..i].rfind("\n\n").unwrap()..i];
    assert!(!atributos.contains("derive"), "{atributos}");
    assert!(donde(&c, "for PendingSend").is_empty());
    let campos = &gateway[i..i + gateway[i..].find("\n}").unwrap()];
    assert!(!campos[4..].contains("pub"), "{campos}");
    // Solo prepare_send lo arma.
    assert_eq!(donde(&c, "-> PendingSend"), ["gateway.rs"]);
    assert!(cuerpo(gateway, "pub async fn prepare_send(").contains("PendingSend {"));
    // Las otras dos son la declaración y su impl.
    assert_eq!(donde(&c, "PendingSend {").len(), 4);
}

#[test]
fn el_motor_solo_pide_operaciones_permitidas() {
    let c = codigo();
    let panel = de(&c, "panel.rs");
    let lista = panel.split_once("OPERACIONES: [&str; 7] = [").unwrap().1;
    let operaciones: Vec<&str> = lista
        .split("];")
        .next()
        .unwrap()
        .split('"')
        .skip(1)
        .step_by(2)
        .collect();
    let en_pagina: Vec<&str> = include_str!("../page/pagina.js")
        .split("case \"")
        .skip(1)
        .filter_map(|c| c.split('"').next())
        .collect();
    assert_eq!(en_pagina, operaciones);
    assert!(
        operaciones
            .iter()
            .all(|o| !o.to_lowercase().contains("enviar"))
    );
    // Cada pedido lleva un literal, después de los espacios y saltos que deja rustfmt.
    fn literales<'a>(f: &'a str, patron: &str) -> Vec<&'a str> {
        f.match_indices(patron)
            .filter(|(i, _)| !f[..*i].ends_with("fn "))
            .map(|(i, _)| {
                let c = f[i + patron.len()..].trim_start();
                let muestra: String = c.chars().take(40).collect();
                assert!(c.starts_with('"'), "{patron} sin un literal: {muestra}");
                c[1..].split('"').next().unwrap_or_default()
            })
            .collect()
    }
    let mut pedidas = 0;
    for (nombre, f) in &c {
        for op in literales(f, ".correr(") {
            assert!(operaciones.contains(&op), "{nombre}: {op}");
            pedidas += 1;
        }
        for funcion in literales(f, "llamada(") {
            assert!(
                ["pedir", "consultar"].contains(&funcion),
                "{nombre}: {funcion}"
            );
        }
    }
    assert!(pedidas > 0);
}

//! INV-ESC-001: la app envía solo con confirmación y solo pide a la página lo permitido. Lee el código de la app y del
//! motor.

use std::path::Path;

use chatcog::OPERACIONES;

/// El código de cada archivo de la app, sin sus pruebas ni esta guarda.
fn codigo_de_la_app() -> Vec<(String, String)> {
    fn agregar(carpeta: &Path, archivos: &mut Vec<(String, String)>) {
        for f in std::fs::read_dir(carpeta).expect("la carpeta").flatten() {
            let ruta = f.path();
            if ruta.is_dir() {
                agregar(&ruta, archivos);
            } else if ruta.extension().is_some_and(|e| e == "rs") && !ruta.ends_with("guarda.rs") {
                let t = std::fs::read_to_string(&ruta).expect("el archivo");
                let codigo = t.split("#[cfg(test)]\nmod ").next().unwrap_or_default();
                archivos.push((f.file_name().to_string_lossy().into(), codigo.into()));
            }
        }
    }
    let mut archivos = Vec::new();
    agregar(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut archivos,
    );
    archivos
}

#[test]
fn solo_si_enviar_llama_a_confirmed_by_person() {
    // INV-ESC-001 (ADR-0011): el motor envía solo con confirmed_by_person. La app lo nombra una vez: en
    // enviar_a_todos, que corre solo desde la ventana de la etapa con «Sí, enviar».
    let app = codigo_de_la_app();
    let mut nombran = Vec::new();
    for (nombre, f) in &app {
        nombran.extend(
            f.match_indices("confirmed_by_person")
                .map(|_| nombre.as_str()),
        );
        // `invoke_enviar_a_todos()` pulsa el botón de la ventana: abre la confirmación, no envía.
        let todos = f
            .match_indices("enviar_a_todos(")
            .filter(|(i, _)| !f[..*i].ends_with("invoke_"))
            .count();
        let esperado = if nombre == "interfaz.rs" { 2 } else { 0 };
        assert_eq!(todos, esperado, "{nombre}: enviar_a_todos");
    }
    assert_eq!(nombran, ["interfaz.rs"], "quién nombra confirmed_by_person");
    let (_, interfaz) = app.iter().find(|(n, _)| n == "interfaz.rs").unwrap();
    let cuerpo = &interfaz[interfaz.find("fn enviar_a_todos(").unwrap()..];
    let cuerpo = &cuerpo[..cuerpo.find("\n    }\n").unwrap()];
    assert!(
        cuerpo.contains("confirmed_by_person"),
        "se confirma dentro de enviar_a_todos"
    );
    let llamada = interfaz
        .match_indices("enviar_a_todos(")
        .map(|(i, _)| i)
        .find(|i| !interfaz[..*i].ends_with("fn "))
        .unwrap();
    let dialogo = &interfaz[interfaz[..llamada].rfind("abrir_dialogo(").unwrap()..llamada];
    assert!(
        dialogo.contains("\"Sí, enviar\""),
        "enviar_a_todos corre solo desde la ventana con «Sí, enviar»"
    );
}

#[test]
fn la_app_solo_pide_operaciones_permitidas() {
    // La lista es exactamente la de pagina.js, ninguna envía, y todo correr del código pide una de ellas.
    let en_pagina: Vec<&str> = include_str!("../../chatcog/page/pagina.js")
        .split("case \"")
        .skip(1)
        .filter_map(|c| c.split('"').next())
        .collect();
    assert_eq!(en_pagina, OPERACIONES);
    assert!(
        OPERACIONES
            .iter()
            .all(|o| !o.to_lowercase().contains("enviar"))
    );
    let fuentes = [
        include_str!("../../chatcog/src/panel.rs"),
        include_str!("autoprueba.rs"),
        include_str!("main.rs"),
    ];
    // Revisión PART-013, hallazgo 7: se saltan los espacios y saltos que deja rustfmt y se exige un literal.
    // Los patrones se arman en partes para que esta misma prueba no se encuentre a sí misma.
    let literales = |f: &'static str, patron: &str| -> Vec<&'static str> {
        f.match_indices(patron)
            .filter(|(i, _)| !f[..*i].ends_with("fn "))
            .map(|(i, _)| {
                let c = f[i + patron.len()..].trim_start();
                assert!(
                    c.starts_with('"'),
                    "{patron} sin un literal: {}",
                    c.chars().take(40).collect::<String>()
                );
                c[1..].split('"').next().unwrap_or_default()
            })
            .collect()
    };
    let mut pedidas = 0;
    for f in fuentes {
        for op in literales(f, concat!(".corr", "er(")) {
            assert!(OPERACIONES.contains(&op), "{op} no está en OPERACIONES");
            pedidas += 1;
        }
        for funcion in literales(f, concat!("llam", "ada(")) {
            assert!(
                ["pedir", "consultar"].contains(&funcion),
                "window.__chatcog.{funcion} no está permitida"
            );
        }
    }
    assert!(pedidas > 0);
}

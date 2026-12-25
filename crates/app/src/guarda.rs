//! INV-ESC-001: la app envía solo con confirmación. Lee el código de la app; lo que se pide a la página lo vigila la
//! guarda del motor (crates/chatcog/src/guarda.rs).

use std::path::Path;

/// El código de cada archivo de la app, sin sus pruebas ni esta guarda.
fn codigo_de_la_app() -> Vec<(String, String)> {
    fn agregar(carpeta: &Path, archivos: &mut Vec<(String, String)>) {
        for f in std::fs::read_dir(carpeta).expect("la carpeta").flatten() {
            let ruta = f.path();
            if ruta.is_dir() {
                agregar(&ruta, archivos);
            } else if ruta.extension().is_some_and(|e| e == "rs") && !ruta.ends_with("guarda.rs") {
                let t = std::fs::read_to_string(&ruta)
                    .expect("el archivo")
                    .replace("\r\n", "\n");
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

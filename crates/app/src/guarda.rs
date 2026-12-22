//! INV-ESC-001: la app envía solo con confirmación y solo pide a la página lo permitido. Lee el código de la app y del
//! motor.

use chatcog::OPERACIONES;

#[test]
fn la_app_envia_solo_con_confirmacion() {
    // INV-ESC-001 (ADR-0011): pagina.js sigue sin enviar; el único envío es pulsar_enviar (enviar.js), con la
    // guardia de host de las pruebas, y la app lo llama en un solo lugar: enviar_a_todos, que corre solo desde
    // la ventana de la etapa con «Sí, enviar».
    let codigo = |f: &'static str| f.split("#[cfg(test)]").next().unwrap_or_default();
    let lib = codigo(include_str!("../../chatcog/src/panel.rs"));
    assert_eq!(lib.matches("ENVIAR_JS").count(), 2, "la constante y su uso");
    let cuerpo = &lib[lib
        .find("pub async fn pulsar_enviar(")
        .expect("pulsar_enviar")..];
    let cuerpo = &cuerpo[..cuerpo.find("\n    }\n").unwrap_or(cuerpo.len())];
    assert!(cuerpo.contains("ENVIAR_JS") && cuerpo.contains("TEST_HOSTS"));
    // Los patrones se arman en partes para que esta misma prueba no se encuentre a sí misma.
    let pulsar = concat!(".pulsar_", "enviar(");
    let a_todos = concat!("enviar_a_", "todos(");
    let app = [
        ("interfaz.rs", codigo(include_str!("interfaz.rs"))),
        ("ventana.rs", codigo(include_str!("ventana.rs"))),
        ("main.rs", codigo(include_str!("main.rs"))),
        ("autoprueba.rs", codigo(include_str!("autoprueba.rs"))),
        ("pruebaronda.rs", codigo(include_str!("pruebaronda.rs"))),
        (
            "pruebainterfaz.rs",
            codigo(include_str!("pruebainterfaz.rs")),
        ),
        ("panel.rs", lib),
    ];
    for (nombre, f) in app {
        // `invoke_enviar_a_todos()` pulsa el botón de la ventana: abre la confirmación, no envía.
        let t = f
            .match_indices(a_todos)
            .filter(|(i, _)| !f[..*i].ends_with("invoke_"))
            .count();
        let p = f.matches(pulsar).count();
        // autoprueba llama una vez a pulsar_enviar fuera de las páginas de prueba: comprueba que se niega.
        let (p_esperado, t_esperado) = match nombre {
            "interfaz.rs" => (1, 2),
            "autoprueba.rs" => (1, 0),
            _ => (0, 0),
        };
        assert_eq!(
            (p, t),
            (p_esperado, t_esperado),
            "{nombre}: pulsar_enviar y enviar_a_todos"
        );
    }
    let interfaz = app[0].1;
    let pulsa = interfaz.find(pulsar).unwrap();
    let def = interfaz.find(concat!("fn enviar_a_", "todos(")).unwrap();
    assert!(
        def < pulsa,
        "pulsar_enviar se llama dentro de enviar_a_todos"
    );
    let llamada_unica = interfaz
        .match_indices(a_todos)
        .map(|(i, _)| i)
        .find(|i| !interfaz[..*i].ends_with("fn "))
        .unwrap();
    let dialogo =
        &interfaz[interfaz[..llamada_unica].rfind("abrir_dialogo(").unwrap()..llamada_unica];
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

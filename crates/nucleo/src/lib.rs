//! Núcleo de ChatCouncil: lógica sin interfaz ni webviews.

pub mod actualizacion;
pub mod ajustes;
pub mod anonimizar;
pub mod archivos;
pub mod datos;
pub mod diagnosticos;
pub mod dominio;
pub mod informe;
mod nfd;
pub mod parseos;
pub mod prompts;
pub mod puerta;
pub mod registro;
pub mod revision_pares;
pub mod ronda;
pub mod urls;

#[cfg(test)]
pub(crate) fn vector(nombre: &str) -> chatcog::json::Value {
    let ruta = format!(
        "{}/../../tests/vectores/{nombre}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    chatcog::json::parse(&std::fs::read_to_string(ruta).unwrap()).expect("vector ilegible")
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn el_workspace_corre_pruebas() {
        assert_eq!(1 + 1, 2);
    }
}

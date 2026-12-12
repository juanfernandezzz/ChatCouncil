//! Núcleo de ChatCouncil: lógica sin interfaz ni webviews.

pub mod actualizacion;
pub mod ajustes;
pub mod anonimizar;
pub mod archivos;
pub mod datos;
pub mod diagnosticos;
pub mod dominio;
pub mod informe;
pub mod json;
mod nfd;
pub mod parseos;
pub mod prompts;
pub mod puerta;
pub mod registro;
pub mod revision_pares;
pub mod ronda;
pub mod texto;
pub mod urls;

#[cfg(test)]
mod pruebas {
    #[test]
    fn el_workspace_corre_pruebas() {
        assert_eq!(1 + 1, 2);
    }
}

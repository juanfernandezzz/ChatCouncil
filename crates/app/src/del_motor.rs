//! Lo que da el motor, con los textos y los tipos de la app.

use chatcog::{AnswerFile, FileProblem, Origin, Reading, Text};
use nucleo::archivos::{self, Entrega};
use nucleo::puerta::Lectura;

/// PART-051 (CAP-018): las fuentes que la página muestra aparte van al final del texto, en cualquier etapa.
pub fn lectura(id: &str, r: Reading) -> Lectura {
    let mut text = r.text;
    if !r.sources.is_empty() {
        let mut bloque = String::from("\n\nFuentes que la página muestra aparte:");
        for (texto, url) in &r.sources {
            bloque.push_str(&format!("\n- {texto} — {url}"));
        }
        // Por unidades UTF-16: un surrogate suelto se conserva.
        let mut u = text.to_utf16();
        u.extend(bloque.encode_utf16());
        text = Text::from_utf16(&u);
    }
    Lectura {
        id: id.into(),
        text,
        generating: r.generating,
        completion_kind: r.completion_kind,
        quiescence_ms: r.quiescence_ms,
        model_label: r.model_label,
        user_text: r.user_text,
        fuentes_href: r.source_links,
        html: r.html,
        error: r.problem,
    }
}

pub fn entrega(a: AnswerFile) -> Entrega {
    Entrega {
        origen: match a.origin {
            Origin::Image => "imagen",
            Origin::Download => "descarga",
        },
        nombre: a.name,
        archivo: a.file.map_err(|p| match p {
            FileProblem::TooMany => archivos::MOTIVO_TOPE,
            FileProblem::OutOfTime => archivos::MOTIVO_TIEMPO_RESPUESTA,
            FileProblem::NotDelivered => archivos::MOTIVO_NO_ENTREGO,
            FileProblem::TooBig => archivos::MOTIVO_GRANDE,
            FileProblem::NotStarted => archivos::MOTIVO_NO_EMPEZO,
            FileProblem::NotFinished => archivos::MOTIVO_NO_TERMINO,
        }),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn las_fuentes_aparte_van_al_final_del_texto() {
        let r = Reading {
            // Un surrogate suelto llega igual.
            text: Text::from_utf16(&[0x61, 0xD800]),
            sources: vec![
                ("Una".into(), "https://x.test/1".into()),
                ("Otra".into(), "https://x.test/2".into()),
            ],
            ..Default::default()
        };
        let mut esperado = vec![0x61, 0xD800];
        esperado.extend("\n\nFuentes que la página muestra aparte:\n- Una — https://x.test/1\n- Otra — https://x.test/2".encode_utf16());
        assert_eq!(lectura("grok", r).text.to_utf16(), esperado);
        assert!(
            lectura("grok", Reading::default())
                .text
                .to_utf16()
                .is_empty()
        );
    }

    #[test]
    fn cada_archivo_que_no_se_guardo_dice_su_motivo() {
        let de = |p| {
            entrega(AnswerFile {
                origin: Origin::Image,
                name: "x".into(),
                file: Err(p),
            })
        };
        for (p, texto) in [
            (
                FileProblem::TooMany,
                "pasó el tope de 12 archivos por respuesta",
            ),
            (
                FileProblem::OutOfTime,
                "se acabó el tiempo de captura de esta respuesta (90 s)",
            ),
            (FileProblem::NotDelivered, "la página no entregó el archivo"),
            (FileProblem::TooBig, "pesa más de 25 MB"),
            (
                FileProblem::NotStarted,
                "la página no empezó la descarga en 10 s",
            ),
            (FileProblem::NotFinished, "la descarga no terminó en 30 s"),
        ] {
            let e = de(p);
            assert_eq!((e.origen, e.archivo), ("imagen", Err(texto)));
        }
        let e = entrega(AnswerFile {
            origin: Origin::Download,
            name: "a.pdf".into(),
            file: Ok("a".into()),
        });
        assert_eq!(
            (e.origen, e.nombre.as_str(), e.archivo),
            ("descarga", "a.pdf", Ok("a".into()))
        );
        assert_eq!(chatcog::MAX_FILES, archivos::TOPE_ARCHIVOS);
    }
}

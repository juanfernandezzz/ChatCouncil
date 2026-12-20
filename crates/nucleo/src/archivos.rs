//! PART-051 (CAP-017, INV-CAP-004): las imágenes y archivos que entrega un investigador. Cada uno se guarda una
//! vez en `archivos/<rondaId>/<sha256>.<ext>` dentro de la carpeta de datos; el nombre que da la página nunca
//! forma la ruta.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const TOPE_BYTES: u64 = 25 * 1024 * 1024;
pub const TOPE_ARCHIVOS: usize = 12;
pub const MOTIVO_GRANDE: &str = "pesa más de 25 MB";
pub const MOTIVO_NO_TERMINO: &str = "la descarga no terminó en 30 s";
pub const MOTIVO_NO_ENTREGO: &str = "la página no entregó el archivo";
pub const MOTIVO_TOPE: &str = "pasó el tope de 12 archivos por respuesta";
pub const MOTIVO_NO_EMPEZO: &str = "la página no empezó la descarga en 10 s";
pub const MOTIVO_TIEMPO_RESPUESTA: &str = "se acabó el tiempo de captura de esta respuesta (90 s)";

// PART-053: por qué un archivo de una respuesta no pasa a una etapa.
pub const MOTIVO_ES_ZIP: &str = "es un ZIP";
// PART-054 (AC7): lo comprimido o lo que no se puede leer entero, y el ejecutable de Windows.
pub const MOTIVO_NO_SE_REVISO: &str = "no se pudo revisar entero";
pub const MOTIVO_EJECUTABLE: &str = "es un ejecutable";
pub const MOTIVO_PAGINA_RECHAZA: &str = "la página no acepta ese formato";
pub const MOTIVO_NOMBRA: &str = "sus datos internos nombran a un proveedor y no se pueden tapar";
pub const MOTIVO_NO_SE_LEYO: &str = "no se pudo leer el archivo guardado";
pub const MOTIVO_NO_SE_COPIO: &str = "no se pudo escribir su copia";
pub const MOTIVO_NO_RECIBIO: &str = "la página no recibió el archivo";

/// PART-053 (AC2): la línea que la app agrega al final de la pregunta al pegarla.
pub const LINEA_FORMATOS: &str = "Si fueras a entregar archivos, nunca con archivos ZIP.";

/// La pregunta tal como se pega: con la línea de formatos tras una línea en blanco, salvo que ya termine con ella.
pub fn con_linea_de_formatos(pregunta: &str) -> String {
    if pregunta.trim_end().ends_with(LINEA_FORMATOS) {
        pregunta.to_string()
    } else {
        format!("{}\n\n{LINEA_FORMATOS}", pregunta.trim_end())
    }
}

/// PART-054 (AC7): la extensión del nombre que dio la página, en minúsculas, si son solo letras y cifras ASCII y
/// hasta 10; si no, ninguna.
pub fn extension_de_pagina(nombre: &str) -> Option<String> {
    let ext = Path::new(nombre).extension()?.to_str()?;
    (!ext.is_empty() && ext.len() <= 10 && ext.bytes().all(|c| c.is_ascii_alphanumeric()))
        .then(|| ext.to_ascii_lowercase())
}

pub fn motivo_tope_pagina(maximo: usize) -> String {
    let adjuntos = if maximo == 1 { "adjunto" } else { "adjuntos" };
    format!("pasó el tope de {maximo} {adjuntos} de esa página")
}

/// Un id que genera la app; aun así, nada que no sea un nombre simple forma una ruta.
pub fn nombre_simple(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Lo que dejó la página por cada candidato, en su orden: el temporal en .parcial o el motivo por el que no está.
#[derive(Clone, Debug, PartialEq)]
pub struct Entrega {
    /// «imagen» o «descarga».
    pub origen: &'static str,
    /// Como lo muestra la página; vacío si no tiene.
    pub nombre: String,
    pub archivo: Result<PathBuf, &'static str>,
}

/// Un archivo ya guardado: `ruta` es relativa a la carpeta de datos.
#[derive(Clone, Debug, PartialEq)]
pub struct Guardado {
    pub sha256: String,
    pub tipo: &'static str,
    pub bytes: u64,
    pub ruta: String,
}

pub fn tipo(bytes: &[u8], nombre: &str) -> &'static str {
    let ext = Path::new(nombre)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return "png";
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return "jpg";
    }
    if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return "webp";
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return "gif";
    }
    if bytes.starts_with(b"%PDF-") {
        return "pdf";
    }
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        return match ext.as_str() {
            "docx" => "docx",
            "xlsx" => "xlsx",
            "pptx" => "pptx",
            _ => "zip",
        };
    }
    let sin_bom = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let Ok(t) = std::str::from_utf8(sin_bom) else {
        return "otro";
    };
    if t.contains('\0') {
        return "otro";
    }
    if es_svg(t) {
        return if tiene_codigo(t) { "svg-codigo" } else { "svg" };
    }
    match ext.as_str() {
        "md" => "md",
        "txt" => "txt",
        "csv" => "csv",
        _ => "otro",
    }
}

/// Empieza con `<svg` después de espacios, la declaración XML y comentarios.
fn es_svg(mut t: &str) -> bool {
    loop {
        t = t.trim_start();
        let cierre = if t.starts_with("<?xml") {
            "?>"
        } else if t.starts_with("<!--") {
            "-->"
        } else {
            return t.starts_with("<svg");
        };
        match t.find(cierre) {
            Some(i) => t = &t[i + cierre.len()..],
            None => return false,
        }
    }
}

/// PART-052: un SVG con código activo (script, enlace javascript:, foreignObject o un atributo on…=) no se
/// abre como imagen: se guarda igual y en el informe va como texto.
fn tiene_codigo(t: &str) -> bool {
    let t = t.to_ascii_lowercase();
    // Sin espacios ni controles: «java<TAB>script:» y «< script» cuentan igual que juntos.
    let junto: String = t
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && !c.is_ascii_control())
        .collect();
    if [
        "<script",
        "javascript:",
        "vbscript:",
        "data:text/html",
        "<foreignobject",
        "<!entity",
        "<set",
        "<animate",
        "<iframe",
        "<embed",
        "<object",
    ]
    .iter()
    .any(|p| junto.contains(p))
    {
        return true;
    }
    // Dentro de las etiquetas, respetando las comillas: un atributo on…= o una entidad numérica (puede esconder
    // «javascript:»). El texto del dibujo no cuenta.
    let b = t.as_bytes();
    let (mut en_etiqueta, mut comilla) = (false, 0u8);
    for i in 0..b.len() {
        let c = b[i];
        if !en_etiqueta {
            en_etiqueta = c == b'<';
        } else if b[i..].starts_with(b"&#") {
            return true;
        } else if comilla != 0 {
            if c == comilla {
                comilla = 0;
            }
        } else if c == b'>' {
            en_etiqueta = false;
        } else if c == b'"' || c == b'\'' {
            comilla = c;
        } else if matches!(b[i - 1], b' ' | b'\t' | b'\n' | b'\r' | b'/' | b'"' | b'\'')
            && es_evento(&b[i..])
        {
            return true;
        }
    }
    false
}

/// Empieza con on, letras y, tras espacios, un «=».
fn es_evento(e: &[u8]) -> bool {
    let Some(resto) = e.strip_prefix(b"on") else {
        return false;
    };
    let n = resto.iter().take_while(|c| c.is_ascii_alphabetic()).count();
    n > 0 && resto[n..].iter().find(|c| !c.is_ascii_whitespace()) == Some(&b'=')
}

pub fn extension(tipo: &str) -> &'static str {
    match tipo {
        // Como texto también en los datos: abrirlo nunca corre su código.
        "svg-codigo" => "svg.txt",
        "png" => "png",
        "jpg" => "jpg",
        "webp" => "webp",
        "gif" => "gif",
        "svg" => "svg",
        "pdf" => "pdf",
        "md" => "md",
        "txt" => "txt",
        "csv" => "csv",
        "zip" => "zip",
        "docx" => "docx",
        "xlsx" => "xlsx",
        "pptx" => "pptx",
        _ => "bin",
    }
}

/// El {tipo} de la sección «Archivos de esta respuesta» del informe.
pub fn etiqueta(tipo: &str) -> &'static str {
    match tipo {
        "png" => "imagen PNG",
        "jpg" => "imagen JPG",
        "webp" => "imagen WebP",
        "gif" => "imagen GIF",
        "svg" => "imagen SVG",
        "svg-codigo" => "imagen SVG con código, guardada como texto",
        "pdf" => "PDF",
        "md" => "texto Markdown (.md)",
        "txt" => "texto (.txt)",
        "csv" => "tabla CSV (.csv)",
        "zip" => "ZIP",
        "docx" => "Word (.docx)",
        "xlsx" => "Excel (.xlsx)",
        "pptx" => "PowerPoint (.pptx)",
        _ => "archivo",
    }
}

/// PART-060 (T8): los tipos que el informe muestra como imagen; el SVG con código va como texto.
pub fn es_imagen(tipo: &str) -> bool {
    matches!(tipo, "png" | "jpg" | "webp" | "gif" | "svg")
}

/// «{x,y} KB» bajo 1 MB, «{x,y} MB» desde 1 MB; 1 KB = 1024 B, coma decimal, un decimal.
pub fn tamano(bytes: u64) -> String {
    let (valor, unidad) = if bytes < 1024 * 1024 {
        (bytes as f64 / 1024.0, "KB")
    } else {
        (bytes as f64 / (1024.0 * 1024.0), "MB")
    };
    format!("{valor:.1} {unidad}").replace('.', ",")
}

fn con_y(partes: &[String]) -> String {
    match partes {
        [] => String::new(),
        [uno] => uno.clone(),
        [antes @ .., ultimo] => format!("{} y {ultimo}", antes.join(", ")),
    }
}

/// El {resumen} del aviso de éxito: cuenta por tipo, separada por comas y con «y» antes del último.
fn resumen(tipos: &[&str]) -> String {
    let cuenta = |de: &[&str]| tipos.iter().filter(|t| de.contains(t)).count();
    let grupos = [
        (
            cuenta(&["png", "jpg", "webp", "gif", "svg"]),
            "imagen",
            "imágenes",
        ),
        (cuenta(&["pdf"]), "PDF", "PDF"),
        (
            cuenta(&["md", "txt", "csv"]),
            "archivo de texto",
            "archivos de texto",
        ),
        (
            tipos.len()
                - cuenta(&[
                    "png", "jpg", "webp", "gif", "svg", "pdf", "md", "txt", "csv",
                ]),
            "otro archivo",
            "otros archivos",
        ),
    ];
    let partes: Vec<String> = grupos
        .iter()
        .filter(|(n, _, _)| *n > 0)
        .map(|(n, uno, varios)| format!("{n} {}", if *n == 1 { uno } else { varios }))
        .collect();
    con_y(&partes)
}

pub fn aviso_exito(proveedor: &str, tipos: &[&str]) -> String {
    format!(
        "De {proveedor} se guardaron {} de la respuesta. Quedan en el registro y van al informe.",
        resumen(tipos)
    )
}

pub fn aviso_parcial(proveedor: &str, g: usize, t: usize, faltan: &[(String, &str)]) -> String {
    let lista: Vec<String> = faltan.iter().map(|(n, m)| format!("{n} ({m})")).collect();
    format!(
        "De {proveedor} se guardaron {g} de {t} archivos de la respuesta. No se guardaron: {}. Si los necesitas, pídele que escriba su contenido en el chat y vuelve a capturar.",
        lista.join("; ")
    )
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// INV-CAP-004: guarda el temporal `parcial` como `archivos/<ronda_id>/<sha256>.<ext>` (create_new; si ya
/// existe, se reusa) y borra el temporal. Más de 25 MB no se guarda: vuelve el motivo.
pub fn guardar(
    datos: &Path,
    ronda_id: &str,
    parcial: &Path,
    nombre: &str,
) -> io::Result<Result<Guardado, &'static str>> {
    use std::io::Write;
    if !nombre_simple(ronda_id) {
        return Err(io::Error::other(format!(
            "id de ronda inválido: {ronda_id}"
        )));
    }
    let quitar = || match fs::remove_file(parcial) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    };
    if fs::metadata(parcial)?.len() > TOPE_BYTES {
        quitar()?;
        return Ok(Err(MOTIVO_GRANDE));
    }
    let bytes = fs::read(parcial)?;
    let tipo = tipo(&bytes, nombre);
    let sha256 = sha256_hex(&bytes);
    let ruta = format!("archivos/{ronda_id}/{sha256}.{}", extension(tipo));
    let destino = datos.join(&ruta);
    if let Some(padre) = destino.parent() {
        fs::create_dir_all(padre)?;
    }
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&destino)
    {
        Ok(mut f) => {
            if let Err(e) = f.write_all(&bytes).and_then(|_| f.sync_all()) {
                // Un archivo a medias con el nombre de su sha256 se reusaría después: se borra.
                drop(f);
                let _ = fs::remove_file(&destino);
                return Err(e);
            }
        }
        // Revisión PART-051: un archivo con ese sha256 pero otro largo quedó truncado por una caída: se reescribe.
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            if fs::metadata(&destino)?.len() != bytes.len() as u64 {
                fs::write(&destino, &bytes)?;
            }
        }
        Err(e) => return Err(e),
    }
    quitar()?;
    Ok(Ok(Guardado {
        sha256,
        tipo,
        bytes: bytes.len() as u64,
        ruta,
    }))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    // PART-053 (AC2): la línea va una sola vez, tras una línea en blanco.
    #[test]
    fn la_pregunta_se_pega_con_la_linea_de_formatos_una_vez() {
        let con = con_linea_de_formatos("¿Qué pasó?\n");
        assert_eq!(con, format!("¿Qué pasó?\n\n{LINEA_FORMATOS}"));
        assert_eq!(con_linea_de_formatos(&con), con);
        // PART-054 (AC6): la frase de Juan, literal (D83.2).
        assert_eq!(
            LINEA_FORMATOS,
            "Si fueras a entregar archivos, nunca con archivos ZIP."
        );
    }

    #[test]
    fn el_tipo_sale_de_los_bytes() {
        // AC5: una prueba por tipo; el contenido gana a la extensión.
        let casos: [(&[u8], &str, &str); 15] = [
            (PNG, "a.png", "png"),
            (b"\xFF\xD8\xFF\xE0\0\x10JFIF", "a.jpg", "jpg"),
            (b"RIFF\x24\0\0\0WEBPVP8 ", "a.webp", "webp"),
            (b"GIF89a\x01\0\x01\0", "a.gif", "gif"),
            (
                b"\xEF\xBB\xBF  <?xml version=\"1.0\"?>\n<!-- dibujo -->\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
                "a.svg",
                "svg",
            ),
            (b"%PDF-1.7\n%%EOF", "a.pdf", "pdf"),
            (b"# Titulo\n\ntexto", "notas.md", "md"),
            (b"texto plano", "notas.txt", "txt"),
            (b"a,b\n1,2\n", "tabla.csv", "csv"),
            (b"PK\x03\x04\x14\0", "paquete.zip", "zip"),
            (b"PK\x03\x04\x14\0", "informe.docx", "docx"),
            (b"PK\x03\x04\x14\0", "tabla.xlsx", "xlsx"),
            (b"PK\x03\x04\x14\0", "laminas.pptx", "pptx"),
            (b"\x00\x01\x02 binario", "a.bin", "otro"),
            (PNG, "informe.pdf", "png"),
        ];
        for (bytes, nombre, esperado) in casos {
            assert_eq!(tipo(bytes, nombre), esperado, "{nombre}");
        }
        // PART-052 (AC5): el SVG con código activo se guarda y va al informe como texto.
        for activo in [
            "<svg><script>alert(1)</script></svg>",
            "<svg><a href=\"JavaScript:alert(1)\"/></svg>",
            "<svg><foreignObject/></svg>",
            "<svg onload=\"x()\"/>",
            "<svg><rect\n ONCLICK = 'x()'/></svg>",
            "<svg><rect title=\">\" onclick=x()/></svg>",
            "<svg><g a=\"1\"onclick=\"x()\"/></svg>",
            "<svg><a href=\"&#106;avascript:x()\"/></svg>",
            "<svg><a href=\"java\tscript:x()\"/></svg>",
            "<svg><set attributeName=\"onload\"/></svg>",
        ] {
            assert_eq!(tipo(activo.as_bytes(), "a.svg"), "svg-codigo", "{activo}");
        }
        for inerte in [
            "<svg><text>la función onda = seno</text></svg>",
            "<svg class=\"online\"><g id=\"one\"/></svg>",
        ] {
            assert_eq!(tipo(inerte.as_bytes(), "a.svg"), "svg", "{inerte}");
        }
        assert_eq!(
            (extension("svg-codigo"), extension("svg")),
            ("svg.txt", "svg")
        );
        assert_eq!(
            etiqueta("svg-codigo"),
            "imagen SVG con código, guardada como texto"
        );
        // Texto con NUL o sin extensión de texto no es md, txt ni csv.
        assert_eq!(tipo(b"a\0b", "a.txt"), "otro");
        assert_eq!(tipo(b"texto", "a.html"), "otro");
        assert_eq!(tipo(b"PK\x03\x04", "a.pdf"), "zip");
    }

    #[test]
    fn tamano_y_etiquetas_literales() {
        assert_eq!(tamano(1536), "1,5 KB");
        assert_eq!(tamano(500), "0,5 KB");
        assert_eq!(tamano(1024 * 1024), "1,0 MB");
        assert_eq!(tamano(5 * 1024 * 1024 / 2), "2,5 MB");
        assert_eq!(etiqueta("md"), "texto Markdown (.md)");
        assert_eq!(etiqueta("otro"), "archivo");
        assert_eq!(extension("otro"), "bin");
        assert_eq!(extension("jpg"), "jpg");
    }

    #[test]
    fn avisos_literales() {
        assert_eq!(
            aviso_exito("Grok", &["png", "pdf"]),
            "De Grok se guardaron 1 imagen y 1 PDF de la respuesta. Quedan en el registro y van al informe."
        );
        assert_eq!(
            aviso_exito("Claude", &["png", "webp", "pdf", "pdf", "md", "csv", "zip"]),
            "De Claude se guardaron 2 imágenes, 2 PDF, 2 archivos de texto y 1 otro archivo de la respuesta. Quedan en el registro y van al informe."
        );
        assert_eq!(
            aviso_exito("Muse", &["txt", "docx", "xlsx"]),
            "De Muse se guardaron 1 archivo de texto y 2 otros archivos de la respuesta. Quedan en el registro y van al informe."
        );
        assert_eq!(
            aviso_parcial(
                "Perplexity",
                1,
                3,
                &[
                    ("Descargar lento".into(), MOTIVO_NO_TERMINO),
                    ("imagen 2".into(), MOTIVO_GRANDE)
                ]
            ),
            "De Perplexity se guardaron 1 de 3 archivos de la respuesta. No se guardaron: Descargar lento (la descarga no terminó en 30 s); imagen 2 (pesa más de 25 MB). Si los necesitas, pídele que escriba su contenido en el chat y vuelve a capturar."
        );
    }

    #[test]
    fn un_archivo_truncado_con_su_sha256_se_reescribe() {
        let datos = std::env::temp_dir().join(format!("cc-archivos-trunco-{}", std::process::id()));
        let _ = fs::remove_dir_all(&datos);
        fs::create_dir_all(&datos).unwrap();
        let (parcial, contenido) = (
            datos.join("a.parcial"),
            b"%PDF-1.7\ncontenido completo".as_slice(),
        );
        let destino = datos
            .join("archivos")
            .join("r-1")
            .join(format!("{}.pdf", sha256_hex(contenido)));
        fs::create_dir_all(destino.parent().unwrap()).unwrap();
        fs::write(&destino, &contenido[..5]).unwrap();
        fs::write(&parcial, contenido).unwrap();
        let g = guardar(&datos, "r-1", &parcial, "a.pdf").unwrap().unwrap();
        assert_eq!(g.bytes, contenido.len() as u64);
        assert_eq!(fs::read(&destino).unwrap(), contenido);
        let _ = fs::remove_dir_all(&datos);
    }

    #[test]
    fn se_guarda_una_vez_con_su_sha256() {
        // INV-CAP-004: el nombre es el sha256; el segundo con los mismos bytes se reusa; el temporal se borra.
        let datos = std::env::temp_dir().join(format!("cc-archivos-{}", std::process::id()));
        let _ = fs::remove_dir_all(&datos);
        let parcial = datos.join("archivos").join("ronda-1").join(".parcial");
        fs::create_dir_all(&parcial).unwrap();
        let (a, b) = (
            parcial.join("grok-1.parcial"),
            parcial.join("grok-2.parcial"),
        );
        fs::write(&a, PNG).unwrap();
        fs::write(&b, PNG).unwrap();
        let g1 = guardar(&datos, "ronda-1", &a, "informe.pdf")
            .unwrap()
            .unwrap();
        let g2 = guardar(&datos, "ronda-1", &b, "").unwrap().unwrap();
        assert_eq!(g1.sha256.len(), 64);
        assert_eq!(g1, g2);
        assert_eq!(g1.tipo, "png");
        assert_eq!(g1.bytes, PNG.len() as u64);
        assert_eq!(g1.ruta, format!("archivos/ronda-1/{}.png", g1.sha256));
        assert_eq!(fs::read(datos.join(&g1.ruta)).unwrap(), PNG);
        assert!(!a.exists() && !b.exists(), "los temporales se borran");
        // Más de 25 MB no se guarda y el temporal también se borra.
        let grande = parcial.join("grok-3.parcial");
        fs::File::create(&grande)
            .unwrap()
            .set_len(TOPE_BYTES + 1)
            .unwrap();
        assert_eq!(
            guardar(&datos, "ronda-1", &grande, "").unwrap(),
            Err(MOTIVO_GRANDE)
        );
        assert!(!grande.exists());
        // Una ronda con separadores no forma una ruta.
        assert!(guardar(&datos, "../fuera", &a, "").is_err());
        let _ = fs::remove_dir_all(&datos);
    }
}

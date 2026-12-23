//! PDF del informe con typst como librería (ADR-0003): Markdown -> marcado typst -> PDF Carta (612 x 792 pt).
//!
//! Todo texto del Markdown entra a typst como literal de cadena: lo escribió un modelo y nunca se interpreta como
//! marcado ni como código (INV-INF-002). El HTML crudo se ve escrito y las imágenes se escriben como texto: ninguna
//! dirección se pide. La excepción son las imágenes del redactor que el informe copió a su subcarpeta (INF-016).

use chatcog::Text;
use nucleo::puerta::Pdf;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::sync::OnceLock;
use typst::diag::{FileError, FileResult, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

/// Fuentes incrustadas: solo las que el informe usa. Libertinus Serif (SIL OFL 1.1) para el texto y DejaVu Sans Mono
/// (licencia Bitstream Vera, redistribución libre) para el código. Copias idénticas de typst-assets 0.15.1, en su
/// mismo orden, con sus licencias en `fuentes/` (D23).
const FUENTES_USADAS: [&[u8]; 10] = [
    include_bytes!("../fuentes/LibertinusSerif-Regular.otf"),
    include_bytes!("../fuentes/LibertinusSerif-Bold.otf"),
    include_bytes!("../fuentes/LibertinusSerif-Italic.otf"),
    include_bytes!("../fuentes/LibertinusSerif-BoldItalic.otf"),
    include_bytes!("../fuentes/LibertinusSerif-Semibold.otf"),
    include_bytes!("../fuentes/LibertinusSerif-SemiboldItalic.otf"),
    include_bytes!("../fuentes/DejaVuSansMono-Bold.ttf"),
    include_bytes!("../fuentes/DejaVuSansMono-BoldOblique.ttf"),
    include_bytes!("../fuentes/DejaVuSansMono-Oblique.ttf"),
    include_bytes!("../fuentes/DejaVuSansMono.ttf"),
];

/// Cuántos bytes de fuentes incrusta (para medir el peso que suman al binario).
pub fn bytes_de_fuentes() -> usize {
    FUENTES_USADAS.iter().map(|b| b.len()).sum()
}

struct Fijos {
    biblioteca: LazyHash<Library>,
    libro: LazyHash<FontBook>,
    fuentes: Vec<Font>,
}

fn fijos() -> &'static Fijos {
    static F: OnceLock<Fijos> = OnceLock::new();
    F.get_or_init(|| {
        let fuentes: Vec<Font> = FUENTES_USADAS
            .iter()
            .filter_map(|&b| Font::new(Bytes::new(b), 0))
            .collect();
        Fijos {
            biblioteca: LazyHash::new(Library::default()),
            libro: LazyHash::new(FontBook::from_fonts(&fuentes)),
            fuentes,
        }
    })
}

struct Mundo {
    id: FileId,
    fuente: Source,
    /// PART-060 (INF-016): las imágenes del redactor junto al PDF, por su ruta en el documento.
    imagenes: HashMap<String, Bytes>,
}

impl World for Mundo {
    fn library(&self) -> &LazyHash<Library> {
        &fijos().biblioteca
    }
    fn book(&self) -> &LazyHash<FontBook> {
        &fijos().libro
    }
    fn main(&self) -> FileId {
        self.id
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.id {
            Ok(self.fuente.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }
    // Ningún archivo del disco ni de la red: el documento solo contiene lo que se le arma, y las imágenes del
    // redactor que compilar() ya leyó.
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.imagenes
            .get(id.vpath().get_without_slash())
            .cloned()
            .ok_or(FileError::AccessDenied)
    }
    fn font(&self, index: usize) -> Option<Font> {
        fijos().fuentes.get(index).cloned()
    }
    fn today(&self, _: Option<typst::foundations::Duration>) -> Option<Datetime> {
        None
    }
}

const PREAMBULO: &str = r##"#set page(paper: "us-letter", margin: 2cm, footer: context [
  #set text(8pt, fill: rgb("#666666"))
  #align(center)[ChatCouncil · página #counter(page).display() de #counter(page).final().first()]
])
#set text(font: ("Libertinus Serif", "DejaVu Sans Mono"), size: 11pt, fill: rgb("#1a1a1a"), lang: "es")
#set par(justify: true, leading: 0.65em)
#show raw: set text(font: "DejaVu Sans Mono", size: 9pt)
#show raw.where(block: true): it => block(width: 100%, fill: rgb("#f0f0f0"), inset: 6pt, it)
#show heading.where(level: 1): it => block(below: 0.6em, width: 100%, stroke: (bottom: 1.5pt), inset: (bottom: 4pt), text(20pt, it.body))
#show heading.where(level: 2): it => block(above: 1.4em, below: 0.6em, width: 100%, stroke: (bottom: 0.5pt + rgb("#bbbbbb")), inset: (bottom: 3pt), text(14pt, it.body))
#show heading.where(level: 3): it => block(above: 1.1em, below: 0.5em, text(12pt, it.body))
#set table(inset: 5pt, stroke: 0.5pt + rgb("#bbbbbb"))
#show table: set text(9.5pt)
"##;

/// Un texto como literal de cadena typst: entre comillas, con `\` y `"` escapados. Dentro de una cadena nada se
/// interpreta, así que un `#` o un `$` del modelo se ven tal cual.
fn literal(s: &str, fuera: &mut String) {
    fuera.push('"');
    for c in s.chars() {
        match c {
            '\\' => fuera.push_str("\\\\"),
            '"' => fuera.push_str("\\\""),
            '\r' => {}
            c => fuera.push(c),
        }
    }
    fuera.push('"');
}

fn texto(s: &str, fuera: &mut String) {
    fuera.push('#');
    literal(s, fuera);
}

/// Solo http, https y mailto son clicables en el PDF; cualquier otro esquema que escriba un modelo queda como
/// texto (revisión PART-008).
fn clicable(url: &str) -> bool {
    let u = url.trim_start().to_ascii_lowercase();
    ["http://", "https://", "mailto:"]
        .iter()
        .any(|p| u.starts_with(p))
}

/// PART-060 (INF-016): una imagen de la subcarpeta del redactor junto al PDF, por su nombre exacto. Ninguna otra
/// dirección del texto se lee del disco ni de la red.
fn imagen_del_redactor(carpeta: &Path, dir: &str) -> Option<Vec<u8>> {
    let nombre = dir
        .strip_prefix(nucleo::informe::SUBCARPETA_REDACTOR)?
        .strip_prefix('/')?;
    let ext = nombre.rsplit_once('.')?.1.to_ascii_lowercase();
    if nombre.contains(['/', '\\', ':'])
        || nombre.starts_with('.')
        || !matches!(ext.as_str(), "png" | "jpg" | "webp" | "gif" | "svg")
    {
        return None;
    }
    std::fs::read(
        carpeta
            .join(nucleo::informe::SUBCARPETA_REDACTOR)
            .join(nombre),
    )
    .ok()
}

/// Markdown a marcado typst. Los saltos simples son líneas sueltas, como en la Unity (`breaks: true`).
pub fn a_typst(markdown: &str) -> String {
    a_typst_con(markdown, &mut |_| false)
}

/// `incrustar` dice qué imágenes entran al PDF; las demás se escriben como texto.
fn a_typst_con(markdown: &str, incrustar: &mut dyn FnMut(&str) -> bool) -> String {
    let mut o = String::with_capacity(markdown.len() * 2 + 1024);
    o.push_str(PREAMBULO);
    let opciones = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let mut imagen: Option<(String, String)> = None; // (dirección, texto alternativo)
    let mut codigo: Option<String> = None;
    for e in Parser::new_ext(markdown, opciones) {
        if let Some((_, alt)) = imagen.as_mut() {
            match &e {
                Event::Text(t) | Event::Code(t) => alt.push_str(t),
                Event::End(TagEnd::Image) => {
                    let (dir, alt) = imagen.take().unwrap();
                    if incrustar(&dir) {
                        // El «;» cierra la llamada: lo que sigue no se lee como sus argumentos.
                        o.push_str("#image(");
                        literal(&dir, &mut o);
                        o.push_str(");");
                        continue;
                    }
                    let escrito = if alt.is_empty() {
                        dir
                    } else {
                        format!("{alt}: {dir}")
                    };
                    texto(&escrito, &mut o);
                }
                _ => {}
            }
            continue;
        }
        if let Some(c) = codigo.as_mut() {
            match &e {
                Event::Text(t) => c.push_str(t),
                Event::End(TagEnd::CodeBlock) => {
                    let c = codigo.take().unwrap();
                    o.push_str("#raw(");
                    literal(c.trim_end_matches('\n'), &mut o);
                    o.push_str(", block: true)\n\n");
                }
                _ => {}
            }
            continue;
        }
        match e {
            Event::Start(t) => match t {
                Tag::Paragraph => {}
                Tag::Heading { level, .. } => {
                    let _ = write!(o, "#heading(level: {})[", level as usize);
                }
                Tag::BlockQuote(_) => o.push_str(
                    "#block(width: 100%, inset: (x: 9pt, y: 5pt), fill: rgb(\"#f5f5f5\"), stroke: (left: 2pt + rgb(\"#999999\")))[",
                ),
                Tag::CodeBlock(_) => codigo = Some(String::new()),
                Tag::List(None) => o.push_str("#list("),
                Tag::List(Some(n)) => {
                    let _ = write!(o, "#enum(start: {n}, ");
                }
                Tag::Item => o.push('['),
                Tag::Table(al) => {
                    o.push_str("#table(columns: (");
                    for _ in 0..al.len().max(1) {
                        o.push_str("1fr,");
                    }
                    o.push_str("), ");
                }
                Tag::TableHead => o.push_str("table.header("),
                Tag::TableRow => {}
                Tag::TableCell => o.push('['),
                Tag::Emphasis => o.push_str("#emph["),
                Tag::Strong => o.push_str("#strong["),
                Tag::Strikethrough => o.push_str("#strike["),
                Tag::Link { dest_url, .. } if clicable(&dest_url) => {
                    o.push_str("#link(");
                    literal(&dest_url, &mut o);
                    o.push_str(")[");
                }
                Tag::Image { dest_url, .. } => imagen = Some((dest_url.to_string(), String::new())),
                _ => o.push_str("#["),
            },
            Event::End(t) => match t {
                TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::BlockQuote(_) => {
                    o.push_str(if matches!(t, TagEnd::Paragraph) { "\n\n" } else { "]\n\n" })
                }
                TagEnd::List(_) | TagEnd::Table => o.push_str(")\n\n"),
                TagEnd::Item | TagEnd::TableCell => o.push_str("],"),
                TagEnd::TableHead => o.push_str("),"),
                TagEnd::TableRow => {}
                _ => o.push(']'),
            },
            // HTML crudo: escrito, nunca insertado.
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => texto(&t, &mut o),
            Event::Code(t) => {
                o.push_str("#raw(");
                literal(&t, &mut o);
                o.push(')');
            }
            Event::SoftBreak | Event::HardBreak => o.push_str("#linebreak()"),
            Event::Rule => o.push_str("#line(length: 100%, stroke: 0.5pt)\n\n"),
            Event::InlineMath(t) | Event::DisplayMath(t) => texto(&t, &mut o),
            Event::FootnoteReference(t) => texto(&format!("[{t}]"), &mut o),
            Event::TaskListMarker(h) => texto(if h { "[x] " } else { "[ ] " }, &mut o),
        }
    }
    o
}

fn mensajes<'a>(e: impl IntoIterator<Item = &'a SourceDiagnostic>) -> String {
    e.into_iter()
        .map(|d| d.message.to_string())
        .collect::<Vec<_>>()
        .join("; ")
}

fn compilar(
    markdown: &Text,
    titulo: &str,
    carpeta: Option<&Path>,
) -> Result<typst_layout::PagedDocument, String> {
    // typst trabaja con String: un sustituto suelto se ve como U+FFFD en el PDF (el .md conserva los bytes).
    let md = markdown.to_string_lossy();
    let mut imagenes = HashMap::new();
    let mut fuente = a_typst_con(&md, &mut |dir| match carpeta
        .and_then(|c| imagen_del_redactor(c, dir))
    {
        Some(b) => {
            imagenes.insert(dir.to_string(), Bytes::new(b));
            true
        }
        None => false,
    });
    // El título va en los metadatos del PDF, como literal.
    fuente.push_str("#set document(title: ");
    literal(titulo, &mut fuente);
    fuente.push_str(
        ")
",
    );
    let id = RootedPath::new(
        VirtualRoot::Project,
        VirtualPath::new("informe.typ").map_err(|e| e.to_string())?,
    )
    .intern();
    let mundo = Mundo {
        id,
        fuente: Source::new(id, fuente),
        imagenes,
    };
    typst::compile::<typst_layout::PagedDocument>(&mundo)
        .output
        .map_err(|e| mensajes(&e))
}

/// Un pánico de typst se vuelve un error del informe: no tumba el proceso (revisión PART-008).
fn protegido<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|p| {
        let motivo = p
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| p.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        Err(format!("typst falló al armar el PDF: {motivo}"))
    })
}

/// Escribe a un temporal de la misma carpeta y le da el nombre final solo al terminar: una escritura que falla
/// no deja un PDF parcial (revisión PART-008). El nombre final nunca se pisa (INV-INF-001): el enlace duro falla
/// si ya existe. El temporal es corto para no pasar el tope de ruta (INF-009).
fn escribir_sin_parcial(
    ruta: &Path,
    escribir: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
) -> Result<(), String> {
    // shortcut: un temporal por proceso y carpeta; si se arman dos PDF a la vez en una carpeta, sumarle un contador.
    let temporal = ruta.with_file_name(format!("~{}.tmp", std::process::id()));
    let mut creado = false;
    let resultado = (|| {
        if ruta.exists() {
            return Err(std::io::ErrorKind::AlreadyExists.into());
        }
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporal)?;
        creado = true;
        escribir(&mut f)?;
        f.sync_all()?;
        drop(f);
        match std::fs::hard_link(&temporal, ruta) {
            // Un volumen sin enlaces duros (FAT, exFAT): se renombra, que ahí es lo más cercano.
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists && !ruta.exists() => {
                std::fs::rename(&temporal, ruta)
            }
            r => r,
        }
    })();
    // Solo el temporal propio: el de otra escritura en curso no se toca.
    if creado {
        let _ = std::fs::remove_file(&temporal);
    }
    resultado.map_err(|e| format!("{}: {e}", ruta.display()))
}

/// El PDF del informe en memoria.
pub fn pdf_bytes(markdown: &Text, titulo: &str) -> Result<Vec<u8>, String> {
    pdf_bytes_en(markdown, titulo, None)
}

/// Con `carpeta`, la del PDF: sus imágenes del redactor entran al documento.
fn pdf_bytes_en(markdown: &Text, titulo: &str, carpeta: Option<&Path>) -> Result<Vec<u8>, String> {
    protegido(|| {
        let documento = compilar(markdown, titulo, carpeta)?;
        typst_pdf::pdf(&documento, &typst_pdf::PdfOptions::default()).map_err(|e| mensajes(&e))
    })
}

/// El puerto PDF del núcleo con typst. Un PDF que ya existe no se pisa: es un dato de investigación.
pub struct PdfTypst;

impl Pdf for PdfTypst {
    fn generar(&self, markdown: &Text, ruta_pdf: &Path, titulo: &str) -> Result<(), String> {
        // PART-060 (INF-016): con las imágenes del redactor; si una no se deja leer como imagen, el PDF sale sin ellas.
        let bytes = pdf_bytes_en(markdown, titulo, ruta_pdf.parent())
            .or_else(|_| pdf_bytes(markdown, titulo))?;
        escribir_sin_parcial(ruta_pdf, |f| f.write_all(&bytes))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::path::PathBuf;

    fn informe_real() -> Text {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/investigacion/2026-11-10-alternativas-ui");
        let md = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.extension().is_some_and(|x| x == "md"))
            .expect("el informe de docs/investigacion");
        Text::from(std::fs::read_to_string(md).unwrap())
    }

    fn carpeta(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("informe-pdf-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    // INF-014: cada página mide 612 x 792 pt.
    #[test]
    fn informe_cada_pagina_es_carta() {
        let doc = compilar(&informe_real(), "Informe", None).unwrap();
        assert!(
            doc.pages().len() > 1,
            "el informe real ocupa varias páginas"
        );
        for (i, p) in doc.pages().iter().enumerate() {
            let t = p.frame.size();
            assert_eq!(
                (t.x.to_pt().round(), t.y.to_pt().round()),
                (612.0, 792.0),
                "página {}",
                i + 1
            );
        }
        let pdf = pdf_bytes(&informe_real(), "Informe").unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        let marcas = pdf.windows(9).filter(|w| *w == b"/MediaBox").count();
        assert_eq!(
            marcas,
            doc.pages().len(),
            "una /MediaBox por página en el PDF"
        );
    }

    // INV-INF-002: el HTML y las imágenes que escribió un modelo se ven escritos; ni se insertan ni se piden.
    // `file()` del mundo niega todo: si el marcado se interpretara, la compilación fallaría.
    #[test]
    fn informe_html_imagenes_y_codigo_typst_del_modelo_se_escriben() {
        let md = "# Título #import \"@preview/x:1.0.0\": *\n\n<img src=\"http://127.0.0.1:9/x.png\"> y <script>alert(1)</script>\n\n\
                  ![gráfico](http://127.0.0.1:9/g.png)\n\n#image(\"/etc/passwd\") $ x^2 $ `#raw` \\ \"comillas\" @ref <lab>\n\n\
                  | a | b |\n|---|---|\n| #read(\"/x\") | 2 |\n\n```\n#include \"/x\"\n```\n\n- uno\n- dos\n\n1. tres\n";
        let tipo = a_typst(md);
        assert!(
            !tipo.contains("#image(\"/etc"),
            "la dirección del modelo no es una llamada"
        );
        pdf_bytes(&Text::from(md.to_string()), "t").expect("compila: nada se interpretó");
    }

    fn imagenes_en(doc: &typst_layout::PagedDocument) -> usize {
        fn en(f: &typst::layout::Frame) -> usize {
            f.items()
                .map(|(_, i)| match i {
                    typst::layout::FrameItem::Image(..) => 1,
                    typst::layout::FrameItem::Group(g) => en(&g.frame),
                    _ => 0,
                })
                .sum()
        }
        doc.pages().iter().map(|p| en(&p.frame)).sum()
    }

    // PART-060 (INF-016): la imagen del redactor copiada junto al PDF queda incrustada; sin el archivo, o con otra
    // dirección, va como texto.
    #[test]
    fn la_imagen_del_redactor_queda_incrustada_en_el_pdf() {
        const PNG: [u8; 70] = [
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78,
            0xda, 0x63, 0x64, 0x60, 0xf8, 0x5f, 0x0f, 0x00, 0x02, 0x87, 0x01, 0x80, 0xeb, 0x47,
            0xba, 0x92, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];
        let d = carpeta("redactor");
        let md = Text::from(
            "#### Archivos del redactor\n\n- GLM — 1.png: imagen PNG, 0,1 KB\n![GLM — 1.png](<redactor/GLM — 1.png>)\n- GLM — 2.zip: ZIP, 1,0 KB\n",
        );
        // Las imágenes del PDF: los XObject de imagen que escribe krilla.
        let es_imagen = |b: &[u8]| String::from_utf8_lossy(b).matches("/Image").count();
        let sin = pdf_bytes_en(&md, "t", Some(&d)).unwrap();
        std::fs::create_dir_all(d.join("redactor")).unwrap();
        std::fs::write(d.join("redactor").join("GLM — 1.png"), PNG).unwrap();
        assert_eq!(imagenes_en(&compilar(&md, "t", Some(&d)).unwrap()), 1);
        assert_eq!(imagenes_en(&compilar(&md, "t", None).unwrap()), 0);
        let otra = Text::from(
            "![x](<redactor/../redactor/GLM — 1.png>) ![y](</redactor/GLM — 1.png>) ![z](<redactor/GLM — 2.zip>)",
        );
        assert_eq!(imagenes_en(&compilar(&otra, "t", Some(&d)).unwrap()), 0);
        PdfTypst.generar(&md, &d.join("informe.pdf"), "t").unwrap();
        let con = std::fs::read(d.join("informe.pdf")).unwrap();
        let directo = pdf_bytes_en(&md, "t", Some(&d)).expect("el PDF con la imagen se exporta");
        assert!(
            es_imagen(&con) > es_imagen(&sin) && es_imagen(&directo) == es_imagen(&con),
            "la imagen va incrustada en el PDF: {} con, {} directo, {} sin",
            es_imagen(&con),
            es_imagen(&directo),
            es_imagen(&sin)
        );
    }

    // Un sustituto suelto (WTF-8) no rompe el PDF.
    #[test]
    fn informe_un_sustituto_suelto_no_rompe_el_pdf() {
        let mut u: Vec<u16> = "antes ".encode_utf16().collect();
        u.push(0xD800);
        u.extend(" después".encode_utf16());
        let t = Text::from_utf16(&u);
        assert!(t.as_str().is_none());
        assert!(pdf_bytes(&t, "t").is_ok());
    }

    // INV-INF-001: un PDF que ya existe no se pisa.
    #[test]
    fn informe_un_pdf_existente_no_se_pisa() {
        let d = carpeta("existente");
        let ruta = d.join("a.pdf");
        std::fs::write(&ruta, b"dato de investigacion").unwrap();
        let r = PdfTypst.generar(&Text::from("# hola".to_string()), &ruta, "t");
        assert!(r.is_err());
        assert_eq!(std::fs::read(&ruta).unwrap(), b"dato de investigacion");
        let nuevo = d.join("b.pdf");
        PdfTypst
            .generar(&Text::from("# hola".to_string()), &nuevo, "t")
            .unwrap();
        assert!(std::fs::read(&nuevo).unwrap().starts_with(b"%PDF-"));
        assert_eq!(
            std::fs::read_dir(&d).unwrap().count(),
            2,
            "no queda ningún temporal"
        );
    }

    /// Los procesos hijos de este proceso, contados por el sistema operativo.
    #[cfg(windows)]
    fn procesos_hijos() -> Vec<String> {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        };
        let pid = std::process::id();
        let mut hijos = Vec::new();
        // SAFETY: la foto es un handle propio que se cierra al final; PROCESSENTRY32W lleva su dwSize.
        unsafe {
            let foto = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).unwrap();
            let mut e = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut hay = Process32FirstW(foto, &mut e).is_ok();
            while hay {
                if e.th32ParentProcessID == pid {
                    let fin = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(260);
                    hijos.push(String::from_utf16_lossy(&e.szExeFile[..fin]));
                }
                hay = Process32NextW(foto, &mut e).is_ok();
            }
            let _ = CloseHandle(foto);
        }
        hijos
    }

    // PAN-014 sin panel (ADR-0003): armar el informe no crea ningún webview ni perfil.
    #[cfg(windows)]
    #[test]
    fn informe_armar_el_pdf_no_crea_webview_ni_perfil() {
        let d = carpeta("sin-panel");
        let ruta = d.join("informe.pdf");
        PdfTypst.generar(&informe_real(), &ruta, "Informe").unwrap();
        assert!(std::fs::read(&ruta).unwrap().starts_with(b"%PDF-"));
        let hijos = procesos_hijos();
        assert!(
            !hijos
                .iter()
                .any(|h| h.to_ascii_lowercase().contains("webview")),
            "procesos hijos: {hijos:?}"
        );
        let en_la_carpeta: Vec<_> = std::fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(
            en_la_carpeta,
            ["informe.pdf"],
            "ni navegador ni perfil informe-pdf"
        );
    }

    const FAMILIAS_DEL_TEXTO: &str = r#"font: ("Libertinus Serif", "DejaVu Sans Mono")"#;

    /// Los caracteres de un Markdown sin glifo en las familias que su contexto declara: el texto, Libertinus Serif
    /// y después DejaVu Sans Mono (que pone ✓ y ✗, ausentes en Libertinus); el código, DejaVu Sans Mono. typst no
    /// avisa de un glifo ausente (lo reemplaza con la fuente que encuentre o lo deja en blanco), así que se mira
    /// la cobertura en las fuentes mismas.
    fn sin_glifo(md: &str) -> Vec<(char, &'static str)> {
        let mut faltan = Vec::new();
        let mut en_bloque = false;
        for e in Parser::new_ext(md, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH) {
            let (t, familia) = match e {
                Event::Start(Tag::CodeBlock(_)) => {
                    en_bloque = true;
                    continue;
                }
                Event::End(TagEnd::CodeBlock) => {
                    en_bloque = false;
                    continue;
                }
                Event::Code(t) => (t, "código"),
                Event::Text(t) if en_bloque => (t, "código"),
                Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => (t, "texto"),
                _ => continue,
            };
            for c in t.chars().filter(|c| !c.is_whitespace() && !c.is_control()) {
                let cubre = fijos()
                    .fuentes
                    .iter()
                    .filter(|f| {
                        f.info().family == "DejaVu Sans Mono"
                            || (familia == "texto" && f.info().family == "Libertinus Serif")
                    })
                    .any(|f| f.info().coverage.contains(c as u32));
                if !cubre && !faltan.contains(&(c, familia)) {
                    faltan.push((c, familia));
                }
            }
        }
        faltan
    }

    // D20: las fuentes incrustadas cubren todo carácter del informe, en particular ✓ y ✗.
    #[test]
    fn informe_las_fuentes_cubren_todos_los_caracteres() {
        let ruta = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/datos/informe-de-una-ronda.json");
        let Some(chatcog::json::Value::Text(informe)) =
            chatcog::json::parse(&std::fs::read_to_string(ruta).unwrap())
        else {
            panic!("informe-de-una-ronda es una cadena");
        };
        assert!(
            PREAMBULO.contains(FAMILIAS_DEL_TEXTO),
            "el texto declara sus familias"
        );
        assert_eq!(sin_glifo("✓ ✗ `✓ ✗`"), vec![], "los marcadores");
        assert_eq!(
            sin_glifo(&informe.to_string_lossy()),
            vec![],
            "el informe de una ronda"
        );
        assert_eq!(
            sin_glifo(&informe_real().to_string_lossy()),
            vec![],
            "docs/investigacion"
        );
    }

    // Revisión PART-008: un pánico de typst es un error del informe, no la caída del proceso.
    #[test]
    fn informe_un_panico_de_typst_es_un_error_y_no_tumba_el_proceso() {
        let r: Result<Vec<u8>, String> = protegido(|| panic!("typst reventó"));
        assert!(r.unwrap_err().contains("typst reventó"));
    }

    // Revisión PART-008: una escritura que falla a medias no deja un PDF parcial con el nombre final.
    #[test]
    fn informe_una_escritura_fallida_no_deja_un_pdf_parcial() {
        let d = carpeta("parcial");
        let r = escribir_sin_parcial(&d.join("a.pdf"), |f| {
            f.write_all(b"%PDF-mitad")?;
            Err(std::io::Error::other("disco lleno"))
        });
        assert!(r.unwrap_err().contains("disco lleno"));
        assert_eq!(
            std::fs::read_dir(&d).unwrap().count(),
            0,
            "ni PDF parcial ni temporal"
        );
    }

    // Revisión PART-009: el temporal de otra escritura en curso no se borra.
    #[test]
    fn informe_el_temporal_de_otra_escritura_no_se_borra() {
        let d = carpeta("temporal-ajeno");
        let ajeno = d.join(format!("~{}.tmp", std::process::id()));
        std::fs::write(&ajeno, b"en curso").unwrap();
        std::fs::write(d.join("a.pdf"), b"viejo").unwrap();
        assert!(escribir_sin_parcial(&d.join("a.pdf"), |_| Ok(())).is_err());
        assert!(escribir_sin_parcial(&d.join("b.pdf"), |_| Ok(())).is_err());
        assert_eq!(std::fs::read(&ajeno).unwrap(), b"en curso");
        assert!(!d.join("b.pdf").exists());
    }

    // Revisión PART-008: solo http, https y mailto son clicables; lo demás queda como texto.
    #[test]
    fn informe_solo_http_https_y_mailto_son_clicables() {
        let t = a_typst(
            "[a](javascript:alert(1)) [b](file:///c:/x) [c](#ancla) [d](HTTPS://x.y/z) [e](http://x.y) [f](mailto:x@y.z) [g](ftp://x.y) [h](/ruta)",
        );
        assert_eq!(t.matches("#link(").count(), 3, "{t}");
        for si in ["HTTPS://x.y/z", "http://x.y", "mailto:x@y.z"] {
            assert!(t.contains(&format!("#link(\"{si}\")")), "{si}");
        }
        for letra in ["a", "b", "c", "g", "h"] {
            assert!(
                t.contains(&format!("#[#\"{letra}\"]")),
                "el texto de {letra} se conserva"
            );
        }
    }

    // Revisión PART-008: los enlaces que escribe un modelo no deben tumbar el PDF entero.
    #[test]
    fn informe_enlaces_raros_de_un_modelo_no_tumban_el_pdf() {
        let md = "[a](javascript:alert(1)) [b](file:///c:/x) [c](#ancla) [d](no es url) [e](<>) [f](/ruta) [g](mailto:x@y.z) [h](http://)
";
        pdf_bytes(&Text::from(md.to_string()), "t").expect("los enlaces raros compilan");
    }
}

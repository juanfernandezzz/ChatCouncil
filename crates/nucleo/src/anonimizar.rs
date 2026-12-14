//! PART-053: copias anónimas de los archivos de las respuestas para las etapas. Tapa lo que se puede
//! tapar sin rehacer el formato; si los datos internos nombran a un proveedor y no se pueden tapar, no hay copia.
//! Lo que se ve en los píxeles de una imagen no se revisa.

use crate::archivos::{MOTIVO_EJECUTABLE, MOTIVO_ES_ZIP, MOTIVO_NO_SE_REVISO, MOTIVO_NOMBRA};
use crate::revision_pares::{Delatores, tapar};
use flate2::read::{DeflateDecoder, ZlibDecoder};
use std::io::Read;

/// Techo de lo inflado por archivo: un archivo que lo pasa no se revisa entero, así que no tiene copia.
const TECHO_INFLADO: u64 = 64 << 20;
const TECHO_ENTRADAS: usize = 4096;

/// La copia anónima del archivo de tipo {tipo} (archivos::tipo), o el motivo por el que no pasa (PART-054, AC7):
/// sus datos internos nombran a un proveedor, no se pudo revisar entero, es un ZIP o es un ejecutable.
pub fn copia_anonima(tipo: &str, bytes: &[u8], d: &Delatores) -> Result<Vec<u8>, &'static str> {
    let entero = |c: Option<Vec<u8>>| c.ok_or(MOTIVO_NO_SE_REVISO);
    match tipo {
        "png" => entero(png(bytes, d)),
        "jpg" => entero(jpg(bytes, d)),
        "webp" => entero(webp(bytes, d)),
        "gif" => entero(gif(bytes)),
        "svg" | "svg-codigo" | "md" | "txt" | "csv" => entero(texto(bytes, d)),
        "pdf" => pdf(bytes, d),
        "docx" | "xlsx" | "pptx" => match ooxml_nombra(bytes, d) {
            Some(false) => Ok(bytes.to_vec()),
            Some(true) => Err(MOTIVO_NOMBRA),
            None => Err(MOTIVO_NO_SE_REVISO),
        },
        "zip" => Err(MOTIVO_ES_ZIP),
        _ => otro(bytes, d),
    }
}

/// PART-054 (AC7): texto UTF-8 sin NUL (con o sin BOM), que se tapa como el texto.
pub fn es_texto(b: &[u8]) -> bool {
    std::str::from_utf8(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b))
        .is_ok_and(|t| !t.contains('\0'))
}

/// Un tipo «otro»: lo que por dentro es un ZIP, un comprimido reconocido por su firma y un ejecutable de Windows
/// no pasan; el texto se tapa; un binario pasa tal cual si sus bytes no nombran a un proveedor (ASCII y UTF-16).
/// shortcut: lo comprimido dentro de un formato desconocido no se revisa (queda escrito en openspec).
fn otro(b: &[u8], d: &Delatores) -> Result<Vec<u8>, &'static str> {
    let comprimido = [
        &b"\x1F\x8B"[..],
        b"7z\xBC\xAF\x27\x1C",
        b"Rar!\x1A\x07",
        b"\xFD7zXZ\0",
    ]
    .iter()
    .any(|f| b.starts_with(f))
        || (b.starts_with(b"BZh") && b.get(3).is_some_and(|c| (b'1'..=b'9').contains(c)));
    if b.starts_with(b"PK\x03\x04") || b.starts_with(b"PK\x05\x06") {
        Err(MOTIVO_ES_ZIP)
    } else if comprimido {
        Err(MOTIVO_NO_SE_REVISO)
    } else if es_texto(b) {
        texto(b, d).ok_or(MOTIVO_NO_SE_REVISO)
    } else if b.starts_with(b"MZ") {
        Err(MOTIVO_EJECUTABLE)
    } else if nombra(b, d) {
        Err(MOTIVO_NOMBRA)
    } else {
        Ok(b.to_vec())
    }
}

/// Se quedan los trozos críticos y los de color y animación; texto, EXIF, fecha y credenciales (caBX) no.
fn png(b: &[u8], d: &Delatores) -> Option<Vec<u8>> {
    let mut out = b.get(..8).filter(|f| *f == b"\x89PNG\r\n\x1a\n")?.to_vec();
    let mut i = 8;
    while i < b.len() {
        let largo = u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize;
        let trozo = b.get(i..i.checked_add(12)?.checked_add(largo)?)?;
        let tipo = &trozo[4..8];
        let queda = tipo[0].is_ascii_uppercase()
            || matches!(
                tipo,
                b"tRNS"
                    | b"gAMA"
                    | b"cHRM"
                    | b"sRGB"
                    | b"iCCP"
                    | b"sBIT"
                    | b"pHYs"
                    | b"bKGD"
                    | b"acTL"
                    | b"fcTL"
                    | b"fdAT"
            );
        if queda && !(tipo == b"iCCP" && iccp_nombra(&trozo[8..trozo.len() - 4], d)) {
            out.extend_from_slice(trozo);
        }
        i += trozo.len();
        if tipo == b"IEND" {
            break;
        }
    }
    Some(out)
}

/// El nombre del perfil ICC o el perfil inflado nombran a un proveedor, o no se puede inflar entero.
fn iccp_nombra(icc: &[u8], d: &Delatores) -> bool {
    let Some(p) = icc.iter().position(|&c| c == 0) else {
        return true;
    };
    match icc
        .get(p + 2..)
        .and_then(|z| inflar(ZlibDecoder::new(z), &mut 0))
    {
        Some((v, true)) => nombra(&icc[..p], d) || nombra(&v, d),
        _ => true,
    }
}

/// Se quedan JFIF (APP0), el perfil de color (los APP2 «ICC_PROFILE», revisados juntos y en su lugar) y el APP14
/// «Adobe» si no nombran a un proveedor; los demás APP (EXIF, XMP, JUMBF), COM y lo que sigue al fin de la imagen no.
fn jpg(b: &[u8], d: &Delatores) -> Option<Vec<u8>> {
    if !b.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut out = vec![0xFF, 0xD8];
    // Los trozos ICC crudos, sus datos unidos (un nombre puede quedar partido entre dos) y dónde van.
    let (mut icc, mut perfil, mut lugar_icc) = (Vec::new(), Vec::new(), None);
    let mut i = 2;
    loop {
        if *b.get(i)? != 0xFF {
            return None;
        }
        let m = *b.get(i + 1)?;
        match m {
            0xFF => i += 1,
            0xD9 => {
                out.extend_from_slice(&[0xFF, 0xD9]);
                if let Some(p) = lugar_icc
                    && !nombra(&perfil, d)
                    && !nombra(&icc, d)
                {
                    out.splice(p..p, icc);
                }
                return Some(out);
            }
            0x01 | 0xD0..=0xD7 => {
                out.extend_from_slice(&[0xFF, m]);
                i += 2;
            }
            0xDA => {
                // La cabecera del scan y sus datos, hasta el próximo marcador que no sea relleno ni RST.
                let largo = u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]) as usize;
                let mut j = i + 2 + largo;
                while !(*b.get(j)? == 0xFF && !matches!(*b.get(j + 1)?, 0x00 | 0xD0..=0xD7 | 0xFF))
                {
                    j += 1;
                }
                out.extend_from_slice(&b[i..j]);
                i = j;
            }
            _ => {
                let largo = u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]) as usize;
                let seg = b.get(i..i + 2 + largo.max(2))?;
                let datos = seg.get(4..).unwrap_or_default();
                match m {
                    0xE2 if datos.starts_with(b"ICC_PROFILE\0") => {
                        lugar_icc.get_or_insert(out.len());
                        icc.extend_from_slice(seg);
                        perfil.extend_from_slice(datos.get(14..).unwrap_or_default());
                    }
                    0xEE if datos.starts_with(b"Adobe") && !nombra(datos, d) => {
                        out.extend_from_slice(seg)
                    }
                    0xE1..=0xEF | 0xFE => {}
                    _ => out.extend_from_slice(seg),
                }
                i += seg.len();
            }
        }
    }
}

/// Se quedan la imagen, el alfa, la animación y el ICC que no nombra a un proveedor; EXIF, XMP y el ICC que nombra no,
/// con sus banderas de VP8X y el tamaño RIFF al día.
fn webp(b: &[u8], d: &Delatores) -> Option<Vec<u8>> {
    if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WEBP" {
        return None;
    }
    let mut out = b[..12].to_vec();
    let (mut banderas_vp8x, mut sin_icc) = (None, false);
    let mut i = 12;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let largo = u32::from_le_bytes(b[i + 4..i + 8].try_into().ok()?) as usize;
        let fin = (i + 8).checked_add(largo)?;
        b.get(i..fin)?;
        let fin = (fin + (largo & 1)).min(b.len());
        let nombra_icc = id == b"ICCP" && nombra(&b[i + 8..i + 8 + largo], d);
        sin_icc |= nombra_icc;
        if !nombra_icc
            && matches!(
                id,
                b"VP8 " | b"VP8L" | b"VP8X" | b"ALPH" | b"ANIM" | b"ANMF" | b"ICCP"
            )
        {
            let ini = out.len();
            out.extend_from_slice(&b[i..fin]);
            if id == b"VP8X" && out.len() > ini + 8 {
                out[ini + 8] &= !0x0C;
                banderas_vp8x = Some(ini + 8);
            }
        }
        i = fin;
    }
    if let (Some(k), true) = (banderas_vp8x, sin_icc) {
        out[k] &= !0x20;
    }
    let tam = u32::try_from(out.len() - 8).ok()?;
    out[4..8].copy_from_slice(&tam.to_le_bytes());
    Some(out)
}

/// Se quedan las imágenes, el control gráfico y el bucle NETSCAPE2.0; comentarios, texto plano y XMP no.
fn gif(b: &[u8]) -> Option<Vec<u8>> {
    if !(b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a")) {
        return None;
    }
    let tabla = |f: u8| {
        if f & 0x80 != 0 {
            3usize << ((f & 7) + 1)
        } else {
            0
        }
    };
    let mut i = 13 + tabla(*b.get(10)?);
    let mut out = b.get(..i)?.to_vec();
    loop {
        match *b.get(i)? {
            0x3B => {
                out.push(0x3B);
                return Some(out);
            }
            0x21 => {
                let etiqueta = *b.get(i + 1)?;
                let fin = sub_bloques(b, i + 2)?;
                if etiqueta == 0xF9
                    || (etiqueta == 0xFF && b.get(i + 3..i + 14) == Some(b"NETSCAPE2.0"))
                {
                    out.extend_from_slice(&b[i..fin]);
                }
                i = fin;
            }
            0x2C => {
                let fin = sub_bloques(b, i + 11 + tabla(*b.get(i + 9)?))?;
                out.extend_from_slice(&b[i..fin]);
                i = fin;
            }
            _ => return None,
        }
    }
}

fn sub_bloques(b: &[u8], mut i: usize) -> Option<usize> {
    loop {
        let n = *b.get(i)? as usize;
        i += 1 + n;
        if n == 0 {
            return b.get(..i).map(|_| i);
        }
    }
}

/// Como el texto de las respuestas: los términos bloqueados quedan como ▮▮▮.
fn texto(b: &[u8], d: &Delatores) -> Option<Vec<u8>> {
    let bom = if b.starts_with(b"\xEF\xBB\xBF") { 3 } else { 0 };
    let t: Vec<u16> = std::str::from_utf8(&b[bom..])
        .ok()?
        .encode_utf16()
        .collect();
    let mut out = b[..bom].to_vec();
    out.extend_from_slice(String::from_utf16(&tapar(&t, d).0).ok()?.as_bytes());
    Some(out)
}

/// Fuera de los streams los términos ASCII se cambian por X del mismo largo, para que la tabla xref siga
/// valiendo. Un término dentro de un stream comprimido, en hex o en UTF-16 no se puede tapar así.
fn pdf(b: &[u8], d: &Delatores) -> Result<Vec<u8>, &'static str> {
    let mut out = b.to_vec();
    let (mut i, mut total) = (0, 0);
    loop {
        let (ini, fin) = siguiente_stream(b, i).unwrap_or((b.len(), b.len()));
        for (p, n) in coincidencias(&b[i..ini], d) {
            out[i + p..i + p + n].fill(b'X');
        }
        if nombra(&out[i..ini], d) || nombra_en_hex(&b[i..ini], d) {
            return Err(MOTIVO_NOMBRA);
        }
        if ini == b.len() {
            return Ok(out);
        }
        let datos = &b[ini..fin];
        let (v, entero) = inflar(ZlibDecoder::new(datos), &mut total).ok_or(MOTIVO_NO_SE_REVISO)?;
        // Un stream que no es zlib entero (XMP plano, imágenes, otros filtros) se revisa también crudo.
        if nombra(&v, d) || (!entero && (nombra(datos, d) || nombra_en_hex(datos, d))) {
            return Err(MOTIVO_NOMBRA);
        }
        i = fin;
    }
}

/// Los datos del próximo stream desde {desde}: después de «stream» y su salto de línea, hasta «endstream».
fn siguiente_stream(b: &[u8], desde: usize) -> Option<(usize, usize)> {
    let mut k = desde;
    loop {
        k += buscar(&b[k..], b"stream")?;
        let antes_end = k >= 3 && &b[k - 3..k] == b"end";
        let datos = match &b[k + 6..] {
            [b'\r', b'\n', ..] => Some(k + 8),
            [b'\n', ..] => Some(k + 7),
            _ => None,
        };
        match datos {
            Some(ini) if !antes_end => {
                let fin = largo_directo(b, k, ini).unwrap_or_else(|| {
                    ini + buscar(&b[ini..], b"endstream").unwrap_or(b.len() - ini)
                });
                return Some((ini, fin));
            }
            _ => k += 6,
        }
    }
}

/// PART-054 (AC4): el fin de los datos según un /Length directo del diccionario del stream que empieza en {k}, si
/// «endstream» está justo donde indica; con un /Length indirecto («5 0 R») o sin él, None.
fn largo_directo(b: &[u8], k: usize, ini: usize) -> Option<usize> {
    let antes = &b[k.saturating_sub(1024)..k];
    let p = antes.windows(7).rposition(|w| w == b"/Length")?;
    let resto = &antes[p + 7..];
    if buscar(resto, b"endobj").is_some() {
        return None;
    }
    let (largo, tras) = numero_pdf(resto)?;
    if numero_pdf(tras).is_some_and(|(_, r)| r.trim_ascii_start().starts_with(b"R")) {
        return None;
    }
    let fin = ini.checked_add(largo)?;
    let cola = b.get(fin..)?;
    let cola = cola.strip_prefix(b"\r").unwrap_or(cola);
    let cola = cola.strip_prefix(b"\n").unwrap_or(cola);
    cola.starts_with(b"endstream").then_some(fin)
}

/// Un entero tras espacios, y lo que sigue.
fn numero_pdf(t: &[u8]) -> Option<(usize, &[u8])> {
    let t = t.trim_ascii_start();
    let n = t.iter().take_while(|c| c.is_ascii_digit()).count();
    let v = std::str::from_utf8(&t[..n]).ok()?.parse().ok()?;
    Some((v, &t[n..]))
}

fn buscar(b: &[u8], aguja: &[u8]) -> Option<usize> {
    b.windows(aguja.len()).position(|w| w == aguja)
}

/// Las cadenas <...> en hex, decodificadas.
fn nombra_en_hex(b: &[u8], d: &Delatores) -> bool {
    let mut i = 0;
    while let Some(p) = b[i..].iter().position(|&c| c == b'<') {
        let ini = i + p + 1;
        if b.get(ini) == Some(&b'<') {
            i = ini + 1;
            continue;
        }
        let Some(largo) = b[ini..].iter().position(|&c| c == b'>') else {
            return false;
        };
        let digitos: Vec<u8> = b[ini..ini + largo]
            .iter()
            .filter(|c| !c.is_ascii_whitespace())
            .copied()
            .collect();
        if digitos.iter().all(u8::is_ascii_hexdigit) {
            let par = |c: &[u8]| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok();
            let bytes: Vec<u8> = digitos.chunks(2).filter_map(par).collect();
            if nombra(&bytes, d) {
                return true;
            }
        }
        i = ini + largo;
    }
    false
}

/// Lo inflado de un trozo y si se infló entero sin error de formato. None si el archivo pasa el techo.
fn inflar(r: impl Read, total: &mut u64) -> Option<(Vec<u8>, bool)> {
    let mut v = Vec::new();
    let entero = r
        .take(TECHO_INFLADO - *total + 1)
        .read_to_end(&mut v)
        .is_ok();
    *total += v.len() as u64;
    (*total <= TECHO_INFLADO).then_some((v, entero))
}

/// Some(true) si un nombre o el contenido de una entrada del ZIP nombra a un proveedor; None si el ZIP no
/// se puede revisar entero (roto, ZIP64, otro método, demasiadas entradas o pasa el techo).
fn ooxml_nombra(b: &[u8], d: &Delatores) -> Option<bool> {
    let le16 = |i: usize| {
        b.get(i..i + 2)
            .map(|x| u16::from_le_bytes([x[0], x[1]]) as usize)
    };
    let le32 = |i: usize| {
        b.get(i..i + 4)
            .map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize)
            .filter(|&v| v <= b.len()) // así las sumas de abajo no desbordan ni en 32 bits
    };
    let desde = b.len().saturating_sub(22 + 0xFFFF);
    let fin_cd = desde + b[desde..].windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let n = le16(fin_cd + 10)?;
    if n > TECHO_ENTRADAS {
        return None;
    }
    let (mut cd, mut total) = (le32(fin_cd + 16)?, 0);
    for _ in 0..n {
        if b.get(cd..cd + 4)? != b"PK\x01\x02" {
            return None;
        }
        let (metodo, comprimido) = (le16(cd + 10)?, le32(cd + 20)?);
        let (nl, el, cl) = (le16(cd + 28)?, le16(cd + 30)?, le16(cd + 32)?);
        let local = le32(cd + 42)?;
        let nombre = b.get(cd + 46..cd + 46 + nl)?;
        if b.get(local..local + 4)? != b"PK\x03\x04" {
            return None;
        }
        let datos = local + 30 + le16(local + 26)? + le16(local + 28)?;
        let crudo = b.get(datos..datos.checked_add(comprimido)?)?;
        let contenido = match metodo {
            0 => {
                // Las entradas sin comprimir también cuentan para el techo: pueden solaparse.
                total += crudo.len() as u64;
                if total > TECHO_INFLADO {
                    return None;
                }
                std::borrow::Cow::Borrowed(crudo)
            }
            8 => match inflar(DeflateDecoder::new(crudo), &mut total)? {
                (v, true) => std::borrow::Cow::Owned(v),
                _ => return None,
            },
            _ => return None,
        };
        let nombra_aqui = nombra(&contenido, d);
        // PART-054 (AC4): en el XML, un nombre puede quedar partido entre trozos de texto.
        let xml = nombre.ends_with(b".xml") || nombre.ends_with(b".rels");
        if nombra(nombre, d) || nombra_aqui || (xml && nombra(&sin_etiquetas(&contenido), d)) {
            return Some(true);
        }
        cd += 46 + nl + el + cl;
    }
    Some(false)
}

/// El texto de un XML sin sus etiquetas: «<w:t>Chat</w:t><w:t>GPT</w:t>» queda «ChatGPT».
fn sin_etiquetas(b: &[u8]) -> Vec<u8> {
    let mut dentro = false;
    b.iter()
        .filter(|&&c| {
            let fuera = !dentro && c != b'<';
            dentro = (dentro || c == b'<') && c != b'>';
            fuera
        })
        .copied()
        .collect()
}

/// Algún término bloqueado, en ASCII o en UTF-16 (se saltan los NUL).
fn nombra(b: &[u8], d: &Delatores) -> bool {
    !coincidencias(b, d).is_empty()
        || (b.contains(&0)
            && !coincidencias(
                &b.iter().copied().filter(|&c| c != 0).collect::<Vec<_>>(),
                d,
            )
            .is_empty())
}

/// (posición, largo) de cada término sin letra ni número ASCII a los lados, sin distinguir mayúsculas, los largos primero.
fn coincidencias(b: &[u8], d: &Delatores) -> Vec<(usize, usize)> {
    let por_largo = d.terminos();
    let (mut v, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let termino = (i == 0 || !b[i - 1].is_ascii_alphanumeric())
            .then(|| {
                por_largo.iter().find(|t| {
                    b.get(i..i + t.len())
                        .is_some_and(|w| w.eq_ignore_ascii_case(t.as_bytes()))
                        && !b.get(i + t.len()).is_some_and(u8::is_ascii_alphanumeric)
                })
            })
            .flatten();
        match termino {
            Some(t) => {
                v.push((i, t.len()));
                i += t.len();
            }
            None => i += 1,
        }
    }
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use flate2::write::{DeflateEncoder, ZlibEncoder};
    use std::io::Write;

    /// Con todos los de specs.json investigando; PART-055 prueba aparte la ronda que no los tiene a todos.
    fn copia_anonima(tipo: &str, b: &[u8]) -> Result<Vec<u8>, &'static str> {
        let ids = crate::datos::ids_de_la_ronda(crate::datos::SPECS_JSON);
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        super::copia_anonima(
            tipo,
            b,
            &Delatores::de_la_ronda(crate::datos::SPECS_JSON, &ids),
        )
    }

    /// PART-055 (AC6): en un archivo solo delatan los investigadores de la ronda.
    #[test]
    fn un_archivo_que_nombra_a_un_operador_pasa_y_uno_que_nombra_a_un_investigador_se_tapa() {
        let d = Delatores::de_la_ronda(crate::datos::SPECS_JSON, &["chatgpt", "claude"]);
        assert_eq!(
            super::copia_anonima("txt", b"Kimi y Claude", &d).unwrap(),
            "Kimi y ▮▮▮".as_bytes()
        );
        assert_eq!(
            super::copia_anonima("otro", b"  Kimi", &d),
            Ok(b"  Kimi".to_vec())
        );
        assert_eq!(
            super::copia_anonima("otro", b"  Claude", &d),
            Err(MOTIVO_NOMBRA)
        );
    }

    /// La copia, sin el motivo; las pruebas del motivo usan copia_anonima.
    fn copia(tipo: &str, b: &[u8]) -> Option<Vec<u8>> {
        copia_anonima(tipo, b).ok()
    }

    fn tiene(b: &[u8], s: &str) -> bool {
        b.windows(s.len())
            .any(|w| w.eq_ignore_ascii_case(s.as_bytes()))
    }

    fn trozo_png(tipo: &[u8; 4], datos: &[u8]) -> Vec<u8> {
        let mut v = (datos.len() as u32).to_be_bytes().to_vec();
        v.extend_from_slice(tipo);
        v.extend_from_slice(datos);
        v.extend_from_slice(&[0; 4]);
        v
    }

    #[test]
    fn png_sin_metadatos_ni_credenciales() {
        let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
        for (t, d) in [
            (b"IHDR", &b"0123456789abc"[..]),
            (b"tEXt", b"Software\0ChatGPT"),
            (b"caBX", b"c2pa OpenAI"),
            (b"IDAT", b"pixeles"),
            (b"IEND", b""),
        ] {
            b.extend(trozo_png(t, d));
        }
        let c = copia("png", &b).unwrap();
        assert!(!tiene(&c, "ChatGPT") && !tiene(&c, "OpenAI"));
        assert!(tiene(&c, "IHDR") && tiene(&c, "pixeles") && c.ends_with(&trozo_png(b"IEND", b"")));
    }

    #[test]
    fn jpg_sin_app1_ni_comentarios() {
        let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 7];
        b.extend_from_slice(b"JFIF\0");
        b.extend_from_slice(&[0xFF, 0xE1, 0, 13]);
        b.extend_from_slice(b"Exif OpenAI");
        b.extend_from_slice(&[0xFF, 0xFE, 0, 8]);
        b.extend_from_slice(b"Claude");
        b.extend_from_slice(&[0xFF, 0xDA, 0, 2]);
        b.extend_from_slice(b"datos");
        b.extend_from_slice(&[0xFF, 0xD9]);
        let c = copia("jpg", &b).unwrap();
        assert!(!tiene(&c, "OpenAI") && !tiene(&c, "Claude"));
        assert!(tiene(&c, "JFIF") && tiene(&c, "datos") && c.ends_with(&[0xFF, 0xD9]));
    }

    #[test]
    fn jpg_sin_appn_ni_lo_que_sigue_al_fin() {
        let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 7];
        b.extend_from_slice(b"JFIF\0");
        b.extend_from_slice(&[0xFF, 0xE2, 0, 20]);
        b.extend_from_slice(b"ICC_PROFILE\0Google");
        b.extend_from_slice(&[0xFF, 0xEE, 0, 7]);
        b.extend_from_slice(b"Adobe");
        b.extend_from_slice(&[0xFF, 0xDA, 0, 2]);
        b.extend_from_slice(b"scan1\xFF\x00x\xFF\xD0");
        b.extend_from_slice(&[0xFF, 0xC4, 0, 4, 1, 2]);
        b.extend_from_slice(&[0xFF, 0xDA, 0, 2]);
        b.extend_from_slice(b"scan2");
        b.extend_from_slice(&[0xFF, 0xD9]);
        b.extend_from_slice(b"\xFF\xE1\x00\x08OpenAI\xFF\xD9");
        let c = copia("jpg", &b).unwrap();
        // PART-054 (AC3): el APP14 Adobe ahora se queda; el perfil ICC que nombra a Google, no.
        assert!(!tiene(&c, "Google") && tiene(&c, "Adobe") && !tiene(&c, "OpenAI"));
        assert!(tiene(&c, "JFIF") && tiene(&c, "scan1") && tiene(&c, "scan2"));
        assert!(c.windows(6).any(|w| w == [0xFF, 0xC4, 0, 4, 1, 2]));
        assert!(c.ends_with(b"scan2\xFF\xD9"));
    }

    #[test]
    fn png_sin_el_perfil_de_color_que_nombra() {
        let con_perfil = |desc: &[u8]| {
            let mut d = b"perfil\0\0".to_vec();
            d.extend(zlib(desc));
            let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
            b.extend(trozo_png(b"IHDR", b"0123456789abc"));
            b.extend(trozo_png(b"iCCP", &d));
            b.extend(trozo_png(b"IEND", b""));
            b
        };
        let sucio = copia("png", &con_perfil(b"desc Google Pixel P3")).unwrap();
        assert!(!tiene(&sucio, "iCCP") && tiene(&sucio, "IHDR"));
        assert!(tiene(
            &copia("png", &con_perfil(b"desc Display P3")).unwrap(),
            "iCCP"
        ));
    }

    fn trozo_riff(id: &[u8; 4], datos: &[u8]) -> Vec<u8> {
        let mut v = id.to_vec();
        v.extend_from_slice(&(datos.len() as u32).to_le_bytes());
        v.extend_from_slice(datos);
        if datos.len() % 2 == 1 {
            v.push(0);
        }
        v
    }

    #[test]
    fn webp_sin_exif_ni_xmp_con_tamano_y_banderas_al_dia() {
        let mut cuerpo = b"WEBP".to_vec();
        cuerpo.extend(trozo_riff(b"VP8X", &[0x0C, 0, 0, 0, 1, 0, 0, 1, 0, 0]));
        cuerpo.extend(trozo_riff(b"VP8 ", b"imagen"));
        cuerpo.extend(trozo_riff(b"EXIF", b"Gemini"));
        cuerpo.extend(trozo_riff(b"XMP ", b"<x>Gemini</x>"));
        let mut b = b"RIFF".to_vec();
        b.extend_from_slice(&(cuerpo.len() as u32).to_le_bytes());
        b.extend(cuerpo);
        let c = copia("webp", &b).unwrap();
        assert!(!tiene(&c, "Gemini") && tiene(&c, "imagen"));
        assert_eq!(
            u32::from_le_bytes(c[4..8].try_into().unwrap()) as usize,
            c.len() - 8
        );
        assert_eq!(c[20] & 0x0C, 0, "banderas de EXIF y XMP en VP8X");
    }

    #[test]
    fn gif_sin_comentarios_ni_xmp_con_bucle() {
        let mut b = b"GIF89a".to_vec();
        b.extend_from_slice(&[1, 0, 1, 0, 0, 0, 0]);
        b.extend_from_slice(&[0x21, 0xFE, 4]);
        b.extend_from_slice(b"Grok");
        b.push(0);
        b.extend_from_slice(&[0x21, 0xFF, 11]);
        b.extend_from_slice(b"XMP DataXMP");
        b.push(4);
        b.extend_from_slice(b"Grok");
        b.push(0);
        b.extend_from_slice(&[0x21, 0xFF, 11]);
        b.extend_from_slice(b"NETSCAPE2.0");
        b.extend_from_slice(&[3, 1, 0, 0, 0]);
        b.extend_from_slice(&[0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 0x01, 0, 0x3B]);
        let c = copia("gif", &b).unwrap();
        assert!(!tiene(&c, "Grok") && tiene(&c, "NETSCAPE2.0"));
        assert!(c.ends_with(&[0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 0x01, 0, 0x3B]));
    }

    #[test]
    fn texto_tapado_como_las_respuestas() {
        let b = "\u{FEFF}Según ChatGPT y gemini, no Museo.".as_bytes();
        let c = copia("md", b).unwrap();
        assert_eq!(
            std::str::from_utf8(&c).unwrap(),
            "\u{FEFF}Según ▮▮▮ y ▮▮▮, no Museo."
        );
        assert_eq!(copia("txt", &[0xFF, 0xFE]), None, "texto que no es UTF-8");
    }

    fn zlib(datos: &[u8]) -> Vec<u8> {
        let mut e = ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(datos).unwrap();
        e.finish().unwrap()
    }

    fn pdf_con(info: &str, stream: &[u8]) -> Vec<u8> {
        let mut b = format!(
            "%PDF-1.7\n1 0 obj << {info} >> endobj\n2 0 obj << /Filter /FlateDecode >>\nstream\n"
        )
        .into_bytes();
        b.extend_from_slice(stream);
        b.extend_from_slice(b"\nendstream\nendobj\ntrailer << /Info 1 0 R >>\n%%EOF\n");
        b
    }

    #[test]
    fn pdf_tapa_sin_cambiar_el_largo() {
        let b = pdf_con(
            "/Producer (Claude) /Creator (Hecho con Mistral)",
            &zlib(b"BT (Hola) Tj ET"),
        );
        let c = copia("pdf", &b).unwrap();
        assert_eq!(c.len(), b.len(), "las tablas xref siguen valiendo");
        assert!(!tiene(&c, "Claude") && !tiene(&c, "Mistral"));
        assert!(c.windows(15).any(|w| w == b"/Producer (XXXX"));
    }

    #[test]
    fn pdf_que_nombra_dentro_de_lo_comprimido_o_en_hex_no_tiene_copia() {
        assert_eq!(
            copia(
                "pdf",
                &pdf_con("/Title (x)", &zlib(b"BT (Segun Qwen) Tj ET"))
            ),
            None
        );
        assert_eq!(
            copia(
                "pdf",
                &pdf_con("/Author <FEFF0043006C0061007500640065>", b"x")
            ),
            None
        );
        assert!(copia("pdf", &pdf_con("/Title (x)", b"\xFF\xD8 jpeg crudo")).is_some());
    }

    #[test]
    fn pdf_con_un_stream_sin_comprimir_que_nombra_no_tiene_copia() {
        let xmp = b"<x:xmpmeta><xmp:CreatorTool>Claude</xmp:CreatorTool></x:xmpmeta>";
        assert_eq!(copia("pdf", &pdf_con("/Title (x)", xmp)), None);
    }

    fn zip(entradas: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let (mut b, mut cd) = (Vec::new(), Vec::new());
        for (nombre, datos, comprimir) in entradas {
            let crudo = if *comprimir {
                let mut e = DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                e.write_all(datos).unwrap();
                e.finish().unwrap()
            } else {
                datos.to_vec()
            };
            let metodo: u16 = if *comprimir { 8 } else { 0 };
            let local = b.len() as u32;
            b.extend_from_slice(b"PK\x03\x04");
            b.extend_from_slice(&[0; 4]);
            b.extend_from_slice(&metodo.to_le_bytes());
            b.extend_from_slice(&[0; 8]);
            b.extend_from_slice(&(crudo.len() as u32).to_le_bytes());
            b.extend_from_slice(&(datos.len() as u32).to_le_bytes());
            b.extend_from_slice(&(nombre.len() as u16).to_le_bytes());
            b.extend_from_slice(&[0; 2]);
            b.extend_from_slice(nombre.as_bytes());
            b.extend_from_slice(&crudo);
            cd.extend_from_slice(b"PK\x01\x02");
            cd.extend_from_slice(&[0; 6]);
            cd.extend_from_slice(&metodo.to_le_bytes());
            cd.extend_from_slice(&[0; 8]);
            cd.extend_from_slice(&(crudo.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(datos.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(nombre.len() as u16).to_le_bytes());
            cd.extend_from_slice(&[0; 12]);
            cd.extend_from_slice(&local.to_le_bytes());
            cd.extend_from_slice(nombre.as_bytes());
        }
        let (n, ini) = (entradas.len() as u16, b.len() as u32);
        let largo = cd.len() as u32;
        b.extend(cd);
        b.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        b.extend_from_slice(&n.to_le_bytes());
        b.extend_from_slice(&n.to_le_bytes());
        b.extend_from_slice(&largo.to_le_bytes());
        b.extend_from_slice(&ini.to_le_bytes());
        b.extend_from_slice(&[0; 2]);
        b
    }

    #[test]
    fn ooxml_limpio_pasa_tal_cual_y_el_que_nombra_no() {
        let limpio = zip(&[
            ("[Content_Types].xml", b"<Types/>", false),
            ("word/document.xml", b"<w:t>Hola</w:t>", true),
        ]);
        assert_eq!(copia("docx", &limpio), Some(limpio.clone()));
        let sucio = zip(&[("docProps/app.xml", b"<Application>Kimi</Application>", true)]);
        assert_eq!(copia("pptx", &sucio), None);
        let en_el_nombre = zip(&[("xl/media/deepseek.png", b"x", false)]);
        assert_eq!(copia("xlsx", &en_el_nombre), None);
    }

    #[test]
    fn ooxml_con_demasiadas_entradas_no_tiene_copia() {
        let mut b = zip(&[("a.xml", b"<a/>", false)]);
        let n = b.len() - 22 + 10;
        b[n..n + 2].copy_from_slice(&5000u16.to_le_bytes());
        assert_eq!(copia("docx", &b), None);
    }

    #[test]
    fn ooxml_que_pasa_el_techo_sin_comprimir_no_tiene_copia() {
        let grande = vec![b'a'; (TECHO_INFLADO + 1) as usize];
        assert_eq!(copia("docx", &zip(&[("a.xml", &grande, false)])), None);
    }

    fn seg_jpg(m: u8, datos: &[u8]) -> Vec<u8> {
        let mut v = vec![0xFF, m];
        v.extend_from_slice(&((datos.len() + 2) as u16).to_be_bytes());
        v.extend_from_slice(datos);
        v
    }

    fn jpg_con(segmentos: &[Vec<u8>]) -> Vec<u8> {
        let mut b = vec![0xFF, 0xD8];
        b.extend(seg_jpg(0xE0, b"JFIF\0"));
        for s in segmentos {
            b.extend_from_slice(s);
        }
        b.extend(seg_jpg(0xDA, b""));
        b.extend_from_slice(b"datos\xFF\xD9");
        b
    }

    // PART-054 (AC3): el perfil de color (sus trozos juntos, en orden) y el APP14 Adobe se quedan si no nombran.
    #[test]
    fn jpg_conserva_el_perfil_de_color_y_adobe() {
        let icc1 = seg_jpg(0xE2, b"ICC_PROFILE\0\x01\x02desc Display");
        let icc2 = seg_jpg(0xE2, b"ICC_PROFILE\0\x02\x02 P3");
        let adobe = seg_jpg(0xEE, b"Adobe\0\x64\0\0\0\0\x01");
        let b = jpg_con(&[
            seg_jpg(0xE1, b"Exif OpenAI"),
            icc1.clone(),
            seg_jpg(0xE2, b"MPF\0\0\0"),
            icc2.clone(),
            adobe.clone(),
            seg_jpg(0xFE, b"Claude"),
        ]);
        let c = copia("jpg", &b).unwrap();
        let mut juntos = icc1;
        juntos.extend(icc2);
        assert!(
            c.windows(juntos.len()).any(|w| w == juntos),
            "los dos trozos ICC, en orden"
        );
        assert!(c.windows(adobe.len()).any(|w| w == adobe));
        assert!(!tiene(&c, "OpenAI") && !tiene(&c, "Claude") && !tiene(&c, "MPF"));
    }

    #[test]
    fn jpg_sin_el_perfil_de_color_que_nombra_aunque_vaya_partido() {
        let b = jpg_con(&[
            seg_jpg(0xE2, b"ICC_PROFILE\0\x01\x02desc Goo"),
            seg_jpg(0xE2, b"ICC_PROFILE\0\x02\x02gle Pixel"),
            seg_jpg(0xEE, b"Adobe\0\x64\0\0\0\0\x01"),
        ]);
        let c = copia("jpg", &b).unwrap();
        assert!(!tiene(&c, "ICC_PROFILE") && tiene(&c, "Adobe") && tiene(&c, "JFIF"));
    }

    // PART-054 (AC4): el ICCP de WebP que nombra se va, con su bandera 0x20 de VP8X apagada.
    #[test]
    fn webp_sin_el_perfil_de_color_que_nombra() {
        let con_perfil = |perfil: &[u8]| {
            let mut cuerpo = b"WEBP".to_vec();
            cuerpo.extend(trozo_riff(b"VP8X", &[0x20, 0, 0, 0, 1, 0, 0, 1, 0, 0]));
            cuerpo.extend(trozo_riff(b"ICCP", perfil));
            cuerpo.extend(trozo_riff(b"VP8 ", b"imagen"));
            let mut b = b"RIFF".to_vec();
            b.extend_from_slice(&(cuerpo.len() as u32).to_le_bytes());
            b.extend(cuerpo);
            b
        };
        let sucio = copia("webp", &con_perfil(b"desc Google Pixel")).unwrap();
        assert!(!tiene(&sucio, "ICCP") && tiene(&sucio, "imagen"));
        assert_eq!(sucio[20] & 0x20, 0, "bandera ICC de VP8X");
        assert_eq!(
            u32::from_le_bytes(sucio[4..8].try_into().unwrap()) as usize,
            sucio.len() - 8
        );
        let limpio = copia("webp", &con_perfil(b"desc Display P3")).unwrap();
        assert!(tiene(&limpio, "ICCP") && limpio[20] & 0x20 != 0);
    }

    // PART-054 (AC4): un nombre partido entre trozos de texto del XML también nombra.
    #[test]
    fn ooxml_con_un_nombre_partido_entre_trozos_no_tiene_copia() {
        let doc = zip(&[(
            "word/document.xml",
            b"<w:r><w:t>Chat</w:t></w:r><w:r><w:t>GPT dijo</w:t></w:r>",
            true,
        )]);
        assert_eq!(copia("docx", &doc), None);
        let rels = zip(&[("_rels/.rels", b"<R><T>Gem</T><T>ini</T></R>", false)]);
        assert_eq!(copia("xlsx", &rels), None);
    }

    // PART-054 (AC4): con un /Length directo, un «endstream» dentro de los datos no corta el stream.
    #[test]
    fn pdf_lee_el_stream_entero_con_su_length_directo() {
        let datos = b"abc endstream Claude xyz";
        let con = |largo: &str| {
            let mut b = format!("%PDF-1.7\n1 0 obj << /Length {largo} >>\nstream\n").into_bytes();
            b.extend_from_slice(datos);
            b.extend_from_slice(b"\nendstream\nendobj\n%%EOF\n");
            b
        };
        assert_eq!(copia("pdf", &con(&datos.len().to_string())), None);
        assert!(
            copia("pdf", &con("5 0 R")).is_some(),
            "con /Length indirecto, como hoy"
        );
    }

    // PART-054 (AC7, D85, D87): sin lista de formatos. Antes un SVG con código y un tipo «otro» no pasaban; ahora
    // pasan tapados o, si son binarios, solo si no nombran. No pasan el ZIP, lo comprimido y el ejecutable.
    #[test]
    fn todo_pasa_salvo_el_zip_lo_comprimido_y_el_ejecutable() {
        use crate::archivos::{
            MOTIVO_EJECUTABLE, MOTIVO_ES_ZIP, MOTIVO_NO_SE_REVISO, MOTIVO_NOMBRA,
        };
        assert_eq!(copia_anonima("zip", b"PK\x03\x04"), Err(MOTIVO_ES_ZIP));
        assert_eq!(copia_anonima("otro", b"PK\x05\x06"), Err(MOTIVO_ES_ZIP));
        for firma in [
            &b"\x1F\x8B\x08\0"[..],
            b"7z\xBC\xAF\x27\x1C\0",
            b"Rar!\x1A\x07\0",
            b"BZh91AY&SY",
            b"\xFD7zXZ\0\0",
        ] {
            assert_eq!(
                copia_anonima("otro", firma),
                Err(MOTIVO_NO_SE_REVISO),
                "{firma:?}"
            );
        }
        assert_eq!(
            copia_anonima("otro", b"MZ\x90\0\x03\0\0\0\x04\0\0\0\xFF\xFF"),
            Err(MOTIVO_EJECUTABLE)
        );
        assert_eq!(
            copia_anonima("otro", "<p>Según ChatGPT</p>".as_bytes()).unwrap(),
            "<p>Según ▮▮▮</p>".as_bytes()
        );
        assert_eq!(
            copia_anonima("svg-codigo", b"<svg><script>Claude()</script></svg>").unwrap(),
            "<svg><script>▮▮▮()</script></svg>".as_bytes()
        );
        assert_eq!(
            copia_anonima("otro", b"\0\x01\xFE binario").unwrap(),
            b"\0\x01\xFE binario"
        );
        assert_eq!(
            copia_anonima("otro", b"\0\x01\xFE OpenAI"),
            Err(MOTIVO_NOMBRA)
        );
        assert_eq!(
            copia_anonima("otro", b"\xFE\0C\0l\0a\0u\0d\0e\0"),
            Err(MOTIVO_NOMBRA),
            "UTF-16"
        );
        let mut muchas = zip(&[("a.xml", b"<a/>", false)]);
        let n = muchas.len() - 22 + 10;
        muchas[n..n + 2].copy_from_slice(&5000u16.to_le_bytes());
        assert_eq!(copia_anonima("docx", &muchas), Err(MOTIVO_NO_SE_REVISO));
        assert_eq!(
            copia_anonima("pdf", &pdf_con("/Title (x)", &zlib(b"Segun Qwen"))),
            Err(MOTIVO_NOMBRA)
        );
    }
}

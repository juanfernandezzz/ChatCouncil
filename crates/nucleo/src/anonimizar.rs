//! PART-053: copias anónimas de los archivos de las respuestas para las etapas. Tapa lo que se puede
//! tapar sin rehacer el formato; si los datos internos nombran a un proveedor y no se pueden tapar, no hay copia.
//! Lo que se ve en los píxeles de una imagen no se revisa.

use crate::revision_pares::{TERMINOS_BLOQUEADOS, tapar};
use flate2::read::{DeflateDecoder, ZlibDecoder};
use std::io::Read;

/// Techo de lo inflado por archivo: un archivo que lo pasa no se revisa entero, así que no tiene copia.
const TECHO_INFLADO: u64 = 64 << 20;
const TECHO_ENTRADAS: usize = 4096;

/// La copia anónima del archivo de tipo {tipo} (archivos::tipo), o None si no se puede tapar.
pub fn copia_anonima(tipo: &str, bytes: &[u8]) -> Option<Vec<u8>> {
    match tipo {
        "png" => png(bytes),
        "jpg" => jpg(bytes),
        "webp" => webp(bytes),
        "gif" => gif(bytes),
        "svg" | "md" | "txt" | "csv" => texto(bytes),
        "pdf" => pdf(bytes),
        "docx" | "xlsx" | "pptx" => (!ooxml_nombra(bytes)?).then(|| bytes.to_vec()),
        _ => None,
    }
}

/// Se quedan los trozos críticos y los de color y animación; texto, EXIF, fecha y credenciales (caBX) no.
fn png(b: &[u8]) -> Option<Vec<u8>> {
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
        if queda && !(tipo == b"iCCP" && iccp_nombra(&trozo[8..trozo.len() - 4])) {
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
fn iccp_nombra(d: &[u8]) -> bool {
    let Some(p) = d.iter().position(|&c| c == 0) else {
        return true;
    };
    match d
        .get(p + 2..)
        .and_then(|z| inflar(ZlibDecoder::new(z), &mut 0))
    {
        Some((v, true)) => nombra(&d[..p]) || nombra(&v),
        _ => true,
    }
}

/// Se queda JFIF (APP0); APP1 a APP15 (EXIF, XMP, ICC, Adobe, JUMBF), COM y lo que sigue al fin de la imagen no.
fn jpg(b: &[u8]) -> Option<Vec<u8>> {
    if !b.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut out = vec![0xFF, 0xD8];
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
                let queda = match m {
                    0xE0 => true,
                    0xE1..=0xEF | 0xFE => false,
                    _ => true,
                };
                if queda {
                    out.extend_from_slice(seg);
                }
                i += seg.len();
            }
        }
    }
}

/// Se quedan la imagen, el alfa, la animación y el ICC; EXIF y XMP no, con sus banderas de VP8X y el tamaño RIFF al día.
fn webp(b: &[u8]) -> Option<Vec<u8>> {
    if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WEBP" {
        return None;
    }
    let mut out = b[..12].to_vec();
    let mut i = 12;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let largo = u32::from_le_bytes(b[i + 4..i + 8].try_into().ok()?) as usize;
        let fin = (i + 8).checked_add(largo)?;
        b.get(i..fin)?;
        let fin = (fin + (largo & 1)).min(b.len());
        if matches!(
            id,
            b"VP8 " | b"VP8L" | b"VP8X" | b"ALPH" | b"ANIM" | b"ANMF" | b"ICCP"
        ) {
            let ini = out.len();
            out.extend_from_slice(&b[i..fin]);
            if let (b"VP8X", Some(banderas)) = (id, out.get_mut(ini + 8)) {
                *banderas &= !0x0C;
            }
        }
        i = fin;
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
fn texto(b: &[u8]) -> Option<Vec<u8>> {
    let bom = if b.starts_with(b"\xEF\xBB\xBF") { 3 } else { 0 };
    let t: Vec<u16> = std::str::from_utf8(&b[bom..])
        .ok()?
        .encode_utf16()
        .collect();
    let mut out = b[..bom].to_vec();
    out.extend_from_slice(String::from_utf16(&tapar(&t).0).ok()?.as_bytes());
    Some(out)
}

/// Fuera de los streams los términos ASCII se cambian por X del mismo largo, para que la tabla xref siga
/// valiendo. Un término dentro de un stream comprimido, en hex o en UTF-16 no se puede tapar así.
fn pdf(b: &[u8]) -> Option<Vec<u8>> {
    let mut out = b.to_vec();
    let (mut i, mut total) = (0, 0);
    loop {
        let (ini, fin) = siguiente_stream(b, i).unwrap_or((b.len(), b.len()));
        for (p, n) in coincidencias(&b[i..ini]) {
            out[i + p..i + p + n].fill(b'X');
        }
        if nombra(&out[i..ini]) || nombra_en_hex(&b[i..ini]) {
            return None;
        }
        if ini == b.len() {
            return Some(out);
        }
        let datos = &b[ini..fin];
        let (v, entero) = inflar(ZlibDecoder::new(datos), &mut total)?;
        // Un stream que no es zlib entero (XMP plano, imágenes, otros filtros) se revisa también crudo.
        if nombra(&v) || (!entero && (nombra(datos) || nombra_en_hex(datos))) {
            return None;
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
                let fin = ini + buscar(&b[ini..], b"endstream").unwrap_or(b.len() - ini);
                return Some((ini, fin));
            }
            _ => k += 6,
        }
    }
}

fn buscar(b: &[u8], aguja: &[u8]) -> Option<usize> {
    b.windows(aguja.len()).position(|w| w == aguja)
}

/// Las cadenas <...> en hex, decodificadas.
fn nombra_en_hex(b: &[u8]) -> bool {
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
            if nombra(&bytes) {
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
fn ooxml_nombra(b: &[u8]) -> Option<bool> {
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
        let nombra_aqui = match metodo {
            0 => {
                // Las entradas sin comprimir también cuentan para el techo: pueden solaparse.
                total += crudo.len() as u64;
                if total > TECHO_INFLADO {
                    return None;
                }
                nombra(crudo)
            }
            8 => match inflar(DeflateDecoder::new(crudo), &mut total)? {
                (v, true) => nombra(&v),
                _ => return None,
            },
            _ => return None,
        };
        if nombra(nombre) || nombra_aqui {
            return Some(true);
        }
        cd += 46 + nl + el + cl;
    }
    Some(false)
}

/// Algún término bloqueado, en ASCII o en UTF-16 (se saltan los NUL).
fn nombra(b: &[u8]) -> bool {
    !coincidencias(b).is_empty()
        || (b.contains(&0)
            && !coincidencias(&b.iter().copied().filter(|&c| c != 0).collect::<Vec<_>>())
                .is_empty())
}

/// (posición, largo) de cada término sin letra ni número ASCII a los lados, sin distinguir mayúsculas, los largos primero.
fn coincidencias(b: &[u8]) -> Vec<(usize, usize)> {
    let mut por_largo = TERMINOS_BLOQUEADOS;
    por_largo.sort_by_key(|x| std::cmp::Reverse(x.len()));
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
        let c = copia_anonima("png", &b).unwrap();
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
        let c = copia_anonima("jpg", &b).unwrap();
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
        let c = copia_anonima("jpg", &b).unwrap();
        assert!(!tiene(&c, "Google") && !tiene(&c, "Adobe") && !tiene(&c, "OpenAI"));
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
        let sucio = copia_anonima("png", &con_perfil(b"desc Google Pixel P3")).unwrap();
        assert!(!tiene(&sucio, "iCCP") && tiene(&sucio, "IHDR"));
        assert!(tiene(
            &copia_anonima("png", &con_perfil(b"desc Display P3")).unwrap(),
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
        let c = copia_anonima("webp", &b).unwrap();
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
        let c = copia_anonima("gif", &b).unwrap();
        assert!(!tiene(&c, "Grok") && tiene(&c, "NETSCAPE2.0"));
        assert!(c.ends_with(&[0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 0x01, 0, 0x3B]));
    }

    #[test]
    fn texto_tapado_como_las_respuestas() {
        let b = "\u{FEFF}Según ChatGPT y gemini, no Museo.".as_bytes();
        let c = copia_anonima("md", b).unwrap();
        assert_eq!(
            std::str::from_utf8(&c).unwrap(),
            "\u{FEFF}Según ▮▮▮ y ▮▮▮, no Museo."
        );
        assert_eq!(
            copia_anonima("txt", &[0xFF, 0xFE]),
            None,
            "texto que no es UTF-8"
        );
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
        let c = copia_anonima("pdf", &b).unwrap();
        assert_eq!(c.len(), b.len(), "las tablas xref siguen valiendo");
        assert!(!tiene(&c, "Claude") && !tiene(&c, "Mistral"));
        assert!(c.windows(15).any(|w| w == b"/Producer (XXXX"));
    }

    #[test]
    fn pdf_que_nombra_dentro_de_lo_comprimido_o_en_hex_no_tiene_copia() {
        assert_eq!(
            copia_anonima(
                "pdf",
                &pdf_con("/Title (x)", &zlib(b"BT (Segun Qwen) Tj ET"))
            ),
            None
        );
        assert_eq!(
            copia_anonima(
                "pdf",
                &pdf_con("/Author <FEFF0043006C0061007500640065>", b"x")
            ),
            None
        );
        assert!(copia_anonima("pdf", &pdf_con("/Title (x)", b"\xFF\xD8 jpeg crudo")).is_some());
    }

    #[test]
    fn pdf_con_un_stream_sin_comprimir_que_nombra_no_tiene_copia() {
        let xmp = b"<x:xmpmeta><xmp:CreatorTool>Claude</xmp:CreatorTool></x:xmpmeta>";
        assert_eq!(copia_anonima("pdf", &pdf_con("/Title (x)", xmp)), None);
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
        assert_eq!(copia_anonima("docx", &limpio), Some(limpio.clone()));
        let sucio = zip(&[("docProps/app.xml", b"<Application>Kimi</Application>", true)]);
        assert_eq!(copia_anonima("pptx", &sucio), None);
        let en_el_nombre = zip(&[("xl/media/deepseek.png", b"x", false)]);
        assert_eq!(copia_anonima("xlsx", &en_el_nombre), None);
    }

    #[test]
    fn ooxml_con_demasiadas_entradas_no_tiene_copia() {
        let mut b = zip(&[("a.xml", b"<a/>", false)]);
        let n = b.len() - 22 + 10;
        b[n..n + 2].copy_from_slice(&5000u16.to_le_bytes());
        assert_eq!(copia_anonima("docx", &b), None);
    }

    #[test]
    fn ooxml_que_pasa_el_techo_sin_comprimir_no_tiene_copia() {
        let grande = vec![b'a'; (TECHO_INFLADO + 1) as usize];
        assert_eq!(
            copia_anonima("docx", &zip(&[("a.xml", &grande, false)])),
            None
        );
    }

    #[test]
    fn zip_y_desconocidos_no_tienen_copia() {
        assert_eq!(copia_anonima("zip", b"PK\x03\x04"), None);
        assert_eq!(copia_anonima("svg-codigo", b"<svg/>"), None);
        assert_eq!(copia_anonima("bin", b"x"), None);
    }
}

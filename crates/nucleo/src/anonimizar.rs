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
/// no pasan; el texto se tapa; un binario pasa tal cual si nada legible en sus bytes nombra a un proveedor.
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
    } else if nombra_en_binario(b, d) {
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
/// valiendo. PART-058 (AC3): un stream sin /Filter se tapa igual, y uno C2PA (/Subtype /application#2Fc2pa) se llena
/// de ceros, tenga o no filtro. Un término dentro de un stream comprimido, en hex o en UTF-16 no se puede tapar así.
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
        // El diccionario del stream: desde su «N 0 obj» hasta «stream».
        let dic = &b[i..ini];
        let dic = &dic[dic.windows(3).rposition(|w| w == b"obj").unwrap_or(0)..];
        if dic
            .windows(18)
            .any(|w| w.eq_ignore_ascii_case(b"application#2Fc2pa"))
        {
            out[ini..fin].fill(0);
            i = fin;
            continue;
        }
        if buscar(dic, b"/Filter").is_none() {
            for (p, n) in coincidencias(&b[ini..fin], d) {
                out[ini + p..ini + p + n].fill(b'X');
            }
        }
        let datos = &out[ini..fin];
        // PART-057: /ASCII85Decode (ReportLab, el de ChatGPT y Grok) se decodifica antes de inflar.
        let a85 = ascii85(datos);
        let fuente = a85.as_deref().unwrap_or(datos);
        let (v, entero) =
            inflar(ZlibDecoder::new(fuente), &mut total).ok_or(MOTIVO_NO_SE_REVISO)?;
        // Un stream que no es zlib entero (XMP plano, imágenes, otros filtros) se revisa también crudo.
        if nombra_en_binario(&v, d)
            || (!entero && (nombra_en_binario(fuente, d) || nombra_en_hex(datos, d)))
        {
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

/// PART-057 (AC1): los datos de un stream /ASCII85Decode (terminan en «~>»), decodificados; None si no lo son.
fn ascii85(b: &[u8]) -> Option<Vec<u8>> {
    let t = b.trim_ascii().strip_suffix(b"~>")?;
    let t = t.strip_prefix(b"<~").unwrap_or(t);
    let (mut out, mut grupo, mut n) = (Vec::with_capacity(t.len() / 5 * 4 + 4), 0u64, 0);
    for &c in t {
        match c {
            b'z' if n == 0 => out.extend_from_slice(&[0; 4]),
            b'!'..=b'u' => {
                grupo = grupo * 85 + u64::from(c - b'!');
                n += 1;
                if n == 5 {
                    out.extend_from_slice(&u32::try_from(grupo).ok()?.to_be_bytes());
                    (grupo, n) = (0, 0);
                }
            }
            c if c.is_ascii_whitespace() => {}
            _ => return None,
        }
    }
    match n {
        0 => {}
        1 => return None,
        _ => {
            for _ in n..5 {
                grupo = grupo * 85 + 84;
            }
            out.extend_from_slice(&u32::try_from(grupo).ok()?.to_be_bytes()[..n - 1]);
        }
    }
    Some(out)
}

fn imprimible(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n') || c.is_ascii_graphic()
}

/// PART-057 (AC2): en bytes que no son texto (un binario desconocido, un stream de PDF) un término de 5 caracteres o
/// más cuenta siempre y uno más corto solo dentro de un tramo de al menos 8 imprimibles, en ASCII o en UTF-16 (el
/// patrón con sus ceros, LE o BE). Una sola pasada: cada byte se mira contra los términos que empiezan con él.
/// shortcut: un término con letras no ASCII se busca solo en UTF-8; si alguno llega a specs.json, sumar su UTF-16.
fn nombra_en_binario(b: &[u8], d: &Delatores) -> bool {
    let terminos: Vec<&[u8]> = d.terminos().iter().map(|t| t.as_bytes()).collect();
    let mut por_inicial = vec![Vec::new(); 256];
    for (k, t) in terminos.iter().enumerate() {
        por_inicial[t[0].to_ascii_lowercase() as usize].push(k);
        if t[0].is_ascii_alphabetic() {
            por_inicial[t[0].to_ascii_uppercase() as usize].push(k);
        }
    }
    let alnum = |i: usize| b.get(i).is_some_and(u8::is_ascii_alphanumeric);
    for (i, &c) in b.iter().enumerate() {
        let candidatos = &por_inicial[c as usize];
        if candidatos.is_empty() || (i > 0 && alnum(i - 1)) {
            continue;
        }
        for &k in candidatos {
            let t = terminos[k];
            let n = t.len();
            if b.get(i..i + n).is_some_and(|w| w.eq_ignore_ascii_case(t)) && !alnum(i + n) {
                if n >= 5 || tramo(b, i, i + n, 1) >= 8 {
                    return true;
                }
                continue;
            }
            // UTF-16: t[0] 0 t[1] 0 … t[n-1]; el carácter de antes y el de después, sin letra ni número.
            let fin = i + 2 * n - 1;
            let es16 = t.is_ascii()
                && b.get(i..fin).is_some_and(|w| {
                    w.iter().enumerate().all(|(j, x)| {
                        if j % 2 == 1 {
                            *x == 0
                        } else {
                            x.eq_ignore_ascii_case(&t[j / 2])
                        }
                    })
                })
                && !(i >= 2 && b[i - 1] == 0 && alnum(i - 2))
                && !alnum(fin)
                && !(b.get(fin) == Some(&0) && alnum(fin + 1));
            if es16 && (n >= 5 || tramo(b, i, fin, 2) >= 8) {
                return true;
            }
        }
    }
    false
}

/// Los caracteres imprimibles seguidos alrededor de b[ini..fin], hasta 8; {paso} 2 es UTF-16 (el carácter y su cero).
fn tramo(b: &[u8], ini: usize, fin: usize, paso: usize) -> usize {
    let n = (fin - ini).div_ceil(paso);
    let (mut izq, mut der) = (ini, if paso == 2 { fin + 1 } else { fin });
    let mut total = n;
    while total < 8 && izq >= paso && imprimible(b[izq - paso]) && (paso == 1 || b[izq - 1] == 0) {
        izq -= paso;
        total += 1;
    }
    while total < 8
        && b.get(der).is_some_and(|&c| imprimible(c))
        && (paso == 1 || b.get(der + 1) == Some(&0))
    {
        der += paso;
        total += 1;
    }
    total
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
        let ids = crate::datos::ids_de_la_ronda(&crate::datos::SPECS_JSON);
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        super::copia_anonima(
            tipo,
            b,
            &Delatores::de_la_ronda(&crate::datos::SPECS_JSON, &ids),
        )
    }

    /// PART-055 (AC6): en un archivo solo delatan los investigadores de la ronda.
    #[test]
    fn un_archivo_que_nombra_a_un_operador_pasa_y_uno_que_nombra_a_un_investigador_se_tapa() {
        let d = Delatores::de_la_ronda(&crate::datos::SPECS_JSON, &["chatgpt", "claude"]);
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

    /// PART-058 (AC3): un PDF con objetos y tabla xref, para comprobar que cada posición sigue apuntando a su objeto.
    fn pdf_con_xref(objetos: &[Vec<u8>]) -> Vec<u8> {
        let mut b = b"%PDF-1.7\n".to_vec();
        let mut pos = Vec::new();
        for (k, o) in objetos.iter().enumerate() {
            pos.push(b.len());
            b.extend_from_slice(format!("{} 0 obj\n", k + 1).as_bytes());
            b.extend_from_slice(o);
            b.extend_from_slice(b"\nendobj\n");
        }
        let xref = b.len();
        b.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", pos.len() + 1).as_bytes());
        for p in &pos {
            b.extend_from_slice(format!("{p:010} 00000 n \n").as_bytes());
        }
        b.extend_from_slice(
            format!(
                "trailer << /Size {} >>\nstartxref\n{xref}\n%%EOF\n",
                pos.len() + 1
            )
            .as_bytes(),
        );
        b
    }

    fn stream_pdf(dic: &str, datos: &[u8]) -> Vec<u8> {
        let mut v = format!("<< {dic} /Length {} >>\nstream\n", datos.len()).into_bytes();
        v.extend_from_slice(datos);
        v.extend_from_slice(b"\nendstream");
        v
    }

    /// PART-058 (AC3): las credenciales C2PA (como en P5-2.pdf de ChatGPT) quedan en ceros con o sin filtro, y lo que
    /// nombra un stream sin filtro se tapa en su lugar; el largo y la tabla xref no cambian.
    #[test]
    fn pdf_con_c2pa_en_ceros_y_el_stream_sin_filtro_tapado_pasa_con_su_xref() {
        let mut c2pa = b"jumb c2pa.signature CN=OpenAI, O=OpenAI, Inc. ".to_vec();
        c2pa.extend(utf16("OpenAI"));
        let objetos = vec![
            b"<< /Type /Catalog >>".to_vec(),
            stream_pdf("/Filter /FlateDecode", &zlib(b"BT (Hola) Tj ET")),
            stream_pdf("/Type /EmbeddedFile /Subtype /application#2Fc2pa", &c2pa),
            stream_pdf(
                "/Type /EmbeddedFile /Subtype /application#2Fc2pa /Filter /FlateDecode",
                &zlib(b"manifiesto de OpenAI"),
            ),
            stream_pdf(
                "/Type /Metadata /Subtype /XML",
                b"<x:xmpmeta><xmp:CreatorTool>Hecho con ChatGPT</xmp:CreatorTool></x:xmpmeta>",
            ),
        ];
        let b = pdf_con_xref(&objetos);
        let c = copia_anonima("pdf", &b).expect("pasa");
        assert_eq!(c.len(), b.len());
        assert!(!tiene(&c, "OpenAI") && !tiene(&c, "ChatGPT"));
        assert!(!c.windows(12).any(|w| w == utf16("OpenAI")), "UTF-16");
        assert!(tiene(&c, "Hecho con XXXXXXX"));
        let mut i = 0;
        while let Some((ini, fin)) = siguiente_stream(&c, i) {
            let (v, _) = inflar(ZlibDecoder::new(&c[ini..fin]), &mut 0).unwrap();
            assert!(!tiene(&v, "OpenAI"), "inflado");
            i = fin;
        }
        let xref = String::from_utf8_lossy(&c[buscar(&c, b"xref\n").unwrap()..]).into_owned();
        let posiciones: Vec<usize> = xref
            .lines()
            .filter(|l| l.ends_with(" n "))
            .map(|l| l[..10].parse().unwrap())
            .collect();
        assert_eq!(posiciones.len(), objetos.len());
        for (k, p) in posiciones.iter().enumerate() {
            assert!(
                c[*p..].starts_with(format!("{} 0 obj", k + 1).as_bytes()),
                "objeto {}",
                k + 1
            );
        }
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
            // PART-058 (AC3): con /Filter, porque un stream sin filtro ahora se tapa en su lugar.
            let mut b =
                format!("%PDF-1.7\n1 0 obj << /Filter /FlateDecode /Length {largo} >>\nstream\n")
                    .into_bytes();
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

    // PART-057 (AC2): en un binario y en los bytes de un stream de PDF, un término de 5 caracteres o más cuenta
    // siempre; uno más corto, solo en un tramo de al menos 8 imprimibles; el UTF-16 se busca con sus ceros.
    fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    fn entre_no_imprimibles(medio: &[u8]) -> Vec<u8> {
        [&b"\x00\x01\xFE\x80"[..], medio, b"\x81\xFF\x02\x00"].concat()
    }

    #[test]
    fn binario_con_un_nombre_legible_no_pasa_y_tres_letras_sueltas_si() {
        use crate::archivos::MOTIVO_NOMBRA;
        let otro = |medio: &[u8]| copia_anonima("otro", &entre_no_imprimibles(medio));
        assert_eq!(otro(b"Creado con ChatGPT"), Err(MOTIVO_NOMBRA));
        assert_eq!(
            otro(&utf16("Creado con ChatGPT")),
            Err(MOTIVO_NOMBRA),
            "UTF-16LE"
        );
        assert_eq!(otro(b"ChatGPT"), Err(MOTIVO_NOMBRA));
        assert_eq!(otro(&utf16("ChatGPT")), Err(MOTIVO_NOMBRA), "UTF-16LE");
        assert_eq!(otro(b"hecho GPT"), Err(MOTIVO_NOMBRA), "tramo de 9");
        assert_eq!(
            otro(&utf16("hecho GPT")),
            Err(MOTIVO_NOMBRA),
            "tramo de 9 en UTF-16"
        );
        // Revisión de PART-057: un texto que no es UTF-8 corta sus líneas con \r\n; los saltos y el tab no cortan el tramo.
        assert_eq!(
            otro(b"Modelo\r\nGrok\r\n"),
            Err(MOTIVO_NOMBRA),
            "tramo con saltos de línea"
        );
        assert_eq!(otro(b"GPT"), Ok(entre_no_imprimibles(b"GPT")));
        assert_eq!(otro(&utf16("GPT")), Ok(entre_no_imprimibles(&utf16("GPT"))));
        assert_eq!(
            otro(b"\x00G\x00P\x00T"),
            Ok(entre_no_imprimibles(b"\x00G\x00P\x00T"))
        );
    }

    #[test]
    fn pdf_con_tres_letras_en_un_stream_de_imagen_pasa_y_con_el_nombre_en_el_contenido_no() {
        let imagen = pdf_con("/Title (x)", &entre_no_imprimibles(b"GPT"));
        assert!(copia("pdf", &imagen).is_some(), "stream de imagen crudo");
        let inflada = pdf_con("/Title (x)", &zlib(&entre_no_imprimibles(b"GPT")));
        assert!(copia("pdf", &inflada).is_some(), "stream de imagen inflado");
        assert_eq!(
            copia("pdf", &pdf_con("/Title (x)", &zlib(b"BT (ChatGPT) Tj ET"))),
            None
        );
        assert_eq!(
            copia("pdf", &pdf_con("/Title (x)", &zlib(b"BT (GPT) Tj ET"))),
            None,
            "tramo de 14"
        );
    }

    fn a85(b: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for c in b.chunks(4) {
            let mut x = [0u8; 4];
            x[..c.len()].copy_from_slice(c);
            let mut n = u32::from_be_bytes(x);
            let mut d = [0u8; 5];
            for k in (0..5).rev() {
                d[k] = (n % 85) as u8 + b'!';
                n /= 85;
            }
            out.extend_from_slice(&d[..c.len() + 1]);
        }
        out.extend_from_slice(b"~>");
        out
    }

    // PART-057 (AC1): ChatGPT y Grok (ReportLab) escriben la página como /ASCII85Decode /FlateDecode.
    #[test]
    fn pdf_con_el_nombre_en_un_stream_ascii85_y_flate_no_tiene_copia() {
        assert_eq!(
            copia(
                "pdf",
                &pdf_con("/Title (x)", &a85(&zlib(b"BT (ChatGPT) Tj ET")))
            ),
            None
        );
        assert!(
            copia(
                "pdf",
                &pdf_con("/Title (x)", &a85(&zlib(b"BT (Hola) Tj ET")))
            )
            .is_some()
        );
        assert_eq!(
            copia("pdf", &pdf_con("/Title (x)", &a85(b"BT (Claude) Tj ET"))),
            None,
            "solo ASCII85"
        );
    }
}

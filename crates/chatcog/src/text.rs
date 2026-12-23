//! Text that keeps everything a page can hold: UTF-8 plus lone UTF-16 surrogates (WTF-8).

use std::borrow::Cow;

/// Text as WTF-8 bytes. A surrogate pair is always joined into one character; only lone surrogates use the 3-byte
/// form ED A0..BF xx.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct Text(Vec<u8>);

/// Ordered by UTF-16 code units, like JavaScript, not by WTF-8 bytes.
impl Ord for Text {
    fn cmp(&self, otro: &Self) -> std::cmp::Ordering {
        self.unidades().cmp(otro.unidades())
    }
}

impl PartialOrd for Text {
    fn partial_cmp(&self, otro: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(otro))
    }
}

impl Text {
    /// Builds the text from UTF-16 without losing anything.
    pub fn from_utf16(unidades: &[u16]) -> Text {
        let mut t = Text::with_capacity(unidades.len());
        for r in char::decode_utf16(unidades.iter().copied()) {
            match r {
                Ok(c) => t.push_str(c.encode_utf8(&mut [0; 4])),
                Err(e) => t.empujar_suelto(e.unpaired_surrogate()),
            }
        }
        t
    }

    /// The text as `&str`, without a copy, when it has no lone surrogates.
    pub fn as_str(&self) -> Option<&str> {
        // Un surrogate en WTF-8 es UTF-8 inválido: validar alcanza para saber si hay alguno.
        std::str::from_utf8(&self.0).ok()
    }

    /// The text to show to a person: each lone surrogate becomes U+FFFD. Not for storing.
    pub fn to_string_lossy(&self) -> Cow<'_, str> {
        match self.as_str() {
            Some(s) => Cow::Borrowed(s),
            None => Cow::Owned(String::from_utf16_lossy(&self.to_utf16())),
        }
    }

    /// The UTF-16 code units.
    pub fn to_utf16(&self) -> Vec<u16> {
        let mut u = Vec::with_capacity(self.0.len());
        u.extend(self.unidades());
        u
    }

    /// The length in UTF-16 code units, without building the vector.
    pub fn len_utf16(&self) -> usize {
        self.code_points()
            .map(|c| 1 + (c >= 0x10000) as usize)
            .sum()
    }

    fn unidades(&self) -> impl Iterator<Item = u16> + '_ {
        self.code_points().flat_map(|c| {
            let par = if c >= 0x10000 {
                let c = c - 0x10000;
                [
                    Some(0xD800 | (c >> 10) as u16),
                    Some(0xDC00 | (c & 0x3FF) as u16),
                ]
            } else {
                [Some(c as u16), None]
            };
            par.into_iter().flatten()
        })
    }

    /// The code points; a lone surrogate is its own value (D800..DFFF).
    pub fn code_points(&self) -> impl Iterator<Item = u32> + '_ {
        let b = &self.0;
        let mut i = 0;
        std::iter::from_fn(move || {
            let p = *b.get(i)? as u32;
            let (largo, inicial) = match p {
                0..=0x7F => (1, p),
                0xC0..=0xDF => (2, p & 0x1F),
                0xE0..=0xEF => (3, p & 0x0F),
                _ => (4, p & 0x07),
            };
            let c = b[i + 1..i + largo]
                .iter()
                .fold(inicial, |c, &x| (c << 6) | (x as u32 & 0x3F));
            i += largo;
            Some(c)
        })
    }

    /// The WTF-8 bytes.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// An empty text with room for `n` bytes.
    pub fn with_capacity(n: usize) -> Text {
        Text(Vec::with_capacity(n))
    }

    /// Adds a string at the end.
    pub fn push_str(&mut self, s: &str) {
        self.0.extend_from_slice(s.as_bytes());
    }

    /// Adds a code point or a UTF-16 unit; a low surrogate after a lone high one joins them.
    pub fn push_code_point(&mut self, c: u32) {
        let n = self.0.len();
        if (0xDC00..=0xDFFF).contains(&c)
            && n >= 3
            && self.0[n - 3] == 0xED
            && (0xA0..=0xAF).contains(&self.0[n - 2])
        {
            let alto =
                0xD000 | ((self.0[n - 2] as u32 & 0x3F) << 6) | (self.0[n - 1] as u32 & 0x3F);
            self.0.truncate(n - 3);
            let par = 0x10000 + ((alto - 0xD800) << 10) + (c - 0xDC00);
            return self.push_str(char::from_u32(par).unwrap().encode_utf8(&mut [0; 4]));
        }
        match char::from_u32(c) {
            Some(ch) => self.push_str(ch.encode_utf8(&mut [0; 4])),
            None => self.empujar_suelto(c as u16),
        }
    }

    /// Adds another text; a lone low surrogate at its start joins a lone high one at the end of this text.
    pub fn push_text(&mut self, otro: &Text) {
        self.push_wtf8(&otro.0);
    }

    /// Like `push_text`, with a slice of a `Text` cut at a code point boundary.
    pub fn push_wtf8(&mut self, otro: &[u8]) {
        match otro.first() {
            // ED abre los puntos D000..DFFF, de 3 bytes: los surrogates sueltos están ahí.
            Some(0xED) => {
                let p = 0xD000 | ((otro[1] as u32 & 0x3F) << 6) | (otro[2] as u32 & 0x3F);
                self.push_code_point(p);
                self.0.extend_from_slice(&otro[3..]);
            }
            _ => self.0.extend_from_slice(otro),
        }
    }

    fn empujar_suelto(&mut self, s: u16) {
        let s = s as u32;
        self.0.extend_from_slice(&[
            0xE0 | (s >> 12) as u8,
            0x80 | ((s >> 6) & 0x3F) as u8,
            0x80 | (s & 0x3F) as u8,
        ]);
    }
}

/// Joins labelled answers in the given order, each one under its `=== label ===` line, with a blank line between them.
pub fn join(answers: &[(&str, &Text)]) -> Text {
    let partes: Vec<(&[u8], &[u8])> = answers
        .iter()
        .map(|(e, t)| (e.as_bytes(), t.as_bytes()))
        .collect();
    // Entre dos textos siempre hay un separador: ningún surrogate queda junto a su par y los bytes siguen en WTF-8.
    Text(chatcog_verified::join(&partes))
}

/// True when `found` is `expected` with nothing but spaces or line breaks added next to ASCII punctuation, as a page
/// does when it turns a link into a chip. Inside a `[[CC-…]]` mark nothing may be added.
pub fn only_adds_spaces(expected: &Text, found: &Text) -> bool {
    let blanco = |c: u16| c == b' ' as u16 || c == b'\n' as u16;
    // Los caracteres que no son blancos, y los blancos antes de cada uno y al final.
    let partes = |t: &Text| {
        let (mut letras, mut huecos) = (Vec::new(), vec![Vec::new()]);
        let mut unidades = t.unidades().peekable();
        while let Some(c) = unidades.next() {
            // \r\n vale \n, y el espacio duro, un espacio.
            if c == b'\r' as u16 && unidades.peek() == Some(&(b'\n' as u16)) {
                continue;
            }
            let c = if c == 0xA0 { b' ' as u16 } else { c };
            if blanco(c) {
                huecos.last_mut().expect("never empty").push(c);
            } else {
                letras.push(c);
                huecos.push(Vec::new());
            }
        }
        (letras, huecos)
    };
    let ((letras, huecos_e), (letras_l, huecos_l)) = (partes(expected), partes(found));
    if letras != letras_l {
        return false;
    }
    // Cada carácter, con el número de la marca [[CC-…]] que lo contiene (0: ninguna).
    let mut marca = vec![0usize; letras.len()];
    let buscar = |aguja: &str, desde: usize| {
        let aguja: Vec<u16> = aguja.encode_utf16().collect();
        letras[desde..]
            .windows(aguja.len())
            .position(|v| v == aguja)
            .map(|i| desde + i)
    };
    let mut i = 0;
    while let Some(a) = buscar("[[CC-", i) {
        let Some(b) = buscar("]]", a + 5) else { break };
        marca[a..b + 2].fill(a + 1);
        i = b + 2;
    }
    let puntuacion = |k: usize| {
        letras
            .get(k)
            .is_some_and(|&c| c < 128 && (c as u8).is_ascii_punctuation())
    };
    huecos_e
        .iter()
        .zip(&huecos_l)
        .enumerate()
        .all(|(k, (e, l))| {
            let mut resto = l.iter();
            let solo_agrega = e.iter().all(|c| resto.any(|d| d == c));
            let junto = (k > 0 && puntuacion(k - 1)) || puntuacion(k);
            let en_marca = k > 0 && marca[k - 1] != 0 && marca.get(k) == Some(&marca[k - 1]);
            e == l || (solo_agrega && junto && !en_marca)
        })
}

impl From<&str> for Text {
    fn from(s: &str) -> Text {
        Text(s.as_bytes().to_vec())
    }
}

impl From<String> for Text {
    fn from(s: String) -> Text {
        Text(s.into_bytes())
    }
}

impl std::fmt::Debug for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.to_string_lossy())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn ida_y_vuelta_con_surrogates_sueltos() {
        // alto suelto, par válido (😀), bajo suelto, alto al final
        let u: Vec<u16> = vec![0x61, 0xD800, 0x62, 0xD83D, 0xDE00, 0xDC00, 0xD801];
        let t = Text::from_utf16(&u);
        assert_eq!(t.to_utf16(), u);
        assert_eq!(t.as_str(), None);
        assert_eq!(t.as_bytes().len(), 1 + 3 + 1 + 4 + 3 + 3);
    }

    #[test]
    fn el_caso_comun_no_copia() {
        let s = String::from("ñandú 😀");
        let puntero = s.as_ptr();
        let t = Text::from(s);
        assert_eq!(t.as_str(), Some("ñandú 😀"));
        assert_eq!(t.as_str().unwrap().as_ptr(), puntero);
        assert!(matches!(t.to_string_lossy(), Cow::Borrowed("ñandú 😀")));
        assert_eq!(
            Text::from_utf16(&"ñandú 😀".encode_utf16().collect::<Vec<_>>()),
            t
        );
    }

    #[test]
    fn la_vista_para_mostrar_cambia_cada_suelto_por_un_fffd() {
        let t = Text::from_utf16(&[0x61, 0xD800, 0x62, 0xDC00]);
        assert_eq!(t.to_string_lossy(), "a\u{FFFD}b\u{FFFD}");
    }

    #[test]
    fn empujar_une_un_par_que_llega_partido() {
        let mut t = Text::default();
        t.push_code_point(0xD83D);
        t.push_code_point(0xDE00);
        assert_eq!(t.as_str(), Some("😀"));
    }

    #[test]
    fn join_conserva_un_surrogate_suelto() {
        let (a, b) = (
            Text::from_utf16(&[0x61, 0xD83D]),
            Text::from_utf16(&[0xDE00]),
        );
        let mut esperado: Vec<u16> = "=== P1 ===\na".encode_utf16().collect();
        esperado.push(0xD83D);
        esperado.extend("\n\n=== P2 ===\n".encode_utf16());
        esperado.push(0xDE00);
        assert_eq!(join(&[("P1", &a), ("P2", &b)]).to_utf16(), esperado);
        assert_eq!(join(&[]), Text::default());
    }

    #[test]
    fn solo_se_toleran_espacios_junto_a_la_puntuacion() {
        let ok = |a: &str, b: &str| only_adds_spaces(&a.into(), &b.into());
        assert!(ok(
            "oficial (https://x.test/c) y",
            "oficial ( https://x.test/c ) y"
        ));
        assert!(ok("a\u{A0}b\r\nc", "a b\nc"));
        assert!(!ok("oficial", "oficiel"));
        assert!(!ok("oficial (", "oficial("));
        assert!(!ok("comunicado", "comu nicado"));
        assert!(!ok("[[CC-MARCA-001-t]]", "[[CC- MARCA-001-t]]"));
    }

    #[test]
    fn el_orden_es_el_de_las_unidades_utf16_como_compare_ordinal() {
        // En bytes WTF-8 U+FF5E < 😀; en UTF-16 es al revés.
        assert!(Text::from("\u{FF5E}") > Text::from("😀"));
        assert!(Text::from_utf16(&[0xDC00]) > Text::from("😀"));
        assert!(Text::from("a") < Text::from("b"));
        assert!(Text::from("ab") > Text::from("a"));
    }
}

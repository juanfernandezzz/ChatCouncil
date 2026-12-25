//! JSON without dependencies. It reads like `JSON.parse` (a `\uXXXX` may leave a lone surrogate) and writes like
//! `JSON.stringify`.

use crate::text::Text;

/// A JSON value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Integer(i64),
    Real(f64),
    Text(Text),
    List(Vec<Value>),
    /// In order of appearance; a repeated name keeps its last value, in the position of the first.
    Object(Vec<(Text, Value)>),
}

/// Reads one whole JSON value; `None` when `JSON.parse` would reject it.
pub fn parse(s: &str) -> Option<Value> {
    let b = s.as_bytes();
    let mut i = 0;
    let v = valor(b, &mut i, 0)?;
    blancos(b, &mut i);
    (i == b.len()).then_some(v)
}

/// Tope de contenedores anidados: sin él, la recursión desborda la pila.
const HONDURA_MAXIMA: usize = 64;

fn blancos(b: &[u8], i: &mut usize) {
    while matches!(b.get(*i), Some(b' ' | b'\t' | b'\n' | b'\r')) {
        *i += 1;
    }
}

fn valor(b: &[u8], i: &mut usize, abiertos: usize) -> Option<Value> {
    blancos(b, i);
    match *b.get(*i)? {
        b'{' => objeto(b, i, abiertos),
        b'[' => lista(b, i, abiertos),
        b'"' => texto(b, i).map(Value::Text),
        b't' => palabra(b, i, b"true", Value::Bool(true)),
        b'f' => palabra(b, i, b"false", Value::Bool(false)),
        b'n' => palabra(b, i, b"null", Value::Null),
        _ => numero(b, i),
    }
}

fn objeto(b: &[u8], i: &mut usize, abiertos: usize) -> Option<Value> {
    if abiertos >= HONDURA_MAXIMA {
        return None;
    }
    let mut o: Vec<(Text, Value)> = Vec::new();
    *i += 1;
    blancos(b, i);
    if b.get(*i) == Some(&b'}') {
        *i += 1;
        return Some(Value::Object(o));
    }
    loop {
        blancos(b, i);
        if b.get(*i) != Some(&b'"') {
            return None;
        }
        let nombre = texto(b, i)?;
        blancos(b, i);
        if b.get(*i) != Some(&b':') {
            return None;
        }
        *i += 1;
        let v = valor(b, i, abiertos + 1)?;
        match o.iter_mut().find(|(n, _)| *n == nombre) {
            Some(par) => par.1 = v,
            None => o.push((nombre, v)),
        }
        blancos(b, i);
        match b.get(*i) {
            Some(b',') => *i += 1,
            Some(b'}') => {
                *i += 1;
                return Some(Value::Object(o));
            }
            _ => return None,
        }
    }
}

fn lista(b: &[u8], i: &mut usize, abiertos: usize) -> Option<Value> {
    if abiertos >= HONDURA_MAXIMA {
        return None;
    }
    let mut a = Vec::new();
    *i += 1;
    blancos(b, i);
    if b.get(*i) == Some(&b']') {
        *i += 1;
        return Some(Value::List(a));
    }
    loop {
        a.push(valor(b, i, abiertos + 1)?);
        blancos(b, i);
        match b.get(*i) {
            Some(b',') => *i += 1,
            Some(b']') => {
                *i += 1;
                return Some(Value::List(a));
            }
            _ => return None,
        }
    }
}

fn texto(b: &[u8], i: &mut usize) -> Option<Text> {
    *i += 1;
    let mut t = Text::default();
    loop {
        // Tramo sin comillas, barras ni controles: se copia de una vez (los bytes ≥ 0x80 son UTF-8 válido).
        let inicio = *i;
        while matches!(b.get(*i), Some(&c) if c != b'"' && c != b'\\' && c >= b' ') {
            *i += 1;
        }
        if *i > inicio {
            t.push_str(std::str::from_utf8(&b[inicio..*i]).ok()?);
        }
        let c = *b.get(*i)?;
        *i += 1;
        match c {
            b'"' => return Some(t),
            b'\\' => {}
            _ => return None, // carácter de control sin escapar
        }
        let e = *b.get(*i)?;
        *i += 1;
        let simple = match e {
            b'"' => '"',
            b'\\' => '\\',
            b'/' => '/',
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                let hex = b.get(*i..*i + 4)?;
                if !hex.iter().all(u8::is_ascii_hexdigit) {
                    return None;
                }
                let codigo = u32::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?;
                *i += 4;
                t.push_code_point(codigo); // un surrogate suelto queda tal cual, como en JSON.parse
                continue;
            }
            _ => return None,
        };
        t.push_code_point(simple as u32);
    }
}

fn digito(b: &[u8], i: usize) -> bool {
    b.get(i).is_some_and(u8::is_ascii_digit)
}

fn numero(b: &[u8], i: &mut usize) -> Option<Value> {
    let inicio = *i;
    if b.get(*i) == Some(&b'-') {
        *i += 1;
    }
    if b.get(*i) == Some(&b'0') {
        *i += 1;
    } else if digito(b, *i) {
        while digito(b, *i) {
            *i += 1;
        }
    } else {
        return None;
    }
    let mut entero = true;
    if b.get(*i) == Some(&b'.') {
        entero = false;
        *i += 1;
        if !digito(b, *i) {
            return None;
        }
        while digito(b, *i) {
            *i += 1;
        }
    }
    if matches!(b.get(*i), Some(b'e' | b'E')) {
        entero = false;
        *i += 1;
        if matches!(b.get(*i), Some(b'+' | b'-')) {
            *i += 1;
        }
        if !digito(b, *i) {
            return None;
        }
        while digito(b, *i) {
            *i += 1;
        }
    }
    let s = std::str::from_utf8(&b[inicio..*i]).ok()?;
    if entero && let Ok(n) = s.parse::<i64>() {
        return Some(Value::Integer(n));
    }
    s.parse::<f64>().ok().map(Value::Real)
}

fn palabra(b: &[u8], i: &mut usize, p: &[u8], v: Value) -> Option<Value> {
    if b.get(*i..*i + p.len())? != p {
        return None;
    }
    *i += p.len();
    Some(v)
}

/// Writes the text between quotes, exactly like `JSON.stringify`.
pub fn escape(t: &Text, salida: &mut Vec<u8>) {
    let b = t.as_bytes();
    salida.push(b'"');
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let corto: Option<&[u8]> = match c {
            b'"' => Some(b"\\\""),
            b'\\' => Some(b"\\\\"),
            0x08 => Some(b"\\b"),
            0x0C => Some(b"\\f"),
            b'\n' => Some(b"\\n"),
            b'\r' => Some(b"\\r"),
            b'\t' => Some(b"\\t"),
            _ => None,
        };
        if let Some(e) = corto {
            salida.extend_from_slice(e);
            i += 1;
        } else if c < 0x20 {
            salida.extend_from_slice(format!("\\u{:04x}", c).as_bytes());
            i += 1;
        } else if c == 0xED && b.get(i + 1).is_some_and(|&x| x >= 0xA0) {
            // En WTF-8 un surrogate siempre está suelto: los pares se guardan unidos.
            let s = 0xD000 | ((b[i + 1] as u32 & 0x3F) << 6) | (b[i + 2] as u32 & 0x3F);
            salida.extend_from_slice(format!("\\u{:04x}", s).as_bytes());
            i += 3;
        } else {
            salida.push(c);
            i += 1;
        }
    }
    salida.push(b'"');
}

/// Writes the value as compact JSON, like `JSON.stringify`.
pub fn write(v: &Value, salida: &mut Vec<u8>) {
    fn lista<T>(
        salida: &mut Vec<u8>,
        abre: u8,
        cierra: u8,
        l: &[T],
        uno: impl Fn(&T, &mut Vec<u8>),
    ) {
        salida.push(abre);
        for (i, x) in l.iter().enumerate() {
            if i > 0 {
                salida.push(b',');
            }
            uno(x, salida);
        }
        salida.push(cierra);
    }
    match v {
        Value::Null => salida.extend_from_slice(b"null"),
        Value::Bool(b) => salida.extend_from_slice(if *b { b"true" } else { b"false" }),
        Value::Integer(n) => salida.extend_from_slice(n.to_string().as_bytes()),
        // Como JSON.stringify: NaN e infinito no son JSON y van como null.
        Value::Real(r) if !r.is_finite() => salida.extend_from_slice(b"null"),
        Value::Real(r) => salida.extend_from_slice(r.to_string().as_bytes()),
        Value::Text(t) => escape(t, salida),
        Value::List(l) => lista(salida, b'[', b']', l, write),
        Value::Object(o) => lista(salida, b'{', b'}', o, |(k, v), s| {
            escape(k, s);
            s.push(b':');
            write(v, s);
        }),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn t(s: &str) -> Text {
        Text::from(s)
    }

    #[test]
    fn un_real_no_finito_se_escribe_null_como_json_stringify() {
        // NaN e infinito no son JSON: la página no podría leer la descripción.
        for r in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut b = Vec::new();
            write(&Value::List(vec![Value::Real(r)]), &mut b);
            assert_eq!(b, b"[null]");
        }
    }

    #[test]
    fn escribir_y_leer_dan_el_mismo_valor() {
        let suelto = Text::from_utf16(&[0x61, 0xD800, 0x62]);
        let v = Value::Object(vec![
            (
                t("a"),
                Value::List(vec![Value::Null, Value::Bool(true), Value::Integer(-3)]),
            ),
            (t("b\"c"), Value::Text(suelto)),
            (t("r"), Value::Real(0.5)),
            (t("o"), Value::Object(vec![])),
        ]);
        let mut s = Vec::new();
        write(&v, &mut s);
        let s = String::from_utf8(s).unwrap();
        assert_eq!(
            s,
            r#"{"a":[null,true,-3],"b\"c":"a\ud800b","r":0.5,"o":{}}"#
        );
        assert_eq!(parse(&s), Some(v));
    }

    #[test]
    fn lee_como_json_parse() {
        assert_eq!(
            parse(r#" {"a":[1,-2.5e1,true,null],"b":"x\/\u00f1"} "#),
            Some(Value::Object(vec![
                (
                    t("a"),
                    Value::List(vec![
                        Value::Integer(1),
                        Value::Real(-25.0),
                        Value::Bool(true),
                        Value::Null
                    ])
                ),
                (t("b"), Value::Text(t("x/ñ"))),
            ]))
        );
        // nombre repetido: gana el último, en la posición del primero
        assert_eq!(
            parse(r#"{"a":1,"b":2,"a":3}"#),
            Some(Value::Object(vec![
                (t("a"), Value::Integer(3)),
                (t("b"), Value::Integer(2))
            ]))
        );
    }

    #[test]
    fn rechaza_lo_que_json_parse_rechaza() {
        for malo in [
            "",
            "{'a':1}",
            "{\"a\":1} x",
            "[1,]",
            "01",
            "\"\u{1}\"",
            "\"\\x\"",
            "\"\\u12g4\"",
            "1.",
            "-",
            "nul",
            "\u{a0}1",
            "/*c*/1",
        ] {
            assert_eq!(parse(malo), None, "{malo:?}");
        }
    }

    #[test]
    fn un_surrogate_suelto_se_lee_y_se_reescribe_igual() {
        let v = parse(r#""a\ud800b\ud83d\ude00\udc00""#).unwrap();
        let Value::Text(x) = v else { panic!() };
        assert_eq!(
            x.to_utf16(),
            vec![0x61, 0xD800, 0x62, 0xD83D, 0xDE00, 0xDC00]
        );
        let mut s = Vec::new();
        escape(&x, &mut s);
        assert_eq!(String::from_utf8(s).unwrap(), "\"a\\ud800b😀\\udc00\"");
    }

    #[test]
    fn escapa_como_json_stringify() {
        let mut s = Vec::new();
        escape(
            &t("\"\\\u{8}\u{c}\n\r\t\u{1}\u{1f}\u{7f} ñ\u{2028}/"),
            &mut s,
        );
        assert_eq!(
            String::from_utf8(s).unwrap(),
            "\"\\\"\\\\\\b\\f\\n\\r\\t\\u0001\\u001f\u{7f} ñ\u{2028}/\""
        );
    }

    #[test]
    fn un_anidamiento_profundo_es_ilegible_y_no_tumba_el_proceso() {
        // Sin tope, esto desborda la pila.
        assert_eq!(parse(&"[".repeat(200_000)), None);
        assert_eq!(parse(&"{\"a\":".repeat(100_000)), None);
        let hondo = format!("{}{}", "[".repeat(64), "]".repeat(64));
        assert!(parse(&hondo).is_some());
    }
}

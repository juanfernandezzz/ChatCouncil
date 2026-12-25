//! PART-040 (F): el modo diagnóstico de la app real. Con `diagnostico.on` en la carpeta de datos, cada evento
//! escribe una línea JSON en `diagnostico\AAAA-MM-DD.jsonl`. Sin el archivo no hay hilo, ni carpeta, ni archivo:
//! cada evento cuesta mirar un bool. No hay puerto de depuración: solo este registro.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::SystemTime;

use nucleo::puerta::{desfase_local_del_sistema, formatear_utc};

pub const BANDERA: &str = "diagnostico.on";

/// Un campo de un evento.
pub enum J {
    T(String),
    N(i64),
    B(bool),
    Nulo,
}

impl J {
    pub fn t(s: impl Into<String>) -> J {
        J::T(s.into())
    }
}

/// El hilo que agrega las líneas; vive solo si la bandera existía al arrancar.
pub struct Escritor {
    tx: Option<Sender<(String, String)>>,
    hilo: Option<JoinHandle<()>>,
}

impl Escritor {
    /// None si no existe `<datos>\diagnostico.on`: no se crea nada.
    pub fn abrir(datos: &Path) -> Option<Escritor> {
        if !datos.join(BANDERA).is_file() {
            return None;
        }
        Some(Self::forzado(datos.join("diagnostico")))
    }

    /// Escribe en `carpeta` sin mirar la bandera (las pruebas).
    pub fn forzado(carpeta: PathBuf) -> Escritor {
        let (tx, rx) = channel::<(String, String)>();
        let hilo = std::thread::spawn(move || {
            for (dia, linea) in rx {
                // Un error al escribir no corta nada: el diagnóstico nunca rompe la app.
                let _ = fs::create_dir_all(&carpeta);
                if let Ok(mut f) = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(carpeta.join(format!("{dia}.jsonl")))
                {
                    let _ = f.write_all(linea.as_bytes());
                }
            }
        });
        Escritor {
            tx: Some(tx),
            hilo: Some(hilo),
        }
    }

    pub fn evento(&self, ev: &str, campos: Vec<(&str, J)>) {
        let ahora = SystemTime::now();
        let local = hora_local(ahora);
        let mut linea = format!("{{\"t\":{},\"ev\":{}", cadena(&local), cadena(ev));
        for (k, v) in campos {
            linea.push(',');
            linea.push_str(&cadena(k));
            linea.push(':');
            match v {
                J::T(s) => linea.push_str(&cadena(&s)),
                J::N(n) => linea.push_str(&n.to_string()),
                J::B(b) => linea.push_str(if b { "true" } else { "false" }),
                J::Nulo => linea.push_str("null"),
            }
        }
        linea.push_str("}\n");
        if let Some(tx) = &self.tx {
            let _ = tx.send((local[..10].to_string(), linea));
        }
    }
}

impl Drop for Escritor {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(h) = self.hilo.take() {
            let _ = h.join();
        }
    }
}

/// «AAAA-MM-DDTHH:mm:ss.fff» en la hora local.
fn hora_local(t: SystemTime) -> String {
    let d = desfase_local_del_sistema(t);
    let l = if d >= 0 {
        t + std::time::Duration::from_secs(d as u64)
    } else {
        t - std::time::Duration::from_secs(d.unsigned_abs())
    };
    formatear_utc(l).trim_end_matches('Z').to_string()
}

/// Una cadena JSON: comillas, barra y controles escapados; lo demás, crudo en UTF-8.
fn cadena(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

static GLOBAL: OnceLock<Option<Escritor>> = OnceLock::new();

/// Al arrancar, con la carpeta de datos que se esté usando.
pub fn iniciar(datos: &Path) {
    let _ = GLOBAL.set(Escritor::abrir(datos));
}

pub fn activo() -> bool {
    matches!(GLOBAL.get(), Some(Some(_)))
}

/// Sin la bandera, los campos ni se arman: la función no se llama.
pub fn evento(ev: &str, campos: impl FnOnce() -> Vec<(&'static str, J)>) {
    if let Some(Some(e)) = GLOBAL.get() {
        e.evento(ev, campos());
    }
}

/// Escribe el archivo adjunto `<datos>\adjuntos\{nombre}` en UTF-8 (sin BOM) y devuelve su ruta.
/// El nombre es solo un nombre de archivo: lo que traiga de carpetas se descarta.
pub fn escribir_adjunto(datos: &Path, nombre: &str, cuerpo: &str) -> std::io::Result<PathBuf> {
    let solo = nombre.rsplit(['\\', '/']).next().unwrap_or("");
    if solo.is_empty() || solo == ".." || solo == "." || solo.contains(':') {
        return Err(std::io::Error::other("el nombre del adjunto no es válido"));
    }
    let carpeta = datos.join("adjuntos");
    fs::create_dir_all(&carpeta)?;
    let ruta = carpeta.join(solo);
    fs::write(&ruta, cuerpo.as_bytes())?;
    Ok(ruta)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn temporal(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cc-diag-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn sin_bandera_no_se_crea_nada() {
        let d = temporal("sin");
        assert!(Escritor::abrir(&d).is_none());
        assert_eq!(fs::read_dir(&d).unwrap().count(), 0);
    }

    #[test]
    fn con_bandera_cada_evento_es_una_linea_json() {
        let d = temporal("con");
        fs::write(d.join(BANDERA), b"").unwrap();
        let e = Escritor::abrir(&d).expect("con bandera abre");
        e.evento(
            "inicio",
            vec![("version", J::t("0.2.37")), ("ancho", J::N(1280))],
        );
        e.evento(
            "pegado",
            vec![
                ("ok", J::B(false)),
                ("texto", J::t("a\"b\\c\nd\u{200b}")),
                ("x", J::Nulo),
            ],
        );
        drop(e);
        let carpeta = d.join("diagnostico");
        let archivos: Vec<_> = fs::read_dir(&carpeta).unwrap().collect();
        assert_eq!(archivos.len(), 1);
        let ruta = archivos[0].as_ref().unwrap().path();
        assert!(ruta.extension().is_some_and(|x| x == "jsonl"));
        let t = fs::read_to_string(&ruta).unwrap();
        let lineas: Vec<_> = t.lines().collect();
        assert_eq!(lineas.len(), 2);
        for l in &lineas {
            assert!(chatcog::json::parse(l).is_some(), "no es JSON: {l}");
        }
        assert!(lineas[0].contains("\"ev\":\"inicio\"") && lineas[0].contains("\"ancho\":1280"));
        assert!(lineas[1].contains("\"ok\":false") && lineas[1].contains("\"x\":null"));
    }

    #[test]
    fn el_adjunto_es_el_cuerpo_byte_a_byte_y_solo_un_nombre() {
        let d = temporal("adj");
        let cuerpo = "línea 1\r\nlínea 2 \u{1F600}";
        let r = escribir_adjunto(&d, "respuestas-1.txt", cuerpo).unwrap();
        assert_eq!(fs::read(&r).unwrap(), cuerpo.as_bytes());
        assert_eq!(r, d.join("adjuntos").join("respuestas-1.txt"));
        let r2 = escribir_adjunto(&d, "..\\..\\fuera.txt", "x").unwrap();
        assert_eq!(r2, d.join("adjuntos").join("fuera.txt"));
        assert!(escribir_adjunto(&d, "..", "x").is_err());
    }

    #[test]
    fn el_adjunto_rechaza_nombres_que_salen_de_la_carpeta() {
        let c = temporal("adj-malos");
        for n in [".", "..", "", "C:x", "a/..", "ruta\\C:y"] {
            assert!(escribir_adjunto(&c, n, "x").is_err(), "{n}");
        }
        let _ = fs::remove_dir_all(&c);
    }
}

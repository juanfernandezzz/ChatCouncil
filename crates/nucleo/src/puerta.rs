//! La Puerta mínima (Puerta.cs de la Unity, D13): la conversación y la ronda en curso, y los comandos
//! que dejan sus hechos en el registro. REG-008 a REG-011, REG-014 a REG-016 y la revisión de pares (OPE-001,
//! OPE-002, OPE-012, OPE-013); el resto de la Puerta llega con las partes que portan sus etapas.

use crate::anonimizar;
use crate::archivos;
use crate::datos;
use crate::dominio;
use crate::informe;
use crate::json::Valor;
use crate::parseos;
use crate::prompts;
use crate::registro::{self, Hecho, RegistroLeido};
use crate::revision_pares::{self, EntradaSello, INTERVALO_MARCA, RespuestaParaOperar};
use crate::ronda::{self, RolesElegidos};
use crate::texto::Texto;
use crate::urls::{self, Http};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// "yyyy-MM-ddTHH:mm:ss.fffZ" en UTC, como Puerta.Ahora.
pub fn formatear_utc(t: SystemTime) -> String {
    // Antes de 1970 los milisegundos son negativos y se redondean hacia abajo, como los ticks de .NET.
    let ms = match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i64,
        Err(e) => {
            let d = e.duration();
            -(d.as_millis() as i64) - i64::from(d.subsec_nanos() % 1_000_000 != 0)
        }
    };
    let (dias, ms_dia) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    // civil_from_days de Howard Hinnant: días desde 1970-01-01 a año, mes y día gregorianos.
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let (h, min, s, f) = (
        ms_dia / 3_600_000,
        ms_dia / 60_000 % 60,
        ms_dia / 1000 % 60,
        ms_dia % 1000,
    );
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}.{f:03}Z")
}

/// Una ronda para la sección de rondas anteriores (D12).
#[derive(Debug, Clone, PartialEq)]
pub struct RondaAnterior {
    pub ronda_id: Option<Texto>,
    pub indice: i64,
    pub enviada_en: Option<Texto>,
    pub pregunta: Option<Texto>,
    pub etapa: &'static str,
    /// None si la ronda no tiene informe en la carpeta "informes".
    pub carpeta_informe: Option<PathBuf>,
}

impl RondaAnterior {
    /// IFZ-014 e IFZ-015: la pregunta y el detalle de la fila del historial (Aplicacion.cs:312-351).
    pub fn lineas(
        &self,
        desfase_local: impl Fn(SystemTime) -> i64,
        android: bool,
    ) -> (String, String) {
        let pregunta = match &self.pregunta {
            Some(p) if p.como_str() == Some(PROMPT_SIN_RONDA) => {
                "(capturada sin pegar la pregunta, y sin declararla)".to_string()
            }
            // Una pregunta larga no ocupa toda la lista: 240 unidades UTF-16, como Substring.
            Some(p) => {
                let u = p.a_utf16();
                if u.len() > 240 {
                    let corta = Texto::desde_utf16(&u[..240]);
                    format!("{}…", corta.para_mostrar().trim_end())
                } else {
                    p.para_mostrar().into_owned()
                }
            }
            None => String::new(),
        };
        let enviada = self
            .enviada_en
            .as_ref()
            .map(|t| t.para_mostrar().into_owned())
            .unwrap_or_default();
        let fecha = leer_utc(&enviada)
            .map(|t| fecha_larga(t, desfase_local(t)))
            .unwrap_or(enviada);
        let etapa = crate::ronda::nombre_de_etapa(if self.carpeta_informe.is_some() {
            "informe"
        } else {
            self.etapa
        });
        // En Android la carpeta no se abre (D41): se dice dónde está.
        let cola = match (&self.carpeta_informe, android) {
            (None, _) => " · sin informe".to_string(),
            (Some(c), true) => format!(" · informe en {}", c.display()),
            (Some(_), false) => String::new(),
        };
        (pregunta, format!("{fecha} · llegó a {etapa}{cola}"))
    }
}

/// "yyyy-MM-ddTHH:mm:ss[.fff]Z" a un instante; otra forma, None.
fn leer_utc(s: &str) -> Option<SystemTime> {
    let b = s.as_bytes();
    let forma = b.len() >= 20
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'T'
        && b[13] == b':'
        && b[16] == b':'
        && s.ends_with('Z');
    if !forma {
        return None;
    }
    let resto = s.get(19..s.len() - 1)?;
    if !(resto.is_empty()
        || resto.starts_with('.') && resto[1..].bytes().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (h, mi, se) = (n(11..13)?, n(14..16)?, n(17..19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    // Días desde 1970-01-01 del calendario civil (H. Hinnant, days_from_civil).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let segundos = (era * 146_097 + doe - 719_468) * 86_400 + h * 3600 + mi * 60 + se;
    u64::try_from(segundos)
        .ok()
        .map(|s| UNIX_EPOCH + Duration::from_secs(s))
}

const MESES: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];

/// «d 'de' MMMM 'de' yyyy, HH:mm» en español, en la hora local.
fn fecha_larga(t: SystemTime, desfase_local_s: i64) -> String {
    let local = if desfase_local_s >= 0 {
        t + Duration::from_secs(desfase_local_s as u64)
    } else {
        t - Duration::from_secs(desfase_local_s.unsigned_abs())
    };
    let s = formatear_utc(local);
    let dia: u32 = s[8..10].parse().unwrap_or(0);
    let mes: usize = s[5..7].parse().unwrap_or(1);
    format!(
        "{dia} de {} de {}, {}",
        MESES[mes.clamp(1, 12) - 1],
        &s[..4],
        &s[11..16]
    )
}

pub struct Puerta {
    carpeta: PathBuf,
    nuevo_id: Box<dyn FnMut() -> String>,
    reloj: Box<dyn Fn() -> SystemTime>,
    activos: Vec<String>,
    roles: RolesElegidos,
    /// El pool de investigadores en su orden fijo, de donde salen los P#.
    pool: Vec<String>,
    /// PART-036 (A6): las specs en uso (las del ejecutable o las de la carpeta de datos), para el informe.
    specs: String,
    indice_ronda: i64,
    conversacion_actual: Option<String>,
    ronda_actual: Option<String>,
    ultima_lectura: Option<(String, u64, SystemTime, Rc<RegistroLeido>)>,
    // D21: lo escrito se asienta en el disco una vez por operación, al terminar la de más afuera.
    sin_asentar: Cell<bool>,
    profundidad: u32,
    veces_asentado: usize,
    // D21: lo leído para el historial, por ruta, con su largo y su fecha; se relee solo lo que cambió.
    historial: RefCell<HashMap<PathBuf, (u64, SystemTime, Leido)>>,
    lecturas_historial: Cell<usize>,
    /// Segundos al este de UTC de la hora local en ese instante: la de los nombres de archivo.
    desfase_local: fn(SystemTime) -> i64,
    // Lo último que se pegó en cada panel, en este proceso: es el promptCompleto de lo que se capture después.
    prompt_investigador: HashMap<String, Texto>,
    prompt_integrador: Option<Texto>,
    prompt_verificador: Option<Texto>,
    prompt_redactor: Option<Texto>,
    marcas_redactor: Option<(String, String)>,
    marcas_integrador: Option<(String, String)>,
    sello_verificaciones: Option<Vec<(String, String)>>,
    // El informe armado en este proceso: el paso pasa a abrir su carpeta en vez de armar otro.
    informe_armado: Option<(String, PathBuf)>,
    // PART-057 (AC3): por (carpeta de la etapa, ruta original, P#-k, términos), el nombre, la copia anónima y si va aparte: cada
    // archivo se revisa y se copia una vez por etapa y sirve a cada destino.
    copias_de_etapa: CopiasDeEtapa,
}

/// PART-058 (AC4): con el largo y la fecha de la copia al crearla, para reusarla sin leerla.
type CopiasDeEtapa = HashMap<
    (PathBuf, String, String, String),
    (
        String,
        Result<(PathBuf, String), &'static str>,
        bool,
        Option<(u64, SystemTime)>,
    ),
>;

/// El largo y la fecha de un archivo; None si no se pueden leer.
fn huella(r: &Path) -> Option<(u64, SystemTime)> {
    fs::metadata(r)
        .ok()
        .and_then(|m| Some((m.len(), m.modified().ok()?)))
}

/// Un archivo leído para el historial: el texto de un informe o los hechos de un registro.
#[derive(Clone)]
enum Leido {
    Informe(Rc<str>),
    Registro(Rc<RegistroLeido>),
}

/// Lo que devuelve el script de página al leer un panel (Lectura de la Unity; los nombres son los
/// del contrato con la página).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lectura {
    pub id: String,
    pub text: Texto,
    /// true generando, false terminado, None no observable.
    pub generating: Option<bool>,
    /// "element-gone" si el fin se observa, "quiescence" si se infiere; None si la lectura no lo dice.
    pub completion_kind: Option<String>,
    pub quiescence_ms: Option<i64>,
    pub model_label: Option<Texto>,
    pub user_text: Option<Texto>,
    pub fuentes_href: Option<i64>,
    pub html: Option<Texto>,
    pub error: Option<Texto>,
}

impl Lectura {
    pub fn con_error(&self, error: impl Into<Texto>) -> Lectura {
        Lectura {
            error: Some(error.into()),
            ..self.clone()
        }
    }

    /// El error, si no es nulo ni vacío (string.IsNullOrEmpty de la Unity).
    fn fallo(&self) -> Option<&Texto> {
        self.error.as_ref().filter(|e| !e.bytes().is_empty())
    }
}

/// El único paso siguiente de la etapa, que decide el motor, y lo que Juan hace a mano en ese momento.
#[derive(Debug, Clone, PartialEq)]
pub struct Paso {
    /// pregunta, investigacion, revision_pares, integracion, verificacion, redaccion o informe.
    pub etapa: &'static str,
    pub accion: &'static str,
    pub texto: &'static str,
    pub recordatorio: &'static str,
}

fn paso(etapa: &'static str, accion: &'static str, texto: &'static str) -> Paso {
    Paso {
        etapa,
        accion,
        texto,
        recordatorio: crate::ronda::recordatorio(etapa),
    }
}

/// El texto del botón primario y si se puede usar ahora (PantallaRonda.cs:508): capturar en
/// investigación u revisión de pares cuenta los pegados sin capturar (PART-059, T3); lo imposible queda
/// deshabilitado (D7).
pub fn texto_del_paso(paso: &Paso, pegados: usize, rol_listo: bool) -> (String, bool) {
    match paso.accion {
        "capturar" if matches!(paso.etapa, "investigacion" | "revision-pares") => {
            (format!("{} ({pegados})", paso.texto), pegados > 0)
        }
        "capturar" => (paso.texto.to_string(), rol_listo),
        _ => (paso.texto.to_string(), true),
    }
}

/// Por debajo de esto una lectura no es una respuesta observable (test-runner.ts): qwen llegó a
/// devolver 3 caracteres como "terminado".
pub const UMBRAL_LECTURA_MINIMO: usize = 20;
/// La ronda de lo que se capturó sin haberlo enviado: el texto ya estaba en pantalla.
pub const PROMPT_SIN_RONDA: &str =
    "(capturado sin ronda de envio: el texto ya estaba en pantalla al presionar Leer/Capturar)";
/// Lo que se registra como prompt cuando la app se reinició entre pegar y capturar.
pub const PROMPT_NO_DISPONIBLE: &str = "(prompt no disponible: no se registró en este proceso — probablemente se reinició la app entre el envío y la captura)";
// Medido en la ronda de cierre: Mistral dejó como respuesta solo el aviso del canvas. No bloquea: deja constancia.
const RESPUESTA_CORTA: usize = 300;

fn strs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

fn opcional(t: Option<&Texto>) -> Valor {
    t.map_or(Valor::Nulo, |t| Valor::Texto(t.clone()))
}

/// La acción del panel que repega la pregunta (PantallaRonda.cs:45).
pub const PEGAR_AQUI: &str = "Pegar la pregunta aquí";
/// La acción del panel que lo captura solo (PantallaRonda.cs:46); la interfaz le agrega la fase.
pub const CAPTURAR_ESTE: &str = "Capturar este panel";
/// Las acciones de un panel en la revisión de pares y en los roles (PantallaRonda.cs:51-54).
pub const PEGAR_REVISION_PARES_AQUI: &str = "Pegar la revisión de pares aquí";
pub const PEGAR_PROMPT_AQUI: &str = "Pegar el prompt aquí";

/// Qué pasó y qué hacer con un panel (D9): el detalle de la cabecera, la línea corta del selector (H7)
/// y la acción que corresponde a su estado (D6).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Situacion {
    pub problema: Option<String>,
    pub corto: Option<&'static str>,
    pub accion: Option<&'static str>,
}

/// Lo que se pega en el panel de un investigador (Puerta.revision_pares).
#[derive(Debug, Clone, PartialEq)]
pub struct RevisionPares {
    pub investigador_id: String,
    /// Lo que se pega: el prompt entero con sus marcas, o sin el cuerpo si va con archivo.
    pub texto: Texto,
    pub cuerpo_archivo: Option<Texto>,
    pub nombre_archivo: Option<String>,
    pub marcas: Vec<String>,
    /// El prompt tal como lo lee el investigador, con el archivo adjunto incluido.
    pub prompt_completo: Texto,
}

/// El material de la ronda para el redactor, en un archivo con marcas, y el prompt que se pega
/// (Puerta.ArchivoRedactor).
#[derive(Debug, Clone, PartialEq)]
pub struct ArchivoRedactor {
    pub prompt: Texto,
    pub cuerpo_archivo: Texto,
    pub nombre_archivo: String,
    pub marca_primera: String,
    pub marca_ultima: String,
    /// D62: qué verificador es A y cuál B en este archivo: (etiqueta, verificadorId).
    pub sello_verificaciones: Vec<(String, String)>,
    /// Sin verificación capturada se arma igual y se avisa.
    pub aviso: Option<String>,
    /// Lo que se registra como promptCompleto de la respuesta del redactor.
    pub prompt_completo: Texto,
}

impl ArchivoRedactor {
    /// Lo que pesa el archivo adjunto, en bytes (R17: el límite de lectura de cada proveedor).
    pub fn peso_del_archivo(&self) -> usize {
        self.cuerpo_archivo.bytes().len()
    }
}

fn falla(mensaje: impl Into<String>) -> io::Error {
    io::Error::other(mensaje.into())
}

fn concatenar(partes: &[&Texto]) -> Texto {
    // Como por UTF-16, sin pasar por él: un surrogate suelto al final de una parte se une con el del
    // principio de la siguiente.
    let mut t = Texto::default();
    for p in partes {
        t.empujar_texto(p);
    }
    t
}

#[cfg(windows)]
pub fn desfase_local_del_sistema(t: SystemTime) -> i64 {
    #[repr(C)]
    struct FileTime {
        bajo: u32,
        alto: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn FileTimeToLocalFileTime(utc: *const FileTime, local: *mut FileTime) -> i32;
    }
    // FILETIME: intervalos de 100 ns desde 1601-01-01. Usa el desfase vigente, el que importa para «ahora».
    let Ok(d) = t.duration_since(UNIX_EPOCH) else {
        return 0;
    };
    let utc = d.as_secs() * 10_000_000 + 116_444_736_000_000_000;
    let entrada = FileTime {
        bajo: utc as u32,
        alto: (utc >> 32) as u32,
    };
    let mut local = FileTime { bajo: 0, alto: 0 };
    // SAFETY: los dos punteros apuntan a FILETIME válidos durante la llamada.
    if unsafe { FileTimeToLocalFileTime(&entrada, &mut local) } == 0 {
        return 0;
    }
    let local = (u64::from(local.alto) << 32) | u64::from(local.bajo);
    (local as i64 - utc as i64) / 10_000_000
}

#[cfg(unix)]
pub fn desfase_local_del_sistema(t: SystemTime) -> i64 {
    use std::ffi::{c_char, c_int, c_long};
    // struct tm de glibc, musl, bionic y Darwin: nueve int, tm_gmtoff y tm_zone.
    #[repr(C)]
    struct Tm {
        campos: [c_int; 9],
        gmtoff: c_long,
        zona: *const c_char,
    }
    unsafe extern "C" {
        fn localtime_r(t: *const c_long, tm: *mut Tm) -> *mut Tm;
    }
    let s = match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as c_long,
        Err(e) => -(e.duration().as_secs() as c_long),
    };
    let mut tm = Tm {
        campos: [0; 9],
        gmtoff: 0,
        zona: std::ptr::null(),
    };
    // SAFETY: time_t es long en estas plataformas; los dos punteros son válidos durante la llamada.
    if unsafe { localtime_r(&s, &mut tm) }.is_null() {
        return 0;
    }
    i64::from(tm.gmtoff)
}

// shortcut: fuera de Windows y Unix la hora de los nombres de archivo es UTC; portar al sumar la plataforma.
#[cfg(not(any(windows, unix)))]
pub fn desfase_local_del_sistema(_: SystemTime) -> i64 {
    0
}

/// PART-053 (AC5): lo que pasa a la página de un destino en una etapa y lo que no.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Adjuntos {
    /// (nombre anónimo, proveedor de origen, copia, sha256 de la copia), en orden de P y k.
    pub archivos: Vec<(String, String, PathBuf, String)>,
    /// (nombre anónimo, proveedor de origen, motivo).
    pub no_pasan: Vec<(String, String, String)>,
    /// PART-054 (AC7): los binarios desconocidos, como `archivos`, para un arrastre aparte después de los demás: una
    /// página que los rechace no tumba al resto.
    pub aparte: Vec<(String, String, PathBuf, String)>,
}

impl Adjuntos {
    pub fn nombres(&self) -> Vec<String> {
        self.archivos
            .iter()
            .chain(&self.aparte)
            .map(|(n, _, _, _)| n.clone())
            .collect()
    }

    pub fn rutas_aparte(&self) -> Vec<PathBuf> {
        self.aparte.iter().map(|(_, _, r, _)| r.clone()).collect()
    }

    pub fn rutas(&self) -> Vec<PathBuf> {
        self.archivos.iter().map(|(_, _, r, _)| r.clone()).collect()
    }

    /// Para el hecho «pegado»: (nombre, sha256).
    pub fn para_registro(&self) -> Vec<(String, String)> {
        self.archivos
            .iter()
            .chain(&self.aparte)
            .map(|(n, _, _, s)| (n.clone(), s.clone()))
            .collect()
    }

    /// PART-058 (AC7b): para el hecho «pegado»: (nombre, motivo) de los que no pasaron.
    pub fn no_pasaron_para_registro(&self) -> Vec<(String, String)> {
        self.no_pasan
            .iter()
            .map(|(n, _, m)| (n.clone(), m.clone()))
            .collect()
    }

    /// El arrastre falló: ninguno llegó a la página.
    pub fn no_recibidos(&mut self) {
        for (n, p, _, _) in self.archivos.drain(..) {
            self.no_pasan
                .push((n, p, archivos::MOTIVO_NO_RECIBIO.into()));
        }
    }

    /// El arrastre aparte falló: ninguno de los binarios llegó a la página.
    pub fn no_recibidos_aparte(&mut self) {
        for (n, p, _, _) in self.aparte.drain(..) {
            self.no_pasan
                .push((n, p, archivos::MOTIVO_NO_RECIBIO.into()));
        }
    }

    /// «A {Proveedor} no pasaron {k} de {n} archivos de las respuestas: {lista}.»; None si pasaron todos.
    pub fn aviso(&self, destino: &str) -> Option<String> {
        if self.no_pasan.is_empty() {
            return None;
        }
        // PART-054 (AC4): agrupados por motivo, en el orden en que aparece cada uno.
        let mut grupos: Vec<(&str, Vec<String>)> = Vec::new();
        for (a, p, m) in &self.no_pasan {
            let archivo = format!("{a} de {}", dominio::nombre_proveedor(p));
            match grupos.iter_mut().find(|(g, _)| g == m) {
                Some((_, v)) => v.push(archivo),
                None => grupos.push((m, vec![archivo])),
            }
        }
        let lista: Vec<String> = grupos
            .iter()
            .map(|(m, v)| format!("{} ({m})", v.join(", ")))
            .collect();
        Some(format!(
            "A {} no pasaron {} de {} archivos de las respuestas: {}.",
            dominio::nombre_proveedor(destino),
            self.no_pasan.len(),
            self.archivos.len() + self.aparte.len() + self.no_pasan.len(),
            lista.join("; ")
        ))
    }
}

/// PART-053: un archivo de una respuesta para una etapa, con su nombre anónimo P{n}-{k}.{ext}.
#[derive(Debug, Clone, PartialEq)]
pub struct ArchivoDeEtapa {
    pub nombre: String,
    pub proveedor_id: String,
    pub tipo: String,
    /// La copia anónima y su sha256, o el motivo por el que no pasa.
    pub copia: Result<(PathBuf, String), &'static str>,
    /// PART-054 (AC7): un binario desconocido va en un arrastre aparte, después de los demás.
    pub aparte: bool,
}

/// Los .v2.jsonl de conversaciones/, en orden de nombre (el de NTFS); los .jsonl de antes no se listan (D59).
fn archivos_de_conversacion(carpeta: &Path) -> Vec<String> {
    let Ok(dir) = fs::read_dir(carpeta.join("conversaciones")) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = dir
        .filter_map(|e| {
            e.ok()?
                .file_name()
                .into_string()
                .ok()?
                .strip_suffix(registro::SUFIJO_REGISTRO)
                .map(String::from)
        })
        .collect();
    ids.sort();
    ids
}

fn texto_de(h: &Hecho, campo: &str) -> Option<Texto> {
    h.texto(campo).cloned()
}

/// Registro, ronda, pregunta efectiva y última respuesta de cada proveedor del pool.
type RondaPreparada = (Rc<RegistroLeido>, Hecho, Texto, HashMap<String, Hecho>);
// El registro leído, la ronda, la pregunta efectiva y la tabla H## de la ronda.
type DatosDeRol = (Rc<RegistroLeido>, Hecho, Texto, prompts::TablaHallazgos);

/// ParaTabla: los hallazgos vigentes de la ronda, de donde sale la tabla H##.
fn para_tabla(hechos: &[Hecho], ronda_id: &Texto) -> Vec<prompts::HallazgoParaTabla> {
    let cadena = |t: Option<&Texto>| t.map(|t| t.para_mostrar().to_string()).unwrap_or_default();
    dominio::salidas_vigentes_de_ronda(hechos, ronda_id)
        .iter()
        .flat_map(|s| {
            s.hallazgos.iter().map(|h| prompts::HallazgoParaTabla {
                hallazgo_id_original: cadena(h.texto("id")),
                categoria: h.texto("categoria").cloned().unwrap_or_default(),
                eje: h.texto("eje").cloned(),
                etiquetas: textos_de_lista(h.valor("etiquetas")),
                estado: h
                    .texto("estado")
                    .cloned()
                    .unwrap_or_else(|| "NO_REVISADO".into()),
                descripcion: h.texto("descripcion").cloned().unwrap_or_default(),
                investigador_id_original: cadena(s.investigador_id),
            })
        })
        .collect()
}

fn textos_de_lista(v: &Valor) -> Vec<Texto> {
    match v {
        Valor::Lista(l) => l
            .iter()
            .filter_map(|v| match v {
                Valor::Texto(t) => Some(t.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Un campo de texto dentro de un objeto del hecho (procedencia, selloVerificaciones).
fn texto_en<'a>(v: &'a Valor, nombre: &str) -> Option<&'a Texto> {
    match v {
        Valor::Objeto(o) => o.iter().find_map(|(n, v)| match v {
            Valor::Texto(t) if n.como_str() == Some(nombre) => Some(t),
            _ => None,
        }),
        _ => None,
    }
}

fn cadena_de(t: Option<&Texto>) -> String {
    t.map(|t| t.para_mostrar().into_owned()).unwrap_or_default()
}

/// Puerto PDF: imprime un Markdown a un PDF en la ruta dada; Err si no pudo (IPdf de la Unity).
pub trait Pdf {
    fn generar(&self, markdown: &Texto, ruta_pdf: &Path, titulo: &str) -> Result<(), String>;
}

/// Lo que devuelve ArmarInforme en la Unity.
#[derive(Debug, Clone, PartialEq)]
pub struct InformeArmado {
    pub ok: bool,
    pub mensaje: String,
    pub ruta: Option<PathBuf>,
    pub completo: bool,
}

/// Las URLs que se comprueban por ronda, como mucho (D62).
pub const TECHO_URLS_POR_RONDA: usize = 20;
const TIEMPO_POR_URL: Duration = Duration::from_secs(10);

/// Las URL distintas de la sección 1 que se piden, en su orden: las de una correspondencia
/// NO_ENCONTRADA no cuentan, y a lo más TECHO_URLS_POR_RONDA por verificación (RESUELTO VER-01).
fn urls_a_comprobar(correspondencias: Vec<parseos::Correspondencia>) -> Vec<Texto> {
    let mut citadas: Vec<Texto> = Vec::new();
    for v in correspondencias {
        if let Some(u) = v.url
            && v.correspondencia != "NO_ENCONTRADA"
            && !citadas.contains(&u)
            && citadas.len() < TECHO_URLS_POR_RONDA
        {
            citadas.push(u);
        }
    }
    citadas
}

/// ResultadoUrls de la Unity: las url-comprobada de la ronda, y si ya estaban todas en el registro.
#[derive(Debug, Clone, PartialEq)]
pub struct ResultadoUrls {
    pub ok: bool,
    pub error: Option<String>,
    pub urls: Vec<Hecho>,
    pub ya_comprobadas: bool,
}
const NOMBRE_FALTANTES: &str = "FALTAN - respuestas sin PDF.txt";

/// EscribirNuevo: nunca se sobrescribe un informe, que es un dato de investigación. UTF-8 sin BOM.
fn escribir_nuevo(ruta: &Path, texto: &Texto) -> io::Result<()> {
    use std::io::Write;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(ruta)?
        .write_all(texto.para_mostrar().as_bytes())
}

/// EntregarCarpeta: la carpeta del informe. Una respuesta cuyo .md o PDF falla no se omite en
/// silencio: las demás se escriben igual y un archivo FALTAN las nombra (INF-008 a INF-010).
#[allow(clippy::too_many_arguments)]
fn entregar_carpeta(
    dir_informes: &Path,
    nombre_base: &str,
    texto_informe: &Texto,
    respuestas: &[(String, String, Texto)],
    // PART-051 (CAP-017): cada archivo de los investigadores (su ruta en los datos) y su nombre en la subcarpeta.
    archivos: &[(Option<PathBuf>, String)],
    // PART-060 (INF-016): los del redactor, a la subcarpeta «redactor».
    redactor: &[(Option<PathBuf>, String)],
    // PART-037 (C4): la parte «investigación» fuera del informe no deja subcarpeta ni dice que faltan respuestas.
    con_respuestas: bool,
    revisiones: &[(String, String, Texto)],
    pdf: &dyn Pdf,
) -> io::Result<InformeArmado> {
    let carpeta_informe = dir_informes.join(nombre_base);
    fs::create_dir_all(dir_informes)?;
    // create_dir falla sola si ya existe: sin hueco entre preguntar y crear (D21).
    fs::create_dir(&carpeta_informe).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => falla(format!(
            "ya existe la carpeta {}",
            carpeta_informe.display()
        )),
        _ => e,
    })?;
    let ruta_md = carpeta_informe.join(format!("{nombre_base}.md"));
    escribir_nuevo(&ruta_md, texto_informe)?;
    // PART-060 (INF-016): antes del PDF, que muestra las imágenes desde ahí. La carpeta es nueva: nada se pisa.
    let faltan_redactor = copiar_a(
        &carpeta_informe.join(informe::SUBCARPETA_REDACTOR),
        redactor,
    );
    let fallo_informe = pdf
        .generar(
            texto_informe,
            &carpeta_informe.join(format!("{nombre_base}.pdf")),
            &format!("{nombre_base} — ChatCouncil"),
        )
        .err();

    let mut faltantes: Vec<(String, String)> = Vec::new();
    let mut fallo_subcarpeta = None;
    let mut nota_escrita = false;
    if !respuestas.is_empty() {
        let dir = carpeta_informe.join(informe::SUBCARPETA_RESPUESTAS);
        match fs::create_dir_all(&dir) {
            Err(e) => fallo_subcarpeta = Some(e.to_string()),
            Ok(()) => {
                for (archivo, titulo, markdown) in respuestas {
                    // El .md primero: es el texto, y otro modelo lo lee sin pasar por el PDF.
                    if let Err(e) = escribir_nuevo(&dir.join(format!("{archivo}.md")), markdown) {
                        faltantes
                            .push((archivo.clone(), format!("no se pudo escribir el .md ({e})")));
                    }
                    if let Err(e) =
                        pdf.generar(markdown, &dir.join(format!("{archivo}.pdf")), titulo)
                    {
                        faltantes
                            .push((archivo.clone(), format!("no se pudo generar el PDF ({e})")));
                    }
                }
                if !faltantes.is_empty() {
                    let mut nota = String::from(
                        "Estos archivos de respuesta de investigador no se pudieron escribir.\nEl texto de cada una sigue entero en el registro de la conversación.\n",
                    );
                    for (a, f) in &faltantes {
                        nota.push_str(&format!("\n- {a}: {f}"));
                    }
                    nota.push('\n');
                    // Si tampoco se puede escribir la nota, la cuenta igual va en el mensaje.
                    nota_escrita =
                        escribir_nuevo(&dir.join(NOMBRE_FALTANTES), &nota.into()).is_ok();
                }
            }
        }
    }

    // Se cuentan RESPUESTAS con algún fallo, no archivos: una puede fallar en el .md y en el PDF.
    let mut con_fallo: Vec<&str> = faltantes.iter().map(|(a, _)| a.as_str()).collect();
    con_fallo.dedup();
    let (total, con_fallo) = (respuestas.len(), con_fallo.len());
    let completas = total - con_fallo;
    let detalle = if !con_respuestas {
        String::new()
    } else if total == 0 {
        "Sin respuestas de investigador en el registro de esta ronda.".to_string()
    } else if let Some(f) = &fallo_subcarpeta {
        format!(
            "NINGUNA de las {total} respuestas de investigador se escribió: no se pudo crear la subcarpeta \"{}\" ({f}). El texto de todas sigue entero en el registro.",
            informe::SUBCARPETA_RESPUESTAS
        )
    } else if con_fallo == 0 {
        format!("{completas} respuestas de investigador, cada una en .md y en PDF.")
    } else {
        format!(
            "{completas} de {total} respuestas completas; {con_fallo} con archivos faltantes{}.",
            if nota_escrita {
                format!(" (nombrados en \"{NOMBRE_FALTANTES}\")")
            } else {
                ", y la nota que los nombra tampoco se pudo escribir".to_string()
            }
        )
    };
    let mut detalle = detalle;
    let mut archivos_completos = true;
    if con_respuestas && !archivos.is_empty() {
        let faltan = copiar_a(
            &carpeta_informe.join(informe::SUBCARPETA_ARCHIVOS),
            archivos,
        );
        let n = archivos.len();
        archivos_completos = faltan.is_empty();
        let dicho = if archivos_completos {
            format!(
                "{n} archivos de los investigadores, en la subcarpeta \"{}\".",
                informe::SUBCARPETA_ARCHIVOS
            )
        } else {
            format!(
                "{} de {n} archivos de los investigadores se copiaron a su subcarpeta; faltan: {}.",
                n - faltan.len(),
                faltan.join(", ")
            )
        };
        detalle = if detalle.is_empty() {
            dicho
        } else {
            format!("{detalle} {dicho}")
        };
    }
    if !faltan_redactor.is_empty() {
        let dicho = format!(
            "{} de {} archivos del redactor se copiaron a su subcarpeta; faltan: {}.",
            redactor.len() - faltan_redactor.len(),
            redactor.len(),
            faltan_redactor.join(", ")
        );
        detalle = if detalle.is_empty() {
            dicho
        } else {
            format!("{detalle} {dicho}")
        };
    }
    // PART-037 (C4): las salidas de la etapa 3, en su subcarpeta, también en .md y en PDF.
    let mut revisiones_completas = true;
    if !revisiones.is_empty() {
        let dir = carpeta_informe.join(informe::SUBCARPETA_REVISIONES);
        let dicho = match fs::create_dir_all(&dir) {
            Err(e) => {
                revisiones_completas = false;
                format!(
                    "NINGUNA de las {} revisiones de pares se escribió: no se pudo crear la subcarpeta \"{}\" ({e}).",
                    revisiones.len(),
                    informe::SUBCARPETA_REVISIONES
                )
            }
            Ok(()) => {
                let mut faltan: Vec<String> = Vec::new();
                for (archivo, titulo, markdown) in revisiones {
                    let md = escribir_nuevo(&dir.join(format!("{archivo}.md")), markdown);
                    let pdf_ok = pdf.generar(markdown, &dir.join(format!("{archivo}.pdf")), titulo);
                    if md.is_err() || pdf_ok.is_err() {
                        faltan.push(archivo.clone());
                    }
                }
                if faltan.is_empty() {
                    format!(
                        "{} revisiones de pares, cada una en .md y en PDF.",
                        revisiones.len()
                    )
                } else {
                    revisiones_completas = false;
                    format!(
                        "{} de {} revisiones de pares completas; con archivos faltantes: {}.",
                        revisiones.len() - faltan.len(),
                        revisiones.len(),
                        faltan.join(", ")
                    )
                }
            }
        };
        detalle = if detalle.is_empty() {
            dicho
        } else {
            format!("{detalle} {dicho}")
        };
    }
    let carpeta = carpeta_informe.display();
    Ok(match fallo_informe {
        Some(f) => InformeArmado {
            ok: true,
            mensaje: format!(
                "Carpeta del informe: {carpeta}. El informe quedó solo en Markdown: no se pudo generar el PDF ({f}). {detalle}"
            ),
            ruta: Some(ruta_md),
            completo: false,
        },
        None => InformeArmado {
            ok: true,
            mensaje: format!(
                "Carpeta del informe: {carpeta}. El informe está en .md y en PDF. {detalle}"
            ),
            completo: faltantes.is_empty()
                && fallo_subcarpeta.is_none()
                && revisiones_completas
                && archivos_completos
                && faltan_redactor.is_empty(),
            ruta: Some(carpeta_informe),
        },
    })
}

/// Copia cada archivo a `dir` con su nombre; devuelve los que no se pudieron copiar.
fn copiar_a<'a>(dir: &Path, archivos: &'a [(Option<PathBuf>, String)]) -> Vec<&'a str> {
    if archivos.is_empty() {
        return Vec::new();
    }
    let creada = fs::create_dir_all(dir).is_ok();
    archivos
        .iter()
        .filter(|(desde, nombre)| {
            !(creada
                && desde
                    .as_ref()
                    .is_some_and(|d| fs::copy(d, dir.join(nombre)).is_ok()))
        })
        .map(|(_, nombre)| nombre.as_str())
        .collect()
}

/// La ruta de un hecho «archivo» viene del registro: solo se sigue si es relativa, bajo archivos/, sin «..», «.»,
/// partes vacías, «\\» ni «:» (un flujo alterno de NTFS).
fn ruta_de_archivo_segura(ruta: &str) -> bool {
    ruta.starts_with("archivos/")
        && ruta
            .split('/')
            .all(|c| !matches!(c, "" | "." | "..") && !c.contains(['\\', ':']))
}

/// PART-051 (CAP-017) y PART-060: los archivos de una respuesta en el orden en que se capturaron: su nombre en
/// la carpeta del informe («{Proveedor} — {k}.{ext}»), su tipo, sus bytes y de dónde copiarlos.
fn archivos_de_respuesta(
    hechos: &[Hecho],
    respuesta_id: Option<&Texto>,
    proveedor: &str,
    carpeta: &Path,
) -> Vec<(String, String, u64, Option<PathBuf>)> {
    hechos
        .iter()
        .filter(|h| h.tipo() == "archivo" && h.texto("respuestaId") == respuesta_id)
        .enumerate()
        .map(|(n, a)| {
            let cad = |k: &str| a.texto(k).and_then(Texto::como_str).unwrap_or_default();
            let tipo = cad("tipoArchivo");
            // La ruta viene del registro: solo se sigue si es relativa y sin «..».
            let ruta = cad("ruta");
            let segura = ruta_de_archivo_segura(ruta);
            (
                format!(
                    "{} — {}.{}",
                    dominio::nombre_proveedor(proveedor),
                    n + 1,
                    archivos::extension(tipo)
                ),
                tipo.to_string(),
                a.entero("bytes").unwrap_or(0).max(0) as u64,
                segura.then(|| carpeta.join(ruta)),
            )
        })
        .collect()
}

/// InformeIntegradorVigente: el texto del último informe del integrador de la ronda.
fn informe_vigente(leido: &RegistroLeido, ronda: &Hecho) -> io::Result<Texto> {
    let id = ronda.texto("id").cloned().unwrap_or_default();
    let h = dominio::ultimo_informe_integrador(&leido.hechos, &id)
        .ok_or_else(|| falla("la ronda todavía no tiene un informe del integrador capturado"))?;
    parseos::texto_del_informe_integrador(
        &h.texto("informeCrudo").cloned().unwrap_or_default(),
        h.texto("html"),
    )
}

impl Puerta {
    /// `pool` es el de investigadores en su orden fijo, de donde salen los P#.
    pub fn new(
        carpeta: PathBuf,
        nuevo_id: Box<dyn FnMut() -> String>,
        reloj: Box<dyn Fn() -> SystemTime>,
        activos: Vec<String>,
        roles: RolesElegidos,
        pool: Vec<String>,
    ) -> Puerta {
        Puerta {
            carpeta,
            nuevo_id,
            reloj,
            activos,
            roles,
            pool,
            specs: datos::SPECS_JSON.to_string(),
            indice_ronda: 0,
            conversacion_actual: None,
            ronda_actual: None,
            ultima_lectura: None,
            sin_asentar: Cell::new(false),
            profundidad: 0,
            veces_asentado: 0,
            historial: RefCell::default(),
            lecturas_historial: Cell::new(0),
            desfase_local: desfase_local_del_sistema,
            prompt_investigador: HashMap::new(),
            prompt_integrador: None,
            prompt_verificador: None,
            prompt_redactor: None,
            marcas_redactor: None,
            marcas_integrador: None,
            sello_verificaciones: None,
            informe_armado: None,
            copias_de_etapa: HashMap::new(),
        }
    }

    /// La carpeta del informe de la ronda actual, si se armó en este proceso.
    pub fn carpeta_informe_armado(&self) -> Option<&Path> {
        self.informe_armado
            .as_ref()
            .filter(|(r, _)| self.ronda_actual.as_ref() == Some(r))
            .map(|(_, c)| c.as_path())
    }

    pub fn conversacion_actual(&self) -> Option<&str> {
        self.conversacion_actual.as_deref()
    }

    pub fn ronda_actual(&self) -> Option<&str> {
        self.ronda_actual.as_deref()
    }

    /// PART-051 (CAP-017): donde el panel deja las descargas de la ronda antes de guardarlas.
    pub fn carpeta_parcial(&self) -> Option<PathBuf> {
        let r = self.ronda_actual.as_ref()?;
        Some(self.carpeta.join("archivos").join(r).join(".parcial"))
    }

    /// PART-051 (CAP-017, INV-CAP-004): guarda lo que entregó la página de `proveedor` en la investigación,
    /// un hecho «archivo» por archivo distinto (después de su respuesta) y el aviso de éxito o parcial, que
    /// también queda registrado. None si no hubo nada que guardar ni que avisar.
    pub fn registrar_archivos(
        &mut self,
        proveedor: &str,
        entregas: &[archivos::Entrega],
    ) -> io::Result<Option<String>> {
        self.registrar_archivos_de(proveedor, entregas, false)
    }

    /// PART-060 (INF-016): lo mismo con la respuesta del redactor; sus archivos solo van al informe.
    pub fn registrar_archivos_redactor(
        &mut self,
        redactor: &str,
        entregas: &[archivos::Entrega],
    ) -> io::Result<Option<String>> {
        self.registrar_archivos_de(redactor, entregas, true)
    }

    fn registrar_archivos_de(
        &mut self,
        proveedor: &str,
        entregas: &[archivos::Entrega],
        del_redactor: bool,
    ) -> io::Result<Option<String>> {
        let (tipo, campo, etapa) = if del_redactor {
            ("respuesta-redactor", "redactorId", "redaccion")
        } else {
            ("respuesta", "proveedorId", "investigacion")
        };
        self.profundidad += 1;
        let r = (|| -> io::Result<Option<String>> {
            let parcial = self.carpeta_parcial();
            let quitar_temporales = || {
                for e in entregas {
                    if let Ok(t) = &e.archivo {
                        let _ = fs::remove_file(t);
                    }
                }
                // Sin recursión: si quedó algo (una descarga que terminó tarde), la carpeta queda.
                if let Some(d) = &parcial {
                    let _ = fs::remove_dir(d);
                }
            };
            let Some(ronda_id) = self.ronda_actual.clone() else {
                quitar_temporales();
                return Ok(None);
            };
            let id = Texto::from(ronda_id.as_str());
            let leido = self.leer_registro()?;
            let Some(respuesta_id) = leido
                .hechos
                .iter()
                .rev()
                .find(|h| {
                    es_de(h, tipo, &id)
                        && h.texto(campo).and_then(Texto::como_str) == Some(proveedor)
                })
                .and_then(|h| h.texto("id").cloned())
            else {
                quitar_temporales();
                return Ok(None);
            };
            let (mut tipos, mut shas, mut faltan) = (Vec::new(), Vec::new(), Vec::new());
            let mut imagenes = 0;
            for (i, e) in entregas.iter().enumerate() {
                if e.origen == "imagen" {
                    imagenes += 1;
                }
                let nombre = match e.nombre.trim() {
                    "" if e.origen == "imagen" => format!("imagen {imagenes}"),
                    "" => format!("archivo {}", i + 1),
                    n => n.to_string(),
                };
                let guardado = match &e.archivo {
                    Err(m) => Err(*m),
                    Ok(t) if i >= archivos::TOPE_ARCHIVOS => {
                        let _ = fs::remove_file(t);
                        Err(archivos::MOTIVO_TOPE)
                    }
                    // Revisión PART-051: un error de disco en un archivo no deja a los demás sin guardar ni sin aviso.
                    Ok(t) => archivos::guardar(&self.carpeta, &ronda_id, t, &e.nombre)
                        .unwrap_or(Err(archivos::MOTIVO_NO_ENTREGO)),
                };
                let g = match guardado {
                    Err(m) => {
                        faltan.push((nombre, m));
                        continue;
                    }
                    Ok(g) => g,
                };
                // La misma imagen por fetch y por su botón de descarga cuenta una vez.
                if shas.contains(&g.sha256) {
                    continue;
                }
                shas.push(g.sha256.clone());
                tipos.push(g.tipo);
                let h = Hecho::nuevo(
                    "archivo",
                    &[
                        ("id", Valor::Texto((self.nuevo_id)().into())),
                        ("rondaId", Valor::Texto(id.clone())),
                        ("respuestaId", Valor::Texto(respuesta_id.clone())),
                        ("proveedorId", Valor::Texto(proveedor.into())),
                        ("origen", Valor::Texto(e.origen.into())),
                        ("nombreEnPagina", Valor::Texto(e.nombre.as_str().into())),
                        ("tipoArchivo", Valor::Texto(g.tipo.into())),
                        ("bytes", Valor::Entero(g.bytes as i64)),
                        ("sha256", Valor::Texto(g.sha256.as_str().into())),
                        ("ruta", Valor::Texto(g.ruta.as_str().into())),
                        ("capturadoEn", Valor::Texto(self.ahora().into())),
                    ],
                )?;
                self.escribir(&h)?;
            }
            quitar_temporales();
            let quien = dominio::nombre_proveedor(proveedor);
            let aviso = if !faltan.is_empty() {
                archivos::aviso_parcial(&quien, tipos.len(), tipos.len() + faltan.len(), &faltan)
            } else if !tipos.is_empty() {
                archivos::aviso_exito(&quien, &tipos)
            } else {
                return Ok(None);
            };
            let h = Hecho::nuevo(
                "aviso-captura",
                &[
                    ("id", Valor::Texto((self.nuevo_id)().into())),
                    ("rondaId", Valor::Texto(id)),
                    ("etapa", Valor::Texto(etapa.into())),
                    ("proveedorId", Valor::Texto(proveedor.into())),
                    ("enlaceDescarga", Valor::Bool(false)),
                    ("archivos", Valor::Texto(aviso.as_str().into())),
                    ("avisadoEn", Valor::Texto(self.ahora().into())),
                ],
            )?;
            self.escribir(&h)?;
            Ok(Some(aviso))
        })();
        self.asentar(r)
    }

    fn ahora(&self) -> String {
        formatear_utc((self.reloj)())
    }

    fn escribir(&self, hecho: &Hecho) -> io::Result<()> {
        self.sin_asentar.set(true);
        registro::agregar(
            &self.carpeta,
            self.conversacion_actual
                .as_deref()
                .expect("sin conversación"),
            hecho,
        )
    }

    /// D21: cierra una operación; la de más afuera asienta en el disco lo que se escribió, una vez
    /// (File::sync_data), y no una vez por línea. Si asentar falla, la operación falla.
    fn asentar<T>(&mut self, r: io::Result<T>) -> io::Result<T> {
        self.profundidad -= 1;
        if self.profundidad > 0 || !self.sin_asentar.replace(false) {
            return r;
        }
        let asentado = match &self.conversacion_actual {
            Some(c) => registro::asentar(&self.carpeta, c),
            None => Ok(()),
        };
        self.veces_asentado += 1;
        if asentado.is_err() {
            // Sigue pendiente: la próxima operación lo reintenta (revisión cierre E6).
            self.sin_asentar.set(true);
        }
        r.and_then(|v| asentado.map(|()| v))
    }

    /// REG-008: el registro de la conversación en curso; se relee solo si el archivo cambió de largo o
    /// de fecha. Dos lecturas sin cambios devuelven la misma instancia.
    pub fn leer_registro(&mut self) -> io::Result<Rc<RegistroLeido>> {
        let Some(conversacion) = self.conversacion_actual.clone() else {
            return Ok(Rc::default());
        };
        let meta = match fs::metadata(registro::ruta_archivo(&self.carpeta, &conversacion)) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Rc::default()),
            Err(e) => return Err(e),
        };
        let (largo, fecha) = (meta.len(), meta.modified()?);
        if let Some((c, l, f, r)) = &self.ultima_lectura
            && *c == conversacion
            && *l == largo
            && *f == fecha
        {
            return Ok(Rc::clone(r));
        }
        // Se mide antes de leer: si el archivo crece en el medio, la próxima llamada ve otro largo y relee.
        let leido = Rc::new(registro::leer_archivo(&self.carpeta, &conversacion)?);
        self.ultima_lectura = Some((conversacion, largo, fecha, Rc::clone(&leido)));
        Ok(leido)
    }

    /// REG-014: al arrancar, la última ronda (por índice) de la conversación no de prueba más nueva
    /// (por creadaEn). Solo lee; un archivo que no se puede leer se salta.
    pub fn restaurar_ronda_activa(&mut self) {
        let mut mejor: Option<(Option<Texto>, String, Hecho)> = None;
        for id in archivos_de_conversacion(&self.carpeta) {
            let Ok(leido) = registro::leer_archivo(&self.carpeta, &id) else {
                continue;
            };
            let id_t = Texto::from(id.as_str());
            let Some(conversacion) = leido
                .hechos
                .iter()
                .find(|h| h.tipo() == "conversacion" && h.texto("id") == Some(&id_t))
            else {
                continue;
            };
            if conversacion.valor("esPrueba") == &Valor::Bool(true) {
                continue;
            }
            let mut ultima: Option<&Hecho> = None;
            for r in leido
                .hechos
                .iter()
                .filter(|h| h.tipo() == "ronda" && h.texto("conversacionId") == Some(&id_t))
            {
                if ultima.is_none_or(|u| r.entero("indice") > u.entero("indice")) {
                    ultima = Some(r);
                }
            }
            let Some(ultima) = ultima else { continue };
            let creada = texto_de(conversacion, "creadaEn");
            if mejor.as_ref().is_none_or(|(c, _, _)| creada > *c) {
                mejor = Some((creada, id, ultima.clone()));
            }
        }
        let Some((_, id, ronda)) = mejor else { return };
        self.conversacion_actual = Some(id);
        self.ronda_actual = ronda.texto("id").map(|t| t.para_mostrar().into_owned());
        self.indice_ronda = ronda.entero("indice").unwrap_or(0) + 1;
    }

    /// Lo leído de `ruta` para el historial: de la memoria si el archivo no cambió de largo ni de
    /// fecha, como leer_registro. Un archivo que no se puede leer no se recuerda.
    fn recordado(&self, ruta: &Path, leer: impl FnOnce() -> io::Result<Leido>) -> Option<Leido> {
        let meta = fs::metadata(ruta).ok()?;
        let (largo, fecha) = (meta.len(), meta.modified().ok()?);
        if let Some((l, f, v)) = self.historial.borrow().get(ruta)
            && (*l, *f) == (largo, fecha)
        {
            return Some(v.clone());
        }
        // Se mide antes de leer: si el archivo crece en el medio, la próxima llamada ve otro largo y relee.
        let v = leer().ok()?;
        self.lecturas_historial
            .set(self.lecturas_historial.get() + 1);
        self.historial
            .borrow_mut()
            .insert(ruta.to_path_buf(), (largo, fecha, v.clone()));
        Some(v)
    }

    /// REG-015: las rondas de este aparato, la más nueva primero, sin las conversaciones de prueba.
    pub fn rondas_anteriores(&self) -> Vec<RondaAnterior> {
        let mut informes: Vec<(PathBuf, Rc<str>)> = Vec::new();
        if let Ok(dir) = fs::read_dir(self.carpeta.join("informes")) {
            let mut carpetas: Vec<PathBuf> = dir
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_dir())
                .collect();
            carpetas.sort();
            for c in carpetas {
                let md = c.join(format!(
                    "{}.md",
                    c.file_name().unwrap_or_default().to_string_lossy()
                ));
                // Un .md que otro programa tiene abierto no bloquea a los demás.
                let leido = self.recordado(&md, || {
                    let b = fs::read(&md)?;
                    Ok(Leido::Informe(
                        String::from_utf8_lossy(&b).replace("\r\n", "\n").into(),
                    ))
                });
                if let Some(Leido::Informe(t)) = leido {
                    informes.push((c, t));
                }
            }
        }
        let mut rondas = Vec::new();
        for id in archivos_de_conversacion(&self.carpeta) {
            let ruta = registro::ruta_archivo(&self.carpeta, &id);
            let Some(Leido::Registro(leido)) = self.recordado(&ruta, || {
                registro::leer_archivo(&self.carpeta, &id).map(|r| Leido::Registro(Rc::new(r)))
            }) else {
                continue;
            };
            let hechos = &leido.hechos;
            let id_t = Texto::from(id.as_str());
            let es_real = hechos
                .iter()
                .find(|h| h.tipo() == "conversacion" && h.texto("id") == Some(&id_t))
                .is_some_and(|c| c.valor("esPrueba") == &Valor::Bool(false));
            if !es_real {
                continue;
            }
            for r in hechos
                .iter()
                .filter(|h| h.tipo() == "ronda" && h.texto("conversacionId") == Some(&id_t))
            {
                let ronda_id = texto_de(r, "id");
                let marca = format!(
                    "Ronda: {}\n",
                    ronda_id
                        .as_ref()
                        .map(|t| t.para_mostrar())
                        .unwrap_or_default()
                );
                rondas.push(RondaAnterior {
                    indice: r.entero("indice").unwrap_or(0),
                    enviada_en: texto_de(r, "enviadaEn"),
                    pregunta: dominio::pregunta_efectiva_de_ronda(hechos, r)
                        .or(r.texto("prompt"))
                        .cloned(),
                    etapa: dominio::etapa_de_ronda(
                        hechos,
                        ronda_id.as_ref().unwrap_or(&Texto::default()),
                        self.pool.len(),
                    ),
                    carpeta_informe: informes
                        .iter()
                        .rev()
                        .find(|(_, t)| t.contains(&marca))
                        .map(|(c, _)| c.clone()),
                    ronda_id,
                });
            }
        }
        // Orden estable, como OrderByDescending(enviadaEn, Ordinal).ThenByDescending(indice).
        rondas.sort_by(|a, b| {
            b.enviada_en
                .cmp(&a.enviada_en)
                .then(b.indice.cmp(&a.indice))
        });
        rondas
    }

    /// REG-016 (D13): vuelve a la etapa Pregunta sin escribir nada y olvida lo pegado en esta ronda;
    /// la conversación sigue.
    pub fn abandonar_ronda(&mut self) {
        self.ronda_actual = None;
        self.prompt_investigador.clear();
        self.prompt_integrador = None;
        self.prompt_verificador = None;
        self.prompt_redactor = None;
        self.marcas_redactor = None;
        self.marcas_integrador = None;
        self.sello_verificaciones = None;
    }

    /// REG-009: la conversación de la app nunca es de prueba.
    fn asegurar_conversacion(&mut self) -> io::Result<()> {
        if self.conversacion_actual.is_some() {
            return Ok(());
        }
        let id = (self.nuevo_id)();
        let h = Hecho::nuevo(
            "conversacion",
            &[
                ("id", Valor::Texto(id.as_str().into())),
                ("creadaEn", Valor::Texto(self.ahora().into())),
                ("esPrueba", Valor::Bool(false)),
            ],
        )?;
        // Vigente solo si su hecho quedó escrito: si no, las rondas irían a un registro sin conversación
        // y no se restaurarían (revisión PART-003; la Unity la fijaba antes de escribir).
        registro::agregar(&self.carpeta, &id, &h)?;
        self.conversacion_actual = Some(id);
        self.sin_asentar.set(true);
        Ok(())
    }

    /// REG-010: escribe la Ronda con su semilla y, como condición suya, qué proveedores estaban
    /// cargados y quién integra.
    pub fn abrir_ronda(&mut self, prompt: impl Into<Texto>) -> io::Result<String> {
        self.profundidad += 1;
        let r = (|| -> io::Result<String> {
            self.asegurar_conversacion()?;
            let semilla = (self.nuevo_id)();
            let id = (self.nuevo_id)();
            let conversacion = self.conversacion_actual.clone().unwrap_or_default();
            let ronda = Hecho::nuevo(
                "ronda",
                &[
                    ("id", Valor::Texto(id.as_str().into())),
                    ("conversacionId", Valor::Texto(conversacion.into())),
                    ("indice", Valor::Entero(self.indice_ronda)),
                    ("prompt", Valor::Texto(prompt.into())),
                    ("enviadaEn", Valor::Texto(self.ahora().into())),
                    ("semilla", Valor::Texto(semilla.into())),
                ],
            )?;
            self.escribir(&ronda)?;
            self.indice_ronda += 1;
            let condicion = Hecho::nuevo(
                "condicion-proveedores-cargados",
                &[
                    ("id", Valor::Texto((self.nuevo_id)().into())),
                    ("rondaId", Valor::Texto(id.as_str().into())),
                    (
                        "proveedores",
                        Valor::Lista(
                            self.activos
                                .iter()
                                .map(|a| Valor::Texto(a.as_str().into()))
                                .collect(),
                        ),
                    ),
                    (
                        "integrador",
                        Valor::Texto(self.roles.integrador.as_str().into()),
                    ),
                    ("registradoEn", Valor::Texto(self.ahora().into())),
                ],
            )?;
            self.escribir(&condicion)?;
            self.ronda_actual = Some(id.clone());
            Ok(id)
        })();
        self.asentar(r)
    }

    /// REG-011: un intento por proveedor, también los que fallaron. Sin ronda abierta es un error.
    pub fn registrar_intentos(
        &mut self,
        resultados: &[(&str, bool, Option<&str>)],
    ) -> io::Result<()> {
        self.profundidad += 1;
        let r = (|| -> io::Result<()> {
            let ronda_id = self.ronda_actual.clone().ok_or_else(|| {
                io::Error::other("no hay una ronda abierta para registrar los intentos")
            })?;
            let ahora = self.ahora();
            for (proveedor, ok, error) in resultados {
                let h = Hecho::nuevo(
                    "intento",
                    &[
                        ("id", Valor::Texto((self.nuevo_id)().into())),
                        ("rondaId", Valor::Texto(ronda_id.as_str().into())),
                        ("proveedorId", Valor::Texto((*proveedor).into())),
                        ("ok", Valor::Bool(*ok)),
                        (
                            "error",
                            error.map_or(Valor::Nulo, |e| Valor::Texto(e.into())),
                        ),
                        ("enviadoEn", Valor::Texto(ahora.as_str().into())),
                    ],
                )?;
                self.escribir(&h)?;
            }
            Ok(())
        })();
        self.asentar(r)
    }

    /// OPE-001: la ronda en curso con su pregunta y la última respuesta de cada proveedor del pool; se
    /// niega con el motivo exacto si falta algo.
    fn preparar_ronda(&mut self, pool: &[&str]) -> io::Result<RondaPreparada> {
        let (Some(_), Some(ronda_id)) = (&self.conversacion_actual, self.ronda_actual.clone())
        else {
            return Err(falla(
                "no hay una ronda activa: captura las respuestas del pool antes de pegar la revisión de pares",
            ));
        };
        let leido = self.leer_registro()?;
        let id = Texto::from(ronda_id.as_str());
        let ronda = leido
            .hechos
            .iter()
            .find(|h| h.tipo() == "ronda" && h.texto("id") == Some(&id))
            .ok_or_else(|| falla("no se encontró la ronda actual en el registro"))?
            .clone();
        let pregunta = dominio::pregunta_efectiva_de_ronda(&leido.hechos, &ronda)
            .cloned()
            .ok_or_else(|| {
                falla(format!(
                    "la ronda {ronda_id} no tiene pregunta registrada: declárala antes de pegar la revisión de pares"
                ))
            })?;
        // UltimaPorProveedor: gana la última captura de cada uno.
        let mut ultimas: HashMap<String, Hecho> = HashMap::new();
        for r in leido
            .hechos
            .iter()
            .filter(|h| h.tipo() == "respuesta" && h.texto("rondaId") == Some(&id))
        {
            if let Some(p) = r.texto("proveedorId").and_then(Texto::como_str)
                && pool.contains(&p)
            {
                ultimas.insert(p.to_string(), r.clone());
            }
        }
        let faltantes: Vec<&str> = pool
            .iter()
            .copied()
            .filter(|p| !ultimas.contains_key(*p))
            .collect();
        if !faltantes.is_empty() {
            return Err(falla(format!(
                "faltan respuestas capturadas en esta ronda: {}. Usa \"Capturar\" antes de pegar la revisión de pares",
                faltantes.join(", ")
            )));
        }
        Ok((leido, ronda, pregunta, ultimas))
    }

    /// OPE-002 y OPE-012: los cuerpos con la semilla persistida de la ronda. La primera vez escribe el
    /// sello; después lo compara con el recién calculado y, si discrepa, se niega sin escribir nada.
    fn armar_y_persistir_cuerpos(
        &mut self,
        pool: &[&str],
    ) -> io::Result<(Texto, revision_pares::CuerposPorInvestigador)> {
        let (leido, ronda, pregunta, ultimas) = self.preparar_ronda(pool)?;
        let ronda_id = ronda.texto("id").cloned().unwrap_or_default();
        let resultado = self.cuerpos_de_ronda(&leido, &ronda, &ultimas, pool)?;
        let existente: Vec<&Hecho> = leido
            .hechos
            .iter()
            .filter(|h| h.tipo() == "sello" && h.texto("rondaId") == Some(&ronda_id))
            .collect();
        if !existente.is_empty() {
            if let Some(motivo) = discrepancia_de_sello(&existente, &resultado.sello) {
                return Err(falla(format!(
                    "el sello ya persistido para la ronda {} no coincide con el que se acaba de calcular ({motivo}) — posible cambio en las respuestas, la semilla o el orden del pool entre consolidaciones. No se escribió nada.",
                    ronda_id.para_mostrar()
                )));
            }
            return Ok((pregunta, resultado));
        }
        for s in &resultado.sello {
            let h = Hecho::nuevo(
                "sello",
                &[
                    ("id", Valor::Texto((self.nuevo_id)().into())),
                    ("rondaId", Valor::Texto(ronda_id.clone())),
                    ("label", Valor::Texto(s.label.as_str().into())),
                    (
                        "codigoEstable",
                        Valor::Texto(s.codigo_estable.as_str().into()),
                    ),
                    (
                        "panelSourceId",
                        Valor::Texto(s.panel_source_id.as_str().into()),
                    ),
                    ("replyId", Valor::Texto(s.reply_id.clone())),
                    ("attemptId", Valor::Texto(s.attempt_id.clone())),
                ],
            )?;
            self.escribir(&h)?;
        }
        Ok((pregunta, resultado))
    }

    /// ArmarCuerposDeRonda: los cuerpos de todos los investigadores con la semilla persistida de la
    /// ronda, sin escribir nada.
    fn cuerpos_de_ronda(
        &mut self,
        leido: &RegistroLeido,
        ronda: &Hecho,
        ultimas: &HashMap<String, Hecho>,
        pool: &[&str],
    ) -> io::Result<revision_pares::CuerposPorInvestigador> {
        // Sin semilla no hay barajado que reproducir, y simular uno inventaría un dato.
        let Some(semilla) = ronda.texto("semilla") else {
            return Err(falla(format!(
                "ronda {} no tiene semilla persistida: no se puede armar un cuerpo anonimizado reproducible sobre una ronda sin semilla.",
                ronda
                    .texto("id")
                    .cloned()
                    .unwrap_or_default()
                    .para_mostrar()
            )));
        };
        let mut urls_por: HashMap<&Texto, Vec<Texto>> = HashMap::new();
        for c in leido.hechos.iter().filter(|h| h.tipo() == "cita") {
            if let (Some(r), Some(u)) = (c.texto("respuestaId"), c.texto("url")) {
                urls_por.entry(r).or_default().push(u.clone());
            }
        }
        let para_operar: Vec<RespuestaParaOperar> = pool
            .iter()
            .map(|p| {
                let r = &ultimas[*p];
                let id = r.texto("id").cloned().unwrap_or_default();
                RespuestaParaOperar {
                    proveedor_id: p.to_string(),
                    urls_citadas: urls_por.get(&id).cloned().unwrap_or_default(),
                    reply_id: id.clone(),
                    attempt_id: id,
                    texto: r.texto("textoOriginal").cloned().unwrap_or_default(),
                }
            })
            .collect();
        let orden = orden_de_los_p(leido, &ronda.texto("id").cloned().unwrap_or_default(), pool);
        let nuevo_id = &mut self.nuevo_id;
        revision_pares::armar_cuerpos_por_investigador(
            &para_operar,
            pool,
            &orden,
            revision_pares::hash_semilla(semilla),
            &revision_pares::Delatores::de_la_ronda(&self.specs, pool),
            &mut || nuevo_id(),
        )
        .map_err(falla)
    }

    // PART-026 (4.2): 6 hexadecimales nuevos por pegado, para que un nombre no se repita dentro del minuto.
    fn azar_de_nombre(&mut self) -> String {
        (self.nuevo_id)()
            .chars()
            .filter(char::is_ascii_hexdigit)
            .rev()
            .take(6)
            .collect()
    }

    // "AAAA-MM-DD-HHMM" con la hora local, para los nombres de archivo que ve Juan.
    fn sello_de_archivo(&self) -> String {
        let t = (self.reloj)();
        let d = (self.desfase_local)(t);
        let local = if d >= 0 {
            t + Duration::from_secs(d as u64)
        } else {
            t - Duration::from_secs(d.unsigned_abs())
        };
        let s = formatear_utc(local);
        format!("{}-{}{}", &s[..10], &s[11..13], &s[14..16])
    }

    /// PART-053 (AC3): los archivos de la última respuesta de cada proveedor de {origenes}, en el orden del
    /// pool y de captura; k cuenta todos los de la respuesta, pasen o no, para que P3-2 sea el mismo archivo
    /// en todas las etapas. Los que pasan quedan copiados, anónimos, en
    /// archivos/<ronda>/etapas/<etapa>/P{n}-{k}.{ext}, una copia para todos los destinos; el original no se toca.
    pub fn archivos_para_etapa(
        &mut self,
        etapa: &str,
        destino: &str,
        origenes: &[&str],
    ) -> io::Result<Vec<ArchivoDeEtapa>> {
        if !archivos::nombre_simple(etapa) || !archivos::nombre_simple(destino) {
            return Err(falla(format!(
                "etapa o destino inválido: {etapa}/{destino}"
            )));
        }
        let pool = self.pool.clone();
        let pool = &strs(&pool)[..];
        let Some(ronda_id) = self.ronda_actual.clone() else {
            return Err(falla("no hay una ronda activa"));
        };
        let leido = self.leer_registro()?;
        let id = Texto::from(ronda_id.as_str());
        // La última captura de cada uno; un proveedor sin respuesta no aporta archivos ni frena la etapa.
        let mut ultimas: HashMap<&str, &Hecho> = HashMap::new();
        for r in leido
            .hechos
            .iter()
            .filter(|h| h.tipo() == "respuesta" && h.texto("rondaId") == Some(&id))
        {
            if let Some(p) = r.texto("proveedorId").and_then(Texto::como_str) {
                ultimas.insert(p, r);
            }
        }
        let codigos = revision_pares::codigos_estables(&orden_de_los_p(&leido, &id, pool));
        let delatores = revision_pares::Delatores::de_la_ronda(&self.specs, pool);
        // PART-057 (AC3): una carpeta por etapa, no por destino; la copia es la misma para todos.
        let carpeta = self
            .carpeta
            .join("archivos")
            .join(&ronda_id)
            .join("etapas")
            .join(etapa);
        let mut v = Vec::new();
        for p in pool.iter().filter(|p| origenes.contains(p)) {
            let Some(respuesta) = ultimas.get(p).map(|r| r.texto("id")) else {
                continue;
            };
            let de_la_respuesta = leido
                .hechos
                .iter()
                .filter(|h| h.tipo() == "archivo" && h.texto("respuestaId") == respuesta);
            for (k, h) in de_la_respuesta.enumerate() {
                let tipo = h
                    .texto("tipoArchivo")
                    .and_then(Texto::como_str)
                    .unwrap_or("otro");
                // La ruta viene del registro; aun así solo se lee dentro de archivos/. Un archivo que no se lee o
                // no se copia lleva su motivo y no frena a los demás.
                let ruta = h
                    .texto("ruta")
                    .and_then(Texto::como_str)
                    .unwrap_or_default();
                let valida = ruta_de_archivo_segura(ruta);
                // PART-057 (AC3): lo ya revisado y copiado en esta etapa sirve tal cual, si la copia sigue ahí.
                // La clave lleva los términos de la ronda; la copia guardada vale si su sha sigue siendo el suyo.
                let clave = (
                    carpeta.clone(),
                    ruta.to_string(),
                    format!("{}-{}", codigos[*p], k + 1),
                    delatores.terminos().join("\n"),
                );
                // PART-058 (AC4): el sha256 se calcula solo si el largo o la fecha cambiaron.
                if let Some((nombre, copia, aparte, guardada)) = self.copias_de_etapa.get(&clave)
                    && copia.as_ref().map_or(true, |(r, sha)| {
                        (guardada.is_some() && huella(r) == *guardada)
                            || fs::read(r).is_ok_and(|b| archivos::sha256_hex(&b) == *sha)
                    })
                {
                    v.push(ArchivoDeEtapa {
                        nombre: nombre.clone(),
                        proveedor_id: p.to_string(),
                        tipo: tipo.to_string(),
                        copia: copia.clone(),
                        aparte: *aparte,
                    });
                    continue;
                }
                let original = valida
                    .then(|| fs::read(self.carpeta.join(ruta)).ok())
                    .flatten();
                // PART-054 (AC7): un tipo «otro» va con la extensión que dio la página: el texto como
                // «.<ext>.txt» (sin extensión, «.txt»), el binario como «.<ext>» (sin extensión, «.bin»), aparte.
                let de_pagina = h
                    .texto("nombreEnPagina")
                    .and_then(Texto::como_str)
                    .and_then(archivos::extension_de_pagina);
                let aparte = tipo == "otro"
                    && original
                        .as_deref()
                        .is_some_and(|b| !anonimizar::es_texto(b));
                let ext = match (tipo, de_pagina) {
                    ("otro", Some(e)) if aparte => e,
                    ("otro", None) if aparte => "bin".into(),
                    ("otro", Some(e)) => format!("{e}.txt"),
                    ("otro", None) => "txt".into(),
                    (t, _) => archivos::extension(t).into(),
                };
                let nombre = format!("{}-{}.{ext}", codigos[*p], k + 1);
                let copia = match original {
                    None => Err(archivos::MOTIVO_NO_SE_LEYO),
                    Some(original) => anonimizar::copia_anonima(tipo, &original, &delatores)
                        .and_then(|b| {
                            let destino = carpeta.join(&nombre);
                            fs::create_dir_all(&carpeta)
                                .and_then(|()| fs::write(&destino, &b))
                                .map(|()| (destino, archivos::sha256_hex(&b)))
                                .map_err(|_| archivos::MOTIVO_NO_SE_COPIO)
                        }),
                };
                // Un fallo de lectura o de escritura puede ser pasajero: no se guarda y el próximo destino reintenta.
                if !matches!(
                    copia,
                    Err(archivos::MOTIVO_NO_SE_LEYO | archivos::MOTIVO_NO_SE_COPIO)
                ) {
                    let guardada = copia.as_ref().ok().and_then(|(r, _)| huella(r));
                    self.copias_de_etapa
                        .insert(clave, (nombre.clone(), copia.clone(), aparte, guardada));
                }
                v.push(ArchivoDeEtapa {
                    nombre,
                    proveedor_id: p.to_string(),
                    tipo: tipo.to_string(),
                    copia,
                    aparte,
                });
            }
        }
        Ok(v)
    }

    /// PART-053 (AC5): lo que pasa a la página de {destino} en {etapa}. Revisa los archivos de los demás
    /// investigadores en la revisión de pares, los de las respuestas que citan sus hallazgos en la verificación
    /// y los de todas en el resto. Se corta antes de arrastrar: la página que pasa su tope rechaza el arrastre
    /// entero. El archivo propio de la etapa (el .txt) cuenta en el tope.
    pub fn adjuntos_para(
        &mut self,
        etapa: &str,
        destino: &str,
        con_archivo_propio: bool,
    ) -> io::Result<Adjuntos> {
        let pool = self.pool.clone();
        let pool = strs(&pool);
        // PART-062 (AC4): en la revisión de pares los archivos del propio destino los quita van_al_destino, abajo.
        let origenes: Vec<&str> = match etapa {
            "verificacion" => {
                let (_, _, hallazgos) = self.rescate_y_hallazgos()?;
                let leido = self.leer_registro()?;
                let ronda = Texto::from(self.ronda_actual.clone().unwrap_or_default().as_str());
                let codigos =
                    revision_pares::codigos_estables(&orden_de_los_p(&leido, &ronda, &pool));
                pool.iter()
                    .copied()
                    .filter(|p| {
                        hallazgos.iter().any(|h| {
                            h.etiquetas
                                .iter()
                                .any(|e| e.como_str() == codigos.get(*p).map(String::as_str))
                        })
                    })
                    .collect()
            }
            _ => pool.clone(),
        };
        // PART-058 (AC1): la revisión de pares y la verificación se envían con la búsqueda web activa (ESC-015).
        let con_busqueda = matches!(etapa, "revision-pares" | "verificacion");
        let (maximo, rechaza) = datos::adjuntos_de(&self.specs, destino, con_busqueda);
        let motivo = datos::motivo_adjuntos_de(&self.specs, destino);
        let todos = self.archivos_para_etapa(etapa, destino, &origenes)?;
        // D97 (PART-062 AC4): ningún archivo de un investigador va a su propio destino y todo archivo de otro va
        // (verificado::van_al_destino, demostrada con Verus). Un dueño fuera del pool nunca coincide con el destino.
        let duenos: Vec<usize> = todos
            .iter()
            .map(|a| {
                pool.iter()
                    .position(|p| *p == a.proveedor_id)
                    .unwrap_or(usize::MAX)
            })
            .collect();
        let yo = pool
            .iter()
            .position(|p| *p == destino)
            .unwrap_or(pool.len());
        let todos = todos
            .into_iter()
            .zip(verificado::van_al_destino(&duenos, yo))
            .filter_map(|(a, va)| va.then_some(a))
            .collect();
        Ok(filtrar_para_la_pagina(
            todos,
            maximo,
            &rechaza,
            con_archivo_propio,
            motivo.as_deref(),
        ))
    }
}

/// PART-058 (AC5): el orden de los P de la ronda: el de su sello si ya lo tiene (sus códigos no cambian); si copió
/// respuestas de otra ronda con sello, el de esa (la revisión de pares reutilizada nombra esos P); si no, el barajado
/// de su semilla. Sin semilla, el del pool.
fn orden_de_los_p<'a>(leido: &RegistroLeido, ronda_id: &Texto, pool: &[&'a str]) -> Vec<&'a str> {
    let sello = sello_por_proveedor(leido, ronda_id);
    let origen = || {
        leido
            .hechos
            .iter()
            .filter(|h| es_de(h, "respuesta", ronda_id))
            .find_map(|h| texto_en(h.valor("copiadaDe"), "rondaId"))
    };
    let sello = if sello.is_empty() {
        origen().map_or(sello, |o| sello_por_proveedor(leido, o))
    } else {
        sello
    };
    if !sello.is_empty() {
        let mut v = pool.to_vec();
        v.sort_by_key(|p| sello.get(p).copied().unwrap_or(usize::MAX));
        return v;
    }
    leido
        .hechos
        .iter()
        .find(|h| h.tipo() == "ronda" && h.texto("id") == Some(ronda_id))
        .and_then(|r| r.texto("semilla"))
        .map_or_else(
            || pool.to_vec(),
            |s| revision_pares::orden_de_los_p(pool, s),
        )
}

// El número de cada P del sello de una ronda, por proveedor.
fn sello_por_proveedor<'h>(leido: &'h RegistroLeido, ronda_id: &Texto) -> HashMap<&'h str, usize> {
    leido
        .hechos
        .iter()
        .filter(|h| es_de(h, "sello", ronda_id))
        .filter_map(|h| {
            let p = h.texto("panelSourceId")?.como_str()?;
            let n = h
                .texto("codigoEstable")?
                .como_str()?
                .strip_prefix('P')?
                .parse()
                .ok()?;
            Some((p, n))
        })
        .collect()
}

/// PART-053 (AC5): lo que la página acepta, hasta su tope; el archivo propio de la etapa ocupa un lugar.
fn filtrar_para_la_pagina(
    todos: Vec<ArchivoDeEtapa>,
    maximo: Option<usize>,
    rechaza: &[String],
    con_archivo_propio: bool,
    // PART-056 (AC4): el motivo de la spec reemplaza al del tope.
    motivo_del_tope: Option<&str>,
) -> Adjuntos {
    let mut cupo = maximo.map(|m| m.saturating_sub(usize::from(con_archivo_propio)));
    let mut a = Adjuntos::default();
    for x in todos {
        let motivo = match &x.copia {
            Err(m) => Some(m.to_string()),
            // La extensión con la que llega a la página: la del nombre anónimo.
            Ok(_)
                if Path::new(&x.nombre)
                    .extension()
                    .is_some_and(|e| rechaza.iter().any(|r| e.eq_ignore_ascii_case(r))) =>
            {
                Some(archivos::MOTIVO_PAGINA_RECHAZA.into())
            }
            Ok(_) if cupo == Some(0) => Some(motivo_del_tope.map_or_else(
                || archivos::motivo_tope_pagina(maximo.unwrap_or(0)),
                str::to_string,
            )),
            Ok(_) => None,
        };
        match (motivo, x.copia) {
            (Some(m), _) => a.no_pasan.push((x.nombre, x.proveedor_id, m)),
            (None, Ok((ruta, sha))) => {
                cupo = cupo.map(|c| c - 1);
                let lista = if x.aparte {
                    &mut a.aparte
                } else {
                    &mut a.archivos
                };
                lista.push((x.nombre, x.proveedor_id, ruta, sha));
            }
            (None, Err(_)) => unreachable!("un Err siempre trae motivo"),
        }
    }
    a
}

impl Puerta {
    /// OPE-013: la revisión de pares de un panel, pegada (el prompt entero con sus marcas) o con archivo (el
    /// prompt sin cuerpo, y el cuerpo con sus marcas en un .txt). Escribe el sello la primera vez.
    pub fn armar_revision_pares(
        &mut self,
        investigador_id: &str,
        con_archivo: bool,
    ) -> io::Result<RevisionPares> {
        self.profundidad += 1;
        let r = (|| -> io::Result<RevisionPares> {
            let pool = self.pool.clone();
            let pool = &strs(&pool)[..];
            if !pool.contains(&investigador_id) {
                return Err(falla(format!(
                    "\"{}\" no es un investigador del pool: no tiene cuerpo que operar",
                    dominio::nombre_proveedor(investigador_id)
                )));
            }
            let (pregunta, resultado) = self.armar_y_persistir_cuerpos(pool)?;
            let cuerpo = resultado
                .cuerpos
                .iter()
                .find(|c| c.investigador_id == investigador_id)
                .expect("un cuerpo por investigador del pool");
            let token = (self.nuevo_id)();
            let marca_fin = format!("[[CC-MARCA-FIN-{token}]]");
            // Cuerpo y marcas siguen en UTF-16 hasta el final: un solo paso a Texto.
            if con_archivo {
                let prompt = revision_pares::prompt_con_archivo(
                    &pregunta,
                    cuerpo.respuestas_para_investigador.len(),
                );
                let (mut unidades, mut marcas) = revision_pares::marcas_intercaladas(
                    &revision_pares::cuerpo_de(&cuerpo.respuestas_para_investigador),
                    &token,
                    INTERVALO_MARCA,
                );
                unidades.extend(format!("\n{marca_fin}\n").encode_utf16());
                marcas.push(marca_fin);
                let archivo = Texto::desde_utf16(&unidades);
                // PART-022, R27: ningún código estable en el nombre; 6 hexadecimales nuevos por panel.
                let azar = self.azar_de_nombre();
                let nombre = format!("respuestas-{}-{azar}.txt", self.sello_de_archivo());
                let cabecera = Texto::from(format!("\n\n=== ARCHIVO ADJUNTO: {nombre} ===\n"));
                return Ok(RevisionPares {
                    investigador_id: investigador_id.to_string(),
                    prompt_completo: concatenar(&[&prompt, &cabecera, &archivo]),
                    texto: prompt,
                    cuerpo_archivo: Some(archivo),
                    nombre_archivo: Some(nombre),
                    marcas,
                });
            }
            // Las marcas van sobre el texto ENTERO; sin salto final, que cada editor trata distinto.
            let (mut unidades, mut marcas) = revision_pares::marcas_intercaladas(
                &revision_pares::prompt_revision_pares_utf16(
                    &pregunta,
                    &cuerpo.respuestas_para_investigador,
                ),
                &token,
                INTERVALO_MARCA,
            );
            unidades.extend(format!("\n{marca_fin}").encode_utf16());
            marcas.push(marca_fin);
            let completo = Texto::desde_utf16(&unidades);
            Ok(RevisionPares {
                investigador_id: investigador_id.to_string(),
                texto: completo.clone(),
                cuerpo_archivo: None,
                nombre_archivo: None,
                marcas,
                prompt_completo: completo,
            })
        })();
        self.asentar(r)
    }

    /// TablaDeRonda (INT-001, INT-002): la tabla de hallazgos de la ronda tal como la ve el
    /// integrador; el verificador y el redactor citan sus H##.
    fn tabla_de_ronda(&mut self, pool: &[&str], rol: &str) -> io::Result<DatosDeRol> {
        let (Some(_), Some(ronda_id)) = (&self.conversacion_actual, self.ronda_actual.clone())
        else {
            return Err(falla("no hay una ronda activa"));
        };
        let leido = self.leer_registro()?;
        let id = Texto::from(ronda_id.as_str());
        let ronda = leido
            .hechos
            .iter()
            .find(|h| h.tipo() == "ronda" && h.texto("id") == Some(&id))
            .ok_or_else(|| falla("no se encontró la ronda actual en el registro"))?
            .clone();
        let Some(semilla) = ronda.texto("semilla").map(revision_pares::hash_semilla) else {
            return Err(falla("la ronda no tiene semilla persistida"));
        };
        let pregunta = dominio::pregunta_efectiva_de_ronda(&leido.hechos, &ronda)
            .cloned()
            .ok_or_else(|| {
                falla(format!(
                    "la ronda {ronda_id} no tiene pregunta registrada válida: declárala antes de pegar el {rol}"
                ))
            })?;
        let tabla = prompts::armar_tabla_hallazgos(&para_tabla(&leido.hechos, &id), pool, semilla)
            .map_err(falla)?;
        Ok((leido, ronda, pregunta, tabla))
    }

    /// INT-003 y PART-022 (B4): el prompt del integrador y, en un archivo adjunto con marcas, la tabla
    /// de hallazgos de la ronda. No escribe nada.
    pub fn armar_integrador(&mut self) -> io::Result<ArchivoRedactor> {
        let pool = self.pool.clone();
        let (_, _, pregunta, tabla) = self.tabla_de_ronda(&strs(&pool), "integrador")?;
        let token = (self.nuevo_id)();
        let (mut unidades, marcas) = revision_pares::marcas_intercaladas(
            &prompts::armar_archivo_integrador(&tabla.para_prompt).a_utf16(),
            &token,
            INTERVALO_MARCA,
        );
        let marca_fin = format!("[[CC-MARCA-FIN-{token}]]");
        unidades.extend(format!("\n{marca_fin}\n").encode_utf16());
        let archivo = Texto::desde_utf16(&unidades);
        let nombre = format!(
            "integrador-{}-{}.txt",
            self.sello_de_archivo(),
            self.azar_de_nombre()
        );
        let prompt = prompts::armar_prompt_integrador(&pregunta);
        let cabecera = Texto::from(format!("\n\n=== ARCHIVO ADJUNTO: {nombre} ===\n"));
        Ok(ArchivoRedactor {
            prompt_completo: concatenar(&[&prompt, &cabecera, &archivo]),
            prompt,
            cuerpo_archivo: archivo,
            nombre_archivo: nombre,
            marca_primera: marcas.first().cloned().unwrap_or_else(|| marca_fin.clone()),
            marca_ultima: marca_fin,
            sello_verificaciones: Vec::new(),
            aviso: None,
        })
    }

    /// El prompt del integrador tal como lo lee el investigador, con el archivo adjunto incluido.
    pub fn armar_prompt_integrador(&mut self) -> io::Result<Texto> {
        Ok(self.armar_integrador()?.prompt_completo)
    }

    /// VER-001, INT-006: la sección QUE CONVIENE RESCATAR del último informe del integrador, tal
    /// cual, y solo los H## que esa sección cita, en orden de primera aparición. Un H## que no está
    /// en la tabla no se inventa.
    pub fn armar_prompt_verificador(&mut self) -> io::Result<Texto> {
        let (pregunta, rescate, hallazgos) = self.rescate_y_hallazgos()?;
        let hallazgos: Vec<&prompts::HallazgoParaIntegrador> = hallazgos.iter().collect();
        Ok(prompts::armar_prompt_verificador(
            &pregunta, &rescate, &hallazgos,
        ))
    }

    /// La pregunta, la sección QUE CONVIENE RESCATAR y los H## que cita, para el verificador.
    fn rescate_y_hallazgos(
        &mut self,
    ) -> io::Result<(Texto, Texto, Vec<prompts::HallazgoParaIntegrador>)> {
        let pool = self.pool.clone();
        let (leido, ronda, pregunta, tabla) = self.tabla_de_ronda(&strs(&pool), "verificador")?;
        let crudo = informe_vigente(&leido, &ronda)?;
        let Some(rescate) =
            parseos::extraer_seccion_rescate(&parseos::extraer_titulo_del_informe(&crudo).1)
        else {
            let mut plano = Vec::new();
            let mut previo_blanco = false;
            for c in crudo.a_utf16() {
                let blanco = char::from_u32(c as u32).is_some_and(registro::es_blanco);
                if !blanco {
                    plano.push(c);
                } else if !previo_blanco {
                    plano.push(b' ' as u16);
                }
                previo_blanco = blanco;
            }
            let inicio = parseos::trim(&plano);
            return Err(falla(format!(
                "el informe del integrador no tiene la seccion QUE CONVIENE RESCATAR. Se capturó (primeros 100 caracteres): \"{}\"",
                Texto::desde_utf16(&inicio[..inicio.len().min(100)]).para_mostrar()
            )));
        };
        let mut ids: Vec<String> = Vec::new();
        for id in parseos::referencias_h(&rescate.a_utf16()) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let hallazgos = ids
            .iter()
            .filter_map(|id| tabla.para_prompt.iter().find(|h| &h.id == id).cloned())
            .collect();
        Ok((pregunta, rescate, hallazgos))
    }

    /// RED-001 a RED-004: el archivo del redactor (informe, verificaciones anonimizadas, la tabla
    /// H## y las respuestas con sus P#, con marcas) y su prompt. Sin verificación se arma igual y
    /// se avisa. No escribe nada.
    pub fn armar_redactor(&mut self) -> io::Result<ArchivoRedactor> {
        let pool = self.pool.clone();
        let pool = &strs(&pool)[..];
        let roles = self.roles.clone();
        let verificadores = &roles.verificadores()[..];
        let (leido, ronda, pregunta, tabla) = self.tabla_de_ronda(pool, "redactor")?;
        let informe = informe_vigente(&leido, &ronda)?;
        let ronda_id = ronda.texto("id").cloned().unwrap_or_default();
        // D62 (revisada): las verificaciones vigentes, anonimizadas y barajadas con la semilla (A y B).
        let salidas = dominio::verificaciones_vigentes(&leido.hechos, &ronda_id, verificadores)
            .into_iter()
            .map(|s| {
                Ok((
                    s.texto("verificadorId")
                        .map(|t| t.para_mostrar().to_string())
                        .unwrap_or_default(),
                    parseos::texto_de_la_salida_verificador(
                        &s.texto("salidaCruda").cloned().unwrap_or_default(),
                        s.texto("html"),
                    )?,
                ))
            })
            .collect::<io::Result<Vec<_>>>()?;
        let (verificaciones, sello) = revision_pares::anonimizar_verificaciones(
            &salidas,
            &ronda.texto("semilla").cloned().unwrap_or_default(),
            // INV-RED-001: el redactor tampoco ve los nombres de los verificadores.
            &revision_pares::Delatores::de_la_ronda(&self.specs, &{
                let mut todos: Vec<&str> = pool.to_vec();
                for (v, _) in &salidas {
                    if !todos.contains(&v.as_str()) {
                        todos.push(v);
                    }
                }
                todos
            }),
        );
        let (leido, ronda, _, ultimas) = self.preparar_ronda(pool)?;
        let respuestas = self
            .cuerpos_de_ronda(&leido, &ronda, &ultimas, pool)?
            .respuestas_todas;
        let material = prompts::MaterialRedactor {
            informe,
            verificaciones,
            tabla: prompts::tabla_de(&tabla.para_prompt),
            respuestas,
        };
        let token = (self.nuevo_id)();
        let (mut unidades, marcas) = revision_pares::marcas_intercaladas(
            &prompts::armar_archivo_redactor(&material).a_utf16(),
            &token,
            INTERVALO_MARCA,
        );
        let marca_fin = format!("[[CC-MARCA-FIN-{token}]]");
        unidades.extend(format!("\n{marca_fin}\n").encode_utf16());
        let archivo = Texto::desde_utf16(&unidades);
        let nombre = format!("redactor-{}.txt", self.sello_de_archivo());
        let prompt = prompts::armar_prompt_redactor(&pregunta);
        let cabecera = Texto::from(format!("\n\n=== ARCHIVO ADJUNTO: {nombre} ===\n"));
        Ok(ArchivoRedactor {
            prompt_completo: concatenar(&[&prompt, &cabecera, &archivo]),
            prompt,
            cuerpo_archivo: archivo,
            nombre_archivo: nombre,
            marca_primera: marcas.first().cloned().unwrap_or_else(|| marca_fin.clone()),
            marca_ultima: marca_fin,
            aviso: sello.is_empty().then(|| {
                "No hay verificación capturada en esta ronda: el archivo lo dice y el redactor trabaja sin ella.".to_string()
            }),
            sello_verificaciones: sello,
        })
    }

    /// ComprobarUrls (VER-009): comprueba las URLs de la sección 1 de la última verificación de cada
    /// verificador de la ronda (D62: el 1 primero), una sola vez por verificación: las ya comprobadas
    /// se devuelven sin salir a la red. Hasta 20 por verificación, todas a la vez, 10 s cada una.
    pub fn comprobar_urls(&mut self, http: &dyn Http) -> io::Result<ResultadoUrls> {
        self.profundidad += 1;
        let r = (|| -> io::Result<ResultadoUrls> {
            let sin = |error: String| ResultadoUrls {
                ok: false,
                error: Some(error),
                urls: Vec::new(),
                ya_comprobadas: false,
            };
            let (Some(_), Some(ronda_id)) =
                (self.conversacion_actual.clone(), self.ronda_actual.clone())
            else {
                return Ok(sin("no hay una ronda activa".into()));
            };
            let leido = self.leer_registro()?;
            let hechos = &leido.hechos;
            let id = Texto::from(ronda_id.as_str());
            let roles = self.roles.clone();
            let salidas = dominio::verificaciones_vigentes(hechos, &id, &roles.verificadores());
            if salidas.is_empty() {
                return Ok(sin(format!(
                    "la ronda {ronda_id} no tiene verificacion capturada"
                )));
            }
            let mut todas = ResultadoUrls {
                ok: true,
                error: None,
                urls: Vec::new(),
                ya_comprobadas: true,
            };
            for salida in salidas {
                let salida_id = salida.texto("id").cloned().unwrap_or_default();
                let previas: Vec<Hecho> = hechos
                    .iter()
                    .filter(|h| {
                        h.tipo() == "url-comprobada"
                            && h.texto("salidaVerificadorId") == Some(&salida_id)
                    })
                    .cloned()
                    .collect();
                let texto = parseos::texto_de_la_salida_verificador(
                    &salida.texto("salidaCruda").cloned().unwrap_or_default(),
                    salida.texto("html"),
                )?;
                // D21: comprobada solo si cada URL citada tiene su hecho; si una escritura falló a
                // mitad, se piden las que faltan (la Unity la daba por comprobada con una sola).
                let citadas: Vec<Texto> = urls_a_comprobar(
                    parseos::parsear_verificacion::<&str>(&texto, &[]).correspondencias,
                )
                .into_iter()
                .filter(|u| !previas.iter().any(|h| h.texto("url") == Some(u)))
                .collect();
                let ya_comprobada = !previas.is_empty() && citadas.is_empty();
                todas.urls.extend(previas);
                if ya_comprobada {
                    continue;
                }
                todas.ya_comprobadas = false;
                // Todas a la vez, como el Task.WhenAll de la Unity: a lo más 20 hilos, cada uno con su tiempo.
                let resultados: Vec<(Option<i64>, Option<String>)> = std::thread::scope(|s| {
                    let hilos: Vec<_> = citadas
                        .iter()
                        .map(|u| {
                            s.spawn(move || {
                                // Una URL que no es texto válido no es http ni https: no se pide.
                                urls::comprobar_url(
                                    u.como_str().unwrap_or(""),
                                    http,
                                    TIEMPO_POR_URL,
                                )
                            })
                        })
                        .collect();
                    hilos
                        .into_iter()
                        .map(|h| {
                            h.join().unwrap_or_else(|_| {
                                (
                                    None,
                                    Some("la comprobación falló por un error interno".into()),
                                )
                            })
                        })
                        .collect()
                });
                for (url, (codigo, detalle)) in citadas.into_iter().zip(resultados) {
                    let mut valores = vec![
                        ("id", Valor::Texto((self.nuevo_id)().into())),
                        ("rondaId", Valor::Texto(id.clone())),
                        ("salidaVerificadorId", Valor::Texto(salida_id.clone())),
                        ("url", Valor::Texto(url)),
                        ("comprobadaEn", Valor::Texto(self.ahora().into())),
                    ];
                    if let Some(c) = codigo {
                        valores.push(("codigo", Valor::Entero(c)));
                    }
                    if let Some(d) = detalle {
                        valores.push(("detalle", Valor::Texto(d.into())));
                    }
                    let h = Hecho::nuevo("url-comprobada", &valores)?;
                    self.escribir(&h)?;
                    todas.urls.push(h);
                }
            }
            Ok(todas)
        })();
        self.asentar(r)
    }

    /// ArmarInforme (INF-002 a INF-011): el informe de la ronda y su carpeta en «informes»: el .md
    /// y su PDF, y una subcarpeta con la respuesta de cada investigador. Antes comprueba las URLs
    /// de la verificación, si las hay y no se comprobaron (INF-001).
    pub fn armar_informe(&mut self, http: &dyn Http, pdf: &dyn Pdf) -> InformeArmado {
        self.armar_informe_o_fallar(http, pdf)
            .unwrap_or_else(|e| InformeArmado {
                ok: false,
                mensaje: format!("No se pudo armar el informe final: {e}"),
                ruta: None,
                completo: false,
            })
    }

    fn armar_informe_o_fallar(
        &mut self,
        http: &dyn Http,
        pdf: &dyn Pdf,
    ) -> io::Result<InformeArmado> {
        self.profundidad += 1;
        let r = (|| -> io::Result<InformeArmado> {
            let sin_ronda = || InformeArmado {
                ok: false,
                mensaje: "No hay una ronda activa para armar el informe.".into(),
                ruta: None,
                completo: false,
            };
            let (Some(conversacion), Some(ronda_id)) =
                (self.conversacion_actual.clone(), self.ronda_actual.clone())
            else {
                return Ok(sin_ronda());
            };
            let leido = self.leer_registro()?;
            let hechos = &leido.hechos;
            let id = Texto::from(ronda_id.as_str());
            let Some(ronda) = hechos
                .iter()
                .find(|h| h.tipo() == "ronda" && h.texto("id") == Some(&id))
            else {
                return Ok(sin_ronda());
            };
            let pool_propio = self.pool.clone();
            let pool = &strs(&pool_propio)[..];
            let roles = self.roles.clone();
            // PART-037 (C1): sin elección, solo el informe final.
            let partes = hechos
                .iter()
                .rfind(|h| es_de(h, "partes-informe", &id))
                .map_or(informe::Partes::NINGUNA, |h| {
                    informe::Partes::de_claves(
                        &textos_de_lista(h.valor("partes"))
                            .iter()
                            .map(|t| t.para_mostrar().into_owned())
                            .collect::<Vec<_>>(),
                    )
                });

            let semilla = ronda.texto("semilla").cloned().unwrap_or_default();
            let sello: Vec<&Hecho> = hechos.iter().filter(|h| es_de(h, "sello", &id)).collect();
            // UltimaPorProveedor: en el orden de la primera captura de cada uno; gana la última.
            let mut del_pool: Vec<&Hecho> = Vec::new();
            for r in hechos.iter().filter(|h| es_de(h, "respuesta", &id)) {
                let p = r.texto("proveedorId");
                if !p
                    .and_then(Texto::como_str)
                    .is_some_and(|p| pool.contains(&p))
                {
                    continue;
                }
                match del_pool.iter_mut().find(|x| x.texto("proveedorId") == p) {
                    Some(x) => *x = r,
                    None => del_pool.push(r),
                }
            }
            let ids_respuesta: HashSet<&Texto> =
                del_pool.iter().filter_map(|r| r.texto("id")).collect();
            let citas: Vec<&Hecho> = hechos
                .iter()
                .filter(|h| {
                    h.tipo() == "cita"
                        && h.texto("respuestaId")
                            .is_some_and(|r| ids_respuesta.contains(r))
                })
                .collect();
            let citas_de = |r: &Hecho| {
                citas
                    .iter()
                    .filter(|c| c.texto("respuestaId") == r.texto("id"))
                    .count()
            };
            let vigentes = dominio::salidas_vigentes_de_ronda(hechos, &id);
            let tabla = prompts::armar_tabla_hallazgos(
                &para_tabla(hechos, &id),
                pool,
                revision_pares::hash_semilla(&semilla),
            )
            .map_err(falla)?;
            // Un investigador nunca desaparece del informe por haber fallado o no dar hallazgos: los tres estados son hechos.
            let revisiones_pares = self.carpeta.join("revisiones-pares");
            let participacion = pool
            .iter()
            .map(|op| {
                let v = vigentes
                    .iter()
                    .find(|v| v.investigador_id.and_then(Texto::como_str) == Some(*op));
                let s = v.and_then(|v| {
                    hechos
                        .iter()
                        .find(|h| h.tipo() == "salida-investigador" && h.texto("id") == v.salida_id)
                });
                let (estado, detalle) = match (v, s) {
                    (Some(v), Some(_)) if !v.hallazgos.is_empty() => {
                        let repetidos: usize = tabla
                            .filas
                            .iter()
                            .filter(|f| f.investigador_id_original == *op)
                            .map(|f| f.repetidos.len())
                            .sum();
                        let detalle = if repetidos > 0 {
                            format!(
                                "{} hallazgos, {repetidos} repetidos (se cuentan una vez)",
                                v.hallazgos.len()
                            )
                        } else {
                            format!("{} hallazgos", v.hallazgos.len())
                        };
                        ("ok", detalle)
                    }
                    (Some(_), Some(s)) => {
                        let descartadas = dominio::etiquetas_validas_del_investigador(op, pool, &sello)
                            .map_or(0, |e| {
                                parseos::parsear_hallazgos(
                                    &s.texto("salidaCruda").cloned().unwrap_or_default(),
                                    &e,
                                )
                                .lineas_descartadas
                            });
                        (
                            "sin-hallazgos",
                            format!(
                                "0 hallazgos parseables ({descartadas} líneas de la salida cruda descartadas)"
                            ),
                        )
                    }
                    _ => (
                        "fallo",
                        "no se capturó salida: no hay salida de investigador en el registro".into(),
                    ),
                };
                informe::ParticipacionInvestigador {
                    investigador_id: op.to_string(),
                    estado: estado.into(),
                    detalle,
                    lectura: s
                        .and_then(|s| lectura_de_salida(&revisiones_pares, s))
                        .map(|l| prompts::texto_de_lectura(l).to_string()),
                }
            })
            .collect();

            let informe_integrador = dominio::ultimo_informe_integrador(hechos, &id);
            let pregunta = dominio::pregunta_efectiva_de_ronda(hechos, ronda)
                .or(ronda.texto("prompt"))
                .cloned()
                .unwrap_or_default();
            let salidas_verificador =
                dominio::verificaciones_vigentes(hechos, &id, &roles.verificadores());
            let comprobadas = if salidas_verificador.is_empty() {
                Vec::new()
            } else {
                self.comprobar_urls(http)?.urls
            };
            let urls: Vec<&Hecho> = comprobadas.iter().collect();

            // Desanonimizar: P# → proveedor con el sello, O# → investigador con la tabla.
            let mut proveedor_de_codigo: HashMap<String, String> = HashMap::new();
            let mut codigo_de_proveedor: HashMap<String, Option<String>> = HashMap::new();
            for s in &sello {
                let panel = cadena_de(s.texto("panelSourceId"));
                let codigo = s.texto("codigoEstable").map(|t| cadena_de(Some(t)));
                if let Some(c) = &codigo {
                    proveedor_de_codigo.insert(c.clone(), panel.clone());
                }
                codigo_de_proveedor.insert(panel, codigo);
            }
            let hallazgos: Vec<informe::HallazgoResuelto> = tabla
                .filas
                .iter()
                .map(|f| informe::HallazgoResuelto {
                    codigo: f.codigo_hallazgo.clone(),
                    categoria: f.categoria.clone(),
                    eje: f.eje.clone(),
                    respuestas_reales: f
                        .etiquetas
                        .iter()
                        .filter_map(|p| p.como_str().and_then(|p| proveedor_de_codigo.get(p)))
                        .cloned()
                        .collect(),
                    estado: f.estado.clone(),
                    descripcion: f.descripcion.clone(),
                    investigador_real: f.investigador_id_original.clone(),
                    repetido_veces: f.repetidos.len(),
                })
                .collect();
            let ids_validos: Vec<&str> = tabla
                .filas
                .iter()
                .map(|f| f.codigo_hallazgo.as_str())
                .collect();
            let texto_integrador = informe_integrador
                .map(|h| {
                    parseos::texto_del_informe_integrador(
                        &h.texto("informeCrudo").cloned().unwrap_or_default(),
                        h.texto("html"),
                    )
                })
                .transpose()?;
            // PART-060 (INF-016): los archivos del redactor y su nombre en la subcarpeta «redactor».
            let mut archivos_redactor: Vec<(Option<PathBuf>, String)> = Vec::new();
            let redaccion = match hechos.iter().rfind(|h| es_de(h, "respuesta-redactor", &id)) {
                None => None,
                Some(r) => {
                    let urls_del_material: Vec<Texto> = citas
                        .iter()
                        .filter_map(|c| c.texto("url").cloned())
                        .collect();
                    let c = prompts::controles_redaccion(
                        &r.texto("textoCrudo").cloned().unwrap_or_default(),
                        r.texto("html"),
                        r.texto("marcaPrimera").and_then(Texto::como_str),
                        r.texto("marcaUltima").and_then(Texto::como_str),
                        &ids_validos,
                        &urls_del_material,
                    )?;
                    let redactor_id = cadena_de(r.texto("redactorId"));
                    let del_redactor =
                        archivos_de_respuesta(hechos, r.texto("id"), &redactor_id, &self.carpeta)
                            .into_iter()
                            .map(|(nombre, tipo, bytes, origen)| {
                                archivos_redactor.push((origen, nombre.clone()));
                                informe::ArchivoDelRedactor {
                                    detalle: format!(
                                        "{}, {}",
                                        archivos::etiqueta(&tipo),
                                        archivos::tamano(bytes)
                                    ),
                                    imagen: archivos::es_imagen(&tipo),
                                    nombre,
                                }
                            })
                            .collect();
                    Some(informe::RedaccionParaInforme {
                        redactor_id,
                        archivos: del_redactor,
                        controles: prompts::lineas_de_control(&c),
                        cuerpo: c.cuerpo,
                        sello_verificaciones: match r.valor("selloVerificaciones") {
                            Valor::Lista(l) => l
                                .iter()
                                .map(|x| {
                                    (
                                        cadena_de(texto_en(x, "etiqueta")),
                                        cadena_de(texto_en(x, "verificadorId")),
                                    )
                                })
                                .collect(),
                            _ => Vec::new(),
                        },
                    })
                }
            };
            let verificaciones = salidas_verificador
                .iter()
                .map(|s| {
                    informe::verificacion_para_informe(
                        s,
                        &urls,
                        &hallazgos,
                        Some(TECHO_URLS_POR_RONDA),
                    )
                })
                .collect::<io::Result<Vec<_>>>()?;
            let cargados: Option<Vec<String>> = dominio::proveedores_cargados_de_ronda(hechos, &id)
                .map(|v| {
                    textos_de_lista(v)
                        .iter()
                        .map(|t| cadena_de(Some(t)))
                        .collect()
                });
            let texto = informe::armar(&informe::InformeFinalInput {
                pregunta: pregunta.clone(),
                fecha: self.ahora(),
                conversacion_id: conversacion,
                ronda_id: ronda_id.clone(),
                referencias_en_orden: texto_integrador
                    .as_ref()
                    .map(|t| {
                        parseos::parsear_referencias_integrador(t, &ids_validos)
                            .referencias
                            .into_iter()
                            .map(|r| informe::ReferenciaResuelta {
                                codigo: r.hallazgo_id,
                                existe: !r.referencia_invalida,
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                informe_integrador_crudo: texto_integrador.clone(),
                hallazgos,
                participacion_investigadores: participacion,
                condiciones: del_pool
                    .iter()
                    .map(|r| {
                        let p = cadena_de(r.texto("proveedorId"));
                        informe::CondicionProveedor {
                            etiqueta_modelo: texto_en(r.valor("procedencia"), "modelLabel")
                                .cloned(),
                            caracteres_respuesta: r
                                .texto("textoOriginal")
                                .map_or(0, Texto::largo_utf16),
                            fuentes_citadas: citas_de(r),
                            codigo_estable: codigo_de_proveedor.get(&p).cloned().flatten(),
                            proveedor_id: p,
                        }
                    })
                    .collect(),
                integridad_entrega:
                    "no persistida en el registro (se informa en pantalla al pegar cada panel)"
                        .into(),
                pegados: self.pegados_del_informe(hechos, &id),
                avisos_captura: seccion_avisos(hechos, &id),
                semilla,
                proveedores_cargados_incompletos: cargados
                    .filter(|c| pool.iter().any(|p| !c.iter().any(|x| x == p))),
                integrador: informe_integrador
                    .and_then(|h| h.texto("investigadorId"))
                    .or_else(|| dominio::integrador_de_ronda(hechos, &id))
                    .map(|t| cadena_de(Some(t))),
                verificaciones,
                redaccion,
                partes,
            });

            // El nombre: fecha y hora locales y el título del integrador (o las primeras palabras de la pregunta).
            let dir = self.carpeta.join("informes");
            fs::create_dir_all(&dir)?;
            let titulo = match informe_integrador {
                None => None,
                Some(h) if h.texto("html").is_some_and(|t| !t.bytes().is_empty()) => {
                    texto_integrador
                        .as_ref()
                        .and_then(|t| parseos::extraer_titulo_del_informe(t).0)
                }
                Some(h) => h.texto("titulo").cloned().or_else(|| {
                    parseos::extraer_titulo_del_informe(
                        &h.texto("informeCrudo").cloned().unwrap_or_default(),
                    )
                    .0
                }),
            };
            // D47: ninguna ruta de la carpeta pasa de 259 caracteres (MAX_PATH). Las más largas son el PDF, que repite
            // el nombre, y la nota de faltantes; se reservan " (999)" y "AAAA-MM-DD HHMM - ".
            // shortcut: con la carpeta "informes" en más de ~168 caracteres no entra ningún título y va el de reserva, que puede
            // dejar la nota de faltantes fuera del límite; mover la carpeta de datos más arriba si alguien la tiene tan honda.
            let unidades = |s: &str| s.encode_utf16().count() as i64;
            let libre = 259 - unidades(&std::path::absolute(&dir)?.to_string_lossy());
            let nombre_max = ((libre - 6) / 2).min(
                libre - 3 - unidades(informe::SUBCARPETA_RESPUESTAS) - unidades(NOMBRE_FALTANTES),
            ) - 6;
            let s = self.sello_de_archivo();
            let sello_local = format!("{} {}", &s[..10], &s[11..]);
            let base = parseos::nombre_base_de_informe(
                titulo.as_ref(),
                &pregunta,
                &sello_local,
                (nombre_max - 18).max(0) as usize,
            );
            let nombre = parseos::nombre_libre_de_informe(&base, |n| {
                let n = n.para_mostrar();
                dir.join(&*n).is_dir()
                    || dir.join(format!("{n}.md")).is_file()
                    || dir.join(format!("{n}.pdf")).is_file()
            })
            .map_err(falla)?
            .para_mostrar()
            .into_owned();
            // Las respuestas de los INVESTIGADORES a la pregunta, en el orden del pool; nunca las salidas de investigador.
            let mut respuestas = Vec::new();
            // PART-051 (CAP-017): los archivos de cada respuesta, con su nombre en la subcarpeta.
            let mut archivos_informe: Vec<(Option<PathBuf>, String)> = Vec::new();
            for (i, op) in pool.iter().enumerate() {
                let Some(r) = del_pool
                    .iter()
                    .find(|r| r.texto("proveedorId").and_then(Texto::como_str) == Some(*op))
                else {
                    continue;
                };
                let procedencia = r.valor("procedencia");
                let mut seccion = String::new();
                for (nombre, tipo, bytes, origen) in
                    archivos_de_respuesta(hechos, r.texto("id"), op, &self.carpeta)
                {
                    seccion.push_str(&format!(
                        "\n- {nombre}: {}, {}",
                        archivos::etiqueta(&tipo),
                        archivos::tamano(bytes)
                    ));
                    archivos_informe.push((origen, nombre));
                }
                respuestas.push((
                    informe::nombre_archivo_respuesta(i, op),
                    format!(
                        "{} — respuesta de investigador",
                        dominio::nombre_proveedor(op)
                    ),
                    informe::markdown_de_respuesta_investigador(
                        &pregunta,
                        &informe::RespuestaParaPdf {
                            proveedor_id: op.to_string(),
                            etiqueta_modelo: texto_en(procedencia, "modelLabel").cloned(),
                            leida_en: cadena_de(r.texto("leidaEn")),
                            texto_original: r.texto("textoOriginal").cloned().unwrap_or_default(),
                            error: r.texto("error").cloned(),
                            fuentes_citadas: citas_de(r),
                            fuentes_href: r.entero("fuentesHref"),
                            fin_de: texto_en(procedencia, "finDe").map(|t| cadena_de(Some(t))),
                        },
                    ),
                ));
                if !seccion.is_empty()
                    && let Some((_, _, md)) = respuestas.last_mut()
                {
                    md.empujar_str(&format!("\n\n### Archivos de esta respuesta\n{seccion}"));
                }
            }
            if !partes.investigacion {
                respuestas.clear();
                archivos_informe.clear();
            }
            // PART-037 (C4): la salida vigente de cada investigador en la etapa 3, en el orden del pool.
            let mut revisiones: Vec<(String, String, Texto)> = Vec::new();
            if partes.revision_pares {
                for (i, op) in pool.iter().enumerate() {
                    let Some(salida) = vigentes
                        .iter()
                        .find(|v| v.investigador_id.and_then(Texto::como_str) == Some(*op))
                        .and_then(|v| {
                            hechos.iter().find(|h| {
                                h.tipo() == "salida-investigador" && h.texto("id") == v.salida_id
                            })
                        })
                    else {
                        continue;
                    };
                    let titulo = format!("{} — revisión de pares", dominio::nombre_proveedor(op));
                    let cuerpo = salida.texto("salidaCruda").cloned().unwrap_or_default();
                    revisiones.push((
                        informe::nombre_archivo_respuesta(i, op),
                        titulo.clone(),
                        informe::markdown_de_revision_de_pares(&titulo, &cuerpo),
                    ));
                }
            }
            let entrega = entregar_carpeta(
                &dir,
                &nombre,
                &texto,
                &respuestas,
                &archivos_informe,
                &archivos_redactor,
                partes.investigacion,
                &revisiones,
                pdf,
            )?;
            self.informe_armado = Some((ronda_id, dir.join(&nombre)));
            Ok(entrega)
        })();
        self.asentar(r)
    }

    /// OPE-015 (ProcesarSalidaInvestigador): la salida del investigador y un hecho por hallazgo, parseados
    /// contra las etiquetas de ESTE investigador.
    #[allow(clippy::too_many_arguments)]
    fn procesar_salida_investigador(
        &mut self,
        ronda_id: &str,
        investigador_id: &str,
        prompt: Valor,
        salida_cruda: &Texto,
        html: Valor,
        validas: &[String],
        copiada_de: Option<Valor>,
    ) -> io::Result<parseos::Hallazgos> {
        let salida_id = (self.nuevo_id)();
        let mut campos = vec![
            ("id", Valor::Texto(salida_id.as_str().into())),
            ("rondaId", Valor::Texto(ronda_id.into())),
            ("investigadorId", Valor::Texto(investigador_id.into())),
            ("promptCompleto", prompt),
            ("salidaCruda", Valor::Texto(salida_cruda.clone())),
            ("recibidaEn", Valor::Texto(self.ahora().into())),
            ("html", html),
        ];
        if let Some(c) = copiada_de {
            campos.push(("copiadaDe", c));
        }
        self.escribir(&Hecho::nuevo("salida-investigador", &campos)?)?;
        let parseo = parseos::parsear_hallazgos(salida_cruda, validas);
        for h in &parseo.hallazgos {
            let hecho = Hecho::nuevo(
                "hallazgo",
                &[
                    ("id", Valor::Texto((self.nuevo_id)().into())),
                    (
                        "salidaInvestigadorId",
                        Valor::Texto(salida_id.as_str().into()),
                    ),
                    ("categoria", Valor::Texto(h.categoria.into())),
                    ("eje", h.eje.clone().map_or(Valor::Nulo, Valor::Texto)),
                    (
                        "etiquetas",
                        Valor::Lista(h.etiquetas.iter().cloned().map(Valor::Texto).collect()),
                    ),
                    ("estado", Valor::Texto(h.estado.into())),
                    ("descripcion", Valor::Texto(h.descripcion.clone())),
                    ("etiquetaInvalida", Valor::Bool(h.etiqueta_invalida)),
                ],
            )?;
            self.escribir(&hecho)?;
        }
        Ok(parseo)
    }

    /// REG-017: una ronda nueva con la misma pregunta y la última respuesta de cada proveedor del pool,
    /// copiada y marcada copiadaDe, con sus citas vueltas a derivar del mismo html. La ronda anterior
    /// queda intacta. Las negativas son mensajes, como en la Unity; un error es de escritura.
    pub fn ronda_nueva_con_respuestas_copiadas(&mut self) -> io::Result<String> {
        self.profundidad += 1;
        let r = (|| -> io::Result<String> {
            let pool = self.pool.clone();
            let pool = &strs(&pool)[..];
            let (Some(_), Some(ronda_id)) = (&self.conversacion_actual, self.ronda_actual.clone())
            else {
                return Ok("No hay una ronda activa de la que copiar.".into());
            };
            let leido = self.leer_registro()?;
            let id = Texto::from(ronda_id.as_str());
            let Some(anterior) = leido
                .hechos
                .iter()
                .find(|h| h.tipo() == "ronda" && h.texto("id") == Some(&id))
            else {
                return Ok("No se encontró la ronda activa en el registro.".into());
            };
            let Some(pregunta) = dominio::pregunta_efectiva_de_ronda(&leido.hechos, anterior)
            else {
                return Ok(
                    "La ronda activa no tiene una pregunta registrada válida: no se puede repetir."
                        .into(),
                );
            };
            // UltimaPorProveedor: la última de cada proveedor, en el orden de su primera captura.
            let mut ultimas: Vec<&Hecho> = Vec::new();
            for r in leido.hechos.iter().filter(|h| {
                h.tipo() == "respuesta"
                    && h.texto("rondaId") == Some(&id)
                    && h.texto("proveedorId")
                        .and_then(Texto::como_str)
                        .is_some_and(|p| pool.contains(&p))
            }) {
                match ultimas
                    .iter_mut()
                    .find(|u| u.texto("proveedorId") == r.texto("proveedorId"))
                {
                    Some(u) => *u = r,
                    None => ultimas.push(r),
                }
            }
            if ultimas.is_empty() {
                return Ok("La ronda activa no tiene respuestas del pool para copiar.".into());
            }
            let nueva = self.abrir_ronda(pregunta.clone())?;
            for r in &ultimas {
                let copia_id = (self.nuevo_id)();
                let mut campos: Vec<(&str, Valor)> = [
                    "proveedorId",
                    "textoOriginal",
                    "leidaEn",
                    "error",
                    "procedencia",
                    "promptUsuarioLeido",
                    "promptCoincideEnPool",
                    "fuentesHref",
                    "html",
                ]
                .into_iter()
                .map(|k| (k, r.valor(k).clone()))
                .collect();
                campos.extend([
                    ("id", Valor::Texto(copia_id.as_str().into())),
                    ("rondaId", Valor::Texto(nueva.as_str().into())),
                    (
                        "copiadaDe",
                        Valor::Objeto(vec![
                            ("rondaId".into(), r.valor("rondaId").clone()),
                            ("respuestaId".into(), r.valor("id").clone()),
                        ]),
                    ),
                ]);
                self.escribir(&Hecho::nuevo("respuesta", &campos)?)?;
                if let Some(html) = r.texto("html") {
                    let nuevo_id = &mut self.nuevo_id;
                    let citas = parseos::extraer_citas(html, &copia_id, &mut || nuevo_id())?;
                    for c in &citas.citas {
                        self.escribir(c)?;
                    }
                }
            }
            // Lo pegado era de la ronda anterior: la nueva empieza por pegar (Puerta.cs:766).
            self.prompt_investigador.clear();
            self.prompt_integrador = None;
            self.prompt_verificador = None;
            self.prompt_redactor = None;
            self.marcas_redactor = None;
            self.marcas_integrador = None;
            self.sello_verificaciones = None;
            Ok(format!(
                "Ronda nueva abierta ({}) con {} respuestas copiadas de la ronda {}. Recaptura con \"Capturar este panel\" lo que quieras corregir.",
                corto(&nueva),
                ultimas.len(),
                corto(&ronda_id)
            ))
        })();
        self.asentar(r)
    }

    /// OPE-016: reutilizar la revisión de pares de un investigador desde la ronda de la que se copiaron las
    /// respuestas. Solo vale si todo lo que ese investigador lee (el pool menos la suya) son copias sin
    /// cambios; los hallazgos se vuelven a derivar contra el sello de esta ronda.
    pub fn reutilizar_revision_pares(
        &mut self,
        investigador_id: &str,
    ) -> io::Result<(bool, String)> {
        self.profundidad += 1;
        let r = (|| -> io::Result<(bool, String)> {
            let pool = self.pool.clone();
            let pool = &strs(&pool)[..];
            let (Some(_), Some(ronda_id)) = (&self.conversacion_actual, self.ronda_actual.clone())
            else {
                return Ok((false, "no hay una ronda activa".into()));
            };
            let nombre = dominio::nombre_proveedor(investigador_id);
            if !pool.contains(&investigador_id) {
                return Ok((
                    false,
                    format!("\"{nombre}\" no es un investigador del pool."),
                ));
            }
            let leido = self.leer_registro()?;
            let id = Texto::from(ronda_id.as_str());
            let sello: Vec<&Hecho> = leido
                .hechos
                .iter()
                .filter(|h| h.tipo() == "sello" && h.texto("rondaId") == Some(&id))
                .collect();
            if sello.is_empty() {
                return Ok((
                false,
                "Esta ronda todavía no tiene sello: pega primero la revisión de pares en algún panel («Pegar la revisión de pares aquí»).".into(),
            ));
            }
            let mut vigentes: HashMap<&str, &Hecho> = HashMap::new();
            for r in leido
                .hechos
                .iter()
                .filter(|h| h.tipo() == "respuesta" && h.texto("rondaId") == Some(&id))
            {
                if let Some(p) = r.texto("proveedorId").and_then(Texto::como_str) {
                    vigentes.insert(p, r);
                }
            }
            let leidas: Vec<&str> = pool
                .iter()
                .copied()
                .filter(|p| *p != investigador_id)
                .collect();
            let copia = |p: &str| {
                vigentes
                    .get(p)
                    .map(|r| r.valor("copiadaDe"))
                    .filter(|c| **c != Valor::Nulo)
            };
            let cambiadas: Vec<String> = leidas
                .iter()
                .filter(|p| copia(p).is_none())
                .map(|p| dominio::nombre_proveedor(p))
                .collect();
            if !cambiadas.is_empty() {
                return Ok((
                    false,
                    format!(
                        "No se puede reutilizar: {nombre} lee respuestas que cambiaron en esta ronda ({}). Tiene que operar de nuevo.",
                        cambiadas.join(", ")
                    ),
                ));
            }
            let mut origenes: Vec<&Valor> = Vec::new();
            for p in &leidas {
                let Some(Valor::Objeto(c)) = copia(p) else {
                    continue;
                };
                let o = c
                    .iter()
                    .find(|(k, _)| k.como_str() == Some("rondaId"))
                    .map_or(&Valor::Nulo, |(_, v)| v);
                if !origenes.contains(&o) {
                    origenes.push(o);
                }
            }
            if origenes.len() != 1 {
                return Ok((
                    false,
                    format!(
                        "Las respuestas copiadas vienen de {} rondas distintas: no hay una revisión de pares anterior equivalente.",
                        origenes.len()
                    ),
                ));
            }
            let origen = origenes[0].clone();
            let origen_corto = match &origen {
                Valor::Texto(t) => corto(&t.para_mostrar()),
                _ => String::new(),
            };
            let Some(vieja) = leido.hechos.iter().rev().find(|h| {
                h.tipo() == "salida-investigador"
                    && h.valor("rondaId") == &origen
                    && h.texto("investigadorId").and_then(Texto::como_str) == Some(investigador_id)
            }) else {
                return Ok((
                    false,
                    format!("No hay una revisión de pares de {nombre} en la ronda {origen_corto}."),
                ));
            };
            let validas =
                dominio::etiquetas_validas_del_investigador(investigador_id, pool, &sello)
                    .map_err(falla)?;
            // ParsearHallazgos de la Unity con salidaCruda null tira: aquí, antes de escribir nada.
            let salida = vieja
                .texto("salidaCruda")
                .cloned()
                .ok_or_else(|| falla("la revisión de pares anterior no tiene salidaCruda"))?;
            let copiada_de = Valor::Objeto(vec![
                ("rondaId".into(), origen.clone()),
                ("salidaInvestigadorId".into(), vieja.valor("id").clone()),
            ]);
            let hallazgos = self.procesar_salida_investigador(
                &ronda_id,
                investigador_id,
                vieja.valor("promptCompleto").clone(),
                &salida,
                vieja.valor("html").clone(),
                &validas,
                Some(copiada_de),
            )?;
            let invalidas = hallazgos
                .hallazgos
                .iter()
                .filter(|h| h.etiqueta_invalida)
                .count();
            let extra = if invalidas > 0 {
                format!(", {invalidas} con etiqueta inválida")
            } else {
                String::new()
            };
            Ok((
                true,
                format!(
                    "{nombre}: se reutilizó su revisión de pares de la ronda {origen_corto} ({} hallazgos{extra}). No hace falta pegarle la revisión de pares de nuevo.",
                    hallazgos.hallazgos.len()
                ),
            ))
        })();
        self.asentar(r)
    }
}

/// El contexto de cada lectura al capturar: la continuidad y el panel de ese proveedor.
pub type Contexto<'a> = &'a dyn Fn(&str) -> (Option<String>, Option<String>);

fn es_de(h: &Hecho, tipo: &str, ronda: &Texto) -> bool {
    h.tipo() == tipo && h.texto("rondaId") == Some(ronda)
}

fn sin_formato_de_verificacion(l: &Lectura) -> io::Result<Option<&'static str>> {
    let texto = parseos::texto_de_la_salida_verificador(&l.text, l.html.as_ref())?;
    Ok(parseos::parsear_verificacion::<&str>(&texto, &[])
        .correspondencias
        .is_empty()
        .then_some("la respuesta no trae ninguna línea de verificación en el formato pedido (¿investigación profunda?): repite la verificación de este panel con solo búsqueda web"))
}

impl Puerta {
    /// CAP-001 a CAP-006 (RegistrarCapturas): guarda un lote de lecturas según la etapa de la ronda,
    /// que dice el registro y nunca el contenido del panel. Sin ronda abierta abre una con el
    /// marcador: lo que está en pantalla se guarda igual. Una lectura por debajo del umbral nunca se
    /// guarda como respuesta buena. Devuelve la etapa y el aviso de los prompts.
    pub fn registrar_capturas(
        &mut self,
        lecturas_crudas: &[Lectura],
        contexto: Contexto,
    ) -> io::Result<(&'static str, String)> {
        self.profundidad += 1;
        let r = (|| -> io::Result<(&'static str, String)> {
            let lecturas: Vec<Lectura> = lecturas_crudas
            .iter()
            .map(|l| {
                let largo = l.text.largo_utf16();
                if largo < UMBRAL_LECTURA_MINIMO && l.fallo().is_none() {
                    l.con_error(format!("lectura por debajo del umbral ({largo} de {UMBRAL_LECTURA_MINIMO} caracteres): no genero una respuesta observable, no se guarda como valida"))
                } else {
                    l.clone()
                }
            })
            .collect();
            if self.ronda_actual.is_none() {
                self.abrir_ronda(PROMPT_SIN_RONDA)?;
            }
            let ronda_id = self.ronda_actual.clone().unwrap_or_default();
            let id = Texto::from(ronda_id.as_str());
            let leido = self.leer_registro()?;
            let hechos = &leido.hechos;
            let etapa = self.etapa_vigente(hechos, &id);
            let sello: Vec<&Hecho> = hechos.iter().filter(|h| es_de(h, "sello", &id)).collect();
            let pool = self.pool.clone();
            let pool = strs(&pool);
            let roles = self.roles.clone();
            let verificadores = roles.verificadores();
            let c = dominio::clasificar_lecturas_por_etapa(
                &lecturas,
                |l| l.id.as_str(),
                etapa,
                &pool,
                &roles.integrador,
                &verificadores,
                &roles.redactor,
            );
            let (mut como_respuesta, mut revision_pares) = (c.como_respuesta, c.revision_pares);
            // Sin sello la revisión de pares no está armada: capturar a un investigador recaptura su respuesta (la última gana).
            let recaptura = etapa == "revision-pares" && sello.is_empty();
            if recaptura {
                como_respuesta.append(&mut revision_pares);
            }
            if !como_respuesta.is_empty() {
                self.escribir_respuestas(&ronda_id, &como_respuesta, contexto)?;
            }
            if etapa == "investigacion" || recaptura {
                for l in &como_respuesta {
                    if l.fallo().is_none() && l.text.largo_utf16() < RESPUESTA_CORTA {
                        self.escribir_error_captura(
                        &ronda_id,
                        etapa,
                        "respuesta",
                        "respuesta sospechosamente corta: puede haber quedado fuera de la captura"
                            .into(),
                        Some(&l.id),
                    )?;
                    }
                }
            }
            // Un fallo al capturar una lectura nunca se adivina ni se descarta en silencio: queda como ErrorCaptura.
            for l in revision_pares.iter().filter(|l| l.fallo().is_none()) {
                match dominio::etiquetas_validas_del_investigador(&l.id, &pool, &sello) {
                    Err(e) => self.escribir_error_captura(
                        &ronda_id,
                        etapa,
                        "salida-investigador",
                        e.into(),
                        None,
                    )?,
                    Ok(validas) => {
                        let prompt = self
                            .prompt_investigador
                            .get(&l.id)
                            .cloned()
                            .unwrap_or_else(|| PROMPT_NO_DISPONIBLE.into());
                        self.procesar_salida_investigador(
                            &ronda_id,
                            &l.id,
                            Valor::Texto(prompt),
                            &l.text,
                            opcional(l.html.as_ref()),
                            &validas,
                            None,
                        )?;
                    }
                }
            }
            let no_disponible = || Valor::Texto(PROMPT_NO_DISPONIBLE.into());
            match etapa {
                "integracion" => {
                    let prompt = self
                        .prompt_integrador
                        .clone()
                        .map_or_else(no_disponible, Valor::Texto);
                    self.rol(
                        &ronda_id,
                        etapa,
                        c.integrador,
                        ("informe-integrador", "integrador", &roles.integrador),
                        |s, l| s.escribir_informe_integrador(&ronda_id, l, prompt),
                    )?;
                }
                "verificacion" => {
                    for (v, lectura) in verificadores.iter().zip(c.verificadores) {
                        // PART-059 (AC2): cada verificador se captura solo; el que no se pidió no deja ErrorCaptura.
                        if lectura.is_none() {
                            continue;
                        }
                        let sin_formato = match lectura {
                            Some(l) if l.fallo().is_none() => {
                                sin_formato_de_verificacion(l)?.map(|e| l.con_error(e))
                            }
                            _ => None,
                        };
                        let prompt = self
                            .prompt_verificador
                            .clone()
                            .map_or_else(no_disponible, Valor::Texto);
                        self.rol(
                            &ronda_id,
                            etapa,
                            sin_formato.as_ref().or(lectura),
                            ("salida-verificador", "verificador", v),
                            |s, l| s.escribir_salida_verificador(&ronda_id, l, prompt),
                        )?;
                    }
                }
                "redaccion" => {
                    let previo = hechos
                        .iter()
                        .rev()
                        .find(|h| es_de(h, "respuesta-redactor", &id));
                    self.rol(
                        &ronda_id,
                        etapa,
                        c.redactor,
                        ("respuesta-redactor", "redactor", &roles.redactor),
                        |s, l| s.escribir_respuesta_redactor(&ronda_id, l, previo),
                    )?;
                }
                _ => {}
            }
            let pregunta = hechos
                .iter()
                .find(|h| h.tipo() == "ronda" && h.texto("id") == Some(&id))
                .and_then(|r| dominio::pregunta_efectiva_de_ronda(hechos, r));
            Ok((
                etapa,
                aviso_prompts_de_captura(
                    lecturas
                        .iter()
                        .map(|l| (l.id.as_str(), l.user_text.as_ref())),
                    pregunta,
                    etapa,
                ),
            ))
        })();
        self.asentar(r)
    }

    /// PART-059 (AC2): la redacción espera a que estén capturados todos los verificadores de la ronda.
    /// Una ronda con la respuesta del redactor ya registrada queda en la redacción, aunque cambien los roles.
    fn etapa_vigente(&self, hechos: &[Hecho], ronda_id: &Texto) -> &'static str {
        let etapa = dominio::etapa_de_ronda(hechos, ronda_id, self.pool.len());
        if etapa != "redaccion"
            || hechos
                .iter()
                .any(|h| es_de(h, "respuesta-redactor", ronda_id))
        {
            return etapa;
        }
        let verificadores = self.roles.verificadores();
        let capturados = dominio::verificaciones_vigentes(hechos, ronda_id, &verificadores)
            .iter()
            .filter(|s| {
                let v = s.texto("verificadorId").and_then(Texto::como_str);
                verificadores.iter().any(|x| v == Some(*x))
            })
            .count();
        if capturados < verificadores.len() {
            "verificacion"
        } else {
            etapa
        }
    }

    /// La captura de un rol: sin su panel o con la lectura fallida queda un ErrorCaptura.
    /// `quien` es (tipo de captura, nombre del rol, id del proveedor).
    fn rol(
        &mut self,
        ronda_id: &str,
        etapa: &str,
        lectura: Option<&Lectura>,
        (tipo, nombre_rol, id): (&str, &str, &str),
        escribir: impl FnOnce(&mut Self, &Lectura) -> io::Result<()>,
    ) -> io::Result<()> {
        match lectura {
            None => self.escribir_error_captura(
                ronda_id,
                etapa,
                tipo,
                format!("el panel del {nombre_rol} ({id}) no estaba abierto al capturar").into(),
                Some(id),
            ),
            Some(l) => match l.fallo() {
                Some(e) => {
                    self.escribir_error_captura(ronda_id, etapa, tipo, e.clone(), Some(&l.id))
                }
                None => escribir(self, l),
            },
        }
    }

    fn escribir_respuestas(
        &mut self,
        ronda_id: &str,
        lecturas: &[&Lectura],
        contexto: Contexto,
    ) -> io::Result<()> {
        let ahora = self.ahora();
        let coincide = prompt_coincide_en_pool(lecturas.iter().map(|l| l.user_text.as_ref()));
        for l in lecturas {
            let (continuidad, panel) = contexto(&l.id);
            // metodoEscritura null: la escritura no informa con qué método entró el texto, y afirmarlo sería simular un dato.
            let procedencia = dominio::derivar_procedencia(
                l.model_label.as_ref(),
                l.completion_kind.as_deref(),
                l.quiescence_ms,
                l.generating,
                &ahora,
                continuidad.as_deref(),
                None,
                panel.as_deref(),
            );
            let respuesta_id = (self.nuevo_id)();
            let h = Hecho::nuevo(
                "respuesta",
                &[
                    ("id", Valor::Texto(respuesta_id.as_str().into())),
                    ("rondaId", Valor::Texto(ronda_id.into())),
                    ("proveedorId", Valor::Texto(l.id.as_str().into())),
                    ("textoOriginal", Valor::Texto(l.text.clone())),
                    ("leidaEn", Valor::Texto(ahora.as_str().into())),
                    ("error", opcional(l.error.as_ref())),
                    ("procedencia", procedencia),
                    ("promptUsuarioLeido", opcional(l.user_text.as_ref())),
                    (
                        "promptCoincideEnPool",
                        coincide.map_or(Valor::Nulo, Valor::Bool),
                    ),
                    (
                        "fuentesHref",
                        l.fuentes_href.map_or(Valor::Nulo, Valor::Entero),
                    ),
                    ("html", opcional(l.html.as_ref())),
                ],
            )?;
            self.escribir(&h)?;
            // Las citas se derivan del html en la misma escritura: si la regla cambia, se re-derivan sin tocar la Respuesta.
            if let Some(html) = &l.html {
                let nuevo_id = &mut self.nuevo_id;
                let citas = parseos::extraer_citas(html, &respuesta_id, &mut || nuevo_id())?;
                for c in &citas.citas {
                    self.escribir(c)?;
                }
            }
        }
        Ok(())
    }

    fn escribir_error_captura(
        &mut self,
        ronda_id: &str,
        etapa: &str,
        tipo: &str,
        detalle: Texto,
        proveedor_id: Option<&str>,
    ) -> io::Result<()> {
        let h = Hecho::nuevo(
            "error-captura",
            &[
                ("id", Valor::Texto((self.nuevo_id)().into())),
                ("rondaId", Valor::Texto(ronda_id.into())),
                ("etapaEsperada", Valor::Texto(etapa.into())),
                ("tipoCapturaIntentado", Valor::Texto(tipo.into())),
                (
                    "proveedorId",
                    proveedor_id
                        .filter(|p| !p.is_empty())
                        .map_or(Valor::Nulo, |p| Valor::Texto(p.into())),
                ),
                ("detalle", Valor::Texto(detalle)),
                ("ocurridoEn", Valor::Texto(self.ahora().into())),
            ],
        )?;
        self.escribir(&h)
    }

    fn escribir_informe_integrador(
        &mut self,
        ronda_id: &str,
        l: &Lectura,
        prompt: Valor,
    ) -> io::Result<()> {
        let id = (self.nuevo_id)();
        let titulo = parseos::extraer_titulo_del_informe(&parseos::texto_del_informe_integrador(
            &l.text,
            l.html.as_ref(),
        )?)
        .0;
        let mut campos = vec![
            ("id", Valor::Texto(id.into())),
            ("rondaId", Valor::Texto(ronda_id.into())),
            ("investigadorId", Valor::Texto(l.id.as_str().into())),
            ("promptCompleto", prompt),
            ("informeCrudo", Valor::Texto(l.text.clone())),
            ("titulo", opcional(titulo.as_ref())),
            ("recibidaEn", Valor::Texto(self.ahora().into())),
            ("html", opcional(l.html.as_ref())),
        ];
        if let Some((a, b)) = &self.marcas_integrador {
            campos.push(("marcaPrimera", Valor::Texto(a.as_str().into())));
            campos.push(("marcaUltima", Valor::Texto(b.as_str().into())));
        }
        let h = Hecho::nuevo("informe-integrador", &campos)?;
        self.escribir(&h)
    }

    fn escribir_salida_verificador(
        &mut self,
        ronda_id: &str,
        l: &Lectura,
        prompt: Valor,
    ) -> io::Result<()> {
        let h = Hecho::nuevo(
            "salida-verificador",
            &[
                ("id", Valor::Texto((self.nuevo_id)().into())),
                ("rondaId", Valor::Texto(ronda_id.into())),
                ("verificadorId", Valor::Texto(l.id.as_str().into())),
                ("promptCompleto", prompt),
                ("salidaCruda", Valor::Texto(l.text.clone())),
                ("recibidaEn", Valor::Texto(self.ahora().into())),
                ("html", opcional(l.html.as_ref())),
            ],
        )?;
        self.escribir(&h)
    }

    /// Las marcas y el prompt pegados en este proceso, o los de la redacción anterior si la app se
    /// reinició.
    fn escribir_respuesta_redactor(
        &mut self,
        ronda_id: &str,
        l: &Lectura,
        previo: Option<&Hecho>,
    ) -> io::Result<()> {
        let no_vacia = |k: &str| {
            previo
                .and_then(|p| p.texto(k))
                .filter(|t| !t.bytes().is_empty())
                .cloned()
        };
        let (primera, ultima) = match &self.marcas_redactor {
            Some((a, b)) => (
                Valor::Texto(a.as_str().into()),
                Valor::Texto(b.as_str().into()),
            ),
            None => match (no_vacia("marcaPrimera"), no_vacia("marcaUltima")) {
                (Some(a), Some(b)) => (Valor::Texto(a), Valor::Texto(b)),
                _ => (Valor::Nulo, Valor::Nulo),
            },
        };
        let prompt = self
            .prompt_redactor
            .clone()
            .or_else(|| previo.and_then(|p| p.texto("promptCompleto")).cloned())
            .unwrap_or_else(|| PROMPT_NO_DISPONIBLE.into());
        let sello = match &self.sello_verificaciones {
            Some(s) => Valor::Lista(
                s.iter()
                    .map(|(e, v)| {
                        Valor::Objeto(vec![
                            ("etiqueta".into(), Valor::Texto(e.as_str().into())),
                            ("verificadorId".into(), Valor::Texto(v.as_str().into())),
                        ])
                    })
                    .collect(),
            ),
            None => previo.map_or(Valor::Nulo, |p| p.valor("selloVerificaciones").clone()),
        };
        let h = Hecho::nuevo(
            "respuesta-redactor",
            &[
                ("id", Valor::Texto((self.nuevo_id)().into())),
                ("rondaId", Valor::Texto(ronda_id.into())),
                ("redactorId", Valor::Texto(l.id.as_str().into())),
                ("promptCompleto", Valor::Texto(prompt)),
                ("textoCrudo", Valor::Texto(l.text.clone())),
                ("html", opcional(l.html.as_ref())),
                ("marcaPrimera", primera),
                ("marcaUltima", ultima),
                ("selloVerificaciones", sello),
                ("recibidaEn", Valor::Texto(self.ahora().into())),
            ],
        )?;
        self.escribir(&h)
    }

    /// PART-059 (AC3): la fase en que se registra una captura en esa etapa. Antes de armar la revisión de pares,
    /// capturar a un investigador recaptura su respuesta: la fase es la investigación.
    pub fn fase_de_captura(&mut self, etapa: &'static str) -> io::Result<&'static str> {
        Ok(
            if etapa == "revision-pares" && !self.revision_pares_armada()? {
                "investigacion"
            } else {
                etapa
            },
        )
    }

    /// OPE-014: la revisión de pares de la ronda ya se armó (hay sello): desde ahí capturar a un investigador
    /// registra su revisión de pares.
    pub fn revision_pares_armada(&mut self) -> io::Result<bool> {
        let Some(ronda) = self.ronda_actual.clone() else {
            return Ok(false);
        };
        let id = Texto::from(ronda.as_str());
        Ok(self
            .leer_registro()?
            .hechos
            .iter()
            .any(|h| es_de(h, "sello", &id)))
    }

    /// La revisión de pares quedó pegada en su panel: lo que ese investigador devuelva se registra con este prompt.
    pub fn revision_pares_pegada(&mut self, revision_pares: &RevisionPares) {
        self.prompt_investigador.insert(
            revision_pares.investigador_id.clone(),
            revision_pares.prompt_completo.clone(),
        );
    }

    pub fn integrador_pegado(&mut self, prompt: Texto) {
        self.prompt_integrador = Some(prompt);
    }

    /// B4: el integrador quedó pegado con su archivo: su respuesta se registra con ese prompt y esas marcas.
    pub fn integrador_pegado_con_archivo(&mut self, archivo: &ArchivoRedactor) {
        self.prompt_integrador = Some(archivo.prompt_completo.clone());
        self.marcas_integrador =
            Some((archivo.marca_primera.clone(), archivo.marca_ultima.clone()));
    }

    pub fn verificador_pegado(&mut self, prompt: Texto) {
        self.prompt_verificador = Some(prompt);
    }

    pub fn redactor_pegado(&mut self, archivo: &ArchivoRedactor) {
        self.prompt_redactor = Some(archivo.prompt_completo.clone());
        self.marcas_redactor = Some((archivo.marca_primera.clone(), archivo.marca_ultima.clone()));
        self.sello_verificaciones = Some(archivo.sello_verificaciones.clone());
    }

    /// PART-036 (A6): las specs que usa la app (la carpeta de datos puede reemplazar las del ejecutable).
    pub fn usar_specs(&mut self, specs: String) {
        self.specs = specs;
    }

    /// PART-036 (A6): «Lo que se pegó» del informe, con las specs en uso.
    fn pegados_del_informe(&self, hechos: &[Hecho], ronda: &Texto) -> Option<String> {
        seccion_pegados(hechos, ronda, &self.specs)
    }

    /// PART-036 (A5): anota el pegado de la pregunta de cada panel. Devuelve (panel, error) de los que no
    /// quedaron anotados.
    pub fn registrar_pegados_de_la_pregunta(
        &mut self,
        ids: &[&str],
        texto: &Texto,
    ) -> Vec<(String, String)> {
        let mut fallos = Vec::new();
        for id in ids {
            if let Err(e) = self.registrar_pegado("investigacion", id, texto, None, false) {
                fallos.push((id.to_string(), e.to_string()));
            }
        }
        fallos
    }

    /// PART-032 (D52.3): un pegado que salió bien, el primero o uno repetido. Guarda cuántos bytes se
    /// escribieron en el compositor y, si hubo archivo, sus bytes y su sha256 (lo mismo que se escribe en
    /// disco: `para_mostrar`). `repetido` es verdadero si la persona pidió volver a pegar o si el panel ya
    /// tenía un pegado en esta etapa. Solo agrega.
    pub fn registrar_pegado(
        &mut self,
        etapa: &str,
        proveedor: &str,
        texto: &Texto,
        archivo: Option<&Texto>,
        repetido: bool,
    ) -> io::Result<()> {
        self.registrar_pegado_con_adjuntos(etapa, proveedor, texto, archivo, repetido, &[], &[])
    }

    /// PART-053 (AC7): el mismo pegado con los archivos de las respuestas que recibió la página, cada uno
    /// con su nombre anónimo y el sha256 de su copia, y los que no pasaron con su motivo (PART-058, AC7b). Sin
    /// archivos el hecho queda como antes.
    #[allow(clippy::too_many_arguments)]
    pub fn registrar_pegado_con_adjuntos(
        &mut self,
        etapa: &str,
        proveedor: &str,
        texto: &Texto,
        archivo: Option<&Texto>,
        repetido: bool,
        adjuntos: &[(String, String)],
        no_pasaron: &[(String, String)],
    ) -> io::Result<()> {
        self.profundidad += 1;
        let r = (|| -> io::Result<()> {
            let ronda_id = self.ronda_actual.clone().ok_or_else(|| {
                io::Error::other("no hay una ronda abierta para registrar el pegado")
            })?;
            let id = Texto::from(ronda_id.as_str());
            let previo = self.leer_registro()?.hechos.iter().any(|h| {
                es_de(h, "pegado", &id)
                    && h.texto("proveedorId").and_then(Texto::como_str) == Some(proveedor)
                    && h.texto("etapa").and_then(Texto::como_str) == Some(etapa)
            });
            let cuerpo = archivo.map(|a| a.para_mostrar().into_owned());
            let objetos = |v: &[(String, String)], segundo: &str| {
                if v.is_empty() {
                    return Valor::Nulo;
                }
                Valor::Lista(
                    v.iter()
                        .map(|(nombre, otro)| {
                            Valor::Objeto(vec![
                                ("nombre".into(), Valor::Texto(nombre.as_str().into())),
                                (segundo.into(), Valor::Texto(otro.as_str().into())),
                            ])
                        })
                        .collect(),
                )
            };
            let lista_adjuntos = objetos(adjuntos, "sha256");
            let h = Hecho::nuevo(
                "pegado",
                &[
                    ("id", Valor::Texto((self.nuevo_id)().into())),
                    ("rondaId", Valor::Texto(id)),
                    ("etapa", Valor::Texto(etapa.into())),
                    ("proveedorId", Valor::Texto(proveedor.into())),
                    ("repetido", Valor::Bool(repetido || previo)),
                    (
                        "bytesTexto",
                        Valor::Entero(texto.para_mostrar().len() as i64),
                    ),
                    (
                        "bytesArchivo",
                        cuerpo
                            .as_ref()
                            .map_or(Valor::Nulo, |c| Valor::Entero(c.len() as i64)),
                    ),
                    (
                        "sha256Archivo",
                        cuerpo.as_ref().map_or(Valor::Nulo, |c| {
                            use sha2::{Digest, Sha256};
                            Valor::Texto(
                                Sha256::digest(c.as_bytes())
                                    .iter()
                                    .map(|b| format!("{b:02x}"))
                                    .collect::<String>()
                                    .into(),
                            )
                        }),
                    ),
                    ("pegadoEn", Valor::Texto(self.ahora().into())),
                    ("adjuntos", lista_adjuntos),
                    ("noPasaron", objetos(no_pasaron, "motivo")),
                ],
            )?;
            self.escribir(&h)
        })();
        self.asentar(r)
    }

    /// PART-033 (D52.3, B2): lo que la captura vio y la persona debe saber. Solo agrega, y solo si hay algo que
    /// avisar: más de un mensaje de la persona en la conversación o un enlace de descarga en la respuesta.
    pub fn registrar_avisos_captura(
        &mut self,
        etapa: &str,
        avisos: &[(&str, Option<i64>, bool)],
    ) -> io::Result<()> {
        self.profundidad += 1;
        let r = (|| -> io::Result<()> {
            let Some(ronda_id) = self.ronda_actual.clone() else {
                return Ok(());
            };
            let previos: Vec<(String, String)> = if avisos
                .iter()
                .any(|(_, m, e)| !(m.is_some_and(|n| n > 1) || *e))
            {
                self.leer_registro()?
                    .hechos
                    .iter()
                    .filter(|h| {
                        h.tipo() == "aviso-captura"
                            // PART-051: el aviso de los archivos no es uno que una recaptura limpia reemplace.
                            && h.texto("archivos").is_none()
                            && h.texto("rondaId")
                                .is_some_and(|t| t.para_mostrar() == ronda_id.as_str())
                    })
                    .filter_map(|h| {
                        Some((
                            h.texto("etapa")?.para_mostrar().into_owned(),
                            h.texto("proveedorId")?.para_mostrar().into_owned(),
                        ))
                    })
                    .collect()
            } else {
                Vec::new()
            };
            for (proveedor, mensajes, enlace) in avisos {
                // Una recaptura limpia reemplaza el aviso anterior de ese panel (el último hecho manda).
                let con_aviso = mensajes.is_some_and(|n| n > 1) || *enlace;
                if !con_aviso && !previos.iter().any(|(e, p)| e == etapa && p == proveedor) {
                    continue;
                }
                let h = Hecho::nuevo(
                    "aviso-captura",
                    &[
                        ("id", Valor::Texto((self.nuevo_id)().into())),
                        ("rondaId", Valor::Texto(Texto::from(ronda_id.as_str()))),
                        ("etapa", Valor::Texto(etapa.into())),
                        ("proveedorId", Valor::Texto((*proveedor).into())),
                        (
                            "mensajesDePersona",
                            mensajes.map_or(Valor::Nulo, Valor::Entero),
                        ),
                        ("enlaceDescarga", Valor::Bool(*enlace)),
                        ("avisadoEn", Valor::Texto(self.ahora().into())),
                    ],
                )?;
                self.escribir(&h)?;
            }
            Ok(())
        })();
        self.asentar(r)
    }

    /// PART-037 (C1): las partes del informe elegidas para esta ronda (el último hecho manda); None si no hay.
    pub fn partes_informe(&mut self) -> io::Result<Option<Vec<String>>> {
        let Some(ronda_id) = self.ronda_actual.clone() else {
            return Ok(None);
        };
        let id = Texto::from(ronda_id.as_str());
        let leido = self.leer_registro()?;
        Ok(leido
            .hechos
            .iter()
            .rfind(|h| es_de(h, "partes-informe", &id))
            .map(|h| {
                textos_de_lista(h.valor("partes"))
                    .iter()
                    .map(|t| t.para_mostrar().into_owned())
                    .collect()
            }))
    }

    /// PART-037 (C1): anota la elección de partes del informe; solo agrega.
    pub fn registrar_partes_informe(&mut self, partes: &[&str]) -> io::Result<()> {
        self.profundidad += 1;
        let r = (|| -> io::Result<()> {
            let ronda_id = self.ronda_actual.clone().ok_or_else(|| {
                io::Error::other("no hay una ronda abierta para registrar las partes del informe")
            })?;
            let h = Hecho::nuevo(
                "partes-informe",
                &[
                    ("id", Valor::Texto((self.nuevo_id)().into())),
                    ("rondaId", Valor::Texto(Texto::from(ronda_id.as_str()))),
                    (
                        "partes",
                        Valor::Lista(partes.iter().map(|p| Valor::Texto((*p).into())).collect()),
                    ),
                    ("elegidasEn", Valor::Texto(self.ahora().into())),
                ],
            )?;
            self.escribir(&h)
        })();
        self.asentar(r)
    }

    /// PART-037 (C2): ¿hay que preguntar las partes del informe ahora? Sí si la ronda no tiene la elección y todos
    /// sus investigadores están capturados sin error.
    pub fn investigacion_capturada_sin_partes(&mut self) -> io::Result<bool> {
        let Some(ronda_id) = self.ronda_actual.clone() else {
            return Ok(false);
        };
        let id = Texto::from(ronda_id.as_str());
        let leido = self.leer_registro()?;
        let hechos = &leido.hechos;
        if hechos.iter().any(|h| es_de(h, "partes-informe", &id)) {
            return Ok(false);
        }
        let pool = self.pool.clone();
        Ok(!pool.is_empty()
            && pool.iter().all(|p| {
                hechos
                    .iter()
                    .rfind(|h| {
                        es_de(h, "respuesta", &id)
                            && h.texto("proveedorId").and_then(Texto::como_str) == Some(p.as_str())
                    })
                    .is_some_and(|r| {
                        r.texto("error").is_none_or(|e| e.largo_utf16() == 0)
                            && r.texto("textoOriginal")
                                .is_some_and(|t| t.largo_utf16() >= UMBRAL_LECTURA_MINIMO)
                    })
            }))
    }

    /// PART-032 (D52.3): «Volver a pegar» parte de cero: la Puerta olvida el prompt pegado de ese panel (o de
    /// todos los de la etapa, sin `proveedor`). En la verificación el prompt es uno para los dos.
    pub fn olvidar_pegado(&mut self, etapa: &str, proveedor: Option<&str>) {
        match (etapa, proveedor) {
            ("revision-pares", Some(p)) => {
                self.prompt_investigador.remove(p);
            }
            ("revision-pares", None) => self.prompt_investigador.clear(),
            ("integracion", _) => self.prompt_integrador = None,
            // Los dos verificadores comparten el prompt: si solo uno vuelve a pegar y falla, el otro sigue pegado.
            ("verificacion", None) => self.prompt_verificador = None,
            ("redaccion", _) => self.prompt_redactor = None,
            _ => {}
        }
    }

    /// INT-005, VER-005: recapturar el integrador o el verificador sin mirar la etapa. Agrega un
    /// hecho; el registro no se reescribe y todo usa el último de la ronda.
    pub fn recapturar(&mut self, rol: &str, lectura: &Lectura) -> io::Result<(bool, String)> {
        self.profundidad += 1;
        let r = (|| -> io::Result<(bool, String)> {
            let (Some(_), Some(ronda_id)) = (&self.conversacion_actual, self.ronda_actual.clone())
            else {
                return Ok((false, "no hay una ronda activa".into()));
            };
            let leido = self.leer_registro()?;
            let tipo = match rol {
                "integrador" => "informe-integrador",
                "verificador" => "salida-verificador",
                _ => return Err(falla(format!("no se recaptura el rol \"{rol}\""))),
            };
            let largo = lectura.text.largo_utf16();
            // Una lectura fallida o bajo el umbral nunca reemplaza a la buena: queda como ErrorCaptura, y el último bueno sigue siendo el que vale.
            let error: Option<Texto> = match lectura.fallo() {
            Some(e) => Some(e.clone()),
            None if largo < UMBRAL_LECTURA_MINIMO => Some(
                format!(
                    "lectura por debajo del umbral ({largo} de {UMBRAL_LECTURA_MINIMO} caracteres)"
                )
                .into(),
            ),
            None if rol == "verificador" => sin_formato_de_verificacion(lectura)?.map(Texto::from),
            None => None,
        };
            let id = Texto::from(ronda_id.as_str());
            let nombre = dominio::nombre_proveedor(&lectura.id);
            if let Some(e) = error {
                let etapa = self.etapa_vigente(&leido.hechos, &id);
                let mensaje = format!("{nombre}: el {rol} no se recapturó ({})", e.para_mostrar());
                self.escribir_error_captura(&ronda_id, etapa, tipo, e, Some(&lectura.id))?;
                return Ok((false, mensaje));
            }
            let previos: Vec<&Hecho> = leido
                .hechos
                .iter()
                .filter(|h| es_de(h, tipo, &id))
                .collect();
            let Some(ultimo) = previos.last() else {
                return Ok((
                false,
                if rol == "integrador" {
                    "No hay un informe de integrador en esta ronda todavía. Usa \"Pegar integrador\"."
                } else {
                    "No hay una verificación en esta ronda todavía. Usa \"Pegar verificación\"."
                }
                .into(),
            ));
            };
            let pegado = if rol == "integrador" {
                &self.prompt_integrador
            } else {
                &self.prompt_verificador
            };
            let prompt = pegado
                .clone()
                .map_or_else(|| ultimo.valor("promptCompleto").clone(), Valor::Texto);
            if rol == "integrador" {
                self.escribir_informe_integrador(&ronda_id, lectura, prompt)?;
            } else {
                self.escribir_salida_verificador(&ronda_id, lectura, prompt)?;
            }
            Ok((
                true,
                format!(
                    "{nombre}: {rol} recapturado, {largo} caracteres ({} en el registro; se usa el último)",
                    previos.len() + 1
                ),
            ))
        })();
        self.asentar(r)
    }

    /// REG-012: la pregunta real de una ronda capturada sin envío. La Ronda no se reescribe: se
    /// agrega este hecho aparte, declarado por el usuario.
    pub fn declarar_pregunta(&mut self, texto: impl Into<Texto>) -> io::Result<Hecho> {
        self.profundidad += 1;
        let r = (|| -> io::Result<Hecho> {
            let ronda_id = self
                .ronda_actual
                .clone()
                .ok_or_else(|| falla("no hay una ronda activa a la que declararle la pregunta"))?;
            let h = Hecho::nuevo(
                "pregunta-declarada",
                &[
                    ("id", Valor::Texto((self.nuevo_id)().into())),
                    ("rondaId", Valor::Texto(ronda_id.into())),
                    ("texto", Valor::Texto(texto.into())),
                    ("declaradaEn", Valor::Texto(self.ahora().into())),
                ],
            )?;
            self.escribir(&h)?;
            Ok(h)
        })();
        self.asentar(r)
    }

    /// RON-003 (PasoSiguiente): el único paso siguiente, que sale del registro y de lo pegado en
    /// esta sesión; nunca de la interfaz.
    pub fn paso_siguiente(&mut self) -> io::Result<Paso> {
        let (Some(_), Some(ronda_id)) = (&self.conversacion_actual, self.ronda_actual.clone())
        else {
            return Ok(paso(
                "pregunta",
                "pegar-pregunta",
                "Pegar la pregunta en los paneles",
            ));
        };
        let leido = self.leer_registro()?;
        let hechos = &leido.hechos;
        let id = Texto::from(ronda_id.as_str());
        let de = |tipo: &'static str, campo: &'static str| {
            hechos
                .iter()
                .filter(move |h| es_de(h, tipo, &id))
                .filter_map(move |h| h.texto(campo).and_then(Texto::como_str))
        };
        Ok(
            match self.etapa_vigente(hechos, &Texto::from(ronda_id.as_str())) {
                "investigacion" => {
                    // Solo una respuesta válida completa al investigador: una captura con error (0 caracteres) no cuenta.
                    let capturados: HashSet<&str> = hechos
                        .iter()
                        .filter(|h| {
                            es_de(h, "respuesta", &Texto::from(ronda_id.as_str()))
                                && h.texto("error").is_none_or(|e| e.bytes().is_empty())
                        })
                        .filter_map(|h| h.texto("proveedorId").and_then(Texto::como_str))
                        .collect();
                    let ronda = hechos.iter().find(|h| {
                        h.tipo() == "ronda"
                            && h.texto("id") == Some(&Texto::from(ronda_id.as_str()))
                    });
                    if !self.pool.iter().all(|p| capturados.contains(p.as_str())) {
                        paso("investigacion", "capturar", "Capturar todos")
                    } else if ronda
                        .is_none_or(|r| dominio::pregunta_efectiva_de_ronda(hechos, r).is_none())
                    {
                        paso(
                            "investigacion",
                            "declarar-pregunta",
                            "Declarar la pregunta de esta ronda",
                        )
                    } else {
                        paso(
                            "revision-pares",
                            "pegar-revision-pares",
                            "Pegar la revisión de pares en los paneles",
                        )
                    }
                }
                "revision-pares" => {
                    let con_salida: HashSet<&str> =
                        de("salida-investigador", "investigadorId").collect();
                    let falta_pegar = self.pool.iter().any(|op| {
                        !con_salida.contains(op.as_str())
                            && !self.prompt_investigador.contains_key(op)
                    });
                    if falta_pegar {
                        paso(
                            "revision-pares",
                            "pegar-revision-pares",
                            "Pegar la revisión de pares en los paneles",
                        )
                    } else {
                        paso("revision-pares", "capturar", "Capturar todos")
                    }
                }
                "integracion" if self.prompt_integrador.is_none() => paso(
                    "integracion",
                    "pegar-integrador",
                    "Pegar el prompt del integrador",
                ),
                "integracion" => paso(
                    "integracion",
                    "capturar",
                    "Capturar el informe del integrador",
                ),
                "verificacion" if self.prompt_verificador.is_none() => paso(
                    "verificacion",
                    "pegar-verificacion",
                    "Pegar el prompt del verificador",
                ),
                "verificacion" => paso("verificacion", "capturar", "Capturar la verificación"),
                _ if de("respuesta-redactor", "id").next().is_some() => {
                    if self.carpeta_informe_armado().is_some() {
                        paso("informe", "abrir-carpeta", "Abrir carpeta")
                    } else {
                        paso("informe", "armar-informe", "Armar el informe")
                    }
                }
                _ if self.prompt_redactor.is_none() => paso(
                    "redaccion",
                    "pegar-redactor",
                    "Pegar el prompt y el archivo del redactor",
                ),
                _ => paso(
                    "redaccion",
                    "capturar",
                    "Capturar la respuesta del redactor",
                ),
            },
        )
    }

    /// La pregunta de la ronda abierta, para repegarla en un panel (PantallaRonda.PegarEnEste).
    pub fn pregunta_de_la_ronda(&mut self) -> io::Result<Option<Texto>> {
        let Some(id) = self.ronda_actual.clone() else {
            return Ok(None);
        };
        let leido = self.leer_registro()?;
        let id = Texto::from(id.as_str());
        Ok(leido
            .hechos
            .iter()
            .find(|h| h.tipo() == "ronda" && h.texto("id") == Some(&id))
            .and_then(|r| dominio::pregunta_efectiva_de_ronda(&leido.hechos, r))
            .cloned())
    }

    /// PantallaRonda.Situacion en la investigación: qué pasó con el panel y qué hacer, del registro.
    /// La revisión de pares y los roles se suman en PART-016. PART-059 (AC1): un panel pegado se ofrece a capturar.
    pub fn situacion_de_panel(
        &mut self,
        id: &str,
        etapa: &str,
        estado: &str,
    ) -> io::Result<Situacion> {
        let accion = |a| Situacion {
            accion: Some(a),
            ..Default::default()
        };
        let pegado = estado == "pegado";
        let rol = self.roles.de_la_etapa(etapa);
        // Un rol fuera de su etapa está para mirarlo: no recibe la pregunta ni la revisión de pares.
        if !self.pool.iter().any(|p| p == id) && !rol.contains(&id) {
            return Ok(Situacion::default());
        }
        if !rol.is_empty() {
            if !rol.contains(&id) {
                return Ok(Situacion::default());
            }
            if estado != "con-problema" {
                return Ok(match estado {
                    "por-pegar" => accion(PEGAR_PROMPT_AQUI),
                    _ if pegado => accion(CAPTURAR_ESTE),
                    _ => Situacion::default(),
                });
            }
            let ronda = Texto::from(self.ronda_actual.clone().unwrap_or_default().as_str());
            let leido = self.leer_registro()?;
            let detalle = leido
                .hechos
                .iter()
                .rev()
                .find(|h| {
                    es_de(h, "error-captura", &ronda)
                        && h.texto("proveedorId").and_then(Texto::como_str) == Some(id)
                        && h.texto("etapaEsperada").and_then(Texto::como_str) == Some(etapa)
                })
                .and_then(|h| h.texto("detalle"))
                .map(|d| d.para_mostrar().into_owned())
                .unwrap_or_default();
            return Ok(Situacion {
                problema: Some(format!(
                    "La captura no sirvió: {detalle}. Revisa la página y vuelve a capturar."
                )),
                corto: Some("La captura no sirvió: captura otra vez desde «Más…»."),
                accion: Some(CAPTURAR_ESTE),
            });
        }
        if etapa == "revision-pares" {
            if estado == "capturado" {
                // R15: lo que ese panel devolvió, ya registrado, se revisa por si fue un bucle.
                let ronda = Texto::from(self.ronda_actual.clone().unwrap_or_default().as_str());
                let leido = self.leer_registro()?;
                let salida = leido.hechos.iter().rev().find(|h| {
                    es_de(h, "salida-investigador", &ronda)
                        && h.texto("investigadorId").and_then(Texto::como_str) == Some(id)
                });
                let bucle = salida
                    .and_then(|h| h.texto("salidaCruda"))
                    .and_then(aviso_de_bucle);
                // PART-027 (D3): además, si el investigador no confirmó que leyó el archivo entero.
                let lectura = salida
                    .and_then(|h| lectura_de_salida(&self.carpeta.join("revisiones-pares"), h))
                    .and_then(revision_pares::aviso_de_lectura);
                let aviso = match (bucle, lectura) {
                    (Some(a), Some(b)) => Some(format!("{a} {b}")),
                    (a, b) => a.or(b),
                };
                return Ok(Situacion {
                    problema: aviso,
                    ..Default::default()
                });
            }
            return Ok(match estado {
                "por-pegar" => accion(PEGAR_REVISION_PARES_AQUI),
                _ if pegado => accion(CAPTURAR_ESTE),
                _ => Situacion::default(),
            });
        }
        if etapa != "investigacion" {
            return Ok(Situacion::default());
        }
        if estado == "por-pegar" {
            return Ok(accion(PEGAR_AQUI));
        }
        if pegado {
            return Ok(accion(CAPTURAR_ESTE));
        }
        if estado != "con-problema" {
            return Ok(Situacion::default());
        }
        let Some(ronda) = self.ronda_actual.clone() else {
            return Ok(Situacion::default());
        };
        let leido = self.leer_registro()?;
        let ronda = Texto::from(ronda.as_str());
        let ultimo = |tipo: &str| {
            leido.hechos.iter().rev().find(|h| {
                es_de(h, tipo, &ronda)
                    && h.texto("proveedorId").and_then(Texto::como_str) == Some(id)
            })
        };
        // Como la interpolación de C#: un error nulo queda vacío.
        let error = |h: &Hecho| {
            h.texto("error")
                .map(|e| e.para_mostrar().into_owned())
                .unwrap_or_default()
        };
        if let Some(r) = ultimo("respuesta") {
            return Ok(Situacion {
                problema: Some(format!(
                    "La captura no sirvió: {}. Revisa la página y vuelve a capturar.",
                    error(r)
                )),
                corto: Some("La captura no sirvió: captura otra vez desde «Más…»."),
                accion: Some(CAPTURAR_ESTE),
            });
        }
        let intento = ultimo("intento").map(error).unwrap_or_default();
        // PART-059 (AC1): sin sondeo de generación la app no sabe si la página ya respondió; capturar sigue en «Más…».
        Ok(Situacion {
            problema: Some(if es_aviso_completo(&intento) {
                intento.clone()
            } else {
                format!(
                    "La pregunta no se pegó: {intento}. Revisa el compositor y vuelve a pegarla."
                )
            }),
            corto: Some("No se pegó: pégala otra vez desde «Más…»."),
            accion: Some(PEGAR_AQUI),
        })
    }

    /// RON-004 (EstadoDePanel): el estado de un panel en la etapa actual, del registro y de lo pegado en esta
    /// sesión. PART-059 (AC1): solo lo que la app sabe; si la página ya respondió no lo dice.
    pub fn estado_de_panel(&mut self, proveedor_id: &str) -> io::Result<&'static str> {
        let (Some(_), Some(ronda_id)) = (&self.conversacion_actual, self.ronda_actual.clone())
        else {
            return Ok("por-pegar");
        };
        let leido = self.leer_registro()?;
        let hechos = &leido.hechos;
        let id = Texto::from(ronda_id.as_str());
        let mut etapa = self.etapa_vigente(hechos, &id);
        // Con la investigación completa el paso ya es la revisión de pares, aunque el registro no tenga todavía sello:
        // sin esto, cada investigador seguía "capturado" por su respuesta y no había nada que pegar.
        if etapa == "investigacion" && self.paso_siguiente()?.etapa == "revision-pares" {
            etapa = "revision-pares";
        }
        let suyo = |h: &Hecho, tipo: &str, campo: &str| {
            es_de(h, tipo, &id) && h.texto(campo).and_then(Texto::como_str) == Some(proveedor_id)
        };
        let hay = |tipo: &str, campo: &str| hechos.iter().any(|h| suyo(h, tipo, campo));
        // PART-032 (D52.3): el orden del registro decide. Un pegado de esta etapa posterior a la última captura
        // de esa etapa deja de estar «capturado»: es un pegado nuevo. Sin hechos
        // «pegado» (rondas viejas) o sin captura, todo sigue como antes.
        let ultimo_idx =
            |tipo: &str, campo: &str| hechos.iter().rposition(|h| suyo(h, tipo, campo));
        let idx_pegado = hechos.iter().rposition(|h| {
            suyo(h, "pegado", "proveedorId")
                && h.texto("etapa").and_then(Texto::como_str) == Some(etapa)
        });
        let (capturado, problema, pegado) = match etapa {
            "investigacion" => {
                let ultimo =
                    |tipo: &str| hechos.iter().rev().find(|h| suyo(h, tipo, "proveedorId"));
                let (intento, respuesta) = (ultimo("intento"), ultimo("respuesta"));
                let con_error = |r: &Hecho| r.texto("error").is_some_and(|e| !e.bytes().is_empty());
                let ok = |i: &Hecho| i.valor("ok") == &Valor::Bool(true);
                // El último pegado correcto: un intento bueno o un hecho «pegado».
                let idx_ok = hechos
                    .iter()
                    .rposition(|h| suyo(h, "intento", "proveedorId") && ok(h));
                let tras = ultimo_idx("respuesta", "proveedorId")
                    .is_some_and(|c| idx_ok.max(idx_pegado) > Some(c));
                if tras {
                    (false, false, true)
                } else {
                    (
                        respuesta.is_some_and(|r| !con_error(r)),
                        respuesta.map_or(intento.is_some_and(|i| !ok(i)), con_error),
                        intento.is_some_and(ok),
                    )
                }
            }
            "revision-pares" => {
                let tras = ultimo_idx("salida-investigador", "investigadorId")
                    .is_some_and(|c| idx_pegado > Some(c));
                (
                    hay("salida-investigador", "investigadorId") && !tras,
                    false,
                    self.prompt_investigador.contains_key(proveedor_id) || tras,
                )
            }
            _ => {
                let de_la_etapa = self.roles.de_la_etapa(etapa).contains(&proveedor_id);
                // T22: quien no es el rol de esta etapa ya terminó lo suyo (un investigador o un rol anterior): capturado si dejó su hecho.
                let capturado = if de_la_etapa {
                    etapa == "redaccion" && hay("respuesta-redactor", "redactorId")
                        // PART-059 (AC2): un verificador ya capturado espera a los demás.
                        || etapa == "verificacion" && hay("salida-verificador", "verificadorId")
                } else {
                    hay("salida-investigador", "investigadorId")
                        || hay("informe-integrador", "investigadorId")
                        || hay("salida-verificador", "verificadorId")
                };
                let problema = hechos.iter().any(|h| {
                    suyo(h, "error-captura", "proveedorId")
                        && h.texto("etapaEsperada").and_then(Texto::como_str) == Some(etapa)
                });
                let pegado = de_la_etapa
                    && match etapa {
                        "integracion" => self.prompt_integrador.is_some(),
                        "verificacion" => self.prompt_verificador.is_some(),
                        _ => self.prompt_redactor.is_some(),
                    };
                let (tipo, campo) = match etapa {
                    "integracion" => ("informe-integrador", "investigadorId"),
                    "verificacion" => ("salida-verificador", "verificadorId"),
                    _ => ("respuesta-redactor", "redactorId"),
                };
                let tras =
                    de_la_etapa && ultimo_idx(tipo, campo).is_some_and(|c| idx_pegado > Some(c));
                (capturado && !tras, problema && !tras, pegado || tras)
            }
        };
        Ok(if capturado {
            "capturado"
        } else if problema {
            "con-problema"
        } else if pegado {
            "pegado"
        } else {
            "por-pegar"
        })
    }
}

/// PART-033 (B2): los avisos de captura de la ronda para «Condiciones de la ronda», el último de cada panel y
/// etapa.
fn seccion_avisos(hechos: &[Hecho], ronda: &Texto) -> Vec<String> {
    let cad = |h: &Hecho, k: &str| {
        h.texto(k)
            .and_then(Texto::como_str)
            .unwrap_or_default()
            .to_string()
    };
    let mut ultimos: Vec<&Hecho> = Vec::new();
    for h in hechos.iter().filter(|h| es_de(h, "aviso-captura", ronda)) {
        match ultimos.iter().position(|u| {
            cad(u, "proveedorId") == cad(h, "proveedorId")
                && cad(u, "etapa") == cad(h, "etapa")
                // PART-051: el aviso de los archivos no reemplaza al de los mensajes ni al revés.
                && u.texto("archivos").is_some() == h.texto("archivos").is_some()
        }) {
            Some(i) => ultimos[i] = h,
            None => ultimos.push(h),
        }
    }
    let mut lineas = Vec::new();
    for h in ultimos {
        let quien = format!(
            "{} ({})",
            dominio::nombre_proveedor(&cad(h, "proveedorId")),
            ronda::nombre_de_etapa(&cad(h, "etapa"))
        );
        if let Some(n) = h.entero("mensajesDePersona").filter(|n| *n > 1) {
            lineas.push(format!("{quien}: la conversación tuvo {n} mensajes de la persona; el registro guarda el que pegó la app y la última respuesta."));
        }
        if h.valor("enlaceDescarga") == &Valor::Bool(true) {
            lineas.push(format!(
                "{quien}: la respuesta traía un archivo o un enlace de descarga."
            ));
        }
        if let Some(t) = h.texto("archivos").and_then(Texto::como_str) {
            lineas.push(format!("{quien}: {t}"));
        }
    }
    lineas
}

/// PART-032 (D52.3): «Lo que se pegó», desde los hechos «pegado» de la ronda; None si no hay ninguno (queda la
/// línea de integridad de entrega de siempre). Cada panel cuenta con su último pegado de la etapa.
fn seccion_pegados(hechos: &[Hecho], ronda: &Texto, specs: &str) -> Option<String> {
    let pegados: Vec<&Hecho> = hechos
        .iter()
        .filter(|h| es_de(h, "pegado", ronda))
        .collect();
    let cad = |h: &Hecho, k: &str| -> String {
        h.texto(k)
            .and_then(Texto::como_str)
            .unwrap_or_default()
            .to_string()
    };
    let lista = ronda::lista_con_y;
    // PART-043 (B6): los paneles capturados en una etapa sin un hecho «pegado» de esa etapa se pegaron a mano.
    let capturados_de = |etapa: &str| -> Vec<String> {
        let (tipo, campo) = match etapa {
            "investigacion" => ("respuesta", "proveedorId"),
            "revision-pares" => ("salida-investigador", "investigadorId"),
            "integracion" => ("informe-integrador", "investigadorId"),
            "verificacion" => ("salida-verificador", "verificadorId"),
            _ => ("respuesta-redactor", "redactorId"),
        };
        let mut v: Vec<String> = Vec::new();
        for h in hechos.iter().filter(|h| es_de(h, tipo, ronda)) {
            let p = cad(h, campo);
            if !v.contains(&p) {
                v.push(p);
            }
        }
        v
    };
    let mut a_mano = Vec::new();
    for etapa in [
        "investigacion",
        "revision-pares",
        "integracion",
        "verificacion",
        "redaccion",
    ] {
        let sin_hecho: Vec<String> = capturados_de(etapa)
            .into_iter()
            .filter(|p| {
                !pegados
                    .iter()
                    .any(|h| cad(h, "etapa") == etapa && cad(h, "proveedorId") == *p)
            })
            .map(|p| dominio::nombre_proveedor(&p))
            .collect();
        if !sin_hecho.is_empty() {
            a_mano.push(format!(
                "Pegado a mano en {}: {}. La app no registró ese pegado.",
                ronda::nombre_de_etapa(etapa),
                lista(&sin_hecho)
            ));
        }
    }
    if pegados.is_empty() && a_mano.is_empty() {
        return None;
    }
    let tam = |v: &[i64]| {
        let (a, b) = (
            v.iter().min().copied().unwrap_or(0),
            v.iter().max().copied().unwrap_or(0),
        );
        if a == b {
            format!("{a} B")
        } else {
            format!("{a} a {b} B")
        }
    };
    let (mut cuerpo, mut repetidos, mut excedidos) = (Vec::new(), Vec::new(), Vec::new());
    for etapa in [
        "investigacion",
        "revision-pares",
        "integracion",
        "verificacion",
        "redaccion",
    ] {
        let de_etapa: Vec<&Hecho> = pegados
            .iter()
            .copied()
            .filter(|h| cad(h, "etapa") == etapa)
            .collect();
        let mut paneles: Vec<String> = Vec::new();
        for h in &de_etapa {
            let p = cad(h, "proveedorId");
            if !paneles.contains(&p) {
                paneles.push(p);
            }
        }
        if paneles.is_empty() {
            continue;
        }
        let nombre_etapa = ronda::nombre_de_etapa(etapa);
        // (panel, bytes del texto, bytes del archivo) del último pegado de cada panel.
        let ultimos: Vec<(String, i64, Option<i64>)> = paneles
            .iter()
            .filter_map(|p| {
                let h = de_etapa.iter().rfind(|h| cad(h, "proveedorId") == *p)?;
                Some((
                    p.clone(),
                    h.entero("bytesTexto").unwrap_or(0),
                    h.entero("bytesArchivo"),
                ))
            })
            .collect();
        let nombres = |v: &[&(String, i64, Option<i64>)]| -> Vec<String> {
            v.iter().map(|u| dominio::nombre_proveedor(&u.0)).collect()
        };
        let todos: Vec<&(String, i64, Option<i64>)> = ultimos.iter().collect();
        let textos: Vec<i64> = ultimos.iter().map(|u| u.1).collect();
        cuerpo.push(format!(
            "{nombre_etapa}: texto de {} en {}.",
            tam(&textos),
            lista(&nombres(&todos))
        ));
        let con_archivo: Vec<&(String, i64, Option<i64>)> =
            ultimos.iter().filter(|u| u.2.is_some()).collect();
        if !con_archivo.is_empty() {
            let pesos: Vec<i64> = con_archivo.iter().filter_map(|u| u.2).collect();
            cuerpo.push(format!(
                "{nombre_etapa}: archivo de {} en {}.",
                tam(&pesos),
                lista(&nombres(&con_archivo))
            ));
        }
        // PART-058 (AC7, T7): los archivos de las respuestas, una línea por grupo de destinos que recibió los mismos.
        let mut grupos: Vec<(Vec<String>, Vec<String>)> = Vec::new();
        for p in &paneles {
            let Some(h) = de_etapa.iter().rfind(|h| cad(h, "proveedorId") == *p) else {
                continue;
            };
            let recibidos = nombres_en(h.valor("adjuntos"));
            if recibidos.is_empty() {
                continue;
            }
            match grupos.iter_mut().find(|g| g.0 == recibidos) {
                Some(g) => g.1.push(dominio::nombre_proveedor(p)),
                None => grupos.push((recibidos, vec![dominio::nombre_proveedor(p)])),
            }
        }
        for (recibidos, destinos) in &grupos {
            cuerpo.push(format!(
                "{nombre_etapa}: archivos de las respuestas {} en {}.",
                lista(recibidos),
                lista(destinos)
            ));
        }
        // PART-058 (AC7b, T7): los que no pasaron en la etapa, una vez cada uno, agrupados por motivo.
        let mut sin_pasar: Vec<(String, Vec<String>)> = Vec::new();
        for p in &paneles {
            let Some(h) = de_etapa.iter().rfind(|h| cad(h, "proveedorId") == *p) else {
                continue;
            };
            let Valor::Lista(l) = h.valor("noPasaron") else {
                continue;
            };
            for o in l {
                let (Some(n), Some(m)) = (texto_en(o, "nombre"), texto_en(o, "motivo")) else {
                    continue;
                };
                let (n, m) = (n.para_mostrar().into_owned(), m.para_mostrar().into_owned());
                match sin_pasar.iter_mut().find(|g| g.0 == m) {
                    Some(g) if !g.1.contains(&n) => g.1.push(n),
                    Some(_) => {}
                    None => sin_pasar.push((m, vec![n])),
                }
            }
        }
        for (motivo, nombres) in &sin_pasar {
            let verbo = if nombres.len() == 1 {
                "pasó"
            } else {
                "pasaron"
            };
            cuerpo.push(format!(
                "{nombre_etapa}: no {verbo} {}: {motivo}.",
                lista(nombres)
            ));
        }
        for p in &paneles {
            let n = de_etapa
                .iter()
                .filter(|h| {
                    cad(h, "proveedorId") == *p && h.valor("repetido") == &Valor::Bool(true)
                })
                .count();
            if n > 0 {
                repetidos.push(format!(
                    "Se volvió a pegar en {} ({nombre_etapa}): {n} {}.",
                    dominio::nombre_proveedor(p),
                    if n == 1 { "vez" } else { "veces" }
                ));
            }
        }
        for (p, _, archivo) in &ultimos {
            let limite = datos::limite_archivo_bytes(specs, p);
            if let (Some(a), Some(l)) = (archivo, limite)
                && usize::try_from(*a).is_ok_and(|a| a > l)
            {
                excedidos.push(format!(
                    "El archivo de {nombre_etapa} supera lo que lee {} (unos {} KB): pudo leer solo una parte.",
                    dominio::nombre_proveedor(p),
                    l / 1000
                ));
            }
        }
    }
    let mut lineas = vec!["**Lo que se pegó**".to_string()];
    lineas.extend(cuerpo);
    lineas.extend(a_mano);
    lineas.extend(repetidos);
    lineas.extend(excedidos);
    Some(lineas.join("\n\n"))
}

// Los «nombre» de una lista de objetos del registro (los adjuntos de un pegado); otra cosa, ninguno.
fn nombres_en(v: &Valor) -> Vec<String> {
    let Valor::Lista(l) = v else {
        return Vec::new();
    };
    l.iter()
        .filter_map(|o| texto_en(o, "nombre").map(|t| t.para_mostrar().into_owned()))
        .collect()
}

// El mismo prompt, no el mismo byte: espacios de más y mayúsculas no son la señal.
fn normalizar_prompt(t: &Texto) -> Vec<u16> {
    let u = t.a_utf16();
    let mut plano = Vec::with_capacity(u.len());
    let mut previo_blanco = false;
    for &c in parseos::trim(&u) {
        let blanco = char::from_u32(c as u32).is_some_and(registro::es_blanco);
        if !blanco {
            plano.push(c);
        } else if !previo_blanco {
            plano.push(b' ' as u16);
        }
        previo_blanco = blanco;
    }
    revision_pares::minusculas(&plano)
}

/// true si todos los prompts leídos son el mismo; false si hay dos distintos; None si hay menos de dos.
fn prompt_coincide_en_pool<'a>(prompts: impl Iterator<Item = Option<&'a Texto>>) -> Option<bool> {
    // Sin espacios y por contención: cada sitio agrega su texto ("Tú dijiste", "…Mostrar más") o pierde saltos (ronda 417be423).
    let sin: Vec<Vec<u16>> = prompts
        .flatten()
        .filter(|t| !t.bytes().is_empty())
        .map(|t| {
            let mut n = normalizar_prompt(t);
            n.retain(|&c| c != b' ' as u16);
            n
        })
        .collect();
    if sin.len() < 2 {
        return None;
    }
    let corto = sin.iter().min_by_key(|t| t.len())?;
    Some(
        sin.iter()
            .all(|t| corto.is_empty() || t.windows(corto.len()).any(|w| w == &corto[..])),
    )
}

/// ESC-018 (PART-029): quita del comienzo, tras los espacios, uno o más tokens de invocación de skill: «/» o «@»
/// pegada a un nombre que empieza con letra o cifra y sigue con letras, cifras, «-», «_», «.» o «:», y después
/// un espacio o salto. «/ruta/archivo» (sin espacio tras el nombre) no se toca. enviar.js tiene la misma regla.
pub fn sin_invocaciones_de_skill(t: &str) -> &str {
    let mut resto = t.trim_start();
    while let Some(cuerpo) = resto.strip_prefix(['/', '@']) {
        let fin = cuerpo
            .find(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':')))
            .unwrap_or(cuerpo.len());
        let empieza_bien = cuerpo.chars().next().is_some_and(char::is_alphanumeric);
        if !empieza_bien || !cuerpo[fin..].starts_with(char::is_whitespace) {
            break;
        }
        resto = cuerpo[fin..].trim_start();
    }
    resto
}

/// PART-040 (C): lo que JS cuenta como espacio en `\s` (no es `char::is_whitespace`: incluye U+FEFF y deja fuera U+0085).
fn es_espacio_js(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// `normal()` de pagina.js: cada racha de espacios pasa a uno y se recorta.
pub fn normal_de_pagina(t: &str) -> String {
    let mut o = String::with_capacity(t.len());
    let mut espacio = false;
    for c in t.chars() {
        if es_espacio_js(c) {
            espacio = true;
        } else {
            if espacio && !o.is_empty() {
                o.push(' ');
            }
            espacio = false;
            o.push(c);
        }
    }
    o
}

fn es_invisible(c: char) -> bool {
    c.is_control()
        || (es_espacio_js(c) && c != ' ')
        || matches!(
            c,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180e}'
                | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}'
                | '\u{fff9}'..='\u{fffb}'
        )
}

/// Los caracteres que no se ven, como U+XXXX; lo demás, tal cual.
pub fn con_invisibles(t: &str) -> String {
    t.chars()
        .map(|c| {
            if es_invisible(c) {
                format!("U+{:04X}", c as u32)
            } else {
                c.to_string()
            }
        })
        .collect()
}

/// Dónde cambió la página el texto: la primera posición (desde 1, en caracteres) que difiere tras la normalización
/// de pagina.js, con hasta `alrededor` caracteres antes y después en cada texto, invisibles como U+XXXX.
#[derive(Debug, PartialEq)]
pub struct Diferencia {
    pub posicion: usize,
    pub esperado: String,
    pub quedo: String,
}

pub fn primera_diferencia(pegado: &str, quedo: &str, alrededor: usize) -> Option<Diferencia> {
    let a: Vec<char> = normal_de_pagina(pegado).chars().collect();
    let b: Vec<char> = normal_de_pagina(quedo).chars().collect();
    let i = a
        .iter()
        .zip(&b)
        .position(|(x, y)| x != y)
        .or_else(|| (a.len() != b.len()).then(|| a.len().min(b.len())))?;
    let ventana = |v: &[char]| -> String {
        let fin = (i + 1 + alrededor).min(v.len());
        con_invisibles(
            &v[i.saturating_sub(alrededor)..fin]
                .iter()
                .collect::<String>(),
        )
    };
    Some(Diferencia {
        posicion: i + 1,
        esperado: ventana(&a),
        quedo: ventana(&b),
    })
}

/// PART-040 (C): el aviso de un pegado cuyo texto la página cambió. `etapa` es «La pregunta», «La revisión de pares»…
pub fn aviso_texto_cambiado(
    etapa: &str,
    escritos: i64,
    presentes: i64,
    d: &Diferencia,
    con_archivo: bool,
) -> String {
    let base = format!(
        "{etapa} no se pegó: la página cambió el texto ({escritos} caracteres pegados, {presentes} en el compositor). Primera diferencia en el carácter {}: se esperaba «{}» y quedó «{}». Usa «Más…» → «Volver a pegar en este panel…»",
        d.posicion, d.esperado, d.quedo
    );
    if con_archivo {
        format!(
            "{base}; si vuelve a fallar, «Más…» → «Abrir la carpeta del archivo adjunto» y arrastra el archivo a la página."
        )
    } else {
        format!("{base}.")
    }
}

/// PART-040 (D): el aviso cuando el compositor ya tenía texto. Si solo tenía la invocación de una skill, se dice
/// cómo seguir; si no, se muestra el comienzo.
pub fn aviso_compositor_ocupado(leido: &str) -> String {
    let leido = leido.trim();
    // El sin_invocaciones pide un espacio tras el nombre: el compositor puede traer la invocación sin él.
    if !leido.is_empty()
        && sin_invocaciones_de_skill(&format!("{leido} "))
            .trim()
            .is_empty()
    {
        return format!(
            "No se pegó: el compositor ya tenía «{leido}». Bórralo, pulsa de nuevo el pegado y después escribe «{leido}» al comienzo del texto pegado."
        );
    }
    let t = normal_de_pagina(leido);
    let mut inicio: String = t.chars().take(40).collect();
    if t.chars().count() > 40 {
        inicio.push('…');
    }
    format!(
        "No se pegó: el compositor ya tenía texto («{inicio}»). Si es un pegado anterior de la app, usa «Más…» → «Volver a pegar en este panel…», que abre una conversación nueva."
    )
}

/// Un aviso de pegado que ya dice todo (C y D): no se envuelve en «La pregunta no se pegó: …».
pub fn es_aviso_completo(t: &str) -> bool {
    t.starts_with("No se pegó: ") || t.contains(" no se pegó: la página cambió el texto")
}

/// Solo letras y cifras, en minúsculas: lo que sobrevive a los saltos aplanados y a los textos que cada sitio agrega.
fn letras_y_cifras(t: &Texto) -> String {
    letras_y_cifras_de(&t.para_mostrar())
}

fn letras_y_cifras_de(t: &str) -> String {
    t.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// CAP-008 y PART-022 (R18): el aviso de "Capturar" sobre si el mensaje de usuario que leyó cada panel es la pregunta
/// pegada. Solo en investigación, donde todos reciben la misma pregunta; en revisión de pares cada investigador recibe a
/// propósito un texto distinto. Coincide si uno contiene al otro; sin mensaje capturado, el proveedor no entra.
/// "" = sin aviso.
pub fn aviso_prompts_de_captura<'a>(
    mensajes: impl IntoIterator<Item = (&'a str, Option<&'a Texto>)>,
    pregunta: Option<&Texto>,
    etapa: &str,
) -> String {
    let Some(pregunta) = pregunta.map(letras_y_cifras).filter(|p| !p.is_empty()) else {
        return String::new();
    };
    if etapa != "investigacion" {
        return String::new();
    }
    // Cada mensaje, tal cual y sin la invocación de skill del comienzo (una pregunta que empieza con «@algo» coincide tal cual).
    let leidos: Vec<(&str, [String; 2])> = mensajes
        .into_iter()
        .filter_map(|(id, t)| {
            let t = t?.para_mostrar();
            Some((
                id,
                [
                    letras_y_cifras_de(&t),
                    letras_y_cifras_de(sin_invocaciones_de_skill(&t)),
                ],
            ))
        })
        .filter(|(_, t)| !t[0].is_empty())
        .collect();
    let distintos: Vec<String> = leidos
        .iter()
        // El mensaje leído contiene la pregunta (los sitios agregan texto), o es casi toda la pregunta
        // (saltos aplanados): un fragmento corto o cortado a la mitad no coincide.
        .filter(|(_, ts)| {
            !ts.iter().any(|t| {
                t.contains(&pregunta)
                    || (!t.is_empty()
                        && pregunta.contains(t.as_str())
                        && t.len() * 10 >= pregunta.len() * 9)
            })
        })
        .map(|(id, _)| dominio::nombre_proveedor(id))
        .collect();
    match distintos.as_slice() {
        [] if leidos.is_empty() => String::new(),
        [] => format!(
            "Prompt de usuario: coincide en los {} proveedores donde se pudo leer.",
            leidos.len()
        ),
        [solo] => format!(
            "⚠ El mensaje enviado en {solo} no coincide con la pregunta pegada: revisa esos paneles antes de comparar respuestas."
        ),
        [resto @ .., ultimo] => format!(
            "⚠ El mensaje enviado en {} y {ultimo} no coincide con la pregunta pegada: revisa esos paneles antes de comparar respuestas.",
            resto.join(", ")
        ),
    }
}

/// D35.5: inferido, se revisa con datos. La fracción de líneas de hallazgo idénticas desde la que se avisa.
const FRACCION_BUCLE: (usize, usize) = (3, 10);
/// Con pocas líneas, una sola repetición no es un bucle: se piden al menos tres.
const MIN_REPETIDAS: usize = 3;

/// PART-027 (D2): el control de lectura de una salida de investigador ya registrada; None sin su .marcas (D5).
fn lectura_de_salida(revisiones_pares: &Path, salida: &Hecho) -> Option<&'static str> {
    revision_pares::lectura_registrada(
        revisiones_pares,
        salida.texto("promptCompleto")?,
        salida.texto("salidaCruda")?,
        salida.texto("html"),
    )
}

/// PART-022, R15: una salida con muchas líneas de hallazgo idénticas, o cuya última línea quedó a medias,
/// puede ser un bucle del modelo. None si no hay motivo para avisar.
pub fn aviso_de_bucle(salida: &Texto) -> Option<String> {
    let r = parseos::parsear_hallazgos(salida, &Vec::<&str>::new());
    let n = r.hallazgos.len();
    let mut vistos = HashSet::new();
    let repetidas = r
        .hallazgos
        .iter()
        .filter(|h| !vistos.insert((h.categoria, &h.eje, &h.etiquetas, &h.descripcion)))
        .count();
    let (num, den) = FRACCION_BUCLE;
    (r.ultima_cortada || (repetidas >= MIN_REPETIDAS && repetidas * den >= n * num)).then(|| {
        format!(
            "la salida repite muchas líneas iguales ({repetidas} de {n}) o viene cortada: puede ser un bucle del modelo. Vuelve a capturar o repite la revisión de pares en este panel antes de integrar."
        )
    })
}

/// Corto: los primeros 8 caracteres (unidades UTF-16, como Substring) de un id.
fn corto(id: &str) -> String {
    String::from_utf16_lossy(&id.encode_utf16().take(8).collect::<Vec<u16>>())
}

fn discrepancia_de_sello(persistido: &[&Hecho], calculado: &[EntradaSello]) -> Option<String> {
    if persistido.len() != calculado.len() {
        return Some(format!(
            "el sello persistido tiene {} entradas y el recién calculado tiene {}",
            persistido.len(),
            calculado.len()
        ));
    }
    let por_label: HashMap<&Texto, &Hecho> = persistido
        .iter()
        .filter_map(|s| Some((s.texto("label")?, *s)))
        .collect();
    let ver = |h: &Hecho, k: &str| {
        h.texto(k)
            .map(|t| t.para_mostrar().into_owned())
            .unwrap_or_default()
    };
    for c in calculado {
        let Some(p) = por_label.get(&Texto::from(c.label.as_str())) else {
            return Some(format!(
                "el sello recién calculado tiene la etiqueta \"{}\", que no está en el persistido",
                c.label
            ));
        };
        let igual = |k: &str, v: &Texto| p.texto(k) == Some(v);
        if !igual("codigoEstable", &c.codigo_estable.as_str().into())
            || !igual("panelSourceId", &c.panel_source_id.as_str().into())
            || !igual("replyId", &c.reply_id)
            || !igual("attemptId", &c.attempt_id)
        {
            return Some(format!(
                "la etiqueta \"{}\" no coincide: persistido {{codigoEstable:{}, panelSourceId:{}, replyId:{}, attemptId:{}}} vs calculado {{codigoEstable:{}, panelSourceId:{}, replyId:{}, attemptId:{}}}",
                c.label,
                ver(p, "codigoEstable"),
                ver(p, "panelSourceId"),
                ver(p, "replyId"),
                ver(p, "attemptId"),
                c.codigo_estable,
                c.panel_source_id,
                c.reply_id.para_mostrar(),
                c.attempt_id.para_mostrar()
            ));
        }
    }
    None
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn una_ruta_de_archivo_solo_vale_bajo_archivos_y_sin_saltos_ni_flujos() {
        assert!(ruta_de_archivo_segura("archivos/r1/a.png"));
        for mala in [
            "archivos/../x",
            "archivos/./x",
            "archivos//x",
            "archivos/x:flujo",
            "archivos/a\\b",
            "otra/x",
            "/archivos/x",
        ] {
            assert!(!ruta_de_archivo_segura(mala), "{mala}");
        }
    }

    #[test]
    fn una_fecha_con_un_caracter_no_ascii_no_es_un_instante_y_no_tumba_la_app() {
        // Revisión PART-014: el corte en el byte 19 caía en medio de la «é».
        assert_eq!(leer_utc("2026-11-13T02:05:0\u{e9}Z"), None);
        assert_eq!(leer_utc("2026-11-13T02:05:07.\u{e9}Z"), None);
        assert!(leer_utc("2026-11-13T02:05:07.123Z").is_some());
    }

    // PART-059 (AC1, T3): «Capturar todos ({n})», con {n} los paneles pegados sin capturar de la etapa.
    #[test]
    fn el_texto_del_paso_cuenta_los_pegados_y_se_deshabilita_sin_ninguno() {
        let c = Carpeta::nueva("paso-capturar-todos");
        let mut q = nueva_puerta(&c.0);
        q.abrir_ronda("¿Pregunta de prueba?").unwrap();
        assert_eq!(q.paso_siguiente().unwrap().texto, "Capturar todos");
        let p = paso("investigacion", "capturar", "Capturar todos");
        assert_eq!(
            texto_del_paso(&p, 0, false),
            ("Capturar todos (0)".into(), false)
        );
        assert_eq!(
            texto_del_paso(&p, 2, false),
            ("Capturar todos (2)".into(), true)
        );
        let r = paso("integracion", "capturar", "X");
        assert_eq!(texto_del_paso(&r, 5, false), ("X".into(), false));
        assert_eq!(texto_del_paso(&r, 0, true), ("X".into(), true));
        let q = paso("pregunta", "pegar", "Pegar");
        assert_eq!(texto_del_paso(&q, 0, false), ("Pegar".into(), true));
    }

    #[test]
    fn una_ronda_anterior_se_muestra_con_su_fecha_local_y_su_etapa() {
        // IFZ-014 e IFZ-015 (Aplicacion.cs:312-351).
        let r = RondaAnterior {
            ronda_id: Some("r1".into()),
            indice: 1,
            enviada_en: Some("2026-11-13T02:05:00.000Z".into()),
            pregunta: Some("¿Qué?".into()),
            etapa: "investigacion",
            carpeta_informe: None,
        };
        let menos3 = |_| -3 * 3600;
        assert_eq!(
            r.lineas(menos3, false),
            (
                "¿Qué?".to_string(),
                "12 de noviembre de 2026, 23:05 · llegó a Investigación · sin informe".to_string()
            )
        );
        let con = RondaAnterior {
            carpeta_informe: Some(PathBuf::from(r"C:\i")),
            ..r.clone()
        };
        assert_eq!(
            con.lineas(menos3, false).1,
            "12 de noviembre de 2026, 23:05 · llegó a Informe"
        );
        assert_eq!(
            con.lineas(menos3, true).1,
            r"12 de noviembre de 2026, 23:05 · llegó a Informe · informe en C:\i"
        );
        let larga = RondaAnterior {
            pregunta: Some(format!("{} b", "a".repeat(239)).into()),
            ..r.clone()
        };
        assert_eq!(
            larga.lineas(menos3, false).0,
            format!("{}…", "a".repeat(239))
        );
        let sin = RondaAnterior {
            pregunta: Some(PROMPT_SIN_RONDA.into()),
            ..r.clone()
        };
        assert_eq!(
            sin.lineas(menos3, false).0,
            "(capturada sin pegar la pregunta, y sin declararla)"
        );
        let ilegible = RondaAnterior {
            enviada_en: Some("ayer".into()),
            ..r
        };
        assert!(
            ilegible
                .lineas(menos3, false)
                .1
                .starts_with("ayer · llegó a")
        );
    }
    use crate::registro::pruebas::str_de;
    use crate::urls::pruebas::HttpFalso;
    use std::cell::RefCell;
    use std::time::Duration;

    /// Guarda los PDF pedidos; si se le dice, falla en uno (PdfFalso de la Unity).
    #[derive(Default)]
    struct PdfFalso {
        pedidos: RefCell<Vec<(PathBuf, String)>>,
        fallar_en: Option<&'static str>,
    }

    impl Pdf for PdfFalso {
        fn generar(&self, _: &Texto, ruta: &Path, titulo: &str) -> Result<(), String> {
            self.pedidos
                .borrow_mut()
                .push((ruta.to_path_buf(), titulo.to_string()));
            if self
                .fallar_en
                .is_some_and(|f| ruta.to_string_lossy().contains(f))
            {
                return Err("la impresora de prueba falló".into());
            }
            fs::write(ruta, "%PDF falso").map_err(|e| e.to_string())
        }
    }

    const POOL: [&str; 7] = [
        "chatgpt", "gemini", "claude", "grok", "mistral", "kimi", "qwen",
    ];

    struct Carpeta(PathBuf);

    impl Carpeta {
        fn nueva(nombre: &str) -> Carpeta {
            let p = std::env::temp_dir().join(format!("cc-puerta-{nombre}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Carpeta(p)
        }
    }

    impl Drop for Carpeta {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// PART-037 (C): la elección de las cuatro partes, como si la persona las marcara todas.
    fn todas_las_partes(p: &mut Puerta) {
        p.registrar_partes_informe(&[
            "investigacion",
            "revision-pares",
            "integracion",
            "verificaciones",
        ])
        .unwrap();
    }

    /// Ids y reloj fijos, como NuevaPuerta de las pruebas de la Unity: las 12:00 UTC del 2026-10-06.
    fn nueva_puerta(carpeta: &Path) -> Puerta {
        puerta_con_ids_desde(carpeta, 1)
    }

    fn puerta_con_ids_desde(carpeta: &Path, primero: u64) -> Puerta {
        let mut n = primero - 1;
        Puerta::new(
            carpeta.to_path_buf(),
            Box::new(move || {
                n += 1;
                format!("00000000-0000-4000-8000-{n:012}")
            }),
            Box::new(|| UNIX_EPOCH + Duration::from_secs(1_791_288_000)),
            crate::revision_pares::CONOCIDOS
                .iter()
                .map(|s| s.to_string())
                .collect(),
            RolesElegidos::new("deepseek", "glm", "qwen", "deepseek"),
            pool_puerta(),
        )
    }

    fn lineas(c: &Path, conversacion: &str) -> Vec<u8> {
        fs::read(registro::ruta_archivo(c, conversacion)).unwrap()
    }

    fn agregar(c: &Path, conversacion: &str, tipo: &str, campos: &[(&str, &str)]) {
        let mut v: Vec<(&str, Valor)> = campos
            .iter()
            .map(|(k, x)| (*k, Valor::Texto((*x).into())))
            .collect();
        if tipo == "conversacion" {
            v.push((
                "esPrueba",
                Valor::Bool(campos.iter().any(|(k, x)| *k == "titulo" && *x == "prueba")),
            ));
            v.retain(|(k, _)| *k != "titulo");
        }
        if let Some(i) = campos.iter().find(|(k, _)| *k == "indice") {
            v.retain(|(k, _)| *k != "indice");
            v.push(("indice", Valor::Entero(i.1.parse().unwrap())));
        }
        registro::agregar(c, conversacion, &Hecho::nuevo(tipo, &v).unwrap()).unwrap();
    }

    #[test]
    fn la_hora_se_escribe_como_la_unity() {
        assert_eq!(
            formatear_utc(UNIX_EPOCH + Duration::from_secs(1_791_288_000)),
            "2026-10-06T12:00:00.000Z"
        );
        assert_eq!(
            formatear_utc(UNIX_EPOCH + Duration::from_millis(951_782_400_123)),
            "2000-02-29T00:00:00.123Z"
        );
        assert_eq!(formatear_utc(UNIX_EPOCH), "1970-01-01T00:00:00.000Z");
    }

    #[test]
    fn abrir_ronda_escribe_conversacion_real_ronda_con_semilla_y_cargados() {
        let c = Carpeta::nueva("abrir");
        let mut p = nueva_puerta(&c.0);
        let id = p.abrir_ronda("¿Pregunta?").unwrap();
        assert_eq!(id, "00000000-0000-4000-8000-000000000003");
        let texto = String::from_utf8(lineas(&c.0, p.conversacion_actual().unwrap())).unwrap();
        let esperado = [
            r#"{"tipo":"conversacion","esquema":1,"id":"00000000-0000-4000-8000-000000000001","creadaEn":"2026-10-06T12:00:00.000Z","titulo":null,"esPrueba":false}"#,
            r#"{"tipo":"ronda","esquema":1,"id":"00000000-0000-4000-8000-000000000003","conversacionId":"00000000-0000-4000-8000-000000000001","indice":0,"prompt":"¿Pregunta?","enviadaEn":"2026-10-06T12:00:00.000Z","semilla":"00000000-0000-4000-8000-000000000002"}"#,
            r#"{"tipo":"condicion-proveedores-cargados","esquema":1,"id":"00000000-0000-4000-8000-000000000004","rondaId":"00000000-0000-4000-8000-000000000003","proveedores":["chatgpt","gemini","claude","grok","mistral","glm","kimi","qwen","deepseek","perplexity"],"integrador":"deepseek","registradoEn":"2026-10-06T12:00:00.000Z"}"#,
            "",
        ]
        .join("\n");
        assert_eq!(texto, esperado);
        let hechos = registro::leer(&texto).hechos;
        let r = Texto::from(id.as_str());
        assert_eq!(
            dominio::integrador_de_ronda(&hechos, &r).and_then(Texto::como_str),
            Some("deepseek")
        );
    }

    #[test]
    fn la_situacion_de_un_panel_dice_que_paso_y_que_hacer() {
        let c = Carpeta::nueva("situacion");
        let mut p = nueva_puerta(&c.0);
        assert_eq!(p.pregunta_de_la_ronda().unwrap(), None);
        p.abrir_ronda("¿Pregunta?").unwrap();
        assert_eq!(
            p.pregunta_de_la_ronda().unwrap(),
            Some(Texto::from("¿Pregunta?"))
        );
        p.registrar_intentos(&[
            ("chatgpt", true, None),
            ("grok", false, Some("el compositor ya tenía texto")),
        ])
        .unwrap();
        let s = |p: &mut Puerta, id: &str, etapa: &str, estado: &str| {
            p.situacion_de_panel(id, etapa, estado).unwrap()
        };
        assert_eq!(
            s(&mut p, "chatgpt", "investigacion", "por-pegar"),
            Situacion {
                accion: Some(PEGAR_AQUI),
                ..Default::default()
            }
        );
        assert_eq!(
            s(&mut p, "chatgpt", "investigacion", "pegado").accion,
            Some(CAPTURAR_ESTE)
        );
        let g = s(&mut p, "grok", "investigacion", "con-problema");
        assert_eq!(
            g.problema.as_deref(),
            Some(
                "La pregunta no se pegó: el compositor ya tenía texto. Revisa el compositor y vuelve a pegarla."
            )
        );
        assert_eq!(g.corto, Some("No se pegó: pégala otra vez desde «Más…»."));
        assert_eq!(g.accion, Some(PEGAR_AQUI));
        let fallida = Lectura {
            id: "chatgpt".into(),
            text: Texto::from("x"),
            error: Some(Texto::from("se cortó")),
            ..Default::default()
        };
        p.registrar_capturas(&[fallida], &|_| (None, None)).unwrap();
        let r = s(&mut p, "chatgpt", "investigacion", "con-problema");
        assert_eq!(
            r.problema.as_deref(),
            Some("La captura no sirvió: se cortó. Revisa la página y vuelve a capturar.")
        );
        assert_eq!(
            r.corto,
            Some("La captura no sirvió: captura otra vez desde «Más…».")
        );
        assert_eq!(r.accion, Some(CAPTURAR_ESTE));
        assert_eq!(
            s(&mut p, "chatgpt", "pregunta", "por-pegar"),
            Situacion::default()
        );
        // PART-016: la revisión de pares y los roles. Un rol fuera de su etapa, y un investigador en la de un rol, quedan sin acción.
        assert_eq!(
            s(&mut p, "chatgpt", "revision-pares", "por-pegar").accion,
            Some(PEGAR_REVISION_PARES_AQUI)
        );
        assert_eq!(
            s(&mut p, "chatgpt", "revision-pares", "pegado").accion,
            Some(CAPTURAR_ESTE)
        );
        assert_eq!(
            s(&mut p, "deepseek", "integracion", "por-pegar").accion,
            Some(PEGAR_PROMPT_AQUI)
        );
        assert_eq!(
            s(&mut p, "glm", "integracion", "por-pegar"),
            Situacion::default()
        );
        assert_eq!(
            s(&mut p, "chatgpt", "integracion", "por-pegar"),
            Situacion::default()
        );
        let v = s(&mut p, "qwen", "verificacion", "con-problema");
        assert_eq!(v.accion, Some(CAPTURAR_ESTE));
        assert_eq!(
            v.corto,
            Some("La captura no sirvió: captura otra vez desde «Más…».")
        );
    }

    #[test]
    fn los_intentos_se_registran_tambien_los_fallidos_y_sin_ronda_es_error() {
        let c = Carpeta::nueva("intentos");
        let mut p = nueva_puerta(&c.0);
        assert!(p.registrar_intentos(&[("chatgpt", true, None)]).is_err());
        assert!(
            !c.0.join("conversaciones").exists(),
            "sin ronda no se escribe nada"
        );
        p.abrir_ronda("¿Pregunta?").unwrap();
        let resultados: Vec<(&str, bool, Option<&str>)> = POOL
            .iter()
            .map(|id| match *id {
                "gemini" | "grok" => (*id, false, Some("no se pudo pegar")),
                _ => (*id, true, None),
            })
            .collect();
        p.registrar_intentos(&resultados).unwrap();
        let hechos = registro::leer_archivo(&c.0, p.conversacion_actual().unwrap())
            .unwrap()
            .hechos;
        let intentos: Vec<&Hecho> = hechos.iter().filter(|h| h.tipo() == "intento").collect();
        assert_eq!(intentos.len(), 7);
        assert_eq!(
            intentos
                .iter()
                .filter(|h| h.valor("ok") == &Valor::Bool(false))
                .count(),
            2
        );
        assert_eq!(
            String::from_utf8(intentos[1].a_linea()).unwrap(),
            r#"{"tipo":"intento","esquema":1,"id":"00000000-0000-4000-8000-000000000006","rondaId":"00000000-0000-4000-8000-000000000003","proveedorId":"gemini","ok":false,"error":"no se pudo pegar","enviadoEn":"2026-10-06T12:00:00.000Z"}"#
        );
    }

    #[test]
    fn el_registro_sin_cambios_no_se_vuelve_a_leer() {
        let c = Carpeta::nueva("cache");
        let mut p = nueva_puerta(&c.0);
        p.abrir_ronda("¿Pregunta?").unwrap();
        let primera = p.leer_registro().unwrap();
        assert!(Rc::ptr_eq(&p.leer_registro().unwrap(), &primera));
        let conversacion = p.conversacion_actual().unwrap().to_string();
        let ronda = p.ronda_actual().unwrap().to_string();
        agregar(
            &c.0,
            &conversacion,
            "pregunta-declarada",
            &[
                ("id", "otra"),
                ("rondaId", &ronda),
                ("texto", "x"),
                ("declaradaEn", "y"),
            ],
        );
        let despues = p.leer_registro().unwrap();
        assert!(!Rc::ptr_eq(&despues, &primera));
        assert_eq!(despues.hechos.len(), primera.hechos.len() + 1);
    }

    /// PART-037 (A11, D59): el registro de ahora vive en `<id>.v2.jsonl`; un `<id>.jsonl` de antes ni se lista ni se lee ni se toca.
    #[test]
    fn el_registro_de_antes_no_se_lee_ni_se_toca() {
        let c = Carpeta::nueva("registro-v2");
        fs::create_dir_all(c.0.join("conversaciones")).unwrap();
        let viejo = c.0.join("conversaciones").join("viejo.jsonl");
        let contenido = b"{\"tipo\":\"conversacion\",\"esquema\":1,\"id\":\"viejo\"}\n";
        fs::write(&viejo, contenido).unwrap();
        fs::write(c.0.join("conversaciones").join("nuevo.v2.jsonl"), b"").unwrap();
        assert_eq!(archivos_de_conversacion(&c.0), vec!["nuevo".to_string()]);
        let mut p = nueva_puerta(&c.0);
        p.restaurar_ronda_activa();
        assert_eq!(p.conversacion_actual(), None);
        assert!(p.rondas_anteriores().is_empty());
        let nueva = p.abrir_ronda("otra").unwrap();
        assert!(!nueva.is_empty());
        let archivo = registro::ruta_archivo(&c.0, p.conversacion_actual().unwrap());
        assert!(
            archivo.to_string_lossy().ends_with(".v2.jsonl"),
            "{archivo:?}"
        );
        assert_eq!(
            fs::read(&viejo).unwrap(),
            contenido,
            "el archivo de antes no cambia"
        );
    }

    #[test]
    fn la_ronda_activa_se_restaura_del_registro() {
        let c = Carpeta::nueva("restaurar");
        let conv = |id: &str, creada: &str, prueba: bool, indices: &[i64]| {
            let titulo = if prueba { "prueba" } else { "real" };
            agregar(
                &c.0,
                id,
                "conversacion",
                &[("id", id), ("creadaEn", creada), ("titulo", titulo)],
            );
            for i in indices {
                let rid = format!("{id}-r{i}");
                let idx = i.to_string();
                agregar(
                    &c.0,
                    id,
                    "ronda",
                    &[
                        ("id", &rid),
                        ("conversacionId", id),
                        ("indice", &idx),
                        ("prompt", "p"),
                        ("enviadaEn", creada),
                    ],
                );
            }
        };
        conv("vieja", "2026-10-01T10:00:00.000Z", false, &[0]);
        conv("real", "2026-10-05T10:00:00.000Z", false, &[1, 0]);
        conv("prueba", "2026-10-06T10:00:00.000Z", true, &[0]);
        conv("sin-rondas", "2026-10-06T11:00:00.000Z", false, &[]);
        fs::write(
            c.0.join("conversaciones").join("ilegible.v2.jsonl"),
            "no es json\n",
        )
        .unwrap();
        let antes = archivos_de_conversacion(&c.0)
            .iter()
            .map(|id| lineas(&c.0, id))
            .collect::<Vec<_>>();

        let mut p = nueva_puerta(&c.0);
        p.restaurar_ronda_activa();
        assert_eq!(p.conversacion_actual(), Some("real"));
        assert_eq!(p.ronda_actual(), Some("real-r1"));
        assert_eq!(
            archivos_de_conversacion(&c.0)
                .iter()
                .map(|id| lineas(&c.0, id))
                .collect::<Vec<_>>(),
            antes,
            "restaurar no escribe"
        );

        let nueva = p.abrir_ronda("otra").unwrap();
        let hechos = registro::leer_archivo(&c.0, "real").unwrap().hechos;
        let ronda = hechos
            .iter()
            .find(|h| h.texto("id").and_then(Texto::como_str) == Some(nueva.as_str()))
            .unwrap();
        assert_eq!(ronda.entero("indice"), Some(2));
    }

    // PART-037 (C5): con solo el informe final no hay lectura del integrador, ni verificaciones, ni subcarpetas.
    #[test]
    fn el_informe_con_solo_el_final_nombra_las_cuatro_partes_que_faltan() {
        let c = Carpeta::nueva("partes-ninguna");
        let mut p = con_investigacion(&c.0, "¿Pregunta de prueba?");
        let r = p.armar_informe(&HttpFalso::default(), &PdfFalso::default());
        assert!(r.ok, "{}", r.mensaje);
        let carpeta = r.ruta.unwrap();
        let md = fs::read_dir(&carpeta)
            .unwrap()
            .flatten()
            .find(|e| e.path().extension().is_some_and(|x| x == "md"))
            .unwrap();
        let t = fs::read_to_string(md.path()).unwrap();
        assert!(!t.contains("## Lectura del integrador"), "{t}");
        assert!(!t.contains("## Participación de los investigadores"));
        assert!(!t.contains("## Hallazgos referenciados"));
        assert!(t.contains("## Condiciones de la ronda"));
        assert!(t.contains("## Lo que este informe no dice"));
        assert!(t.contains("Este informe no incluye la investigación inicial, la revisión de pares, la integración y la tabla de hallazgos y las verificaciones. Están en el registro de la ronda."), "{t}");
        assert!(!carpeta.join(informe::SUBCARPETA_RESPUESTAS).exists());
        assert!(!carpeta.join(informe::SUBCARPETA_REVISIONES).exists());
    }

    // PART-037 (C5): con todo elegido, el informe sale completo, con la subcarpeta de revisiones y sin la línea.
    #[test]
    fn el_informe_con_todo_elegido_sale_completo_y_trae_las_revisiones_de_pares() {
        let c = Carpeta::nueva("partes-todas");
        let mut p = con_investigacion(&c.0, "¿Pregunta de prueba?");
        todas_las_partes(&mut p);
        let r = p.armar_informe(&HttpFalso::default(), &PdfFalso::default());
        assert!(r.ok && r.completo, "{}", r.mensaje);
        let carpeta = r.ruta.unwrap();
        let md = fs::read_dir(&carpeta)
            .unwrap()
            .flatten()
            .find(|e| e.path().extension().is_some_and(|x| x == "md"))
            .unwrap();
        let t = fs::read_to_string(md.path()).unwrap();
        assert!(t.contains("## Lectura del integrador"));
        assert!(t.contains("## Participación de los investigadores"));
        assert!(!t.contains("Este informe no incluye"), "{t}");
        assert!(carpeta.join(informe::SUBCARPETA_RESPUESTAS).is_dir());
    }

    // PART-037 (C1): vale la última elección de la ronda; la anterior sigue en el registro.
    #[test]
    fn las_partes_del_informe_valen_por_la_ultima_eleccion() {
        let c = Carpeta::nueva("partes-ultima");
        let mut p = nueva_puerta(&c.0);
        p.abrir_ronda("¿Pregunta?").unwrap();
        assert_eq!(p.partes_informe().unwrap(), None);
        p.registrar_partes_informe(&["investigacion"]).unwrap();
        p.registrar_partes_informe(&["integracion", "verificaciones"])
            .unwrap();
        assert_eq!(
            p.partes_informe().unwrap(),
            Some(vec![
                "integracion".to_string(),
                "verificaciones".to_string()
            ])
        );
        let hechos = registro::leer_archivo(&c.0, p.conversacion_actual().unwrap())
            .unwrap()
            .hechos;
        assert_eq!(
            hechos
                .iter()
                .filter(|h| h.tipo() == "partes-informe")
                .count(),
            2
        );
    }

    #[test]
    fn abandonar_la_ronda_vuelve_a_la_pregunta_sin_tocar_el_registro() {
        let c = Carpeta::nueva("abandonar");
        let mut p = nueva_puerta(&c.0);
        let abandonada = p.abrir_ronda("la primera").unwrap();
        p.registrar_intentos(&[("chatgpt", true, None)]).unwrap();
        let conversacion = p.conversacion_actual().unwrap().to_string();
        let antes = lineas(&c.0, &conversacion);

        p.abandonar_ronda();
        assert_eq!(p.ronda_actual(), None);
        assert_eq!(lineas(&c.0, &conversacion), antes);

        let mut reabierta = nueva_puerta(&c.0);
        reabierta.restaurar_ronda_activa();
        assert_eq!(reabierta.ronda_actual(), Some(abandonada.as_str()));

        let nueva = p.abrir_ronda("la segunda").unwrap();
        assert_eq!(p.conversacion_actual(), Some(conversacion.as_str()));
        let hechos = registro::leer_archivo(&c.0, &conversacion).unwrap().hechos;
        let rondas: Vec<(String, i64)> = hechos
            .iter()
            .filter(|h| h.tipo() == "ronda")
            .map(|h| {
                (
                    h.texto("id").unwrap().para_mostrar().into_owned(),
                    h.entero("indice").unwrap(),
                )
            })
            .collect();
        assert_eq!(rondas, vec![(abandonada, 0), (nueva, 1)]);
    }

    fn crear_informe(c: &Path, nombre: &str, ronda: &str) -> PathBuf {
        let dir = c.join("informes").join(nombre);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(format!("{nombre}.md")),
            format!("# Informe\n\nRonda: {ronda}\nmás texto\n"),
        )
        .unwrap();
        dir
    }

    #[test]
    fn las_rondas_anteriores_salen_del_registro_con_su_informe() {
        let c = Carpeta::nueva("anteriores");
        let mut p = nueva_puerta(&c.0);
        assert!(p.rondas_anteriores().is_empty());
        let primera = p.abrir_ronda("¿Primera pregunta?").unwrap();
        let informe = crear_informe(&c.0, "2026-10-06 0900 primera", &primera);
        p.abandonar_ronda();
        let segunda = p.abrir_ronda("¿Segunda pregunta?").unwrap();
        let conversacion = p.conversacion_actual().unwrap().to_string();
        // Un sello en la segunda la lleva a revisión de pares; la etapa sale del registro.
        agregar(
            &c.0,
            &conversacion,
            "sello",
            &[("id", "s"), ("rondaId", &segunda)],
        );
        agregar(
            &c.0,
            "prueba",
            "conversacion",
            &[
                ("id", "prueba"),
                ("creadaEn", "2026-10-06T12:00:00.000Z"),
                ("titulo", "prueba"),
            ],
        );
        agregar(
            &c.0,
            "prueba",
            "ronda",
            &[
                ("id", "r-prueba"),
                ("conversacionId", "prueba"),
                ("indice", "0"),
                ("prompt", "no va"),
            ],
        );

        let rondas = p.rondas_anteriores();
        let resumen: Vec<(String, String, &str, Option<PathBuf>)> = rondas
            .iter()
            .map(|r| {
                let s = |t: &Option<Texto>| t.as_ref().unwrap().para_mostrar().into_owned();
                (
                    s(&r.ronda_id),
                    s(&r.pregunta),
                    r.etapa,
                    r.carpeta_informe.clone(),
                )
            })
            .collect();
        assert_eq!(
            resumen,
            vec![
                (
                    segunda,
                    "¿Segunda pregunta?".to_string(),
                    "revision-pares",
                    None
                ),
                (
                    primera,
                    "¿Primera pregunta?".to_string(),
                    "investigacion",
                    Some(informe)
                ),
            ]
        );
        assert_eq!(
            rondas[1].enviada_en.as_ref().and_then(Texto::como_str),
            Some("2026-10-06T12:00:00.000Z")
        );
    }

    // Revisión cierre E6: si asentar falla, lo escrito sigue pendiente y la próxima operación lo
    // reintenta.
    #[test]
    fn registro_un_asentado_fallido_queda_pendiente() {
        let c = Carpeta::nueva("asentar-falla");
        let mut p = nueva_puerta(&c.0);
        // Un id que no vale como nombre de archivo: asentar falla.
        p.conversacion_actual = Some("a/b".into());
        p.sin_asentar.set(true);
        p.profundidad = 1;
        assert!(p.asentar(Ok(())).is_err());
        assert!(p.sin_asentar.get(), "sigue pendiente");
        assert_eq!(p.profundidad, 0);
    }

    // D21: una carpeta de informe que ya existe da el mismo error de siempre y queda como estaba.
    #[test]
    fn informe_una_carpeta_que_ya_existe_no_se_toca() {
        let c = Carpeta::nueva("carpeta-existente");
        let dir = c.0.join("informes");
        let existente = dir.join("2026-10-06 0900 informe");
        fs::create_dir_all(&existente).unwrap();
        fs::write(existente.join("anterior.md"), "anterior").unwrap();
        let pdf = PdfFalso::default();
        let e = entregar_carpeta(
            &dir,
            "2026-10-06 0900 informe",
            &Texto::from("nuevo"),
            &[],
            &[],
            &[],
            true,
            &[],
            &pdf,
        )
        .err()
        .unwrap();
        assert_eq!(
            e.to_string(),
            format!("ya existe la carpeta {}", existente.display())
        );
        assert_eq!(fs::read_dir(&existente).unwrap().count(), 1);
        assert_eq!(
            fs::read_to_string(existente.join("anterior.md")).unwrap(),
            "anterior"
        );
        assert!(pdf.pedidos.borrow().is_empty());
    }

    // D21: el historial recuerda cada informe y cada registro por largo y fecha, y solo relee lo
    // que cambió.
    #[test]
    fn historial_una_segunda_llamada_sin_cambios_no_relee() {
        let c = Carpeta::nueva("historial-recordado");
        let mut p = nueva_puerta(&c.0);
        let primera = p.abrir_ronda("¿Primera pregunta?").unwrap();
        let conversacion = p.conversacion_actual().unwrap().to_string();
        let informe = crear_informe(&c.0, "informe-primera", &primera);
        agregar(
            &c.0,
            "otra",
            "conversacion",
            &[("id", "otra"), ("creadaEn", "2026-10-07T12:00:00.000Z")],
        );
        agregar(
            &c.0,
            "otra",
            "ronda",
            &[
                ("id", "r-otra"),
                ("conversacionId", "otra"),
                ("indice", "0"),
                ("prompt", "¿Otra?"),
                ("enviadaEn", "2026-10-07T12:00:00.000Z"),
            ],
        );
        let ver = |p: &Puerta| -> Vec<(String, &str, Option<PathBuf>)> {
            p.rondas_anteriores()
                .into_iter()
                .map(|r| {
                    (
                        r.ronda_id.unwrap().para_mostrar().into_owned(),
                        r.etapa,
                        r.carpeta_informe,
                    )
                })
                .collect()
        };
        let esperado = vec![
            ("r-otra".to_string(), "investigacion", None),
            (primera.clone(), "investigacion", Some(informe.clone())),
        ];
        assert_eq!(ver(&p), esperado);
        assert_eq!(p.lecturas_historial.get(), 3, "dos registros y un informe");
        assert_eq!(ver(&p), esperado);
        assert_eq!(p.lecturas_historial.get(), 3, "sin cambios no se relee");

        // Un registro que cambió se relee, y solo ese.
        agregar(
            &c.0,
            &conversacion,
            "sello",
            &[("id", "s"), ("rondaId", &primera)],
        );
        assert_eq!(ver(&p)[1].1, "revision-pares");
        assert_eq!(p.lecturas_historial.get(), 4);

        // Un informe que cambió se relee, y solo ese.
        fs::write(informe.join("informe-primera.md"), "ya sin la marca").unwrap();
        assert_eq!(ver(&p)[1].2, None);
        assert_eq!(p.lecturas_historial.get(), 5);
        assert_eq!(ver(&p)[1].2, None);
        assert_eq!(p.lecturas_historial.get(), 5);
    }

    #[cfg(windows)]
    #[test]
    fn un_archivo_ilegible_no_rompe_el_historial() {
        use std::os::windows::fs::OpenOptionsExt;
        let bloquear = |ruta: &Path| {
            fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(ruta)
                .unwrap()
        };
        let c = Carpeta::nueva("ilegible");
        let mut p = nueva_puerta(&c.0);
        let primera = p.abrir_ronda("¿Primera pregunta?").unwrap();
        let informe = crear_informe(&c.0, "informe-primera", &primera);
        let archivo_primera = registro::ruta_archivo(&c.0, p.conversacion_actual().unwrap());
        agregar(
            &c.0,
            "otra",
            "conversacion",
            &[("id", "otra"), ("creadaEn", "2026-10-07T12:00:00.000Z")],
        );
        agregar(
            &c.0,
            "otra",
            "ronda",
            &[
                ("id", "r-otra"),
                ("conversacionId", "otra"),
                ("indice", "0"),
                ("prompt", "¿Otra?"),
                ("enviadaEn", "2026-10-07T12:00:00.000Z"),
            ],
        );
        let ids = |p: &Puerta| -> Vec<(String, Option<PathBuf>)> {
            p.rondas_anteriores()
                .into_iter()
                .map(|r| {
                    (
                        r.ronda_id.unwrap().para_mostrar().into_owned(),
                        r.carpeta_informe,
                    )
                })
                .collect()
        };

        let md = informe.join("informe-primera.md");
        {
            let _cerrado = bloquear(&md);
            assert_eq!(
                ids(&p),
                vec![("r-otra".into(), None), (primera.clone(), None)]
            );
        }
        {
            let _cerrado = bloquear(&archivo_primera);
            // Quien nunca lo leyó lo salta; quien ya lo leyó y no cambió lo recuerda (D21).
            let mut q = nueva_puerta(&c.0);
            assert_eq!(ids(&q), vec![("r-otra".into(), None)]);
            assert_eq!(
                ids(&p),
                vec![
                    ("r-otra".into(), None),
                    (primera.clone(), Some(informe.clone()))
                ]
            );
            q.restaurar_ronda_activa();
            assert_eq!(q.ronda_actual(), Some("r-otra"));
        }
        // Un editor que guarda el .md con CRLF no lo separa de su ronda.
        let texto = fs::read_to_string(&md).unwrap().replace('\n', "\r\n");
        fs::write(&md, texto).unwrap();
        assert_eq!(
            ids(&p).into_iter().find(|(r, _)| *r == primera).unwrap().1,
            Some(informe)
        );
    }

    #[test]
    fn una_escritura_fallida_no_deja_la_conversacion_a_medias() {
        // revisión PART-003: si el hecho conversacion no se escribió, la conversación no queda vigente.
        let c = Carpeta::nueva("falla");
        fs::write(c.0.join("conversaciones"), "bloquea la carpeta").unwrap();
        let mut p = nueva_puerta(&c.0);
        assert!(p.abrir_ronda("pregunta").is_err());
        fs::remove_file(c.0.join("conversaciones")).unwrap();
        let id = p.abrir_ronda("pregunta").unwrap();
        let mut q = nueva_puerta(&c.0);
        q.restaurar_ronda_activa();
        assert_eq!(q.ronda_actual(), Some(id.as_str()));
        let r = q.leer_registro().unwrap();
        let ronda = r.hechos.iter().find(|h| h.tipo() == "ronda").unwrap();
        assert_eq!(ronda.entero("indice"), Some(0));
    }

    // ------------------------------------------------------------ revisión de pares

    const CONVERSACION_CORRIDA: &str = "00000000-0000-4000-8000-000000000001";
    const RONDA_CORRIDA: &str = "00000000-0000-4000-8000-000000000003";

    fn strs_del_vector(nombre: &str) -> Vec<String> {
        use crate::registro::pruebas::{lista, str_de};
        lista(&crate::json::vector(nombre))
            .iter()
            .map(|l| str_de(l).to_string())
            .collect()
    }

    fn lineas_corrida() -> Vec<String> {
        strs_del_vector("CorridaRevisionParesLineas")
    }

    fn pool_puerta() -> Vec<String> {
        strs_del_vector("PoolPuerta")
    }

    const SEMILLA_CORRIDA: &str = "00000000-0000-4000-8000-000000000002";

    /// PART-058 (AC5): las líneas de sello de la Unity (P en el orden del pool) con el P que da la semilla de la ronda.
    fn sellos_con_la_semilla(lineas: &[String], pool: &[&str]) -> Vec<String> {
        let orden = revision_pares::orden_de_los_p(pool, &Texto::from(SEMILLA_CORRIDA));
        assert_ne!(orden, pool, "con esta semilla el orden no es el del pool");
        let codigos = revision_pares::codigos_estables(&orden);
        lineas
            .iter()
            .map(|l| {
                let h = &registro::leer(&format!("{l}\n")).hechos[0];
                let campo = |k| h.texto(k).unwrap().para_mostrar().into_owned();
                l.replace(
                    &format!("\"codigoEstable\":\"{}\"", campo("codigoEstable")),
                    &format!("\"codigoEstable\":\"{}\"", codigos[&campo("panelSourceId")]),
                )
            })
            .collect()
    }

    /// PART-058 (AC5): una ronda con sello conserva sus P (los de la Unity, en el orden del pool); la misma ronda sin
    /// sello toma los de su semilla.
    #[test]
    fn una_ronda_con_sello_conserva_sus_p_y_sin_sello_toma_los_de_su_semilla() {
        let todas = lineas_corrida();
        let pool = pool_puerta();
        let pool = strs(&pool);
        let ronda = Texto::from(RONDA_CORRIDA);
        let con_sello = registro::leer(&format!("{}\n", todas[..20].join("\n")));
        assert_eq!(orden_de_los_p(&con_sello, &ronda, &pool), pool);
        let sin_sello = registro::leer(&format!("{}\n", todas[..=12].join("\n")));
        let orden = orden_de_los_p(&sin_sello, &ronda, &pool);
        assert_eq!(
            orden,
            revision_pares::orden_de_los_p(&pool, &Texto::from(SEMILLA_CORRIDA))
        );
        assert_ne!(orden, pool);
    }

    /// El registro de la corrida hasta sus respuestas (líneas 0 a `hasta`), con la puerta en su ronda,
    /// ids desde el 15 y la hora local a −3 h, como NuevaPuerta de la Unity.
    fn puerta_en_corrida(c: &Path, lineas: &[String]) -> Puerta {
        fs::create_dir_all(c.join("conversaciones")).unwrap();
        let mut texto = lineas.join("\n");
        texto.push('\n');
        fs::write(registro::ruta_archivo(c, CONVERSACION_CORRIDA), texto).unwrap();
        let mut p = puerta_con_ids_desde(c, 15);
        p.desfase_local = |_| -3 * 3600;
        p.restaurar_ronda_activa();
        assert_eq!(p.ronda_actual(), Some(RONDA_CORRIDA));
        p
    }

    #[test]
    fn captura_una_salida_con_bucle_o_cortada_avisa_y_una_normal_no() {
        let linea = |d: &str| format!("DIVERGENCIA|HECHOS|P1,P2|{d}");
        let normal = Texto::from(
            (0..10)
                .map(|i| linea(&format!("d{i}")))
                .collect::<Vec<_>>()
                .join("\n"),
        );
        assert_eq!(aviso_de_bucle(&normal), None);
        // 3 repetidas de 10: justo el 30 %.
        let mut v: Vec<String> = (0..6).map(|i| linea(&format!("d{i}"))).collect();
        v.extend(vec![linea("x"); 4]);
        let en_el_limite = aviso_de_bucle(&Texto::from(v.join("\n"))).unwrap();
        assert!(en_el_limite.contains("(3 de 10)"), "{en_el_limite}");
        // 2 repetidas de 10 (20 %): no avisa.
        let mut v: Vec<String> = (0..7).map(|i| linea(&format!("d{i}"))).collect();
        v.extend(vec![linea("x"); 3]);
        assert_eq!(aviso_de_bucle(&Texto::from(v.join("\n"))), None);
        // Un bucle de verdad.
        let bucle = Texto::from(vec![linea("igual"); 20].join("\n"));
        assert!(aviso_de_bucle(&bucle).unwrap().contains("(19 de 20)"));
        // Pocas líneas: una repetida de 3 (33 %) y una de 2 (50 %) no avisan.
        let poco = Texto::from(format!(
            "{0}
{0}
{1}",
            linea("a"),
            linea("b")
        ));
        assert_eq!(aviso_de_bucle(&poco), None);
        // Última línea a medias.
        let cortada = Texto::from(format!("{}\nDIVERGENCIA|HECHOS|P1", linea("a")));
        assert!(aviso_de_bucle(&cortada).is_some());
    }

    /// PART-022, R27: el nombre del archivo no lleva ningún código estable, y siete paneles dan siete nombres.
    #[test]
    fn revision_pares_el_nombre_del_archivo_no_lleva_codigo_estable_y_es_distinto_por_panel() {
        let c = Carpeta::nueva("revision-pares-nombres");
        let todas = lineas_corrida();
        let pool = pool_puerta();
        let mut p = puerta_en_corrida(&c.0, &todas[..=12]);
        let nombres: Vec<String> = pool
            .iter()
            .map(|op| {
                p.armar_revision_pares(op, true)
                    .unwrap()
                    .nombre_archivo
                    .unwrap()
            })
            .collect();
        assert_eq!(nombres.len(), 7);
        assert_eq!(nombres.iter().collect::<HashSet<_>>().len(), 7);
        for n in &nombres {
            let (_, resto) = n.split_once('-').unwrap();
            assert!(n.starts_with("respuestas-") && n.ends_with(".txt"), "{n}");
            assert!(!n.contains("revision-pares"), "{n}");
            let azar = resto.rsplit_once('-').unwrap().1.trim_end_matches(".txt");
            assert!(
                azar.len() == 6 && azar.chars().all(|c| c.is_ascii_hexdigit()),
                "{n}"
            );
        }
    }

    #[test]
    fn revision_pares_la_corrida_de_la_unity_da_los_mismos_sellos_y_prompts() {
        let c = Carpeta::nueva("revision-pares-corrida");
        let todas = lineas_corrida();
        let pool = pool_puerta();
        let pool: Vec<&str> = pool.iter().map(String::as_str).collect();
        let mut p = puerta_en_corrida(&c.0, &todas[..=12]);
        let mut revisiones_pares = Vec::new();
        for op in &pool {
            revisiones_pares.push(p.armar_revision_pares(op, *op == "kimi").unwrap());
        }
        let escritas: Vec<String> = String::from_utf8(lineas(&c.0, CONVERSACION_CORRIDA))
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(
            escritas.len(),
            20,
            "solo la primera revisión de pares escribe el sello"
        );
        assert_eq!(
            escritas[13..20],
            sellos_con_la_semilla(&todas[13..20], &pool),
            "los siete sellos, byte a byte, con los P de la semilla (PART-058)"
        );
        assert!(
            revisiones_pares.iter().all(|o| o
                .marcas
                .last()
                .unwrap()
                .starts_with("[[CC-MARCA-FIN-"))
        );
    }

    /// REG-017 y OPE-016 sobre la corrida de la Unity: ronda nueva con las respuestas copiadas (líneas
    /// 60 a 70), kimi recapturada (71), la revisión de pares de chatgpt escribe el sello (72 a 78) y kimi
    /// reutiliza la suya (79 a 82); chatgpt no puede, porque lee la de kimi, que cambió.
    #[test]
    fn parseos_reuso_la_ronda_copiada_y_la_revision_pares_reutilizada_son_las_de_la_unity() {
        let c = Carpeta::nueva("revision-pares-reuso");
        let todas = lineas_corrida();
        let mut p = puerta_en_corrida(&c.0, &todas[..=59]);
        // Los cargados de la puerta de la Unity: los de la condición de la primera ronda (línea 2).
        let condicion = registro::leer(&format!(
            "{}
",
            todas[2]
        ))
        .hechos;
        p.activos = crate::registro::pruebas::lista(condicion[0].valor("proveedores"))
            .iter()
            .map(|v| crate::registro::pruebas::str_de(v).to_string())
            .collect();
        let mut n = 125u64;
        p.nuevo_id = Box::new(move || {
            n += 1;
            format!("00000000-0000-4000-8000-{n:012}")
        });
        let mensaje = p.ronda_nueva_con_respuestas_copiadas().unwrap();
        assert_eq!(
            mensaje,
            "Ronda nueva abierta (00000000) con 7 respuestas copiadas de la ronda 00000000. Recaptura con \"Capturar este panel\" lo que quieras corregir."
        );
        // La captura de kimi no es de esta parte: entra su línea tal cual y consume su id.
        let ruta = registro::ruta_archivo(&c.0, CONVERSACION_CORRIDA);
        let mut archivo = fs::read(&ruta).unwrap();
        archivo.extend_from_slice(
            format!(
                "{}
",
                todas[71]
            )
            .as_bytes(),
        );
        fs::write(&ruta, archivo).unwrap();
        (p.nuevo_id)();
        p.armar_revision_pares("chatgpt", false).unwrap();
        let kimi = p.reutilizar_revision_pares("kimi").unwrap();
        let chatgpt = p.reutilizar_revision_pares("chatgpt").unwrap();
        let escritas: Vec<String> = String::from_utf8(lineas(&c.0, CONVERSACION_CORRIDA))
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(escritas.len(), todas.len());
        for (i, (e, t)) in escritas.iter().zip(&todas).enumerate().skip(60) {
            assert_eq!(e, t, "línea {i}");
        }
        let str_de =
            |n: &str| crate::registro::pruebas::str_de(&crate::json::vector(n)).to_string();
        assert_eq!(kimi, (true, str_de("MensajeReusoKimi")));
        assert_eq!(chatgpt, (false, str_de("MensajeReusoChatgpt")));
    }

    #[test]
    fn parseos_reuso_sin_ronda_sin_sello_o_fuera_del_pool_se_niega_sin_escribir() {
        let c = Carpeta::nueva("revision-pares-reuso-negativas");
        let mut vacia = nueva_puerta(&c.0);
        assert_eq!(
            vacia.ronda_nueva_con_respuestas_copiadas().unwrap(),
            "No hay una ronda activa de la que copiar."
        );
        assert_eq!(
            vacia.reutilizar_revision_pares("kimi").unwrap(),
            (false, "no hay una ronda activa".to_string())
        );
        let mut p = puerta_en_corrida(&c.0, &lineas_corrida()[..=12]);
        let antes = lineas(&c.0, CONVERSACION_CORRIDA);
        assert_eq!(
            p.reutilizar_revision_pares("glm").unwrap(),
            (false, "\"GLM\" no es un investigador del pool.".to_string())
        );
        assert_eq!(
            p.reutilizar_revision_pares("kimi").unwrap(),
            (false, "Esta ronda todavía no tiene sello: pega primero la revisión de pares en algún panel («Pegar la revisión de pares aquí»).".to_string())
        );
        assert_eq!(lineas(&c.0, CONVERSACION_CORRIDA), antes);
    }

    #[test]
    fn parseos_la_ronda_copiada_conserva_un_surrogate_suelto_de_la_pregunta() {
        // revisión PART-005: Puerta.cs:753 pasa el string intacto a AbrirRonda.
        let c = Carpeta::nueva("revision-pares-reuso-surrogate");
        let mut corrida = lineas_corrida()[..=12].to_vec();
        corrida[1] = corrida[1].replace("\"prompt\":\"¿Qué", "\"prompt\":\"\\ud800¿Qué");
        let mut p = puerta_en_corrida(&c.0, &corrida);
        p.ronda_nueva_con_respuestas_copiadas().unwrap();
        let leido = p.leer_registro().unwrap();
        let prompts: Vec<&Texto> = leido
            .hechos
            .iter()
            .filter(|h| h.tipo() == "ronda")
            .filter_map(|h| h.texto("prompt"))
            .collect();
        assert_eq!(prompts.len(), 2);
        assert_eq!(prompts[0].a_utf16()[0], 0xD800);
        assert_eq!(prompts[1], prompts[0]);
    }

    // ------------------------------------------------------------ roles (PART-006)

    fn hecho_de_corrida(todas: &[String], i: usize) -> Hecho {
        registro::leer(&format!("{}\n", todas[i])).hechos.remove(0)
    }

    fn ids_desde(p: &mut Puerta, primero: u64) {
        let mut n = primero - 1;
        p.nuevo_id = Box::new(move || {
            n += 1;
            format!("00000000-0000-4000-8000-{n:012}")
        });
    }

    /// INT-003, VER-001 y RED-001 a RED-004 sobre la corrida de la Unity: cada prompt es el
    /// promptCompleto que la Unity registró, byte a byte. Línea 49: informe sin rescate; 50: el
    /// recapturado; 51 y 52: las verificaciones de glm y qwen; 53: la respuesta del redactor.
    #[test]
    #[ignore = "PART-022: los prompts se apartaron de la Unity a propósito (D35 a D38); el vector de la Unity ya no es el criterio, ver DESVIACIONES.md"]
    fn prompts_los_de_los_roles_en_la_corrida_son_los_de_la_unity() {
        let todas = lineas_corrida();
        let prompt_de = |i: usize| {
            hecho_de_corrida(&todas, i)
                .texto("promptCompleto")
                .cloned()
                .unwrap()
        };

        let c = Carpeta::nueva("roles-integrador");
        let mut p = puerta_en_corrida(&c.0, &todas[..49]);
        assert_eq!(p.armar_prompt_integrador().unwrap(), prompt_de(49));

        let c = Carpeta::nueva("roles-verificador");
        let mut p = puerta_en_corrida(&c.0, &todas[..=50]);
        let verificador = p.armar_prompt_verificador().unwrap();
        assert_eq!(verificador, prompt_de(51));
        assert_eq!(verificador, prompt_de(52));

        let c = Carpeta::nueva("roles-redactor");
        let mut p = puerta_en_corrida(&c.0, &todas[..=52]);
        // Los ids de la Unity: siete del armado de cuerpos (111 a 117) y el token (118).
        ids_desde(&mut p, 111);
        let antes = lineas(&c.0, CONVERSACION_CORRIDA);
        let r = p.armar_redactor().unwrap();
        let respuesta = hecho_de_corrida(&todas, 53);
        assert_eq!(r.prompt_completo, prompt_de(53));
        let texto = |k: &str| respuesta.texto(k).and_then(Texto::como_str).unwrap();
        assert_eq!(r.marca_primera, texto("marcaPrimera"));
        assert_eq!(r.marca_ultima, texto("marcaUltima"));
        let sello: Vec<(String, String)> =
            crate::registro::pruebas::lista(respuesta.valor("selloVerificaciones"))
                .iter()
                .map(|s| {
                    let campo = |k| {
                        crate::registro::pruebas::str_de(crate::registro::pruebas::campo(s, k))
                            .to_string()
                    };
                    (campo("etiqueta"), campo("verificadorId"))
                })
                .collect();
        assert_eq!(r.sello_verificaciones, sello);
        assert_eq!(
            r.nombre_archivo,
            crate::registro::pruebas::str_de(&crate::json::vector("ArchivoRedactor"))
        );
        assert_eq!(r.aviso, None);
        assert_eq!(
            lineas(&c.0, CONVERSACION_CORRIDA),
            antes,
            "armar los roles no escribe"
        );
    }

    /// INT-002: sin ronda, sin semilla o sin pregunta válida, ningún rol se arma.
    #[test]
    fn prompts_los_roles_sin_ronda_semilla_o_pregunta_se_niegan_con_el_motivo_de_la_unity() {
        let todas = lineas_corrida();
        let errores = |p: &mut Puerta| {
            [
                p.armar_prompt_integrador().unwrap_err().to_string(),
                p.armar_prompt_verificador().unwrap_err().to_string(),
                p.armar_redactor().unwrap_err().to_string(),
            ]
        };

        let c = Carpeta::nueva("roles-sin-ronda");
        assert_eq!(
            errores(&mut nueva_puerta(&c.0)),
            ["no hay una ronda activa"; 3]
        );

        let c = Carpeta::nueva("roles-sin-semilla");
        let mut sin_semilla = todas[..=52].to_vec();
        sin_semilla[1] = sin_semilla[1].replace(
            "\"semilla\":\"00000000-0000-4000-8000-000000000002\"",
            "\"semilla\":null",
        );
        assert_ne!(sin_semilla[1], todas[1]);
        assert_eq!(
            errores(&mut puerta_en_corrida(&c.0, &sin_semilla)),
            ["la ronda no tiene semilla persistida"; 3]
        );

        let c = Carpeta::nueva("roles-sin-pregunta");
        let mut sin_pregunta = todas[..=52].to_vec();
        sin_pregunta[1] = sin_pregunta[1].replace(
            "\"prompt\":\"¿Qué dice la evidencia sobre la dosis?\"",
            "\"prompt\":\"\"",
        );
        assert_ne!(sin_pregunta[1], todas[1]);
        assert_eq!(
            errores(&mut puerta_en_corrida(&c.0, &sin_pregunta)),
            ["integrador", "verificador", "redactor"].map(|rol| format!(
                "la ronda {RONDA_CORRIDA} no tiene pregunta registrada válida: declárala antes de pegar el {rol}"
            ))
        );
    }

    /// INT-006: el verificador necesita un informe con la sección de rescate; sin ella, el error
    /// muestra el comienzo de lo capturado.
    #[test]
    fn prompts_el_verificador_sin_informe_o_sin_rescate_se_niega() {
        let todas = lineas_corrida();
        let c = Carpeta::nueva("roles-sin-informe");
        let mut p = puerta_en_corrida(&c.0, &todas[..49]);
        assert_eq!(
            p.armar_prompt_verificador().unwrap_err().to_string(),
            "la ronda todavía no tiene un informe del integrador capturado"
        );
        assert_eq!(
            p.armar_redactor().unwrap_err().to_string(),
            "la ronda todavía no tiene un informe del integrador capturado"
        );
        let c = Carpeta::nueva("roles-sin-rescate");
        let mut p = puerta_en_corrida(&c.0, &todas[..=49]);
        assert_eq!(
            p.armar_prompt_verificador().unwrap_err().to_string(),
            "el informe del integrador no tiene la seccion QUE CONVIENE RESCATAR. Se capturó (primeros 100 caracteres): \"TITULO: Informe a medias Texto incompleto [H1].\""
        );
    }

    /// RED-003: sin verificación capturada el archivo se arma igual, lo dice, y se avisa.
    #[test]
    fn prompts_el_redactor_sin_verificacion_se_arma_y_avisa() {
        let todas = lineas_corrida();
        let c = Carpeta::nueva("roles-sin-verificacion");
        let mut p = puerta_en_corrida(&c.0, &todas[..=50]);
        let r = p.armar_redactor().unwrap();
        assert!(r.sello_verificaciones.is_empty());
        assert_eq!(
            r.aviso.as_deref(),
            Some(
                "No hay verificación capturada en esta ronda: el archivo lo dice y el redactor trabaja sin ella."
            )
        );
        assert!(
            r.cuerpo_archivo
                .para_mostrar()
                .contains("===== VERIFICACION =====\n\n(sin verificacion capturada en esta ronda)")
        );
        assert!(
            r.cuerpo_archivo
                .para_mostrar()
                .ends_with(&format!("\n{}\n", r.marca_ultima))
        );
    }

    #[test]
    fn revision_pares_sin_ronda_sin_pregunta_o_con_faltantes_se_niega_con_el_motivo_de_la_unity() {
        let error = |p: &mut Puerta| {
            p.armar_revision_pares("chatgpt", false)
                .unwrap_err()
                .to_string()
        };

        let c = Carpeta::nueva("revision-pares-sin-ronda");
        assert_eq!(
            error(&mut nueva_puerta(&c.0)),
            "no hay una ronda activa: captura las respuestas del pool antes de pegar la revisión de pares"
        );

        // PuertaPruebas:510: solo chatgpt capturado.
        let c = Carpeta::nueva("revision-pares-faltantes");
        let todas = lineas_corrida();
        let mut p = puerta_en_corrida(&c.0, &todas[..=5]);
        let antes = lineas(&c.0, CONVERSACION_CORRIDA);
        assert_eq!(
            error(&mut p),
            "faltan respuestas capturadas en esta ronda: gemini, claude, grok, mistral, kimi, perplexity. Usa \"Capturar\" antes de pegar la revisión de pares"
        );
        assert_eq!(
            lineas(&c.0, CONVERSACION_CORRIDA),
            antes,
            "no se escribe nada"
        );

        let c = Carpeta::nueva("revision-pares-sin-pregunta");
        let mut sin_pregunta = todas[..=12].to_vec();
        sin_pregunta[1] = sin_pregunta[1].replace(
            "\"prompt\":\"¿Qué dice la evidencia sobre la dosis?\"",
            "\"prompt\":\"\"",
        );
        assert_ne!(sin_pregunta[1], todas[1]);
        let mut p = puerta_en_corrida(&c.0, &sin_pregunta);
        assert_eq!(
            error(&mut p),
            format!(
                "la ronda {RONDA_CORRIDA} no tiene pregunta registrada: declárala antes de pegar la revisión de pares"
            )
        );
    }

    #[test]
    fn revision_pares_una_ronda_sin_semilla_se_niega_y_no_escribe_sello() {
        // INV-OPE-004
        let c = Carpeta::nueva("revision-pares-sin-semilla");
        let todas = lineas_corrida();
        let mut lineas_sin = todas[..=12].to_vec();
        lineas_sin[1] = lineas_sin[1].replace(
            "\"semilla\":\"00000000-0000-4000-8000-000000000002\"",
            "\"semilla\":null",
        );
        assert_ne!(lineas_sin[1], todas[1]);
        let mut p = puerta_en_corrida(&c.0, &lineas_sin);
        let antes = lineas(&c.0, CONVERSACION_CORRIDA);
        assert_eq!(
            p.armar_revision_pares("chatgpt", false)
                .unwrap_err()
                .to_string(),
            format!(
                "ronda {RONDA_CORRIDA} no tiene semilla persistida: no se puede armar un cuerpo anonimizado reproducible sobre una ronda sin semilla."
            )
        );
        assert_eq!(lineas(&c.0, CONVERSACION_CORRIDA), antes, "sin sello");
    }

    #[test]
    fn revision_pares_con_el_sello_ya_escrito_una_respuesta_cambiada_se_niega_sin_escribir() {
        // PuertaPruebas:248: después del sello, kimi se recaptura con otra respuesta.
        let c = Carpeta::nueva("revision-pares-sello");
        let todas = lineas_corrida();
        let mut p = puerta_en_corrida(&c.0, &todas[..=12]);
        p.armar_revision_pares("chatgpt", false).unwrap();
        let mismo = p.armar_revision_pares("gemini", false);
        assert!(mismo.is_ok(), "el mismo sello recalculado coincide");
        let corregida = todas[10].replace("00000000-0000-4000-8000-000000000012", "corregida");
        assert_ne!(corregida, todas[10]);
        let hecho = registro::leer(&format!("{corregida}\n")).hechos.remove(0);
        registro::agregar(&c.0, CONVERSACION_CORRIDA, &hecho).unwrap();
        let antes = lineas(&c.0, CONVERSACION_CORRIDA);
        let e = p
            .armar_revision_pares("claude", false)
            .unwrap_err()
            .to_string();
        println!("{e}");
        let pool = pool_puerta();
        let orden = revision_pares::orden_de_los_p(&strs(&pool), &Texto::from(SEMILLA_CORRIDA));
        let kimi = &revision_pares::codigos_estables(&orden)["kimi"];
        assert!(e.starts_with(&format!(
            "el sello ya persistido para la ronda {RONDA_CORRIDA} no coincide con el que se acaba de calcular (la etiqueta \"Modelo G\" no coincide: persistido {{codigoEstable:{kimi}, panelSourceId:kimi, replyId:00000000-0000-4000-8000-000000000012"
        )), "{e}");
        assert!(e.ends_with("No se escribió nada."), "{e}");
        assert_eq!(
            lineas(&c.0, CONVERSACION_CORRIDA),
            antes,
            "no se escribió nada"
        );
    }

    #[test]
    fn revision_pares_un_investigador_fuera_del_pool_no_tiene_cuerpo() {
        let c = Carpeta::nueva("revision-pares-fuera");
        let mut p = puerta_en_corrida(&c.0, &lineas_corrida()[..=12]);
        let antes = lineas(&c.0, CONVERSACION_CORRIDA);
        assert_eq!(
            p.armar_revision_pares("deepseek", false)
                .unwrap_err()
                .to_string(),
            "\"DeepSeek\" no es un investigador del pool: no tiene cuerpo que operar"
        );
        assert_eq!(
            p.armar_revision_pares("nuevo", false)
                .unwrap_err()
                .to_string(),
            "\"Nuevo\" no es un investigador del pool: no tiene cuerpo que operar"
        );
        assert_eq!(lineas(&c.0, CONVERSACION_CORRIDA), antes);
    }

    /// Ciclos de CPU del hilo actual (D15, enmienda a ADR-0007) y tiempos de la máquina
    /// (inactivo, total) en intervalos de 100 ns, para la CPU de la máquina durante la medición.
    #[cfg(windows)]
    fn ciclos_del_hilo() -> Option<u64> {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentThread() -> *mut std::ffi::c_void;
            fn QueryThreadCycleTime(hilo: *mut std::ffi::c_void, ciclos: *mut u64) -> i32;
        }
        let mut ciclos = 0u64;
        // SAFETY: el seudo-handle del hilo actual siempre es válido; el puntero apunta a un u64 vivo.
        (unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut ciclos) } != 0).then_some(ciclos)
    }

    #[cfg(windows)]
    fn tiempos_de_la_maquina() -> Option<(u64, u64)> {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetSystemTimes(inactivo: *mut u64, kernel: *mut u64, usuario: *mut u64) -> i32;
        }
        let (mut inactivo, mut kernel, mut usuario) = (0u64, 0u64, 0u64);
        // SAFETY: FILETIME es un u64 alineado; los tres punteros viven durante la llamada.
        let ok = unsafe { GetSystemTimes(&mut inactivo, &mut kernel, &mut usuario) } != 0;
        // El tiempo de kernel ya incluye el inactivo.
        ok.then_some((inactivo, kernel + usuario))
    }

    // Fuera de Windows la medición queda como no medida: falta el equivalente por plataforma
    // (docs/SEGUNDA-PASADA.md).
    #[cfg(not(windows))]
    fn ciclos_del_hilo() -> Option<u64> {
        None
    }

    #[cfg(not(windows))]
    fn tiempos_de_la_maquina() -> Option<(u64, u64)> {
        None
    }

    /// PART-004 T3: armar la revisión de pares de los siete del pool con los textos reales de la ronda del
    /// 2026-11-10 (docs/investigacion), medida con D15 (ciclos del hilo, mediana de 3, dispersión
    /// ≤ 10 %). Se corre a mano, en release:
    /// cargo test --release -p nucleo medicion -- --ignored --nocapture --test-threads=1
    #[test]
    #[ignore]
    fn revision_pares_medicion_con_las_respuestas_de_la_ronda_2026_11_10() {
        let carpeta = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../../docs/investigacion/2026-11-10-alternativas-ui/Respuestas de los investigadores",
        );
        let archivos = [
            ("chatgpt", "1 - ChatGPT.md"),
            ("gemini", "2 - Gemini.md"),
            ("claude", "3 - Claude.md"),
            ("grok", "4 - Grok.md"),
            ("mistral", "5 - Mistral.md"),
            ("kimi", "6 - Kimi.md"),
            ("perplexity", "7 - Perplexity.md"),
        ];
        let mut todas = lineas_corrida()[..=12].to_vec();
        let mut unidades = 0;
        for linea in todas.iter_mut() {
            let h = registro::leer(&format!("{linea}\n")).hechos.remove(0);
            if h.tipo() != "respuesta" {
                continue;
            }
            let Some((_, nombre)) = archivos
                .iter()
                .find(|(id, _)| h.texto("proveedorId").and_then(Texto::como_str) == Some(*id))
            else {
                continue;
            };
            let nuevo: Texto = fs::read_to_string(carpeta.join(nombre))
                .unwrap()
                .as_str()
                .into();
            unidades += nuevo.a_utf16().len();
            let (mut viejo_json, mut nuevo_json) = (Vec::new(), Vec::new());
            crate::json::escapar(h.texto("textoOriginal").unwrap(), &mut viejo_json);
            crate::json::escapar(&nuevo, &mut nuevo_json);
            let (viejo_json, nuevo_json) = (
                String::from_utf8(viejo_json).unwrap(),
                String::from_utf8(nuevo_json).unwrap(),
            );
            assert_eq!(linea.matches(&viejo_json).count(), 1);
            *linea = linea.replace(&viejo_json, &nuevo_json);
        }
        println!("respuestas: 7, unidades UTF-16: {unidades}");
        let pool = pool_puerta();
        let pool: Vec<&str> = pool.iter().map(String::as_str).collect();
        let Some(_) = ciclos_del_hilo() else {
            println!("no medido: sin ciclos del hilo en esta plataforma (D15)");
            return;
        };
        let mut totales = Vec::new();
        for corrida in 1..=3 {
            let c = Carpeta::nueva(&format!("revision-pares-medicion-{corrida}"));
            let mut p = puerta_en_corrida(&c.0, &todas);
            let maquina_antes = tiempos_de_la_maquina().unwrap();
            let reloj = std::time::Instant::now();
            let ciclos_antes = ciclos_del_hilo().unwrap();
            let mut detalle = Vec::new();
            for op in &pool {
                let (t, k) = (std::time::Instant::now(), ciclos_del_hilo().unwrap());
                let o = p.armar_revision_pares(op, *op == "kimi").unwrap();
                let ciclos = ciclos_del_hilo().unwrap() - k;
                detalle.push(format!(
                    "{op} {:.1} Mciclos {:.2} ms",
                    ciclos as f64 / 1e6,
                    t.elapsed().as_secs_f64() * 1000.0
                ));
                assert!(o.prompt_completo.a_utf16().len() > unidades / 2);
            }
            let ciclos = ciclos_del_hilo().unwrap() - ciclos_antes;
            let ms = reloj.elapsed().as_secs_f64() * 1000.0;
            let maquina_despues = tiempos_de_la_maquina().unwrap();
            let total = maquina_despues.1 - maquina_antes.1;
            let ocupado = total - (maquina_despues.0 - maquina_antes.0);
            println!(
                "corrida {corrida}: siete revisiones de pares {:.1} Mciclos, reloj {ms:.2} ms, CPU de la máquina {:.1} % ({})",
                ciclos as f64 / 1e6,
                100.0 * ocupado as f64 / total.max(1) as f64,
                detalle.join(", ")
            );
            totales.push(ciclos);
        }
        totales.sort_unstable();
        let mediana = totales[1];
        let dispersion = 100.0 * (totales[2] - totales[0]) as f64 / mediana as f64;
        println!(
            "D15: mediana {:.1} Mciclos, dispersión {dispersion:.1} % ({})",
            mediana as f64 / 1e6,
            if dispersion <= 10.0 {
                "vale"
            } else {
                "no vale, repetir"
            }
        );
    }

    #[test]
    fn concatenar_une_los_surrogates_sueltos_de_la_frontera_como_la_unity() {
        let t = |u: &[u16]| Texto::desde_utf16(u);
        // alto suelto al final + bajo suelto al principio = un solo carácter (😀)
        let unido = concatenar(&[&t(&[0x61, 0xD83D]), &t(&[0xDE00, 0x62])]);
        assert_eq!(unido, Texto::from("a😀b"));
        assert_eq!(unido.a_utf16(), [0x61, 0xD83D, 0xDE00, 0x62]);
        // sin par en la frontera, cada suelto queda suelto; U+D7FF (ED 9F BF) no es un surrogate
        let sueltos = concatenar(&[&t(&[0xDC00]), &t(&[0xD800]), &t(&[0xD7FF, 0xD801])]);
        assert_eq!(sueltos.a_utf16(), [0xDC00, 0xD800, 0xD7FF, 0xD801]);
        assert_eq!(
            concatenar(&[&Texto::from("ñ"), &Texto::default(), &Texto::from("ú")]),
            Texto::from("ñú")
        );
    }

    #[test]
    fn la_hora_antes_de_1970_no_se_vuelve_1970() {
        // revisión PART-003
        assert_eq!(
            formatear_utc(UNIX_EPOCH - Duration::from_millis(1)),
            "1969-12-31T23:59:59.999Z"
        );
        assert_eq!(
            formatear_utc(UNIX_EPOCH - Duration::from_micros(1500)),
            "1969-12-31T23:59:59.998Z"
        );
    }

    // ------------------------------------------------------------ captura (PART-007)

    fn confirmada(_: &str) -> (Option<String>, Option<String>) {
        (Some("confirmada".into()), None)
    }

    fn indeterminada(_: &str) -> (Option<String>, Option<String>) {
        (Some("indeterminada".into()), None)
    }

    /// Algunos vectores son un JSON dentro de un string (JsonEstricto.Leer de la Unity).
    fn json_de(nombre: &str) -> Valor {
        match crate::json::vector(nombre) {
            Valor::Texto(t) => crate::json::leer(t.como_str().unwrap()).unwrap(),
            v => v,
        }
    }

    fn opt<'a>(v: &'a Valor, k: &str) -> Option<&'a Valor> {
        match v {
            Valor::Objeto(o) => o
                .iter()
                .find(|(n, _)| n.como_str() == Some(k))
                .map(|(_, x)| x)
                .filter(|x| **x != Valor::Nulo),
            _ => None,
        }
    }

    fn lectura(v: &Valor) -> Lectura {
        let texto = |k| opt(v, k).map(|x| registro::pruebas::texto_de(x).clone());
        let cadena = |k| opt(v, k).map(|x| registro::pruebas::str_de(x).to_string());
        let entero = |k| match opt(v, k) {
            Some(Valor::Entero(n)) => Some(*n),
            _ => None,
        };
        Lectura {
            id: cadena("id").unwrap(),
            text: texto("text").unwrap_or_default(),
            generating: match opt(v, "generating") {
                Some(Valor::Bool(b)) => Some(*b),
                _ => None,
            },
            completion_kind: cadena("completionKind"),
            quiescence_ms: entero("quiescenceMs"),
            model_label: texto("modelLabel"),
            user_text: texto("userText"),
            fuentes_href: entero("fuentesHref"),
            html: texto("html"),
            error: texto("error"),
        }
    }

    fn lote(lotes: &Valor, nombre: &str) -> Vec<Lectura> {
        registro::pruebas::lista(registro::pruebas::campo(lotes, nombre))
            .iter()
            .map(lectura)
            .collect()
    }

    fn pregunta_revision_pares() -> String {
        registro::pruebas::str_de(&crate::json::vector("PreguntaRevisionPares")).to_string()
    }

    fn lineas_de(c: &Path, p: &Puerta) -> Vec<String> {
        String::from_utf8(lineas(c, p.conversacion_actual().unwrap()))
            .unwrap()
            .lines()
            .map(String::from)
            .collect()
    }

    fn hechos_de(c: &Path, p: &Puerta) -> Vec<Hecho> {
        registro::leer_archivo(c, p.conversacion_actual().unwrap())
            .unwrap()
            .hechos
    }

    fn de_tipo<'a>(hechos: &'a [Hecho], tipo: &'a str) -> impl Iterator<Item = &'a Hecho> {
        hechos.iter().filter(move |h| h.tipo() == tipo)
    }

    fn s<'a>(h: &'a Hecho, k: &str) -> Option<&'a str> {
        h.texto(k).and_then(Texto::como_str)
    }

    /// La ronda hasta la integración: investigación, revisión de pares pegada y capturada en dos lotes.
    fn ronda_hasta_la_integracion(c: &Path) -> (Puerta, Valor) {
        let mut p = nueva_puerta(c);
        let lotes = json_de("LotesRevisionPares");
        p.abrir_ronda(pregunta_revision_pares()).unwrap();
        p.registrar_capturas(&lote(&lotes, "investigacion"), &confirmada)
            .unwrap();
        for op in pool_puerta() {
            let o = p.armar_revision_pares(&op, false).unwrap();
            p.revision_pares_pegada(&o);
        }
        p.registrar_capturas(&lote(&lotes, "investigadores1"), &confirmada)
            .unwrap();
        p.registrar_capturas(&lote(&lotes, "investigadores2"), &confirmada)
            .unwrap();
        (p, lotes)
    }

    // PART-027 (D2, D3, D5): la cabecera del panel avisa si el investigador no confirmó que leyó el archivo entero.
    #[test]
    fn la_cabecera_del_investigador_avisa_si_no_confirmo_la_lectura() {
        let c = Carpeta::nueva("lectura-investigador");
        let mut p = nueva_puerta(&c.0);
        let lotes = json_de("LotesRevisionPares");
        p.abrir_ronda(pregunta_revision_pares()).unwrap();
        p.registrar_capturas(&lote(&lotes, "investigacion"), &confirmada)
            .unwrap();
        let o = p.armar_revision_pares("chatgpt", true).unwrap();
        p.revision_pares_pegada(&o);
        let mut l = lote(&lotes, "investigadores1")
            .into_iter()
            .find(|l| l.id == "chatgpt")
            .unwrap();
        let cuerpo = l.text.para_mostrar().into_owned();
        let aviso = |p: &mut Puerta| {
            p.situacion_de_panel("chatgpt", "revision-pares", "capturado")
                .unwrap()
                .problema
        };
        p.registrar_capturas(std::slice::from_ref(&l), &confirmada)
            .unwrap();
        // D5: sin .marcas (pegada antes de 0.2.16) no hay aviso nuevo.
        assert_eq!(aviso(&mut p), None);
        let dir = c.0.join("revisiones-pares");
        fs::create_dir_all(&dir).unwrap();
        revision_pares::guardar_marcas(&dir.join(o.nombre_archivo.as_ref().unwrap()), &o.marcas)
            .unwrap();
        // Sin línea ARCHIVO.
        assert!(aviso(&mut p).unwrap().starts_with(
            "el investigador no confirmó que leyó el archivo entero: se saltó la primera línea ARCHIVO"
        ));
        // Marcas distintas.
        l.text = Texto::from(format!(
            "ARCHIVO: [[CC-MARCA-0000-X]] y [[CC-MARCA-FIN-X]]\n{cuerpo}"
        ));
        p.registrar_capturas(std::slice::from_ref(&l), &confirmada)
            .unwrap();
        assert_eq!(
            aviso(&mut p).as_deref(),
            Some(
                "el investigador no confirmó que leyó el archivo entero: las marcas de la primera línea no son las del archivo: leyó parcial o resumió. Revisa el panel o repite la revisión de pares en él."
            )
        );
        // Marcas correctas: sin aviso.
        l.text = Texto::from(format!(
            "ARCHIVO: {} y {}\n{cuerpo}",
            o.marcas.first().unwrap(),
            o.marcas.last().unwrap()
        ));
        p.registrar_capturas(std::slice::from_ref(&l), &confirmada)
            .unwrap();
        assert_eq!(aviso(&mut p), None);
    }

    // PART-026 (4.2): el archivo del integrador no repite nombre en el mismo minuto (R27: ningún código estable).
    #[test]
    fn integrador_dos_pegados_en_el_mismo_minuto_dan_nombres_distintos() {
        let c = Carpeta::nueva("integrador-nombres");
        let (mut p, _) = ronda_hasta_la_integracion(&c.0);
        let a = p.armar_integrador().unwrap().nombre_archivo;
        let b = p.armar_integrador().unwrap().nombre_archivo;
        assert_ne!(a, b, "dos pegados en el mismo minuto");
        for n in [&a, &b] {
            // La hora del sello es la local: la prueba no depende de la zona horaria de quien la corre.
            let resto = n
                .strip_prefix("integrador-2026-10-06-")
                .and_then(|r| r.strip_suffix(".txt"))
                .and_then(|r| r.get(4..))
                .and_then(|r| r.strip_prefix('-'))
                .unwrap_or_else(|| panic!("nombre inesperado: {n}"));
            assert_eq!(resto.len(), 6, "{n}");
            assert!(resto.chars().all(|c| c.is_ascii_hexdigit()), "{n}");
        }
    }

    // Medido en la ronda real (2026-10-22): seis capturas de chatgpt en 0 caracteres cerraron la investigación con 6 de 7.
    #[test]
    fn ronda_una_captura_con_error_no_cierra_la_investigacion() {
        let c = Carpeta::nueva("captura-error");
        let mut p = nueva_puerta(&c.0);
        let mut lecturas = lote(&json_de("LotesRevisionPares"), "investigacion");
        let i = lecturas.iter().position(|l| l.id == "chatgpt").unwrap();
        let original = std::mem::take(&mut lecturas[i].text);
        p.abrir_ronda(pregunta_revision_pares()).unwrap();
        p.registrar_capturas(&lecturas, &confirmada).unwrap();
        let paso = p.paso_siguiente().unwrap();
        assert_eq!((paso.etapa, paso.accion), ("investigacion", "capturar"));
        assert_eq!(p.estado_de_panel("chatgpt").unwrap(), "con-problema");

        lecturas[i].text = original;
        p.registrar_capturas(&lecturas[i..=i], &confirmada).unwrap();
        assert_eq!(
            p.paso_siguiente().unwrap().etapa,
            "revision-pares",
            "con la recaptura válida, la investigación sí se cierra"
        );
    }

    // Ronda 417be423: Qwen en investigación profunda devolvió un ensayo sin una sola línea de verificación.
    #[test]
    fn ronda_una_verificacion_sin_lineas_no_se_guarda_como_valida() {
        let c = Carpeta::nueva("verificacion-sin-lineas");
        let (mut p, lotes) = ronda_hasta_la_integracion(&c.0);
        let prompt = p.armar_prompt_integrador().unwrap();
        p.integrador_pegado(prompt);
        p.registrar_capturas(&lote(&lotes, "integradorCorto"), &confirmada)
            .unwrap();
        p.recapturar(
            "integrador",
            &lectura(registro::pruebas::campo(&lotes, "integradorCompleto")),
        )
        .unwrap();
        let prompt = p.armar_prompt_verificador().unwrap();
        p.verificador_pegado(prompt);
        let mut verificadores = lote(&lotes, "verificador");
        let ensayo = verificadores.last_mut().unwrap();
        ensayo.text = "Deep Research Completed\nResumen\nUn ensayo largo sobre las fuentes, sin ninguna línea en el formato pedido.".into();
        ensayo.html = None;
        let ensayo = ensayo.clone();
        p.registrar_capturas(&verificadores, &confirmada).unwrap();
        let hechos = hechos_de(&c.0, &p);
        assert!(
            !de_tipo(&hechos, "salida-verificador")
                .any(|h| s(h, "verificadorId") == Some(&ensayo.id))
        );
        assert!(
            de_tipo(&hechos, "error-captura").any(|h| s(h, "proveedorId") == Some(&ensayo.id)
                && s(h, "detalle").unwrap().contains("formato pedido"))
        );
        assert!(
            !p.recapturar("verificador", &ensayo).unwrap().0,
            "recapturarlo tampoco lo guarda"
        );
    }

    // Ronda 417be423: la investigación profunda de Claude se capturó a medias y la ronda ya estaba en la revisión de pares.
    #[test]
    fn ronda_antes_de_armar_la_revision_pares_capturar_recaptura_la_investigacion() {
        let c = Carpeta::nueva("recaptura-investigacion");
        let mut p = nueva_puerta(&c.0);
        p.abrir_ronda(pregunta_revision_pares()).unwrap();
        let investigacion = lote(&json_de("LotesRevisionPares"), "investigacion");
        p.registrar_capturas(&investigacion, &confirmada).unwrap();
        let mut nueva = investigacion[0].clone();
        nueva
            .text
            .empujar_str("\n\nEl informe completo, que faltaba en la primera captura.");
        p.registrar_capturas(std::slice::from_ref(&nueva), &confirmada)
            .unwrap();
        let hechos = hechos_de(&c.0, &p);
        let suyas: Vec<&Hecho> = de_tipo(&hechos, "respuesta")
            .filter(|h| s(h, "proveedorId") == Some(&nueva.id))
            .collect();
        assert_eq!(suyas.len(), 2);
        assert!(
            s(suyas[1], "textoOriginal")
                .unwrap()
                .ends_with("faltaba en la primera captura.")
        );
        assert_eq!(de_tipo(&hechos, "salida-investigador").count(), 0);
        assert!(!p.revision_pares_armada().unwrap());
        p.armar_revision_pares(&pool_puerta()[0], false).unwrap();
        assert!(
            p.revision_pares_armada().unwrap(),
            "con el sello, capturar vuelve a ser la revisión de pares"
        );
    }

    /// Una ronda entera con las corridas de la Unity. Las líneas de url-comprobada (y sus 6 ids) son de
    /// PART-009 y el informe de PART-008: aquí se saltan y el resto se compara byte a byte.
    /// Una puerta con la ronda abierta y las siete respuestas de la investigación.
    fn con_investigacion(c: &Path, pregunta: &str) -> Puerta {
        let mut p = nueva_puerta(c);
        // Sin esto el sello del nombre depende de la zona horaria de la máquina (0900 aquí, 1200 en el CI).
        p.desfase_local = |_| -3 * 3600;
        p.abrir_ronda(pregunta).unwrap();
        p.registrar_capturas(
            &lote(&json_de("LotesRevisionPares"), "investigacion"),
            &confirmada,
        )
        .unwrap();
        p
    }

    // PART-051 (CAP-017): los temporales que dejaría la captura de un panel, en la carpeta .parcial de la ronda.
    fn temporales(p: &Puerta, archivos: &[(&str, Vec<u8>)]) -> Vec<PathBuf> {
        let parcial = p.carpeta_parcial().unwrap();
        fs::create_dir_all(&parcial).unwrap();
        archivos
            .iter()
            .map(|(n, b)| {
                let r = parcial.join(n);
                fs::write(&r, b).unwrap();
                r
            })
            .collect()
    }

    fn png_de(largo: usize, semilla: u8) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
        b.resize(largo, semilla);
        b
    }

    fn pdf_de(largo: usize) -> Vec<u8> {
        let mut b = b"%PDF-1.4\n".to_vec();
        b.resize(largo, b' ');
        b
    }

    fn entrega(
        origen: &'static str,
        nombre: &str,
        archivo: Result<PathBuf, &'static str>,
    ) -> archivos::Entrega {
        archivos::Entrega {
            origen,
            nombre: nombre.into(),
            archivo,
        }
    }

    /// Grok entrega una imagen, un PDF y la misma imagen otra vez (por su botón de descarga).
    fn con_archivos_de_grok(c: &Path) -> (Puerta, Option<String>) {
        let mut p = con_investigacion(c, "¿Pregunta de prueba?");
        let t = temporales(
            &p,
            &[
                ("grok-1.parcial", png_de(2048, 7)),
                ("grok-2.parcial", pdf_de(1536)),
                ("grok-3.parcial", png_de(2048, 7)),
            ],
        );
        let aviso = p
            .registrar_archivos(
                "grok",
                &[
                    entrega("imagen", "", Ok(t[0].clone())),
                    entrega("descarga", "informe.pdf", Ok(t[1].clone())),
                    entrega("descarga", "grafico.png", Ok(t[2].clone())),
                ],
            )
            .unwrap();
        (p, aviso)
    }

    // PART-053 (AC3): los archivos de las respuestas pasan anónimos a una etapa; k cuenta todos, pasen o no.
    #[test]
    fn un_proveedor_sin_respuesta_no_frena_los_archivos_de_la_integracion() {
        let c = Carpeta::nueva("sin-respuesta");
        let mut p = con_investigacion(&c.0, "¿Pregunta de prueba?");
        let t = temporales(&p, &[("g1.parcial", pdf_de(1536))]);
        p.registrar_archivos("grok", &[entrega("descarga", "a.pdf", Ok(t[0].clone()))])
            .unwrap();
        p.pool.push("sin-respuesta".into());
        let pool = p.pool.clone();
        let pool = strs(&pool);
        let a = p
            .archivos_para_etapa("integracion", "deepseek", &pool)
            .unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].proveedor_id, "grok");
        assert!(a[0].copia.is_ok());
    }

    /// PART-062 (AC4): en la revisión de pares ningún archivo de un investigador va a su propio destino y los de los
    /// demás sí.
    #[test]
    fn la_revision_de_pares_no_manda_a_nadie_sus_propios_archivos() {
        let c = Carpeta::nueva("archivos-propios");
        let mut p = con_investigacion(&c.0, "¿Pregunta de prueba?");
        let t = temporales(&p, &[("g1.parcial", pdf_de(1536))]);
        p.registrar_archivos("grok", &[entrega("descarga", "a.pdf", Ok(t[0].clone()))])
            .unwrap();
        let pool = p.pool.clone();
        let otro = pool.iter().find(|x| *x != "grok").unwrap().clone();
        let de = |a: &Adjuntos| a.archivos.iter().map(|x| x.1.clone()).collect::<Vec<_>>();
        assert!(de(&p.adjuntos_para("revision-pares", "grok", false).unwrap()).is_empty());
        assert_eq!(
            de(&p.adjuntos_para("revision-pares", &otro, false).unwrap()),
            ["grok"]
        );
    }

    #[test]
    fn un_archivo_que_no_se_lee_no_frena_a_los_demas() {
        let c = Carpeta::nueva("archivo-falta");
        let mut p = con_investigacion(&c.0, "¿Pregunta de prueba?");
        let t = temporales(
            &p,
            &[("g1.parcial", pdf_de(1536)), ("g2.parcial", pdf_de(2048))],
        );
        p.registrar_archivos(
            "grok",
            &[
                entrega("descarga", "a.pdf", Ok(t[0].clone())),
                entrega("descarga", "b.pdf", Ok(t[1].clone())),
            ],
        )
        .unwrap();
        let ruta = p
            .leer_registro()
            .unwrap()
            .hechos
            .iter()
            .find(|h| h.tipo() == "archivo")
            .and_then(|h| h.texto("ruta"))
            .and_then(Texto::como_str)
            .unwrap()
            .to_string();
        fs::remove_file(c.0.join(&ruta)).unwrap();
        let pool = p.pool.clone();
        let pool = strs(&pool);
        let destino = *pool.iter().find(|x| **x != "grok").unwrap();
        let a = p
            .archivos_para_etapa("revision-pares", destino, &pool)
            .unwrap();
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].copia, Err(archivos::MOTIVO_NO_SE_LEYO));
        assert!(a[1].copia.is_ok());
    }

    #[test]
    fn los_archivos_pasan_anonimos_a_la_etapa_con_su_nombre_p_k() {
        let c = Carpeta::nueva("archivos-etapa");
        let mut p = con_investigacion(&c.0, "¿Pregunta de prueba?");
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        for (t, d) in [
            (&b"IHDR"[..], &b"cabecera"[..]),
            (b"tEXt", b"Software\0ChatGPT"),
            (b"IEND", b""),
        ] {
            png.extend_from_slice(&(d.len() as u32).to_be_bytes());
            png.extend_from_slice(t);
            png.extend_from_slice(d);
            png.extend_from_slice(&[0; 4]);
        }
        let t = temporales(
            &p,
            &[
                ("g1.parcial", png.clone()),
                ("g2.parcial", b"PK\x03\x04 zip".to_vec()),
                ("g3.parcial", pdf_de(1536)),
                ("g4.parcial", b"<svg><script>x()</script></svg>".to_vec()),
                ("g5.parcial", "<p>Según ChatGPT</p>".as_bytes().to_vec()),
                ("g6.parcial", b"\0\x01\xFE datos".to_vec()),
                ("g7.parcial", b"\0\x01\xFE sin nombre".to_vec()),
            ],
        );
        p.registrar_archivos(
            "grok",
            &[
                entrega("imagen", "", Ok(t[0].clone())),
                entrega("descarga", "datos.zip", Ok(t[1].clone())),
                entrega("descarga", "informe.pdf", Ok(t[2].clone())),
                entrega("descarga", "dibujo.svg", Ok(t[3].clone())),
                entrega("descarga", "nota.HTML", Ok(t[4].clone())),
                entrega("descarga", "tabla.dat", Ok(t[5].clone())),
                entrega("descarga", "sin extension", Ok(t[6].clone())),
            ],
        )
        .unwrap();
        let pool = p.pool.clone();
        let pool = strs(&pool);
        let ronda = Texto::from(p.ronda_actual().unwrap());
        let orden = orden_de_los_p(&p.leer_registro().unwrap(), &ronda, &pool);
        let n = revision_pares::codigos_estables(&orden)["grok"].clone();
        let destino = *pool.iter().find(|x| **x != "grok").unwrap();
        let a = p
            .archivos_para_etapa("revision-pares", destino, &pool)
            .unwrap();
        let nombres: Vec<&str> = a.iter().map(|x| x.nombre.as_str()).collect();
        let svg = archivos::extension("svg-codigo");
        assert_eq!(
            nombres,
            [
                format!("{n}-1.png"),
                format!("{n}-2.zip"),
                format!("{n}-3.pdf"),
                format!("{n}-4.{svg}"),
                format!("{n}-5.html.txt"),
                format!("{n}-6.dat"),
                format!("{n}-7.bin"),
            ]
        );
        assert!(a.iter().all(|x| x.proveedor_id == "grok"));
        assert_eq!(a[1].copia, Err(archivos::MOTIVO_ES_ZIP));
        // PART-054 (AC7): antes un SVG con código no pasaba; ahora pasa como texto, tapado.
        assert!(a[3].copia.is_ok() && !a[3].aparte);
        let html = fs::read(&a[4].copia.clone().unwrap().0).unwrap();
        assert_eq!(html, "<p>Según ▮▮▮</p>".as_bytes());
        assert!(!a[4].aparte, "el texto va con los demás");
        assert!(
            a[5].copia.is_ok() && a[5].aparte && a[6].aparte,
            "los binarios, en un arrastre aparte"
        );
        let (ruta, sha) = a[0].copia.clone().unwrap();
        let ronda = p.ronda_actual.clone().unwrap();
        // PART-057 (AC3): una copia por archivo y etapa, la misma para cada destino.
        assert_eq!(
            ruta,
            c.0.join("archivos")
                .join(&ronda)
                .join("etapas")
                .join("revision-pares")
                .join(format!("{n}-1.png"))
        );
        let otro_destino = *pool
            .iter()
            .find(|x| **x != "grok" && **x != destino)
            .unwrap();
        let b = p
            .archivos_para_etapa("revision-pares", otro_destino, &pool)
            .unwrap();
        assert_eq!(
            b.iter().map(|x| &x.copia).collect::<Vec<_>>(),
            a.iter().map(|x| &x.copia).collect::<Vec<_>>()
        );
        let copia = fs::read(&ruta).unwrap();
        assert_eq!(archivos::sha256_hex(&copia), sha);
        let tiene = |b: &[u8]| b.windows(7).any(|w| w == b"ChatGPT");
        assert!(!tiene(&copia), "la copia no nombra al proveedor");
        let original =
            c.0.join("archivos")
                .join(&ronda)
                .join(format!("{}.png", archivos::sha256_hex(&png)));
        assert!(
            tiene(&fs::read(original).unwrap()),
            "el original no se toca"
        );
        assert!(a[2].copia.is_ok());
        // Solo los de los orígenes pedidos.
        let sin_grok: Vec<&str> = pool.iter().copied().filter(|x| *x != "grok").collect();
        assert!(
            p.archivos_para_etapa("integrador", "glm", &sin_grok)
                .unwrap()
                .is_empty()
        );
        assert!(p.archivos_para_etapa("..", destino, &pool).is_err());
        assert!(
            p.archivos_para_etapa("revision-pares", "a/b", &pool)
                .is_err()
        );
    }

    // PART-057 (AC3, revisión): la copia guardada no sobrevive a un cambio de términos ni guarda un fallo pasajero.
    #[test]
    fn la_copia_de_etapa_se_rehace_si_cambian_los_terminos_o_si_fallo_la_lectura() {
        let c = Carpeta::nueva("archivos-etapa-cache");
        let mut p = con_investigacion(&c.0, "¿Pregunta de prueba?");
        let bin = b"\0\x01\xFE Zorblatix\0\x02".to_vec();
        let t = temporales(&p, &[("g1.parcial", bin.clone())]);
        p.registrar_archivos(
            "grok",
            &[entrega("descarga", "tabla.dat", Ok(t[0].clone()))],
        )
        .unwrap();
        let pool = p.pool.clone();
        let pool = strs(&pool);
        let destinos: Vec<&str> = pool.iter().copied().filter(|x| *x != "grok").collect();
        let ronda = p.ronda_actual.clone().unwrap();
        let sha_bin = archivos::sha256_hex(&bin);
        let original = fs::read_dir(c.0.join("archivos").join(&ronda))
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|r| {
                r.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(&sha_bin)
            })
            .unwrap();
        let apartado = original.with_extension("apartado");
        fs::rename(&original, &apartado).unwrap();
        let a = p
            .archivos_para_etapa("revision-pares", destinos[0], &pool)
            .unwrap();
        assert_eq!(a[0].copia, Err(archivos::MOTIVO_NO_SE_LEYO));
        fs::rename(&apartado, &original).unwrap();
        let b = p
            .archivos_para_etapa("revision-pares", destinos[1], &pool)
            .unwrap();
        assert!(b[0].copia.is_ok(), "un fallo de lectura no queda guardado");
        let (ruta, sha) = b[0].copia.clone().unwrap();
        fs::write(&ruta, b"otra cosa").unwrap();
        let e = p
            .archivos_para_etapa("revision-pares", destinos[2], &pool)
            .unwrap();
        assert_eq!(e[0].copia, Ok((ruta.clone(), sha.clone())));
        assert_eq!(
            archivos::sha256_hex(&fs::read(&ruta).unwrap()),
            sha,
            "una copia cambiada en disco se rehace"
        );
        p.specs = p.specs.replacen("\"Grok\"", "\"Grok\", \"Zorblatix\"", 1);
        let d = p
            .archivos_para_etapa("revision-pares", destinos[3], &pool)
            .unwrap();
        assert_eq!(
            d[0].copia,
            Err(archivos::MOTIVO_NOMBRA),
            "con los términos nuevos se revisa otra vez"
        );
    }

    // PART-058 (AC4): reusar la copia compara su largo y su fecha con los de su creación; el sha256, solo si cambiaron.
    #[test]
    fn la_copia_de_etapa_se_reusa_por_largo_y_fecha_sin_leerla() {
        let c = Carpeta::nueva("archivos-etapa-huella");
        let mut p = con_investigacion(&c.0, "¿Pregunta de prueba?");
        let t = temporales(&p, &[("g1.parcial", b"\0\x01\xFE datos\0\x02".to_vec())]);
        p.registrar_archivos(
            "grok",
            &[entrega("descarga", "tabla.dat", Ok(t[0].clone()))],
        )
        .unwrap();
        let pool = p.pool.clone();
        let pool = strs(&pool);
        let destinos: Vec<&str> = pool.iter().copied().filter(|x| *x != "grok").collect();
        let a = p
            .archivos_para_etapa("revision-pares", destinos[0], &pool)
            .unwrap();
        let (ruta, _) = a[0].copia.clone().unwrap();
        let antes = fs::read(&ruta).unwrap();
        let fecha = fs::metadata(&ruta).unwrap().modified().unwrap();
        // Mismo largo y misma fecha, otro contenido: se reusa sin leerla.
        let otro: Vec<u8> = antes.iter().map(|b| b ^ 1).collect();
        fs::write(&ruta, &otro).unwrap();
        fs::File::options()
            .write(true)
            .open(&ruta)
            .unwrap()
            .set_modified(fecha)
            .unwrap();
        p.archivos_para_etapa("revision-pares", destinos[1], &pool)
            .unwrap();
        assert_eq!(fs::read(&ruta).unwrap(), otro, "sin leer ni rehacer");
        // Otra fecha: se compara el sha256 y se rehace.
        fs::File::options()
            .write(true)
            .open(&ruta)
            .unwrap()
            .set_modified(fecha + std::time::Duration::from_secs(5))
            .unwrap();
        p.archivos_para_etapa("revision-pares", destinos[2], &pool)
            .unwrap();
        assert_eq!(fs::read(&ruta).unwrap(), antes, "con otra fecha se rehace");
    }

    // PART-054 (AC4): el aviso agrupa por motivo, en el orden en que aparece cada uno; el tope de 1 va en singular.
    #[test]
    fn el_aviso_de_adjuntos_agrupa_por_motivo() {
        let a = Adjuntos {
            archivos: vec![(
                "P1-1.png".into(),
                "chatgpt".into(),
                PathBuf::new(),
                String::new(),
            )],
            no_pasan: vec![
                (
                    "P1-2.zip".into(),
                    "chatgpt".into(),
                    archivos::MOTIVO_ES_ZIP.into(),
                ),
                (
                    "P2-1.pdf".into(),
                    "claude".into(),
                    archivos::motivo_tope_pagina(1),
                ),
                (
                    "P3-1.zip".into(),
                    "gemini".into(),
                    archivos::MOTIVO_ES_ZIP.into(),
                ),
            ],
            aparte: Vec::new(),
        };
        assert_eq!(
            a.aviso("kimi").unwrap(),
            "A Kimi no pasaron 3 de 4 archivos de las respuestas: P1-2.zip de ChatGPT, P3-1.zip de Gemini (es un ZIP); P2-1.pdf de Claude (pasó el tope de 1 adjunto de esa página)."
        );
        assert_eq!(
            archivos::motivo_tope_pagina(3),
            "pasó el tope de 3 adjuntos de esa página"
        );
    }

    // PART-053 (AC5): se corta antes de arrastrar; el archivo propio ocupa un lugar; el aviso lista los que no pasan.
    #[test]
    fn la_pagina_recibe_hasta_su_tope_y_sin_lo_que_rechaza() {
        let x = |n: &str, p: &str, tipo: &str, copia: Result<(PathBuf, String), &'static str>| {
            ArchivoDeEtapa {
                nombre: n.into(),
                proveedor_id: p.into(),
                tipo: tipo.into(),
                copia,
                aparte: tipo == "otro",
            }
        };
        let ok = |n: &str| Ok((PathBuf::from(n), format!("sha-{n}")));
        let todos = vec![
            x("P1-1.png", "chatgpt", "png", ok("P1-1.png")),
            x("P1-2.zip", "chatgpt", "zip", Err(archivos::MOTIVO_ES_ZIP)),
            x("P2-1.webp", "claude", "webp", ok("P2-1.webp")),
            x("P2-2.pdf", "claude", "pdf", ok("P2-2.pdf")),
            x("P3-1.csv", "gemini", "csv", ok("P3-1.csv")),
        ];
        let a = filtrar_para_la_pagina(todos.clone(), Some(3), &["webp".to_string()], true, None);
        assert_eq!(a.nombres(), ["P1-1.png", "P2-2.pdf"]);
        assert_eq!(
            a.para_registro()[1],
            ("P2-2.pdf".to_string(), "sha-P2-2.pdf".to_string())
        );
        assert_eq!(
            a.aviso("kimi").unwrap(),
            "A Kimi no pasaron 3 de 5 archivos de las respuestas: P1-2.zip de ChatGPT (es un ZIP); P2-1.webp de Claude (la página no acepta ese formato); P3-1.csv de Gemini (pasó el tope de 3 adjuntos de esa página)."
        );
        let cero =
            filtrar_para_la_pagina(todos.clone(), Some(0), &[], false, Some("su plan no deja"));
        assert!(cero.archivos.is_empty());
        assert_eq!(
            cero.no_pasan
                .iter()
                .filter(|(_, _, m)| m == "su plan no deja")
                .count(),
            4
        );
        let sin_tope = filtrar_para_la_pagina(todos, None, &[], false, None);
        assert_eq!(sin_tope.archivos.len(), 4);
        let mut b = sin_tope.clone();
        b.no_recibidos();
        assert!(b.archivos.is_empty());
        assert!(
            b.aviso("glm")
                .unwrap()
                .contains("P1-1.png de ChatGPT, P2-1.webp de Claude, P2-2.pdf de Claude, P3-1.csv de Gemini (la página no recibió el archivo)")
        );
        assert_eq!(Adjuntos::default().aviso("glm"), None);
        // PART-054 (AC7): el binario desconocido va aparte, cuenta en el tope y se rechaza por su extensión.
        let bin = vec![x("P4-1.dat", "grok", "otro", ok("P4-1.dat"))];
        let c = filtrar_para_la_pagina(bin.clone(), Some(2), &[], false, None);
        assert!(
            c.archivos.is_empty() && c.nombres() == ["P4-1.dat"] && c.rutas_aparte().len() == 1
        );
        let mut d = c.clone();
        d.no_recibidos_aparte();
        assert!(
            d.aviso("glm")
                .unwrap()
                .contains("P4-1.dat de Grok (la página no recibió el archivo)")
        );
        let e = filtrar_para_la_pagina(bin, None, &["dat".to_string()], false, None);
        assert!(e.aparte.is_empty() && e.no_pasan.len() == 1);
    }

    // PART-053 (AC6): el párrafo va solo con archivos, literal, con o sin la frase del archivo de marcas.
    #[test]
    fn el_prompt_lleva_el_parrafo_de_los_archivos_solo_si_hay() {
        let p = Texto::from("PROMPT");
        assert_eq!(revision_pares::con_parrafo_de_archivos(&p, &[], true), p);
        let nombres = ["P1-1.png".to_string(), "P3-2.pdf".to_string()];
        let con = revision_pares::con_parrafo_de_archivos(&p, &nombres, true)
            .para_mostrar()
            .into_owned();
        assert_eq!(
            con,
            "PROMPT\n\nARCHIVOS DE LAS RESPUESTAS\n\nAdemas van adjuntos 2 archivos que entregaron las respuestas: P1-1.png, P3-2.pdf. El nombre de cada uno empieza con el identificador de la respuesta que lo entrego; por ejemplo, P3-2.pdf es el segundo archivo de la respuesta P3. No son el archivo con las marcas [[CC-...]] ni lo reemplazan. Son parte de esa respuesta: revisalos con el mismo criterio que su texto y, cuando te apoyes en uno, citalo con su nombre entre corchetes, por ejemplo [P3-2.pdf]. Si no puedes abrir alguno, dilo en una linea y sigue."
        );
        let sin = revision_pares::con_parrafo_de_archivos(&p, &nombres, false)
            .para_mostrar()
            .into_owned();
        assert_eq!(
            sin,
            con.replace(
                " No son el archivo con las marcas [[CC-...]] ni lo reemplazan.",
                ""
            )
        );
    }

    // AC3, INV-CAP-004: cada archivo queda una vez, nombrado por su sha256, con su hecho después de su respuesta.
    #[test]
    fn los_archivos_de_la_investigacion_quedan_por_sha256_tras_su_respuesta() {
        let c = Carpeta::nueva("archivos-grok");
        let (p, aviso) = con_archivos_de_grok(&c.0);
        assert_eq!(
            aviso.as_deref(),
            Some(
                "De Grok se guardaron 1 imagen y 1 PDF de la respuesta. Quedan en el registro y van al informe."
            )
        );
        let hechos = hechos_de(&c.0, &p);
        let respuesta = hechos
            .iter()
            .rposition(|h| h.tipo() == "respuesta" && s(h, "proveedorId") == Some("grok"))
            .unwrap();
        let archivos: Vec<(usize, &Hecho)> = hechos
            .iter()
            .enumerate()
            .filter(|(_, h)| h.tipo() == "archivo")
            .collect();
        let leido = registro::leer_archivo(&c.0, p.conversacion_actual().unwrap()).unwrap();
        assert!(leido.lineas_ilegibles.is_empty());
        assert_eq!(archivos.len(), 2, "la imagen repetida cuenta una vez");
        let ronda = p.ronda_actual().unwrap().to_string();
        for (i, a) in &archivos {
            assert!(*i > respuesta, "el archivo va después de su respuesta");
            assert_eq!(s(a, "respuestaId"), s(&hechos[respuesta], "id"));
            assert_eq!(s(a, "rondaId"), Some(ronda.as_str()));
            assert_eq!(s(a, "proveedorId"), Some("grok"));
            let sha = s(a, "sha256").unwrap();
            let ruta = s(a, "ruta").unwrap();
            assert_eq!(
                ruta,
                format!("archivos/{ronda}/{sha}.{}", s(a, "tipoArchivo").unwrap())
            );
            assert_eq!(
                archivos::sha256_hex(&fs::read(c.0.join(ruta)).unwrap()),
                sha
            );
        }
        let de = |k: &str| {
            archivos
                .iter()
                .map(|(_, a)| s(a, k).unwrap_or("").to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(de("tipoArchivo"), ["png", "pdf"]);
        assert_eq!(de("origen"), ["imagen", "descarga"]);
        assert_eq!(de("nombreEnPagina"), ["", "informe.pdf"]);
        assert_eq!(archivos[0].1.entero("bytes"), Some(2048));
        assert!(!p.carpeta_parcial().unwrap().exists(), "sin temporales");
        let aviso_registrado: Vec<&str> = de_tipo(&hechos, "aviso-captura")
            .filter_map(|h| s(h, "archivos"))
            .collect();
        assert_eq!(aviso_registrado, [aviso.unwrap().as_str()]);
    }

    // AC4: los topes y la descarga que no terminó dan el aviso parcial, cada uno con su motivo literal.
    #[test]
    fn los_topes_dan_el_aviso_parcial_con_cada_motivo() {
        let c = Carpeta::nueva("archivos-topes");
        let mut p = con_investigacion(&c.0, "¿Pregunta de prueba?");
        let mut t = temporales(&p, &[("grok-1.parcial", png_de(300, 1))]);
        let grande = p.carpeta_parcial().unwrap().join("grok-2.parcial");
        fs::File::create(&grande)
            .unwrap()
            .set_len(archivos::TOPE_BYTES + 1)
            .unwrap();
        t.push(grande);
        let textos: Vec<(String, Vec<u8>)> = (3..=13)
            .map(|n| {
                (
                    format!("grok-{n}.parcial"),
                    format!("texto {n}").into_bytes(),
                )
            })
            .collect();
        let textos: Vec<(&str, Vec<u8>)> = textos
            .iter()
            .map(|(n, b)| (n.as_str(), b.clone()))
            .collect();
        t.extend(temporales(&p, &textos));
        let mut entregas = vec![
            entrega("imagen", "", Ok(t[0].clone())),
            entrega(
                "descarga",
                "Descargar lento",
                Err(archivos::MOTIVO_NO_TERMINO),
            ),
            entrega("descarga", "datos.zip", Ok(t[1].clone())),
        ];
        for (i, r) in t[2..].iter().enumerate() {
            entregas.push(entrega(
                "descarga",
                &format!("notas-{}.txt", i + 1),
                Ok(r.clone()),
            ));
        }
        assert_eq!(entregas.len(), 14);
        let aviso = p.registrar_archivos("grok", &entregas).unwrap();
        assert_eq!(
            aviso.as_deref(),
            Some(
                "De Grok se guardaron 10 de 14 archivos de la respuesta. No se guardaron: Descargar lento (la descarga no terminó en 30 s); datos.zip (pesa más de 25 MB); notas-10.txt (pasó el tope de 12 archivos por respuesta); notas-11.txt (pasó el tope de 12 archivos por respuesta). Si los necesitas, pídele que escriba su contenido en el chat y vuelve a capturar."
            )
        );
        assert_eq!(de_tipo(&hechos_de(&c.0, &p), "archivo").count(), 10);
        assert!(
            !p.carpeta_parcial().unwrap().exists(),
            "ni el grande ni los de más quedan"
        );
    }

    // AC6: la subcarpeta y la sección con sus textos literales.
    #[test]
    fn el_informe_trae_los_archivos_en_su_subcarpeta_y_en_la_seccion() {
        let c = Carpeta::nueva("archivos-informe");
        let (mut p, _) = con_archivos_de_grok(&c.0);
        todas_las_partes(&mut p);
        let r = p.armar_informe(&HttpFalso::default(), &PdfFalso::default());
        assert!(r.ok && r.completo, "{}", r.mensaje);
        let carpeta = r.ruta.unwrap();
        let sub = carpeta.join(informe::SUBCARPETA_ARCHIVOS);
        let mut nombres: Vec<String> = fs::read_dir(&sub)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        nombres.sort();
        assert_eq!(nombres, ["Grok — 1.png", "Grok — 2.pdf"]);
        assert_eq!(fs::read(sub.join("Grok — 2.pdf")).unwrap(), pdf_de(1536));
        let md = fs::read_to_string(
            carpeta
                .join(informe::SUBCARPETA_RESPUESTAS)
                .join("4 - Grok.md"),
        )
        .unwrap();
        assert!(
            md.ends_with("\n\n### Archivos de esta respuesta\n\n- Grok — 1.png: imagen PNG, 2,0 KB\n- Grok — 2.pdf: PDF, 1,5 KB"),
            "{md}"
        );
        assert!(
            r.mensaje.ends_with(" 2 archivos de los investigadores, en la subcarpeta \"Archivos de los investigadores\"."),
            "{}",
            r.mensaje
        );
    }

    // PART-052 (AC5): el SVG con código activo va como texto en la subcarpeta y en la sección; el inerte, como .svg.
    #[test]
    fn el_svg_con_codigo_va_como_texto_en_el_informe() {
        let c = Carpeta::nueva("archivos-svg");
        let mut p = con_investigacion(&c.0, "¿Pregunta de prueba?");
        let activo = b"<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"x()\"/>".to_vec();
        let inerte = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><rect/></svg>".to_vec();
        let t = temporales(
            &p,
            &[
                ("grok-1.parcial", activo.clone()),
                ("grok-2.parcial", inerte),
            ],
        );
        p.registrar_archivos(
            "grok",
            &[
                entrega("descarga", "grafico.svg", Ok(t[0].clone())),
                entrega("descarga", "otro.svg", Ok(t[1].clone())),
            ],
        )
        .unwrap();
        todas_las_partes(&mut p);
        let r = p.armar_informe(&HttpFalso::default(), &PdfFalso::default());
        assert!(r.ok && r.completo, "{}", r.mensaje);
        let carpeta = r.ruta.unwrap();
        let sub = carpeta.join(informe::SUBCARPETA_ARCHIVOS);
        let mut nombres: Vec<String> = fs::read_dir(&sub)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        nombres.sort();
        assert_eq!(nombres, ["Grok — 1.svg.txt", "Grok — 2.svg"]);
        assert_eq!(fs::read(sub.join("Grok — 1.svg.txt")).unwrap(), activo);
        let md = fs::read_to_string(
            carpeta
                .join(informe::SUBCARPETA_RESPUESTAS)
                .join("4 - Grok.md"),
        )
        .unwrap();
        assert!(
            md.contains("\n- Grok — 1.svg.txt: imagen SVG con código, guardada como texto, ")
                && md.contains("\n- Grok — 2.svg: imagen SVG, "),
            "{md}"
        );
    }

    #[test]
    fn el_informe_nombra_el_archivo_que_no_se_pudo_copiar() {
        let c = Carpeta::nueva("archivos-informe-falta");
        let (mut p, _) = con_archivos_de_grok(&c.0);
        let pdf = hechos_de(&c.0, &p)
            .into_iter()
            .find(|h| h.tipo() == "archivo" && s(h, "tipoArchivo") == Some("pdf"))
            .unwrap();
        fs::remove_file(c.0.join(s(&pdf, "ruta").unwrap())).unwrap();
        todas_las_partes(&mut p);
        let r = p.armar_informe(&HttpFalso::default(), &PdfFalso::default());
        assert!(r.ok && !r.completo, "{}", r.mensaje);
        assert!(
            r.mensaje.ends_with(" 1 de 2 archivos de los investigadores se copiaron a su subcarpeta; faltan: Grok — 2.pdf."),
            "{}",
            r.mensaje
        );
    }

    // AC6: sin la parte de investigación, ni subcarpeta, ni sección, ni línea.
    #[test]
    fn sin_la_investigacion_el_informe_no_trae_archivos() {
        let c = Carpeta::nueva("archivos-sin-investigacion");
        let (mut p, _) = con_archivos_de_grok(&c.0);
        p.registrar_partes_informe(&["integracion"]).unwrap();
        let r = p.armar_informe(&HttpFalso::default(), &PdfFalso::default());
        assert!(r.ok, "{}", r.mensaje);
        let carpeta = r.ruta.unwrap();
        assert!(!carpeta.join(informe::SUBCARPETA_ARCHIVOS).exists());
        assert!(
            !r.mensaje.contains("archivos de los investigadores"),
            "{}",
            r.mensaje
        );
    }

    // PART-060 (AC2, AC3, INF-016): los archivos del redactor quedan ligados a su respuesta, van a «redactor»
    // antes del PDF y el .md los lista con T8; la imagen, debajo de su línea.
    #[test]
    fn el_informe_trae_los_archivos_del_redactor() {
        /// Lo que hay en «redactor» cada vez que se pide un PDF junto a esa subcarpeta.
        struct VeLaSubcarpeta(RefCell<Vec<String>>);
        impl Pdf for VeLaSubcarpeta {
            fn generar(&self, _: &Texto, ruta: &Path, _: &str) -> Result<(), String> {
                if let Ok(d) = fs::read_dir(ruta.with_file_name(informe::SUBCARPETA_REDACTOR)) {
                    self.0.borrow_mut().extend(
                        d.flatten()
                            .map(|e| e.file_name().to_string_lossy().into_owned()),
                    );
                }
                fs::write(ruta, "%PDF falso").map_err(|e| e.to_string())
            }
        }
        let c = Carpeta::nueva("archivos-redactor");
        let mut p = ronda_hasta_la_redaccion(&c.0);
        let archivo = p.armar_redactor().unwrap();
        p.redactor_pegado(&archivo);
        let l = lectura(&json_de("LecturaRedactorRevisionPares"));
        let redactor = l.id.clone();
        p.registrar_capturas(&[l], &confirmada).unwrap();
        let mut zip = b"PK\x03\x04\x14\x00".to_vec();
        zip.resize(1024, 0);
        let t = temporales(
            &p,
            &[
                ("r-1.parcial", png_de(2048, 9)),
                ("r-2.parcial", zip.clone()),
            ],
        );
        let aviso = p
            .registrar_archivos_redactor(
                &redactor,
                &[
                    entrega("descarga", "grafico.png", Ok(t[0].clone())),
                    entrega("descarga", "paquete.zip", Ok(t[1].clone())),
                ],
            )
            .unwrap();
        assert!(aviso.is_some());
        let hechos = hechos_de(&c.0, &p);
        let respuesta = de_tipo(&hechos, "respuesta-redactor")
            .last()
            .and_then(|r| s(r, "id"));
        let suyos: Vec<&Hecho> = de_tipo(&hechos, "archivo").collect();
        assert_eq!(suyos.len(), 2);
        assert!(suyos.iter().all(|a| s(a, "respuestaId") == respuesta));
        assert_eq!(
            de_tipo(&hechos, "aviso-captura")
                .last()
                .and_then(|a| s(a, "etapa")),
            Some("redaccion")
        );
        todas_las_partes(&mut p);
        let pdf = VeLaSubcarpeta(RefCell::new(Vec::new()));
        let r = p.armar_informe(&HttpFalso::default(), &pdf);
        assert!(r.ok && r.completo, "{}", r.mensaje);
        let quien = dominio::nombre_proveedor(&redactor);
        let (imagen, paquete) = (format!("{quien} — 1.png"), format!("{quien} — 2.zip"));
        assert!(
            pdf.0.borrow().contains(&imagen),
            "la imagen ya está en «redactor» al pedir el PDF: {:?}",
            pdf.0.borrow()
        );
        let carpeta = r.ruta.unwrap();
        let sub = carpeta.join(informe::SUBCARPETA_REDACTOR);
        let mut nombres: Vec<String> = fs::read_dir(&sub)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        nombres.sort();
        assert_eq!(nombres, [imagen.clone(), paquete.clone()]);
        assert_eq!(fs::read(sub.join(&paquete)).unwrap(), zip);
        let nombre = carpeta.file_name().unwrap().to_string_lossy().into_owned();
        let md = fs::read_to_string(carpeta.join(format!("{nombre}.md"))).unwrap();
        let t8 = format!(
            "\n#### Archivos del redactor\n\n- {imagen}: imagen PNG, 2,0 KB\n![{imagen}](<redactor/{imagen}>)\n- {paquete}: ZIP, 1,0 KB\n"
        );
        assert!(md.contains(&t8), "{md}");
    }

    // INF-009 e INF-010: una respuesta que no llega a PDF queda nombrada en la carpeta; si no, se
    // lee como que ese proveedor no participó.
    #[test]
    fn informe_si_falla_el_pdf_de_una_respuesta_las_demas_se_escriben_y_faltan_la_nombra() {
        let c = Carpeta::nueva("informe-pdf-falla");
        let mut p = con_investigacion(&c.0, "¿Pregunta de prueba?");
        let pdf = PdfFalso {
            fallar_en: Some("4 - Grok.pdf"),
            ..Default::default()
        };
        todas_las_partes(&mut p);
        let r = p.armar_informe(&HttpFalso::default(), &pdf);
        let respuestas = r
            .ruta
            .as_ref()
            .unwrap()
            .join(informe::SUBCARPETA_RESPUESTAS);
        let con = |ext: &str| {
            fs::read_dir(&respuestas)
                .unwrap()
                .filter(|e| {
                    e.as_ref()
                        .unwrap()
                        .path()
                        .extension()
                        .is_some_and(|x| x == ext)
                })
                .count()
        };
        assert_eq!((con("md"), con("pdf")), (7, 6));
        assert!(
            fs::read_to_string(respuestas.join("FALTAN - respuestas sin PDF.txt"))
                .unwrap()
                .contains("- 4 - Grok: no se pudo generar el PDF (la impresora de prueba falló)")
        );
        assert!(r.mensaje.ends_with(
            "6 de 7 respuestas completas; 1 con archivos faltantes (nombrados en \"FALTAN - respuestas sin PDF.txt\")."
        ), "{}", r.mensaje);
        assert!(
            !r.completo,
            "un informe con archivos faltantes no está completo"
        );
    }

    // INF-009: si falla el PDF del informe, queda el .md y se dice.
    #[test]
    fn informe_si_falla_el_pdf_del_informe_queda_el_md_y_se_dice() {
        let c = Carpeta::nueva("informe-pdf-principal");
        let mut p = con_investigacion(&c.0, "¿Pregunta de prueba?");
        let pdf = PdfFalso {
            fallar_en: Some("Pregunta de prueba.pdf"),
            ..Default::default()
        };
        let r = p.armar_informe(&HttpFalso::default(), &pdf);
        assert!(r.ok && !r.completo);
        assert!(
            r.ruta
                .as_ref()
                .unwrap()
                .extension()
                .is_some_and(|x| x == "md")
        );
        assert!(r.mensaje.contains(
            "El informe quedó solo en Markdown: no se pudo generar el PDF (la impresora de prueba falló)."
        ), "{}", r.mensaje);
    }

    // D47: ninguna ruta de la carpeta pasa de 259 caracteres (MAX_PATH); el título se acorta, no se pierde.
    #[test]
    fn informe_ninguna_ruta_pasa_de_259_caracteres() {
        let raiz = Carpeta::nueva("informe-rutas");
        let largo = raiz.0.to_string_lossy().encode_utf16().count();
        let honda = raiz
            .0
            .join("d".repeat(150usize.saturating_sub(largo).max(1)));
        fs::create_dir_all(&honda).unwrap();
        let mut p = con_investigacion(
            &honda,
            "¿Cuáles investigaciones longitudinales comparables documentan efectos persistentes?",
        );
        todas_las_partes(&mut p);
        let r = p.armar_informe(&HttpFalso::default(), &PdfFalso::default());
        assert!(r.ok && r.completo, "{}", r.mensaje);
        let mut rutas = Vec::new();
        let mut pendientes = vec![honda.join("informes")];
        while let Some(d) = pendientes.pop() {
            for e in fs::read_dir(d).unwrap() {
                let e = e.unwrap().path();
                if e.is_dir() {
                    pendientes.push(e);
                } else {
                    rutas.push(e.to_string_lossy().encode_utf16().count());
                }
            }
        }
        assert_eq!(rutas.len(), 16);
        assert!(rutas.iter().all(|&n| n <= 259), "{rutas:?}");
        let nombre = r
            .ruta
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(
            nombre.starts_with("2026-10-06 0900 - ¿Cuáles"),
            "{nombre:?} en {honda:?}"
        );
    }

    // INV-INF-001: un informe nunca se sobrescribe; armarlo otra vez usa el nombre libre siguiente.
    #[test]
    fn informe_nunca_se_sobrescribe() {
        let c = Carpeta::nueva("informe-dos-veces");
        let mut p = con_investigacion(&c.0, "¿Pregunta de prueba?");
        let primera = p
            .armar_informe(&HttpFalso::default(), &PdfFalso::default())
            .ruta
            .unwrap();
        let md = primera.join(format!(
            "{}.md",
            primera.file_name().unwrap().to_string_lossy()
        ));
        fs::write(&md, "editado por Juan").unwrap();
        let segunda = p.armar_informe(&HttpFalso::default(), &PdfFalso::default());
        assert!(segunda.ok, "{}", segunda.mensaje);
        assert_eq!(
            segunda.ruta.unwrap().file_name().unwrap().to_string_lossy(),
            format!("{} (2)", primera.file_name().unwrap().to_string_lossy())
        );
        assert_eq!(fs::read_to_string(&md).unwrap(), "editado por Juan");
    }

    #[test]
    fn informe_sin_ronda_activa_se_niega() {
        let c = Carpeta::nueva("informe-sin-ronda");
        let r = nueva_puerta(&c.0).armar_informe(&HttpFalso::default(), &PdfFalso::default());
        assert_eq!(
            (r.ok, r.mensaje.as_str(), r.ruta),
            (
                false,
                "No hay una ronda activa para armar el informe.",
                None
            )
        );
        assert!(!c.0.join("informes").exists());
    }

    #[test]
    #[ignore = "PART-022: los prompts se apartaron de la Unity a propósito (D35 a D38); el vector de la Unity ya no es el criterio, ver DESVIACIONES.md"]
    fn ronda_entera_deja_los_mismos_hechos_que_la_unity() {
        use std::cell::Cell;
        use std::rc::Rc;
        let c = Carpeta::nueva("ronda-entera");
        let contador = Rc::new(Cell::new(0u64));
        let n = contador.clone();
        let mut p = Puerta::new(
            c.0.clone(),
            Box::new(move || {
                n.set(n.get() + 1);
                format!("00000000-0000-4000-8000-{:012}", n.get())
            }),
            Box::new(|| UNIX_EPOCH + Duration::from_secs(1_791_288_000)),
            crate::revision_pares::CONOCIDOS
                .iter()
                .map(|s| s.to_string())
                .collect(),
            RolesElegidos::new("deepseek", "glm", "qwen", "deepseek"),
            pool_puerta(),
        );
        p.desfase_local = |_| -3 * 3600;
        let lotes = json_de("LotesRevisionPares");
        let mut pasos = vec![p.paso_siguiente().unwrap().accion];
        macro_rules! paso {
            () => {
                pasos.push(p.paso_siguiente().unwrap().accion)
            };
        }
        p.abrir_ronda(pregunta_revision_pares()).unwrap();
        paso!();
        p.registrar_capturas(&lote(&lotes, "investigacion"), &confirmada)
            .unwrap();
        paso!();
        let mut archivo_kimi = None;
        for op in pool_puerta() {
            let o = p.armar_revision_pares(&op, op == "kimi").unwrap();
            p.revision_pares_pegada(&o);
            if op == "kimi" {
                archivo_kimi = o.nombre_archivo.clone();
            }
        }
        paso!();
        let estado = |p: &mut Puerta, id| p.estado_de_panel(id).unwrap();
        assert_eq!(estado(&mut p, "chatgpt"), "pegado");
        assert_eq!(estado(&mut p, "chatgpt"), "pegado");
        p.registrar_capturas(&lote(&lotes, "investigadores1"), &confirmada)
            .unwrap();
        paso!();
        assert_eq!(estado(&mut p, "chatgpt"), "capturado");
        assert_eq!(estado(&mut p, "claude"), "pegado");
        p.registrar_capturas(&lote(&lotes, "investigadores2"), &confirmada)
            .unwrap();
        paso!();
        let prompt = p.armar_prompt_integrador().unwrap();
        p.integrador_pegado(prompt);
        paso!();
        p.registrar_capturas(&lote(&lotes, "integradorCorto"), &confirmada)
            .unwrap();
        paso!();
        let recaptura = p
            .recapturar(
                "integrador",
                &lectura(registro::pruebas::campo(&lotes, "integradorCompleto")),
            )
            .unwrap();
        let prompt = p.armar_prompt_verificador().unwrap();
        p.verificador_pegado(prompt);
        paso!();
        p.registrar_capturas(&lote(&lotes, "verificador"), &confirmada)
            .unwrap();
        paso!();
        let redactor = p.armar_redactor().unwrap();
        p.redactor_pegado(&redactor);
        paso!();
        p.registrar_capturas(
            &[lectura(&json_de("LecturaRedactorRevisionPares"))],
            &confirmada,
        )
        .unwrap();
        paso!();
        let primera = Texto::from(p.ronda_actual().unwrap());
        assert_eq!(
            pasos,
            [
                "pegar-pregunta",
                "capturar",
                "pegar-revision-pares",
                "capturar",
                "capturar",
                "pegar-integrador",
                "capturar",
                "pegar-verificacion",
                "capturar",
                "pegar-redactor",
                "capturar",
                "armar-informe",
            ]
        );
        // T11 (VER-009): las URLs una sola vez por verificación. Las seis líneas url-comprobada que deja
        // el núcleo son las de ComprobarUrls en la Unity: el registro entero se compara al final.
        let todas = lineas_corrida();
        let http = crate::urls::pruebas::HttpFalso::default();
        let pedidos = || http.pedidos.load(std::sync::atomic::Ordering::SeqCst);
        // T11: el informe con su carpeta (INF-002, INF-005, INF-008, INF-011). INF-001: armarlo
        // comprueba las URLs, que nadie comprobó antes; INF-007: su estado sale en el informe.
        let pdf = PdfFalso::default();
        todas_las_partes(&mut p);
        let informe = p.armar_informe(&http, &pdf);
        let tras_el_informe = pedidos();
        assert!(tras_el_informe > 0, "el informe comprobó las URLs");
        let (urls, segunda) = (
            p.comprobar_urls(&http).unwrap(),
            p.comprobar_urls(&http).unwrap(),
        );
        assert!(urls.ok && urls.ya_comprobadas && segunda.ya_comprobadas);
        assert_eq!(segunda.urls, urls.urls);
        assert_eq!(urls.urls.len(), 6);
        assert_eq!(
            pedidos(),
            tras_el_informe,
            "una URL ya comprobada no se pide otra vez"
        );
        let nombre = str_de(&crate::json::vector("NombreBaseInforme")).to_string();
        let carpeta_informe = c.0.join("informes").join(&nombre);
        assert!(informe.ok && informe.completo, "{}", informe.mensaje);
        assert_eq!(
            fs::read_to_string(carpeta_informe.join(format!("{nombre}.md"))).unwrap(),
            str_de(&crate::json::vector("InformeDeRonda"))
        );
        let respuestas = crate::json::vector("RespuestasDeCarpeta");
        let subcarpeta = carpeta_informe.join(informe::SUBCARPETA_RESPUESTAS);
        for r in registro::pruebas::lista(&respuestas) {
            let archivo = str_de(registro::pruebas::campo(r, "archivo"));
            assert_eq!(
                fs::read_to_string(subcarpeta.join(format!("{archivo}.md"))).unwrap(),
                str_de(registro::pruebas::campo(r, "markdown")),
                "{archivo}"
            );
            assert!(pdf.pedidos.borrow().contains(&(
                subcarpeta.join(format!("{archivo}.pdf")),
                str_de(registro::pruebas::campo(r, "titulo")).to_string()
            )));
        }
        // El motor no abre nada (D41): la carpeta la abre la interfaz.
        assert_eq!(
            informe.mensaje,
            format!(
                "Carpeta del informe: {}. El informe está en .md y en PDF. 7 respuestas de investigador, cada una en .md y en PDF.",
                carpeta_informe.display()
            )
        );
        // Armado el informe, el paso es abrir su carpeta, no armar otro.
        paso!();
        assert_eq!(pasos.last(), Some(&"abrir-carpeta"));
        assert_eq!(p.carpeta_informe_armado(), Some(carpeta_informe.as_path()));
        p.ronda_nueva_con_respuestas_copiadas().unwrap();
        // Lo pegado en la ronda anterior se olvida: la nueva empieza por pegar (Puerta.cs:766).
        assert_eq!(p.estado_de_panel("chatgpt").unwrap(), "por-pegar");
        p.registrar_capturas(&lote(&lotes, "kimiNueva"), &confirmada)
            .unwrap();
        let o = p.armar_revision_pares("chatgpt", false).unwrap();
        p.revision_pares_pegada(&o);
        p.reutilizar_revision_pares("kimi").unwrap();
        p.reutilizar_revision_pares("chatgpt").unwrap();

        assert_eq!(urls.urls.len(), 6);
        let escritas = lineas_de(&c.0, &p);
        assert_eq!(escritas.len(), todas.len());
        for (i, (a, b)) in escritas.iter().zip(&todas).enumerate() {
            assert_eq!(a, b, "línea {i}");
        }
        assert_eq!(
            archivo_kimi.as_deref(),
            Some(registro::pruebas::str_de(&crate::json::vector(
                "ArchivoKimi"
            )))
        );
        assert_eq!(
            recaptura,
            (
                true,
                registro::pruebas::str_de(&crate::json::vector("MensajeRecaptura")).to_string()
            )
        );
        let hechos = hechos_de(&c.0, &p);
        assert_eq!(
            de_tipo(&hechos, "sello")
                .filter(|h| h.texto("rondaId") == Some(&primera))
                .count(),
            7
        );
        assert_eq!(de_tipo(&hechos, "informe-integrador").count(), 2);
        assert_eq!(
            dominio::ultimo_informe_integrador(&hechos, &primera).and_then(|h| s(h, "titulo")),
            Some("La dosis")
        );
    }

    // VER-009, RESUELTO VER-01 (Puerta.cs:861 y 963): a lo más 20 URL distintas por verificación, en su
    // orden; las repetidas y las de NO_ENCONTRADA no gastan el tope.
    #[test]
    fn urls_el_tope_es_de_20_por_verificacion() {
        let cita = |correspondencia, url: &str| parseos::Correspondencia {
            sostiene: None,
            correspondencia,
            tipos_fuente: Vec::new(),
            tipos_no_reconocidos: Vec::new(),
            hallazgo_id: "H01".into(),
            url: Some(url.into()),
            texto: Texto::default(),
            hallazgo_invalido: false,
            formato_anterior: false,
        };
        let mut citas = vec![
            cita("NO_ENCONTRADA", "https://no.org"),
            cita("CONFIRMA", "https://u0.org"),
            cita("CONFIRMA", "https://u0.org"),
        ];
        citas.extend((1..25).map(|i| cita("CONFIRMA", &format!("https://u{i}.org"))));
        let esperadas: Vec<Texto> = (0..20)
            .map(|i| format!("https://u{i}.org").into())
            .collect();
        assert_eq!(urls_a_comprobar(citas), esperadas);
    }

    // D21: si una escritura falla a mitad, la verificación no queda por comprobada: la siguiente
    // comprobación pide solo las URL que faltan, y cada una queda con un solo hecho.
    #[test]
    fn urls_una_comprobacion_a_medias_se_completa_pidiendo_solo_lo_que_falta() {
        #[derive(Default)]
        struct Anota(std::sync::Mutex<Vec<String>>);
        impl Http for Anota {
            fn pedir(&self, url: &str, _: &str, _: Duration) -> Result<u16, String> {
                self.0.lock().unwrap().push(url.to_string());
                Ok(200)
            }
        }
        #[allow(clippy::permissions_set_readonly_false)] // el archivo es de la prueba
        fn solo_lectura(ruta: &Path, si: bool) {
            let mut permisos = fs::metadata(ruta).unwrap().permissions();
            permisos.set_readonly(si);
            fs::set_permissions(ruta, permisos).unwrap();
        }
        let c = Carpeta::nueva("urls-a-medias");
        let mut p = ronda_hasta_la_redaccion(&c.0);
        let conversacion = p.conversacion_actual.clone().unwrap();
        let ruta = registro::ruta_archivo(&c.0, &conversacion);
        let comprobadas = || {
            let mut urls: Vec<String> = registro::leer_archivo(&c.0, &conversacion)
                .unwrap()
                .hechos
                .iter()
                .filter(|h| h.tipo() == "url-comprobada")
                .map(|h| {
                    let campo = |n| h.texto(n).unwrap().para_mostrar().to_string();
                    format!("{} {}", campo("salidaVerificadorId"), campo("url"))
                })
                .collect();
            urls.sort();
            urls
        };
        // Al pedir el segundo id el registro queda de solo lectura: la segunda escritura falla.
        let (mut n, r) = (0, ruta.clone());
        p.nuevo_id = Box::new(move || {
            n += 1;
            if n == 2 {
                solo_lectura(&r, true);
            }
            format!("00000000-0000-4000-8000-{:012}", 5000 + n)
        });
        let http = Anota::default();
        assert!(p.comprobar_urls(&http).is_err());
        solo_lectura(&ruta, false);
        let primeras = comprobadas();
        assert_eq!(primeras.len(), 1, "quedó una sola URL comprobada");
        let pedidas_antes = http.0.lock().unwrap().len();

        let r = p.comprobar_urls(&http).unwrap();
        assert!(r.ok && !r.ya_comprobadas);
        assert_eq!(r.urls.len(), 6);
        let mut todas = comprobadas();
        assert_eq!(todas.len(), 6);
        todas.dedup();
        assert_eq!(
            todas.len(),
            6,
            "ninguna URL de una verificación quedó con dos hechos"
        );
        let nuevas = http.0.lock().unwrap()[pedidas_antes..].to_vec();
        assert_eq!(nuevas.len(), 5, "solo las que faltaban: {nuevas:?}");

        let r = p.comprobar_urls(&http).unwrap();
        assert!(r.ya_comprobadas);
        assert_eq!(http.0.lock().unwrap().len(), pedidas_antes + 5);
    }

    // D21, medición a mano (D16): registrar_capturas del integrador y de los verificadores sobre la
    // corrida de la Unity, 20 rondas por proceso.
    #[test]
    #[ignore]
    fn medir_registrar_capturas() {
        let mut micros = Vec::new();
        for i in 0..20 {
            let c = Carpeta::nueva(&format!("medir-capturas-{i}"));
            let (mut p, lotes) = ronda_hasta_la_integracion(&c.0);
            let prompt = p.armar_prompt_integrador().unwrap();
            p.integrador_pegado(prompt);
            let integrador = [lectura(registro::pruebas::campo(
                &lotes,
                "integradorCompleto",
            ))];
            let t = std::time::Instant::now();
            p.registrar_capturas(&integrador, &confirmada).unwrap();
            let mut d = t.elapsed();
            let prompt = p.armar_prompt_verificador().unwrap();
            p.verificador_pegado(prompt);
            let verificadores = lote(&lotes, "verificador");
            let t = std::time::Instant::now();
            p.registrar_capturas(&verificadores, &confirmada).unwrap();
            d += t.elapsed();
            micros.push(d.as_micros());
        }
        micros.sort();
        println!(
            "MEDIDA registrar_capturas (2 por ronda): mediana {} us; min {}; max {}",
            micros[10], micros[0], micros[19]
        );
    }

    // D21, medición a mano (D16): dos llamadas seguidas al historial con 50 rondas sintéticas (la
    // corrida de la Unity en 50 conversaciones, cada una con su informe).
    #[test]
    #[ignore]
    fn medir_historial_con_50_rondas() {
        let c = Carpeta::nueva("medir-historial");
        let corrida = lineas_corrida().join(
            "
",
        ) + "
";
        // El id de la conversación es el nombre de su archivo.
        let original = registro::leer(&corrida).hechos[0]
            .texto("id")
            .unwrap()
            .para_mostrar()
            .to_string();
        fs::create_dir_all(c.0.join("conversaciones")).unwrap();
        for i in 0..50 {
            let id = format!("c{i:02}");
            fs::write(
                registro::ruta_archivo(&c.0, &id),
                corrida.replace(&original, &id),
            )
            .unwrap();
            let dir = c.0.join("informes").join(format!("informe {i:02}"));
            fs::create_dir_all(&dir).unwrap();
            fs::write(
                dir.join(format!("informe {i:02}.md")),
                format!(
                    "# Informe

Ronda: r{i}

{}",
                    "texto del informe
"
                    .repeat(2000)
                ),
            )
            .unwrap();
        }
        let mut micros = Vec::new();
        let mut rondas = 0;
        for _ in 0..5 {
            let p = nueva_puerta(&c.0);
            let t = std::time::Instant::now();
            rondas = p.rondas_anteriores().len();
            let n = p.rondas_anteriores().len();
            micros.push(t.elapsed().as_micros());
            assert_eq!(n, rondas);
            assert!(rondas >= 50, "{rondas}");
        }
        micros.sort();
        println!(
            "MEDIDA historial (2 llamadas, {rondas} rondas): mediana {} us; min {}; max {}",
            micros[2], micros[0], micros[4]
        );
    }

    // D21: cada operación que escribe asienta el registro una sola vez, al terminar; una que no
    // escribe, ninguna. Que los bytes no cambian lo prueba ronda_entera_deja_los_mismos_hechos_que_la_unity.
    #[test]
    fn registro_cada_revision_pares_que_escribe_se_asienta_una_vez() {
        let c = Carpeta::nueva("asentar");
        let mut p = nueva_puerta(&c.0);
        let http = HttpFalso::default();
        p.comprobar_urls(&http).unwrap();
        assert_eq!(p.veces_asentado, 0, "sin ronda no se escribe nada");
        // La conversación y la ronda: dos hechos o más, una vez.
        p.abrir_ronda("¿Pregunta?").unwrap();
        assert_eq!(p.veces_asentado, 1);
        p.comprobar_urls(&http).unwrap();
        assert_eq!(p.veces_asentado, 1, "sin verificación no se escribe nada");

        let c = Carpeta::nueva("asentar-roles");
        let (mut p, lotes) = ronda_hasta_la_integracion(&c.0);
        let prompt = p.armar_prompt_integrador().unwrap();
        p.integrador_pegado(prompt);
        let n = p.veces_asentado;
        p.registrar_capturas(
            &[lectura(registro::pruebas::campo(
                &lotes,
                "integradorCompleto",
            ))],
            &confirmada,
        )
        .unwrap();
        assert_eq!(p.veces_asentado, n + 1);
        let prompt = p.armar_prompt_verificador().unwrap();
        p.verificador_pegado(prompt);
        // Dos verificadores, dos hechos, una vez.
        p.registrar_capturas(&lote(&lotes, "verificador"), &confirmada)
            .unwrap();
        assert_eq!(p.veces_asentado, n + 2);
        // Seis url-comprobada, una vez; ya comprobadas, ninguna.
        assert_eq!(p.comprobar_urls(&http).unwrap().urls.len(), 6);
        assert_eq!(p.veces_asentado, n + 3);
        p.comprobar_urls(&http).unwrap();
        assert_eq!(p.veces_asentado, n + 3);
        // Una operación que llama a otra (abre la ronda y copia las respuestas): una vez.
        p.ronda_nueva_con_respuestas_copiadas().unwrap();
        assert_eq!(p.veces_asentado, n + 4);
    }

    // VER-009: sin ronda o sin verificación capturada no hay nada que comprobar, y nada sale a la red.
    #[test]
    fn urls_sin_ronda_o_sin_verificacion_es_un_error_y_no_se_pide_nada() {
        let c = Carpeta::nueva("urls-sin-ronda");
        let mut p = nueva_puerta(&c.0);
        let http = crate::urls::pruebas::HttpFalso::default();
        let r = p.comprobar_urls(&http).unwrap();
        assert_eq!(
            (r.ok, r.error.as_deref()),
            (false, Some("no hay una ronda activa"))
        );
        p.abrir_ronda("¿Pregunta?").unwrap();
        let r = p.comprobar_urls(&http).unwrap();
        let ronda = p.ronda_actual().unwrap().to_string();
        assert_eq!(
            (r.ok, r.error),
            (
                false,
                Some(format!("la ronda {ronda} no tiene verificacion capturada"))
            )
        );
        assert_eq!(http.pedidos.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    // T22: un investigador que ya operó y un rol cuya etapa pasó están capturados; el rol de la etapa sigue su estado.
    #[test]
    fn ronda_en_las_etapas_de_los_roles_lo_ya_capturado_sigue_capturado() {
        let c = Carpeta::nueva("roles-capturados");
        let (mut p, lotes) = ronda_hasta_la_integracion(&c.0);
        let estado = |p: &mut Puerta, id| p.estado_de_panel(id).unwrap();
        assert_eq!(p.paso_siguiente().unwrap().etapa, "integracion");
        assert_eq!(estado(&mut p, "chatgpt"), "capturado");
        assert_eq!(estado(&mut p, "deepseek"), "por-pegar");
        assert_eq!(estado(&mut p, "glm"), "por-pegar");

        let prompt = p.armar_prompt_integrador().unwrap();
        p.integrador_pegado(prompt);
        assert_eq!(estado(&mut p, "deepseek"), "pegado");
        p.registrar_capturas(
            &[lectura(registro::pruebas::campo(
                &lotes,
                "integradorCompleto",
            ))],
            &confirmada,
        )
        .unwrap();
        assert_eq!(p.paso_siguiente().unwrap().etapa, "verificacion");
        assert_eq!(estado(&mut p, "chatgpt"), "capturado");
        assert_eq!(estado(&mut p, "glm"), "por-pegar");
        assert_eq!(estado(&mut p, "deepseek"), "capturado");

        let prompt = p.armar_prompt_verificador().unwrap();
        p.verificador_pegado(prompt);
        p.registrar_capturas(&lote(&lotes, "verificador"), &confirmada)
            .unwrap();
        assert_eq!(p.paso_siguiente().unwrap().etapa, "redaccion");
        assert_eq!(estado(&mut p, "glm"), "capturado");
        assert_eq!(
            estado(&mut p, "deepseek"),
            "por-pegar",
            "el redactor es el integrador: su etapa vuelve a empezar"
        );

        let redactor = p.armar_redactor().unwrap();
        p.redactor_pegado(&redactor);
        p.registrar_capturas(
            &[lectura(&json_de("LecturaRedactorRevisionPares"))],
            &confirmada,
        )
        .unwrap();
        assert_eq!(p.paso_siguiente().unwrap().etapa, "informe");
        assert_eq!(estado(&mut p, "deepseek"), "capturado");
        assert_eq!(estado(&mut p, "chatgpt"), "capturado");
    }

    // T22: una recaptura que falla o queda bajo el umbral no reemplaza al informe bueno.
    #[test]
    fn ronda_una_recaptura_fallida_queda_como_error_y_no_reemplaza() {
        let c = Carpeta::nueva("recaptura-fallida");
        let (mut p, lotes) = ronda_hasta_la_integracion(&c.0);
        let prompt = p.armar_prompt_integrador().unwrap();
        p.integrador_pegado(prompt);
        p.registrar_capturas(
            &[lectura(registro::pruebas::campo(
                &lotes,
                "integradorCompleto",
            ))],
            &confirmada,
        )
        .unwrap();
        let deepseek = |text: &str| Lectura {
            id: "deepseek".into(),
            text: text.into(),
            ..Lectura::default()
        };
        let fallida = p
            .recapturar(
                "integrador",
                &deepseek("").con_error("el panel no está abierto"),
            )
            .unwrap();
        let corta = p.recapturar("integrador", &deepseek("corto")).unwrap();
        let hechos = hechos_de(&c.0, &p);
        assert_eq!(
            fallida,
            (
                false,
                "DeepSeek: el integrador no se recapturó (el panel no está abierto)".into()
            )
        );
        assert!(!corta.0);
        assert_eq!(de_tipo(&hechos, "informe-integrador").count(), 1);
        let ronda = Texto::from(p.ronda_actual().unwrap());
        assert_eq!(
            dominio::ultimo_informe_integrador(&hechos, &ronda).and_then(|h| s(h, "titulo")),
            Some("La dosis")
        );
        let errores: Vec<Option<&str>> = de_tipo(&hechos, "error-captura")
            .filter(|h| s(h, "tipoCapturaIntentado") == Some("informe-integrador"))
            .map(|h| s(h, "proveedorId"))
            .collect();
        assert_eq!(errores, [Some("deepseek"), Some("deepseek")]);
        assert!(
            p.recapturar("redactor", &deepseek("x")).is_err(),
            "otro rol no se recaptura"
        );
    }

    fn registrar_intentos9(p: &mut Puerta) {
        let intentos: Vec<(String, bool, Option<String>)> =
            registro::pruebas::lista(&json_de("Intentos9"))
                .iter()
                .map(|i| {
                    (
                        registro::pruebas::str_de(registro::pruebas::campo(i, "id")).to_string(),
                        opt(i, "ok") == Some(&Valor::Bool(true)),
                        opt(i, "error").map(|e| registro::pruebas::str_de(e).to_string()),
                    )
                })
                .collect();
        let intentos: Vec<(&str, bool, Option<&str>)> = intentos
            .iter()
            .map(|(a, b, e)| (a.as_str(), *b, e.as_deref()))
            .collect();
        p.registrar_intentos(&intentos).unwrap();
    }

    fn contexto9(id: &str) -> (Option<String>, Option<String>) {
        let c = json_de("Contexto9");
        let de = opt(&c, id).unwrap();
        let k = |k| opt(de, k).map(|v| registro::pruebas::str_de(v).to_string());
        (k("continuidad"), k("panel"))
    }

    fn lecturas9() -> Vec<Lectura> {
        registro::pruebas::lista(&json_de("Lecturas9"))
            .iter()
            .map(lectura)
            .collect()
    }

    // Una respuesta guardada con error o un envío fallido es un panel con problema, no uno capturado.
    #[test]
    fn ronda_el_estado_de_cada_panel_sale_del_registro() {
        let c = Carpeta::nueva("estado-panel");
        let mut p = nueva_puerta(&c.0);
        p.abrir_ronda("¿Pregunta de prueba?").unwrap();
        let estado = |p: &mut Puerta, id| p.estado_de_panel(id).unwrap();
        assert_eq!(estado(&mut p, "chatgpt"), "por-pegar");
        registrar_intentos9(&mut p);
        assert_eq!(estado(&mut p, "chatgpt"), "pegado");
        assert_eq!(estado(&mut p, "grok"), "con-problema");
        let (dos, resto): (Vec<Lectura>, Vec<Lectura>) = lecturas9()
            .into_iter()
            .partition(|l| l.id == "chatgpt" || l.id == "claude");
        p.registrar_capturas(&dos, &contexto9).unwrap();
        assert_eq!(estado(&mut p, "chatgpt"), "capturado");
        assert_eq!(estado(&mut p, "claude"), "con-problema");
        // Todos los investigadores, no casi todos: con claude fallido la investigación no se cierra.
        p.registrar_capturas(&resto, &contexto9).unwrap();
        assert_eq!(p.paso_siguiente().unwrap().etapa, "investigacion");
        assert_eq!(estado(&mut p, "chatgpt"), "capturado");
        assert_eq!(estado(&mut p, "claude"), "con-problema");
    }

    fn x400(id: &str) -> Lectura {
        Lectura {
            id: id.into(),
            text: "x".repeat(400).into(),
            ..Lectura::default()
        }
    }

    // T21: con la investigación completa el paso ya es la revisión de pares aunque no haya sello: el panel está por pegar.
    #[test]
    fn ronda_el_estado_del_panel_sigue_al_paso_cuando_empieza_la_revision_pares() {
        let c = Carpeta::nueva("panel-sigue-paso");
        let mut p = nueva_puerta(&c.0);
        p.abrir_ronda("¿Pregunta de prueba?").unwrap();
        let lecturas: Vec<Lectura> = pool_puerta().iter().map(|id| x400(id)).collect();
        p.registrar_capturas(&lecturas, &indeterminada).unwrap();
        assert_eq!(p.paso_siguiente().unwrap().etapa, "revision-pares");
        assert_eq!(p.estado_de_panel("chatgpt").unwrap(), "por-pegar");
        let o = p.armar_revision_pares("chatgpt", false).unwrap();
        // ESC-013: armada no es pegada; solo la que la interfaz verificó en el panel se marca.
        assert_eq!(p.estado_de_panel("chatgpt").unwrap(), "por-pegar");
        p.revision_pares_pegada(&o);
        assert_eq!(p.estado_de_panel("chatgpt").unwrap(), "pegado");
    }

    // PART-033 (B2): el aviso solo se registra si hay algo que avisar, y el informe lo cuenta una vez por panel y etapa.
    #[test]
    fn el_aviso_de_captura_se_registra_solo_con_algo_que_avisar_y_el_informe_lo_dice() {
        let c = Carpeta::nueva("aviso-captura");
        let mut p = nueva_puerta(&c.0);
        p.abrir_ronda("¿Pregunta?").unwrap();
        p.registrar_avisos_captura(
            "investigacion",
            &[
                ("chatgpt", Some(1), false),
                ("gemini", None, false),
                ("claude", Some(3), false),
                ("mistral", Some(1), true),
            ],
        )
        .unwrap();
        p.registrar_avisos_captura("investigacion", &[("claude", Some(4), true)])
            .unwrap();
        let hechos = hechos_de(&c.0, &p);
        let v: Vec<(String, Option<i64>, bool)> = de_tipo(&hechos, "aviso-captura")
            .map(|h| {
                (
                    s(h, "proveedorId").unwrap().to_string(),
                    h.entero("mensajesDePersona"),
                    h.valor("enlaceDescarga") == &Valor::Bool(true),
                )
            })
            .collect();
        assert_eq!(
            v,
            vec![
                ("claude".into(), Some(3), false),
                ("mistral".into(), Some(1), true),
                ("claude".into(), Some(4), true),
            ]
        );
        let ronda = Texto::from(p.ronda_actual.clone().unwrap().as_str());
        assert_eq!(
            seccion_avisos(&hechos, &ronda),
            vec![
                "Claude (Investigación): la conversación tuvo 4 mensajes de la persona; el registro guarda el que pegó la app y la última respuesta.".to_string(),
                "Claude (Investigación): la respuesta traía un archivo o un enlace de descarga.".to_string(),
                "Mistral (Investigación): la respuesta traía un archivo o un enlace de descarga.".to_string(),
            ]
        );
        assert!(seccion_avisos(&hechos, &Texto::from("otra")).is_empty());
    }

    // PART-032 (D52.3, A6): «Lo que se pegó» dice cuánto se pegó, las veces repetidas y el archivo que no cabe.
    #[test]
    fn lo_que_se_pego_dice_tamanos_repetidos_y_archivos_que_no_caben() {
        let ronda = Texto::from("r1");
        let pegado = |etapa: &str, p: &str, rep: bool, texto: i64, archivo: Option<i64>| {
            Hecho::nuevo(
                "pegado",
                &[
                    ("rondaId", Valor::Texto("r1".into())),
                    ("etapa", Valor::Texto(etapa.into())),
                    ("proveedorId", Valor::Texto(p.into())),
                    ("repetido", Valor::Bool(rep)),
                    ("bytesTexto", Valor::Entero(texto)),
                    ("bytesArchivo", archivo.map_or(Valor::Nulo, Valor::Entero)),
                ],
            )
            .unwrap()
        };
        assert_eq!(seccion_pegados(&[], &ronda, datos::SPECS_JSON), None);
        let hechos = vec![
            pegado("investigacion", "chatgpt", false, 25, None),
            pegado("investigacion", "gemini", false, 25, None),
            pegado("investigacion", "claude", false, 30, None),
            pegado("investigacion", "claude", true, 30, None),
            pegado("redaccion", "deepseek", false, 200, Some(120000)),
            pegado("redaccion", "deepseek", true, 200, Some(120000)),
            pegado("redaccion", "deepseek", true, 200, Some(120000)),
        ];
        let s = seccion_pegados(&hechos, &ronda, datos::SPECS_JSON).unwrap();
        assert_eq!(
            s,
            [
                "**Lo que se pegó**",
                "Investigación: texto de 25 a 30 B en ChatGPT, Gemini y Claude.",
                "Redacción: texto de 200 B en DeepSeek.",
                "Redacción: archivo de 120000 B en DeepSeek.",
                "Se volvió a pegar en Claude (Investigación): 1 vez.",
                "Se volvió a pegar en DeepSeek (Redacción): 2 veces.",
                "El archivo de Redacción supera lo que lee DeepSeek (unos 90 KB): pudo leer solo una parte.",
            ]
            .join("\n\n")
        );
        // Los de otra ronda no cuentan.
        assert_eq!(
            seccion_pegados(&hechos, &Texto::from("r2"), datos::SPECS_JSON),
            None
        );
    }

    // PART-043 (B6): lo capturado en una etapa sin un hecho «pegado» de esa etapa se dice como pegado a mano.
    #[test]
    fn lo_que_se_pego_dice_los_pegados_a_mano() {
        let ronda = Texto::from("r1");
        let pegado = |etapa: &str, p: &str| {
            Hecho::nuevo(
                "pegado",
                &[
                    ("rondaId", Valor::Texto("r1".into())),
                    ("etapa", Valor::Texto(etapa.into())),
                    ("proveedorId", Valor::Texto(p.into())),
                    ("repetido", Valor::Bool(false)),
                    ("bytesTexto", Valor::Entero(25)),
                    ("bytesArchivo", Valor::Nulo),
                ],
            )
            .unwrap()
        };
        let captura = |tipo: &str, campo: &str, p: &str| {
            Hecho::nuevo(
                tipo,
                &[
                    ("rondaId", Valor::Texto("r1".into())),
                    (campo, Valor::Texto(p.into())),
                ],
            )
            .unwrap()
        };
        // Investigación: ChatGPT con pegado y capturado; Gemini y Claude capturados sin pegado. Verificación: Qwen con
        // pegado y capturado, DeepSeek solo capturado.
        let hechos = vec![
            pegado("investigacion", "chatgpt"),
            captura("respuesta", "proveedorId", "chatgpt"),
            captura("respuesta", "proveedorId", "gemini"),
            captura("respuesta", "proveedorId", "claude"),
            pegado("verificacion", "qwen"),
            captura("salida-verificador", "verificadorId", "qwen"),
            captura("salida-verificador", "verificadorId", "deepseek"),
        ];
        let s = seccion_pegados(&hechos, &ronda, datos::SPECS_JSON).unwrap();
        assert_eq!(
            s,
            [
                "**Lo que se pegó**",
                "Investigación: texto de 25 B en ChatGPT.",
                "Verificación: texto de 25 B en Qwen.",
                "Pegado a mano en Investigación: Gemini y Claude. La app no registró ese pegado.",
                "Pegado a mano en Verificación: DeepSeek. La app no registró ese pegado.",
            ]
            .join("\n\n")
        );
        // Una etapa con su hecho «pegado» no lleva la línea.
        let todos = vec![
            pegado("investigacion", "chatgpt"),
            captura("respuesta", "proveedorId", "chatgpt"),
        ];
        let s = seccion_pegados(&todos, &ronda, datos::SPECS_JSON).unwrap();
        assert!(!s.contains("Pegado a mano"), "{s}");
        // Solo capturas, sin ningún pegado: la sección existe y dice todo a mano.
        let a_mano = vec![captura("respuesta", "proveedorId", "kimi")];
        assert_eq!(
            seccion_pegados(&a_mano, &ronda, datos::SPECS_JSON).unwrap(),
            "**Lo que se pegó**\n\nPegado a mano en Investigación: Kimi. La app no registró ese pegado."
        );
    }

    // PART-036 (A5): un pegado que no se anota no corta a los demás.
    #[test]
    fn un_pegado_que_no_se_anota_no_corta_a_los_demas() {
        let c = Carpeta::nueva("pegados-sin-anotar");
        let mut p = nueva_puerta(&c.0);
        p.abrir_ronda("¿Pregunta de prueba?").unwrap();
        registrar_intentos9(&mut p);
        let ruta = registro::ruta_archivo(&c.0, p.conversacion_actual().unwrap());
        // El segundo pegado encuentra el registro de solo lectura; el tercero, ya no.
        let mut llamadas = 0u64;
        p.nuevo_id = Box::new(move || {
            llamadas += 1;
            let mut permisos = fs::metadata(&ruta).unwrap().permissions();
            permisos.set_readonly(llamadas == 2);
            fs::set_permissions(&ruta, permisos).unwrap();
            format!("00000000-0000-4000-8000-{:012}", 900 + llamadas)
        });
        let texto = Texto::from("¿Pregunta de prueba? ñ");
        let fallos = p.registrar_pegados_de_la_pregunta(&["chatgpt", "gemini", "claude"], &texto);
        assert_eq!(fallos.len(), 1, "falla solo el segundo: {fallos:?}");
        assert_eq!(fallos[0].0, "gemini");
        let anotados: Vec<String> = hechos_de(&c.0, &p)
            .iter()
            .filter(|h| h.tipo() == "pegado")
            .filter_map(|h| h.texto("proveedorId").and_then(Texto::como_str))
            .map(String::from)
            .collect();
        assert_eq!(anotados, ["chatgpt", "claude"]);
    }

    // PART-036 (A6): «Lo que se pegó» usa las specs en uso, no las del ejecutable.
    #[test]
    fn lo_que_se_pego_usa_las_specs_en_uso() {
        let c = Carpeta::nueva("pegados-specs-en-uso");
        let mut p = nueva_puerta(&c.0);
        let ronda = Texto::from("r1");
        let pegado = Hecho::nuevo(
            "pegado",
            &[
                ("id", Valor::Texto("x".into())),
                ("rondaId", Valor::Texto(ronda.clone())),
                ("etapa", Valor::Texto("redaccion".into())),
                ("proveedorId", Valor::Texto("deepseek".into())),
                ("repetido", Valor::Bool(false)),
                ("bytesTexto", Valor::Entero(200)),
                ("bytesArchivo", Valor::Entero(120000)),
            ],
        )
        .unwrap();
        let con = |p: &Puerta| {
            p.pegados_del_informe(std::slice::from_ref(&pegado), &ronda)
                .unwrap()
        };
        assert!(con(&p).contains("(unos 90 KB)"), "{}", con(&p));
        let otras = datos::SPECS_JSON.replacen(
            "\"limiteArchivoBytes\": 90000",
            "\"limiteArchivoBytes\": 50000",
            1,
        );
        assert_ne!(
            otras,
            datos::SPECS_JSON,
            "la spec de deepseek trae su límite"
        );
        p.usar_specs(otras);
        assert!(con(&p).contains("(unos 50 KB)"), "{}", con(&p));
    }

    // PART-058 (AC7, T7): «Lo que se pegó» dice qué archivos de las respuestas recibió cada grupo de destinos.
    #[test]
    fn lo_que_se_pego_dice_los_archivos_de_las_respuestas_por_grupo_de_destinos() {
        let ronda = Texto::from("r1");
        let pegado = |etapa: &str, p: &str, adjuntos: &[&str]| {
            let lista = adjuntos
                .iter()
                .map(|n| {
                    Valor::Objeto(vec![
                        ("nombre".into(), Valor::Texto((*n).into())),
                        ("sha256".into(), Valor::Texto("ab".repeat(32).into())),
                    ])
                })
                .collect();
            Hecho::nuevo(
                "pegado",
                &[
                    ("rondaId", Valor::Texto("r1".into())),
                    ("etapa", Valor::Texto(etapa.into())),
                    ("proveedorId", Valor::Texto(p.into())),
                    ("bytesTexto", Valor::Entero(10)),
                    (
                        "adjuntos",
                        if adjuntos.is_empty() {
                            Valor::Nulo
                        } else {
                            Valor::Lista(lista)
                        },
                    ),
                ],
            )
            .unwrap()
        };
        let hechos = vec![
            pegado("revision-pares", "chatgpt", &["P2-1.png"]),
            pegado("revision-pares", "gemini", &["P1-1.png"]),
            pegado("verificacion", "qwen", &["P7-1.png", "P7-3.md"]),
            pegado("verificacion", "deepseek", &["P7-1.png", "P7-3.md"]),
            pegado("verificacion", "perplexity", &[]),
        ];
        let s = seccion_pegados(&hechos, &ronda, datos::SPECS_JSON).unwrap();
        assert_eq!(
            s,
            [
                "**Lo que se pegó**",
                "Revisión de pares: texto de 10 B en ChatGPT y Gemini.",
                "Revisión de pares: archivos de las respuestas P2-1.png en ChatGPT.",
                "Revisión de pares: archivos de las respuestas P1-1.png en Gemini.",
                "Verificación: texto de 10 B en Qwen, DeepSeek y Perplexity.",
                "Verificación: archivos de las respuestas P7-1.png y P7-3.md en Qwen y DeepSeek.",
            ]
            .join("\n\n")
        );
    }

    // PART-058 (AC7b, T7): «Lo que se pegó» dice qué archivos no pasaron en cada etapa, agrupados por motivo.
    #[test]
    fn lo_que_se_pego_dice_los_archivos_que_no_pasaron_por_motivo() {
        let ronda = Texto::from("r1");
        let pegado = |etapa: &str, p: &str, no: &[(&str, &str)]| {
            let lista = no
                .iter()
                .map(|(n, m)| {
                    Valor::Objeto(vec![
                        ("nombre".into(), Valor::Texto((*n).into())),
                        ("motivo".into(), Valor::Texto((*m).into())),
                    ])
                })
                .collect();
            Hecho::nuevo(
                "pegado",
                &[
                    ("rondaId", Valor::Texto("r1".into())),
                    ("etapa", Valor::Texto(etapa.into())),
                    ("proveedorId", Valor::Texto(p.into())),
                    ("bytesTexto", Valor::Entero(10)),
                    (
                        "noPasaron",
                        if no.is_empty() {
                            Valor::Nulo
                        } else {
                            Valor::Lista(lista)
                        },
                    ),
                ],
            )
            .unwrap()
        };
        let hechos = vec![
            pegado(
                "revision-pares",
                "chatgpt",
                &[("P7-2.pdf", "nombra a un proveedor")],
            ),
            pegado(
                "revision-pares",
                "gemini",
                &[("P7-2.pdf", "nombra a un proveedor")],
            ),
            pegado(
                "verificacion",
                "perplexity",
                &[("P7-1.png", "pasó el tope"), ("P7-3.md", "pasó el tope")],
            ),
            pegado(
                "verificacion",
                "qwen",
                &[("P7-2.pdf", "nombra a un proveedor")],
            ),
        ];
        let s = seccion_pegados(&hechos, &ronda, datos::SPECS_JSON).unwrap();
        assert_eq!(
            s,
            [
                "**Lo que se pegó**",
                "Revisión de pares: texto de 10 B en ChatGPT y Gemini.",
                "Revisión de pares: no pasó P7-2.pdf: nombra a un proveedor.",
                "Verificación: texto de 10 B en Perplexity y Qwen.",
                "Verificación: no pasaron P7-1.png y P7-3.md: pasó el tope.",
                "Verificación: no pasó P7-2.pdf: nombra a un proveedor.",
            ]
            .join("\n\n")
        );
    }

    // PART-053 (AC7): el pegado lleva los archivos de las respuestas con el sha256 de su copia; sin ellos, nada.
    #[test]
    fn el_pegado_lleva_sus_adjuntos_con_nombre_y_sha256() {
        let c = Carpeta::nueva("pegado-adjuntos");
        let mut p = nueva_puerta(&c.0);
        p.abrir_ronda("¿Pregunta de prueba?").unwrap();
        let t = Texto::from("prompt");
        p.registrar_pegado("integracion", "glm", &t, None, false)
            .unwrap();
        let adjuntos = [
            ("P1-1.png".to_string(), "ab".repeat(32)),
            ("P3-2.pdf".to_string(), "cd".repeat(32)),
        ];
        p.registrar_pegado_con_adjuntos("integracion", "glm", &t, None, true, &adjuntos, &[])
            .unwrap();
        // PART-058 (AC7b): el que no pasó va en «noPasaron» con su motivo; sin ninguno, el campo no se escribe.
        let no = [("P2-1.pdf".to_string(), "nombra a un proveedor".to_string())];
        p.registrar_pegado_con_adjuntos("integracion", "glm", &t, None, true, &[], &no)
            .unwrap();
        let lineas = lineas_de(&c.0, &p);
        let pegados: Vec<&String> = lineas
            .iter()
            .filter(|l| l.contains("\"tipo\":\"pegado\""))
            .collect();
        assert!(!pegados[0].contains("adjuntos"), "{}", pegados[0]);
        assert!(!pegados[1].contains("noPasaron"), "{}", pegados[1]);
        assert!(
            pegados[2].ends_with(
                ",\"noPasaron\":[{\"nombre\":\"P2-1.pdf\",\"motivo\":\"nombra a un proveedor\"}]}"
            ),
            "{}",
            pegados[2]
        );
        assert!(
            pegados[1].contains(&format!(
                "\"adjuntos\":[{{\"nombre\":\"P1-1.png\",\"sha256\":\"{}\"}},{{\"nombre\":\"P3-2.pdf\",\"sha256\":\"{}\"}}]",
                "ab".repeat(32),
                "cd".repeat(32)
            )),
            "{}",
            pegados[1]
        );
        // El registro se vuelve a leer con el campo nuevo.
        assert_eq!(
            hechos_de(&c.0, &p)
                .iter()
                .filter(|h| h.tipo() == "pegado")
                .count(),
            3
        );
    }

    // PART-032 (D52.3, A4): el último pegado de la etapa, si es posterior a la última captura, quita el «capturado».
    #[test]
    fn pegado_posterior_a_la_captura_quita_el_capturado_en_la_investigacion() {
        let c = Carpeta::nueva("pegado-investigacion");
        let mut p = nueva_puerta(&c.0);
        p.abrir_ronda("¿Pregunta de prueba?").unwrap();
        registrar_intentos9(&mut p);
        let texto = Texto::from("¿Pregunta de prueba? ñ");
        p.registrar_pegado("investigacion", "chatgpt", &texto, None, false)
            .unwrap();
        let solo_chatgpt: Vec<Lectura> = lecturas9()
            .into_iter()
            .filter(|l| l.id == "chatgpt")
            .collect();
        p.registrar_capturas(&solo_chatgpt, &contexto9).unwrap();
        let estado = |p: &mut Puerta| p.estado_de_panel("chatgpt").unwrap();
        assert_eq!(
            estado(&mut p),
            "capturado",
            "el primer pegado es anterior a la captura"
        );
        let antes = lineas_de(&c.0, &p);
        p.registrar_pegado("investigacion", "chatgpt", &texto, None, true)
            .unwrap();
        let despues = lineas_de(&c.0, &p);
        assert_eq!(
            &despues[..antes.len()],
            &antes[..],
            "el prefijo del registro queda igual"
        );
        assert_eq!(despues.len(), antes.len() + 1);
        assert_eq!(estado(&mut p), "pegado");
        assert_eq!(estado(&mut p), "pegado");
        p.registrar_capturas(&solo_chatgpt, &contexto9).unwrap();
        assert_eq!(estado(&mut p), "capturado", "una captura nueva lo devuelve");
        let hechos = hechos_de(&c.0, &p);
        let pegados: Vec<&Hecho> = de_tipo(&hechos, "pegado").collect();
        assert_eq!(pegados.len(), 2);
        assert_eq!(pegados[0].valor("repetido"), &Valor::Bool(false));
        assert_eq!(pegados[1].valor("repetido"), &Valor::Bool(true));
        assert_eq!(s(pegados[1], "etapa"), Some("investigacion"));
        assert_eq!(s(pegados[1], "proveedorId"), Some("chatgpt"));
        assert_eq!(
            pegados[1].entero("bytesTexto"),
            Some(texto.para_mostrar().len() as i64)
        );
        assert!(
            !String::from_utf8(pegados[1].a_linea())
                .unwrap()
                .contains("bytesArchivo")
        );
    }

    // Un pegado repetido en la misma etapa se marca solo, aunque quien llama no lo diga.
    #[test]
    fn el_segundo_pegado_de_un_panel_en_la_etapa_es_repetido() {
        let c = Carpeta::nueva("pegado-repetido");
        let mut p = nueva_puerta(&c.0);
        p.abrir_ronda("¿Pregunta?").unwrap();
        let t = Texto::from("hola");
        p.registrar_pegado("investigacion", "chatgpt", &t, None, false)
            .unwrap();
        p.registrar_pegado("investigacion", "chatgpt", &t, None, false)
            .unwrap();
        p.registrar_pegado("investigacion", "gemini", &t, None, false)
            .unwrap();
        let hechos = hechos_de(&c.0, &p);
        let r: Vec<(String, bool)> = de_tipo(&hechos, "pegado")
            .map(|h| {
                (
                    s(h, "proveedorId").unwrap().to_string(),
                    h.valor("repetido") == &Valor::Bool(true),
                )
            })
            .collect();
        assert_eq!(
            r,
            vec![
                ("chatgpt".into(), false),
                ("chatgpt".into(), true),
                ("gemini".into(), false)
            ]
        );
    }

    #[test]
    fn pegado_posterior_a_la_captura_quita_el_capturado_en_la_revision_pares() {
        let c = Carpeta::nueva("pegado-revision-pares");
        let mut p = nueva_puerta(&c.0);
        let lotes = json_de("LotesRevisionPares");
        p.abrir_ronda(pregunta_revision_pares()).unwrap();
        p.registrar_capturas(&lote(&lotes, "investigacion"), &confirmada)
            .unwrap();
        for op in pool_puerta() {
            let o = p.armar_revision_pares(&op, false).unwrap();
            p.revision_pares_pegada(&o);
            p.registrar_pegado(
                "revision-pares",
                &op,
                &o.texto,
                o.cuerpo_archivo.as_ref(),
                false,
            )
            .unwrap();
        }
        p.registrar_capturas(&lote(&lotes, "investigadores1"), &confirmada)
            .unwrap();
        let estado = |p: &mut Puerta| p.estado_de_panel("chatgpt").unwrap();
        assert_eq!(p.paso_siguiente().unwrap().etapa, "revision-pares");
        assert_eq!(estado(&mut p), "capturado");
        // Volver a pegar: la Puerta olvida el pegado anterior y el nuevo es posterior a la captura.
        p.olvidar_pegado("revision-pares", Some("chatgpt"));
        assert_eq!(
            estado(&mut p),
            "capturado",
            "olvidar no cambia lo capturado"
        );
        let o = p.armar_revision_pares("chatgpt", false).unwrap();
        p.revision_pares_pegada(&o);
        p.registrar_pegado(
            "revision-pares",
            "chatgpt",
            &o.texto,
            o.cuerpo_archivo.as_ref(),
            true,
        )
        .unwrap();
        assert_eq!(estado(&mut p), "pegado");
        assert_eq!(estado(&mut p), "pegado");
        let hechos = hechos_de(&c.0, &p);
        let ultimo = de_tipo(&hechos, "pegado")
            .filter(|h| s(h, "proveedorId") == Some("chatgpt"))
            .last()
            .unwrap();
        assert_eq!(ultimo.valor("repetido"), &Valor::Bool(true));
        // Sin archivo (por texto) no hay bytesArchivo ni sha256Archivo.
        assert!(o.cuerpo_archivo.is_none());
        assert!(
            !String::from_utf8(ultimo.a_linea())
                .unwrap()
                .contains("sha256Archivo")
        );
    }

    #[test]
    fn la_fase_de_captura_es_la_investigacion_hasta_armar_la_revision_de_pares() {
        // PART-059 (AC3): antes del sello, capturar a un investigador recaptura su respuesta.
        let c = Carpeta::nueva("fase-de-captura");
        let mut p = con_investigacion(&c.0, "¿Pregunta de prueba?");
        let etapa = p.paso_siguiente().unwrap().etapa;
        assert_eq!(etapa, "revision-pares");
        assert_eq!(p.fase_de_captura(etapa).unwrap(), "investigacion");
        p.armar_revision_pares("chatgpt", false).unwrap();
        assert_eq!(p.fase_de_captura(etapa).unwrap(), "revision-pares");
    }

    #[test]
    fn cada_verificador_se_captura_solo_y_la_redaccion_espera_a_todos() {
        // PART-059 (AC2): capturar un verificador registra solo su salida; el otro sigue pegado, sin
        // ErrorCaptura, y la redacción espera a que estén todos.
        let c = Carpeta::nueva("verificador-solo");
        let (mut p, lotes) = ronda_hasta_la_integracion(&c.0);
        let prompt = p.armar_prompt_integrador().unwrap();
        p.integrador_pegado(prompt);
        p.registrar_capturas(&lote(&lotes, "integradorCorto"), &confirmada)
            .unwrap();
        p.recapturar(
            "integrador",
            &lectura(registro::pruebas::campo(&lotes, "integradorCompleto")),
        )
        .unwrap();
        let prompt = p.armar_prompt_verificador().unwrap();
        p.verificador_pegado(prompt);
        let todos = lote(&lotes, "verificador");
        assert_eq!(todos.len(), 2);
        let (primero, segundo) = (todos[0].id.clone(), todos[1].id.clone());
        p.registrar_capturas(&todos[..1], &confirmada).unwrap();
        assert_eq!(p.paso_siguiente().unwrap().etapa, "verificacion");
        assert_eq!(p.estado_de_panel(&primero).unwrap(), "capturado");
        assert_eq!(p.estado_de_panel(&segundo).unwrap(), "pegado");
        let hechos = hechos_de(&c.0, &p);
        assert!(
            de_tipo(&hechos, "error-captura")
                .all(|h| s(h, "proveedorId") != Some(segundo.as_str()))
        );
        p.registrar_capturas(&todos[1..], &confirmada).unwrap();
        assert_eq!(p.paso_siguiente().unwrap().etapa, "redaccion");
    }

    #[test]
    fn volver_a_pegar_en_la_verificacion_y_la_redaccion_sigue_el_registro() {
        let c = Carpeta::nueva("pegado-roles");
        let (mut p, lotes) = ronda_hasta_la_integracion(&c.0);
        let prompt = p.armar_prompt_integrador().unwrap();
        p.integrador_pegado(prompt.clone());
        p.registrar_pegado("integracion", "deepseek", &prompt, None, false)
            .unwrap();
        assert_eq!(p.estado_de_panel("deepseek").unwrap(), "pegado");
        p.olvidar_pegado("integracion", None);
        assert_eq!(
            p.estado_de_panel("deepseek").unwrap(),
            "por-pegar",
            "sin captura, olvidar deja el panel por pegar"
        );
        p.registrar_pegado("integracion", "deepseek", &prompt, None, true)
            .unwrap();
        p.integrador_pegado(prompt.clone());
        p.registrar_capturas(&lote(&lotes, "integradorCorto"), &confirmada)
            .unwrap();
        p.recapturar(
            "integrador",
            &lectura(registro::pruebas::campo(&lotes, "integradorCompleto")),
        )
        .unwrap();
        // Verificación: qwen capturó; el pegado nuevo es posterior.
        let prompt = p.armar_prompt_verificador().unwrap();
        p.verificador_pegado(prompt.clone());
        p.registrar_pegado("verificacion", "qwen", &prompt, None, false)
            .unwrap();
        p.registrar_pegado("verificacion", "deepseek", &prompt, None, false)
            .unwrap();
        assert_eq!(p.paso_siguiente().unwrap().etapa, "verificacion");
        // El prompt es uno para los dos: olvidar uno solo no le quita el pegado al otro (si el nuevo pegado falla).
        p.olvidar_pegado("verificacion", Some("qwen"));
        assert_eq!(p.estado_de_panel("deepseek").unwrap(), "capturado");
        p.olvidar_pegado("verificacion", None);
        assert_eq!(p.estado_de_panel("qwen").unwrap(), "por-pegar");
        p.registrar_pegado("verificacion", "qwen", &prompt, None, true)
            .unwrap();
        p.verificador_pegado(prompt.clone());
        assert_eq!(p.estado_de_panel("qwen").unwrap(), "pegado");
        assert_eq!(p.estado_de_panel("qwen").unwrap(), "pegado");
        let todos = lote(&lotes, "verificador");
        p.registrar_capturas(&todos, &confirmada).unwrap();
        // Redacción: pegada, olvidada y vuelta a pegar con archivo.
        let redactor = p.armar_redactor().unwrap();
        p.redactor_pegado(&redactor);
        p.registrar_pegado(
            "redaccion",
            "deepseek",
            &redactor.prompt,
            Some(&redactor.cuerpo_archivo),
            false,
        )
        .unwrap();
        assert_eq!(p.paso_siguiente().unwrap().etapa, "redaccion");
        assert_eq!(p.estado_de_panel("deepseek").unwrap(), "pegado");
        p.olvidar_pegado("redaccion", None);
        assert_eq!(p.estado_de_panel("deepseek").unwrap(), "por-pegar");
        p.redactor_pegado(&redactor);
        p.registrar_pegado(
            "redaccion",
            "deepseek",
            &redactor.prompt,
            Some(&redactor.cuerpo_archivo),
            true,
        )
        .unwrap();
        assert_eq!(p.estado_de_panel("deepseek").unwrap(), "pegado");
        let hechos = hechos_de(&c.0, &p);
        let ultimo = de_tipo(&hechos, "pegado").last().unwrap();
        let cuerpo = redactor.cuerpo_archivo.para_mostrar().into_owned();
        assert_eq!(ultimo.entero("bytesArchivo"), Some(cuerpo.len() as i64));
        let sha: String = {
            use sha2::{Digest, Sha256};
            Sha256::digest(cuerpo.as_bytes())
                .iter()
                .map(|x| format!("{x:02x}"))
                .collect()
        };
        assert_eq!(s(ultimo, "sha256Archivo"), Some(sha.as_str()));
        assert_eq!(
            ultimo.entero("bytesTexto"),
            Some(redactor.prompt.para_mostrar().len() as i64)
        );
    }

    // Caso de falla de PART-007: sin las respuestas del pool la revisión de pares se niega, no escribe y el paso sigue en capturar.
    #[test]
    fn ronda_sin_las_respuestas_del_pool_la_revision_pares_se_niega() {
        let c = Carpeta::nueva("sin-pool");
        let mut p = nueva_puerta(&c.0);
        p.abrir_ronda("¿Pregunta?").unwrap();
        p.registrar_capturas(&[x400("chatgpt")], &confirmada)
            .unwrap();
        let antes = lineas_de(&c.0, &p);
        let e = p
            .armar_revision_pares("chatgpt", false)
            .unwrap_err()
            .to_string();
        assert!(
            e.starts_with("faltan respuestas capturadas en esta ronda: gemini, claude"),
            "{e}"
        );
        assert_eq!(lineas_de(&c.0, &p), antes, "no se escribió nada");
        assert_eq!(p.paso_siguiente().unwrap().accion, "capturar");
    }

    #[test]
    fn ronda_el_umbral_de_lectura_es_el_de_la_unity() {
        assert_eq!(UMBRAL_LECTURA_MINIMO, 20);
    }

    // La corrida simulada: nueve lecturas dejan los mismos hechos, byte a byte, que la Unity.
    #[test]
    fn ronda_la_corrida_de_nueve_lecturas_deja_los_mismos_hechos_que_la_unity() {
        let c = Carpeta::nueva("corrida-nueve");
        let mut p = nueva_puerta(&c.0);
        p.abrir_ronda("¿Pregunta de prueba?").unwrap();
        registrar_intentos9(&mut p);
        let (etapa, aviso) = p.registrar_capturas(&lecturas9(), &contexto9).unwrap();
        p.declarar_pregunta("Pregunta declarada de verdad").unwrap();
        let esperadas = strs_del_vector("CorridaLineas");
        let escritas = lineas_de(&c.0, &p);
        assert_eq!(escritas.len(), esperadas.len());
        for (i, (a, b)) in escritas.iter().zip(&esperadas).enumerate() {
            assert_eq!(a, b, "línea {i}");
        }
        let vector = |n| registro::pruebas::str_de(&crate::json::vector(n)).to_string();
        assert_eq!(etapa, vector("CorridaEtapa"));
        assert_eq!(aviso, vector("CorridaAviso"));
        let hechos = hechos_de(&c.0, &p);
        let mut conteo = std::collections::BTreeMap::new();
        for h in &hechos {
            *conteo.entry(h.tipo().to_string()).or_insert(0) += 1;
        }
        let esperado: std::collections::BTreeMap<String, i32> = [
            ("conversacion", 1),
            ("ronda", 1),
            ("condicion-proveedores-cargados", 1),
            ("intento", 9),
            ("respuesta", 9),
            ("cita", 2),
            ("error-captura", 2),
            ("pregunta-declarada", 1),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        assert_eq!(conteo, esperado);
    }

    // Capturar sin haber enviado: se guarda en una ronda con el marcador y la pregunta declarada pasa a ser la efectiva.
    #[test]
    fn ronda_sin_abrir_la_captura_abre_una_con_el_marcador_y_la_pregunta_se_declara() {
        let c = Carpeta::nueva("sin-ronda");
        let mut p = nueva_puerta(&c.0);
        p.registrar_capturas(&[x400("chatgpt")], &indeterminada)
            .unwrap();
        let hechos = hechos_de(&c.0, &p);
        let rondas: Vec<&Hecho> = de_tipo(&hechos, "ronda").collect();
        assert_eq!(rondas.len(), 1);
        assert_eq!(s(rondas[0], "prompt"), Some(PROMPT_SIN_RONDA));
        assert_eq!(
            dominio::pregunta_efectiva_de_ronda(&hechos, rondas[0]),
            None
        );

        p.declarar_pregunta("La pregunta real").unwrap();
        let hechos = hechos_de(&c.0, &p);
        let ronda = de_tipo(&hechos, "ronda").next().unwrap();
        assert_eq!(
            dominio::pregunta_efectiva_de_ronda(&hechos, ronda).and_then(Texto::como_str),
            Some("La pregunta real")
        );
    }

    // REG-016: abandonar vuelve a la Pregunta y olvida lo pegado; la ronda nueva no hereda prompts.
    #[test]
    fn ronda_abandonada_olvida_los_prompts_pegados() {
        let c = Carpeta::nueva("abandonar-prompts");
        let (mut p, _) = ronda_hasta_la_integracion(&c.0);
        let prompt = p.armar_prompt_integrador().unwrap();
        p.integrador_pegado(prompt);
        assert_eq!(p.paso_siguiente().unwrap().accion, "capturar");
        p.abandonar_ronda();
        assert_eq!(p.paso_siguiente().unwrap().accion, "pegar-pregunta");
        assert!(p.prompt_investigador.is_empty());
        assert_eq!(
            (
                &p.prompt_integrador,
                &p.prompt_verificador,
                &p.prompt_redactor,
                &p.marcas_redactor,
                &p.sello_verificaciones
            ),
            (&None, &None, &None, &None, &None)
        );
    }

    // RON-015: el nombre visible de los diez conocidos; un id sin entrada sale con la inicial en mayúscula.
    #[test]
    fn ronda_el_nombre_visible_de_los_diez_conocidos() {
        let nombres: Vec<String> = crate::revision_pares::CONOCIDOS
            .iter()
            .map(|id| dominio::nombre_proveedor(id))
            .collect();
        assert_eq!(
            nombres,
            [
                "ChatGPT",
                "Gemini",
                "Claude",
                "Grok",
                "Mistral",
                "GLM",
                "Kimi",
                "Qwen",
                "DeepSeek",
                "Perplexity"
            ]
        );
        assert_eq!(dominio::nombre_proveedor("minimax"), "MiniMax");
    }

    /// La ronda hasta la redacción: integrador y verificadores capturados, el redactor sin pegar.
    fn ronda_hasta_la_redaccion(c: &Path) -> Puerta {
        let (mut p, lotes) = ronda_hasta_la_integracion(c);
        let prompt = p.armar_prompt_integrador().unwrap();
        p.integrador_pegado(prompt);
        p.registrar_capturas(
            &[lectura(registro::pruebas::campo(
                &lotes,
                "integradorCompleto",
            ))],
            &confirmada,
        )
        .unwrap();
        let prompt = p.armar_prompt_verificador().unwrap();
        p.verificador_pegado(prompt);
        p.registrar_capturas(&lote(&lotes, "verificador"), &confirmada)
            .unwrap();
        p
    }

    /// La app reabierta: otra Puerta sobre el mismo registro, sin nada pegado en este proceso.
    fn reabierta(c: &Path) -> Puerta {
        let mut q = puerta_con_ids_desde(c, 1000);
        q.restaurar_ronda_activa();
        q
    }

    // RED-005 y ARR-003: reabierta la app, la ronda vuelve con su etapa y el redactor usa las marcas,
    // el prompt y el sello de la redacción anterior; sin redacción anterior quedan vacíos.
    #[test]
    fn ronda_reabierta_retoma_su_etapa_y_el_redactor_usa_las_marcas_anteriores() {
        let redactor = || lectura(&json_de("LecturaRedactorRevisionPares"));
        let campos = |h: &Hecho| {
            [
                "marcaPrimera",
                "marcaUltima",
                "promptCompleto",
                "selloVerificaciones",
            ]
            .map(|k| h.valor(k).clone())
        };

        let c = Carpeta::nueva("reabierta-con-marcas");
        let mut p = ronda_hasta_la_redaccion(&c.0);
        let archivo = p.armar_redactor().unwrap();
        p.redactor_pegado(&archivo);
        p.registrar_capturas(&[redactor()], &confirmada).unwrap();
        let mut q = reabierta(&c.0);
        assert_eq!(q.ronda_actual(), p.ronda_actual());
        let paso = q.paso_siguiente().unwrap();
        assert_eq!((paso.etapa, paso.accion), ("informe", "armar-informe"));
        q.registrar_capturas(&[redactor()], &confirmada).unwrap();
        let hechos = hechos_de(&c.0, &q);
        let r: Vec<&Hecho> = de_tipo(&hechos, "respuesta-redactor").collect();
        assert_eq!(r.len(), 2);
        assert_eq!(campos(r[1]), campos(r[0]));
        assert!(s(r[0], "marcaUltima").is_some_and(|m| !m.is_empty()));

        let c = Carpeta::nueva("reabierta-sin-marcas");
        drop(ronda_hasta_la_redaccion(&c.0));
        let mut q = reabierta(&c.0);
        let paso = q.paso_siguiente().unwrap();
        assert_eq!((paso.etapa, paso.accion), ("redaccion", "pegar-redactor"));
        q.registrar_capturas(&[redactor()], &confirmada).unwrap();
        let hechos = hechos_de(&c.0, &q);
        let r = de_tipo(&hechos, "respuesta-redactor").next().unwrap();
        assert_eq!(
            campos(r),
            [
                Valor::Nulo,
                Valor::Nulo,
                Valor::Texto(PROMPT_NO_DISPONIBLE.into()),
                Valor::Nulo
            ]
        );
    }

    // RON-016: una pregunta declarada en blanco no se escribe; un surrogate suelto no es blanco.
    #[test]
    fn ronda_la_pregunta_declarada_en_blanco_no_se_escribe() {
        let c = Carpeta::nueva("declarar-blanco");
        let mut p = nueva_puerta(&c.0);
        p.abrir_ronda("¿Pregunta?").unwrap();
        let antes = lineas_de(&c.0, &p);
        for blanco in ["", "  \n\t\u{3000}"] {
            assert_eq!(
                crate::ronda::declarar(&mut p, &blanco.into()).unwrap(),
                Err(crate::ronda::DECLARADA_VACIA)
            );
        }
        assert_eq!(lineas_de(&c.0, &p), antes, "no se escribió nada");
        let suelto = Texto::desde_utf16(&[0x20, 0xD800]);
        assert_eq!(
            crate::ronda::declarar(&mut p, &suelto).unwrap(),
            Ok(crate::ronda::DECLARADA)
        );
        let hechos = hechos_de(&c.0, &p);
        let declarada = de_tipo(&hechos, "pregunta-declarada").next().unwrap();
        assert_eq!(declarada.texto("texto"), Some(&suelto));
    }

    #[test]
    fn ronda_declarar_sin_ronda_abierta_se_niega() {
        let c = Carpeta::nueva("declarar-sin-ronda");
        assert!(nueva_puerta(&c.0).declarar_pregunta("x").is_err());
    }

    /// PART-022, R18: cada mensaje de usuario se compara con la pregunta pegada, solo letras y cifras.
    #[test]
    fn captura_el_aviso_de_prompts_compara_cada_mensaje_con_la_pregunta() {
        let q = Texto::from("¿Qué dice la evidencia sobre la dosis?");
        let con = |m: &[(&str, &str)], etapa: &str| {
            let t: Vec<(String, Texto)> = m
                .iter()
                .map(|(i, t)| (i.to_string(), Texto::from(*t)))
                .collect();
            aviso_prompts_de_captura(
                t.iter().map(|(i, t)| (i.as_str(), Some(t))),
                Some(&q),
                etapa,
            )
        };
        // Con prefijo, sufijo y saltos aplanados coincide.
        assert!(
            con(
                &[
                    (
                        "chatgpt",
                        "Tú dijiste: ¿Qué dice la evidencia sobre la dosis?"
                    ),
                    (
                        "kimi",
                        "¿Qué dice la evidencia
sobre la dosis? Mostrar más"
                    ),
                ],
                "investigacion"
            )
            .starts_with("Prompt de usuario: coincide en los 2")
        );
        // Un fragmento corto o cortado a la mitad no coincide: justo lo que el aviso debe detectar.
        assert!(
            con(&[("chatgpt", "Qué dice"), ("kimi", "Tú")], "investigacion")
                .starts_with("⚠ El mensaje enviado en")
        );
        // Con texto distinto no: nombra al proveedor.
        let aviso = con(
            &[
                ("chatgpt", "¿Qué dice la evidencia sobre la dosis?"),
                ("kimi", "otra cosa"),
            ],
            "investigacion",
        );
        assert_eq!(
            aviso,
            "⚠ El mensaje enviado en Kimi no coincide con la pregunta pegada: revisa esos paneles antes de comparar respuestas."
        );
        // Sin mensaje capturado, el proveedor no entra; fuera de investigación no hay aviso.
        assert_eq!(
            aviso_prompts_de_captura([("kimi", None)], Some(&q), "investigacion"),
            ""
        );
        assert_eq!(con(&[("kimi", "otra cosa")], "revision-pares"), "");
    }

    /// PART-029, ESC-018: la invocación de una skill al comienzo no es texto distinto.
    #[test]
    fn la_invocacion_de_una_skill_al_comienzo_no_cuenta_como_texto_distinto() {
        use super::sin_invocaciones_de_skill as sin;
        assert_eq!(sin("/research-protocol ¿Qué dice?"), "¿Qué dice?");
        assert_eq!(sin("@research-protocol ¿Qué dice?"), "¿Qué dice?");
        assert_eq!(sin("  /plugin:skill\n¿Qué dice?"), "¿Qué dice?");
        assert_eq!(sin("/a.b_c-1 @otra ¿Qué dice?"), "¿Qué dice?");
        // Sin espacio tras el nombre, o con un nombre que no empieza con letra o cifra, no se toca.
        assert_eq!(sin("/ruta/archivo"), "/ruta/archivo");
        assert_eq!(sin("/ruta/archivo y más"), "/ruta/archivo y más");
        assert_eq!(sin("/research-protocol"), "/research-protocol");
        assert_eq!(sin("/-x ¿Qué dice?"), "/-x ¿Qué dice?");
        assert_eq!(sin("/ ¿Qué dice?"), "/ ¿Qué dice?");
        // Solo al comienzo.
        assert_eq!(sin("¿Qué /dice? x"), "¿Qué /dice? x");
        // En el aviso de captura: la pregunta casi entera con la invocación delante coincide; otra cosa no.
        let pregunta = "¿Qué dice la evidencia sobre la dosis de este fármaco en adultos mayores?";
        let q = Texto::from(pregunta);
        let casi = &pregunta[..pregunta.len() - 4];
        let aviso = |m: &str| {
            let t = Texto::from(m);
            aviso_prompts_de_captura([("kimi", Some(&t))], Some(&q), "investigacion")
        };
        for prefijo in [
            "/research-protocol ",
            "@research-protocol ",
            "/plugin:skill ",
        ] {
            assert!(
                aviso(&format!("{prefijo}{casi}")).starts_with("Prompt de usuario: coincide"),
                "{prefijo}"
            );
        }
        assert!(aviso("/research-protocol otra cosa").starts_with("⚠ El mensaje enviado en Kimi"));
        assert_eq!(sin("/investigación ¿Qué dice?"), "¿Qué dice?");
        // Una pregunta que empieza con «@algo» coincide tal cual, aunque el sitio la aplane.
        let q2 = Texto::from(
            "@ana ¿Qué dice la evidencia sobre la dosis de este fármaco en adultos mayores?",
        );
        let t2 = Texto::from(
            "@ana ¿Qué dice la evidencia sobre la dosis de este fármaco en adultos mayores",
        );
        assert!(
            aviso_prompts_de_captura([("kimi", Some(&t2))], Some(&q2), "investigacion")
                .starts_with("Prompt de usuario: coincide")
        );
    }
}

#[cfg(test)]
mod pruebas_p40 {
    use super::*;

    #[test]
    fn normal_de_pagina_cuenta_como_espacio_lo_mismo_que_js() {
        assert_eq!(normal_de_pagina("  a \u{a0}\n b\u{feff}"), "a b");
        // U+0085 no es \s en JS (sí lo es para char::is_whitespace); U+200B tampoco.
        assert_eq!(normal_de_pagina("a\u{85}b"), "a\u{85}b");
        assert_eq!(normal_de_pagina("a\u{200b}b"), "a\u{200b}b");
    }

    #[test]
    fn dos_caracteres_insertados_se_ubican_y_se_ven() {
        let pegado = "Hola mundo, esto es una revisión de pares";
        let quedo = "Hola mundo, esto es\u{200b} una revisión\u{200b} de pares";
        let d = primera_diferencia(pegado, quedo, 20).unwrap();
        assert_eq!(d.posicion, 20);
        assert_eq!(d.esperado, "Hola mundo, esto es una revisión de pare");
        assert_eq!(
            d.quedo,
            "Hola mundo, esto esU+200B una revisiónU+200B de pa"
        );
    }

    #[test]
    fn sin_diferencia_tras_normalizar_no_hay_primera_diferencia() {
        assert_eq!(primera_diferencia("a  b\n c", "a b c ", 20), None);
        assert_eq!(primera_diferencia("", "", 20), None);
    }

    #[test]
    fn la_posicion_cuenta_caracteres_y_no_unidades_utf16() {
        assert_eq!(primera_diferencia("a😀b", "a😀c", 20).unwrap().posicion, 3);
        // Más largo o más corto: la diferencia está donde termina el menor.
        assert_eq!(primera_diferencia("abc", "abcd", 20).unwrap().posicion, 4);
        assert_eq!(primera_diferencia("abcd", "abc", 20).unwrap().posicion, 4);
    }

    #[test]
    fn el_aviso_de_texto_cambiado_es_el_literal() {
        let d = Diferencia {
            posicion: 20,
            esperado: "abc".into(),
            quedo: "abU+200Bc".into(),
        };
        assert_eq!(
            aviso_texto_cambiado("La revisión de pares", 9652, 9654, &d, true),
            "La revisión de pares no se pegó: la página cambió el texto (9652 caracteres pegados, 9654 en el compositor). Primera diferencia en el carácter 20: se esperaba «abc» y quedó «abU+200Bc». Usa «Más…» → «Volver a pegar en este panel…»; si vuelve a fallar, «Más…» → «Abrir la carpeta del archivo adjunto» y arrastra el archivo a la página."
        );
        assert_eq!(
            aviso_texto_cambiado("La pregunta", 10, 12, &d, false),
            "La pregunta no se pegó: la página cambió el texto (10 caracteres pegados, 12 en el compositor). Primera diferencia en el carácter 20: se esperaba «abc» y quedó «abU+200Bc». Usa «Más…» → «Volver a pegar en este panel…»."
        );
    }

    #[test]
    fn el_compositor_con_solo_la_invocacion_de_una_skill_dice_como_seguir() {
        for leido in [
            "/research-protocol",
            "@research-protocol",
            " @research-protocol \n",
        ] {
            let t = leido.trim();
            assert_eq!(
                aviso_compositor_ocupado(leido),
                format!(
                    "No se pegó: el compositor ya tenía «{t}». Bórralo, pulsa de nuevo el pegado y después escribe «{t}» al comienzo del texto pegado."
                )
            );
        }
    }

    #[test]
    fn el_compositor_con_otro_texto_muestra_el_comienzo() {
        assert_eq!(
            aviso_compositor_ocupado("un borrador"),
            "No se pegó: el compositor ya tenía texto («un borrador»). Si es un pegado anterior de la app, usa «Más…» → «Volver a pegar en este panel…», que abre una conversación nueva."
        );
        let largo = "x".repeat(41);
        let a = aviso_compositor_ocupado(&largo);
        assert!(a.contains(&format!("(«{}…»)", "x".repeat(40))), "{a}");
        // /ruta/archivo sin espacio tras el nombre no es una invocación (ESC-018): es otro texto.
        assert!(aviso_compositor_ocupado("/ruta/archivo.txt hola").contains("ya tenía texto"));
    }

    #[test]
    fn los_avisos_completos_no_se_envuelven() {
        assert!(es_aviso_completo(&aviso_compositor_ocupado("x")));
        let d = primera_diferencia("a", "b", 20).unwrap();
        assert!(es_aviso_completo(&aviso_texto_cambiado(
            "La pregunta",
            1,
            1,
            &d,
            false
        )));
        assert!(!es_aviso_completo("el compositor no encontrado"));
    }
}

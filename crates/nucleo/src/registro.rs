//! El registro: una línea de JSON por hecho, append-only (Registro.cs y Hechos.cs de la Unity).
//! Los tipos (los dieciséis de la Unity y los que agregan PART-032 y PART-033) salen de una tabla de esquemas: el orden de los campos es el orden en que los
//! escribe la Unity, así una línea escrita acá es byte a byte la misma.

use chatcog::Text;
use chatcog::json::{self, Value};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const VERSION_ESQUEMA: i64 = 1;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Clase {
    /// string: null por defecto.
    Text,
    /// string con valor por defecto si falta.
    TextoDefecto(&'static str),
    /// int: 0 por defecto, null no se acepta.
    Entero,
    /// int con 1 por defecto: la versión del esquema.
    Esquema,
    EnteroNulo,
    /// bool: false por defecto, null no se acepta.
    Bool,
    BoolNulo,
    /// List<string>: null por defecto.
    ListaTexto,
    /// Objeto anidado (todos sus campos aceptan null): null por defecto.
    Objeto(&'static [Campo]),
    /// Lista de objetos anidados: null por defecto.
    ListaObjetos(&'static [Campo]),
}

#[derive(Debug, PartialEq)]
struct Campo {
    nombre: &'static str,
    clase: Clase,
    /// [JsonProperty(NullValueHandling = Ignore)]: con null no se escribe.
    omitir_nulo: bool,
}

const fn c(nombre: &'static str, clase: Clase) -> Campo {
    Campo {
        nombre,
        clase,
        omitir_nulo: false,
    }
}

const fn omitible(nombre: &'static str, clase: Clase) -> Campo {
    Campo {
        nombre,
        clase,
        omitir_nulo: true,
    }
}

use Clase::*;

const PROCEDENCIA: &[Campo] = &[
    c("modelLabel", Text),
    c("modelLabelLeidaEn", Text),
    c("finDe", Text),
    c("quiescenceMs", EnteroNulo),
    c("generandoAlLeer", BoolNulo),
    c("continuidad", Text),
    c("metodoEscritura", Text),
    c("panel", Text),
];
const COPIA_RESPUESTA: &[Campo] = &[c("rondaId", Text), c("respuestaId", Text)];
const COPIA_SALIDA: &[Campo] = &[c("rondaId", Text), c("salidaInvestigadorId", Text)];
const ETIQUETA_VERIFICADOR: &[Campo] = &[c("etiqueta", Text), c("verificadorId", Text)];
// PART-053 (AC7): un archivo de las respuestas que recibió la página, con el sha256 de su copia anónima.
const ADJUNTO_PEGADO: &[Campo] = &[c("nombre", Text), c("sha256", Text)];
// PART-058 (AC7b, A5): un archivo de las respuestas que no pasó a la página, con su motivo.
const NO_PASO_PEGADO: &[Campo] = &[c("nombre", Text), c("motivo", Text)];

/// Los tipos; todos empiezan con esquema e id (tipo se escribe antes, desde el nombre).
const TIPOS: &[(&str, &[Campo])] = &[
    (
        "conversacion",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("creadaEn", Text),
            c("titulo", Text),
            c("esPrueba", Bool),
        ],
    ),
    (
        "ronda",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("conversacionId", Text),
            c("indice", Entero),
            c("prompt", Text),
            c("enviadaEn", Text),
            c("semilla", Text),
        ],
    ),
    (
        "intento",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("proveedorId", Text),
            c("ok", Bool),
            c("error", Text),
            c("enviadoEn", Text),
        ],
    ),
    (
        "respuesta",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("proveedorId", Text),
            c("textoOriginal", Text),
            c("leidaEn", Text),
            c("error", Text),
            c("procedencia", Objeto(PROCEDENCIA)),
            c("promptUsuarioLeido", Text),
            c("promptCoincideEnPool", BoolNulo),
            c("fuentesHref", EnteroNulo),
            c("html", Text),
            omitible("copiadaDe", Objeto(COPIA_RESPUESTA)),
        ],
    ),
    // PART-051 (CAP-017, INV-CAP-004): una imagen o archivo de esa respuesta, guardado por su sha256.
    (
        "archivo",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("respuestaId", Text),
            c("proveedorId", Text),
            c("origen", Text),
            c("nombreEnPagina", Text),
            // «tipo» ya es el tipo del hecho en la misma línea: con el mismo nombre ganaría el último.
            c("tipoArchivo", Text),
            c("bytes", Entero),
            c("sha256", Text),
            c("ruta", Text),
            c("capturadoEn", Text),
        ],
    ),
    (
        "cita",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("respuestaId", Text),
            c("url", Text),
            c("textoVisible", Text),
            c("dondeVive", Text),
        ],
    ),
    (
        "sello",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("label", Text),
            c("codigoEstable", Text),
            c("panelSourceId", Text),
            c("replyId", Text),
            c("attemptId", Text),
        ],
    ),
    (
        "salida-investigador",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("investigadorId", Text),
            c("promptCompleto", Text),
            c("salidaCruda", Text),
            c("recibidaEn", Text),
            c("html", Text),
            omitible("copiadaDe", Objeto(COPIA_SALIDA)),
        ],
    ),
    (
        "hallazgo",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("salidaInvestigadorId", Text),
            c("categoria", Text),
            c("eje", Text),
            c("etiquetas", ListaTexto),
            c("estado", Text),
            c("descripcion", Text),
            c("etiquetaInvalida", Bool),
        ],
    ),
    (
        "informe-integrador",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("investigadorId", Text),
            c("promptCompleto", Text),
            c("informeCrudo", Text),
            c("titulo", Text),
            c("recibidaEn", Text),
            c("html", Text),
            // PART-022, B4: las marcas del archivo que leyó el integrador.
            omitible("marcaPrimera", Text),
            omitible("marcaUltima", Text),
        ],
    ),
    (
        "salida-verificador",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("verificadorId", Text),
            c("promptCompleto", Text),
            c("salidaCruda", Text),
            c("recibidaEn", Text),
            c("html", Text),
        ],
    ),
    (
        "respuesta-redactor",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("redactorId", Text),
            c("promptCompleto", Text),
            c("textoCrudo", Text),
            c("html", Text),
            c("marcaPrimera", Text),
            c("marcaUltima", Text),
            c("selloVerificaciones", ListaObjetos(ETIQUETA_VERIFICADOR)),
            c("recibidaEn", Text),
        ],
    ),
    (
        "url-comprobada",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("salidaVerificadorId", Text),
            c("url", Text),
            c("codigo", EnteroNulo),
            c("detalle", Text),
            c("comprobadaEn", Text),
        ],
    ),
    (
        "condicion-herramientas",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("proveedorId", Text),
            c("etapa", Text),
            c("busquedaWebActivada", Bool),
            c("fuente", Text),
            c("registradoEn", Text),
        ],
    ),
    (
        "error-captura",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("etapaEsperada", Text),
            c("tipoCapturaIntentado", Text),
            omitible("proveedorId", Text),
            c("detalle", Text),
            c("ocurridoEn", Text),
        ],
    ),
    (
        "pregunta-declarada",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("texto", Text),
            c("declaradaEn", Text),
            c("procedencia", TextoDefecto("declarado-por-usuario")),
        ],
    ),
    (
        "condicion-proveedores-cargados",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("proveedores", ListaTexto),
            c("integrador", Text),
            c("registradoEn", Text),
        ],
    ),
    // PART-032 (D52.3): cada pegado que salió bien, de cualquier etapa; lo que se escribió y el archivo, no su contenido.
    (
        "pegado",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("etapa", Text),
            c("proveedorId", Text),
            c("repetido", Bool),
            c("bytesTexto", Entero),
            omitible("bytesArchivo", EnteroNulo),
            omitible("sha256Archivo", Text),
            c("pegadoEn", Text),
            omitible("adjuntos", ListaObjetos(ADJUNTO_PEGADO)),
            omitible("noPasaron", ListaObjetos(NO_PASO_PEGADO)),
        ],
    ),
    // PART-037 (C1): las partes del informe que la persona quiso conservar; vale el último de la ronda.
    (
        "partes-informe",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("partes", ListaTexto),
            c("elegidasEn", Text),
        ],
    ),
    // PART-033 (D52.3, B2): lo que la captura vio y la persona debe saber: más de un mensaje suyo en la
    // conversación o un enlace de descarga en la respuesta.
    (
        "aviso-captura",
        &[
            c("esquema", Esquema),
            c("id", Text),
            c("rondaId", Text),
            c("etapa", Text),
            c("proveedorId", Text),
            omitible("mensajesDePersona", EnteroNulo),
            c("enlaceDescarga", Bool),
            // PART-051: el aviso de éxito o parcial de los archivos de la respuesta.
            omitible("archivos", Text),
            c("avisadoEn", Text),
        ],
    ),
];

/// Un hecho del registro: su tipo y un valor por campo, en el orden del esquema.
#[derive(Debug, Clone, PartialEq)]
pub struct Hecho {
    tipo: &'static str,
    campos: &'static [Campo],
    valores: Vec<Value>,
}

fn defecto(clase: Clase) -> Value {
    match clase {
        TextoDefecto(d) => Value::Text(d.into()),
        Entero => Value::Integer(0),
        Esquema => Value::Integer(VERSION_ESQUEMA),
        Bool => Value::Bool(false),
        _ => Value::Null,
    }
}

fn buscar<'a>(objeto: &'a [(Text, Value)], nombre: &str) -> Option<&'a Value> {
    objeto
        .iter()
        .find(|(n, _)| n.as_bytes() == nombre.as_bytes())
        .map(|(_, v)| v)
}

/// Lleva un valor leído a la clase del campo, como ToObject de Newtonsoft; None si no encaja.
// shortcut: no coerciona entre tipos (número a string, "3" a int) ni empareja nombres sin distinguir
// mayúsculas como Newtonsoft; la Unity nunca escribe así. Si aparece un registro así, portarlo.
fn normalizar(clase: Clase, v: Option<&Value>) -> Option<Value> {
    let Some(v) = v else {
        return Some(defecto(clase));
    };
    let entero = |v: &Value| match *v {
        Value::Integer(n) if i32::try_from(n).is_ok() => Some(Value::Integer(n)),
        Value::Real(r) if r.fract() == 0.0 && r.abs() <= i32::MAX as f64 => {
            Some(Value::Integer(r as i64))
        }
        _ => None,
    };
    match (clase, v) {
        (Entero | Esquema | Bool, Value::Null) => None,
        (_, Value::Null) => Some(Value::Null),
        (Text | TextoDefecto(_), Value::Text(_)) | (Bool | BoolNulo, Value::Bool(_)) => {
            Some(v.clone())
        }
        (Entero | Esquema | EnteroNulo, _) => entero(v),
        (ListaTexto, Value::List(l))
            if l.iter().all(|x| matches!(x, Value::Text(_) | Value::Null)) =>
        {
            Some(v.clone())
        }
        (Objeto(sub), Value::Object(o)) => objeto(sub, o),
        (ListaObjetos(sub), Value::List(l)) => l
            .iter()
            .map(|x| match x {
                Value::Null => Some(Value::Null),
                Value::Object(o) => objeto(sub, o),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
            .map(Value::List),
        _ => None,
    }
}

/// Un objeto anidado con sus campos en el orden del esquema; las claves desconocidas se ignoran.
fn objeto(campos: &[Campo], o: &[(Text, Value)]) -> Option<Value> {
    campos
        .iter()
        .map(|c| {
            Some((
                Text::from(c.nombre),
                normalizar(c.clase, buscar(o, c.nombre))?,
            ))
        })
        .collect::<Option<Vec<_>>>()
        .map(Value::Object)
}

impl Hecho {
    /// Un hecho nuevo con los valores dados y el resto por defecto. Cada valor se valida contra la
    /// clase de su campo, igual que al leer: lo que el lector no aceptaría nunca se construye
    /// (revisión PART-003). Un tipo o campo desconocido también es un error.
    pub fn nuevo(tipo: &str, valores: &[(&str, Value)]) -> io::Result<Hecho> {
        let invalido = |m: String| io::Error::new(io::ErrorKind::InvalidInput, m);
        let (tipo, campos) = *TIPOS
            .iter()
            .find(|(t, _)| *t == tipo)
            .ok_or_else(|| invalido(format!("tipo de hecho desconocido: {tipo}")))?;
        let mut h = Hecho {
            tipo,
            campos,
            valores: campos.iter().map(|c| defecto(c.clase)).collect(),
        };
        for (nombre, v) in valores {
            let i = campos
                .iter()
                .position(|c| c.nombre == *nombre)
                .ok_or_else(|| invalido(format!("{tipo}: campo desconocido {nombre}")))?;
            h.valores[i] = normalizar(campos[i].clase, Some(v))
                .ok_or_else(|| invalido(format!("{tipo}.{nombre}: {v:?} no es de su clase")))?;
        }
        Ok(h)
    }

    pub fn tipo(&self) -> &'static str {
        self.tipo
    }

    pub fn valor(&self, nombre: &str) -> &Value {
        let i = self
            .campos
            .iter()
            .position(|c| c.nombre == nombre)
            .expect("campo desconocido");
        &self.valores[i]
    }

    pub fn texto(&self, nombre: &str) -> Option<&Text> {
        match self.valor(nombre) {
            Value::Text(t) => Some(t),
            _ => None,
        }
    }

    pub fn entero(&self, nombre: &str) -> Option<i64> {
        match self.valor(nombre) {
            Value::Integer(n) => Some(*n),
            _ => None,
        }
    }

    /// Una línea del registro, sin el salto final: igual que Registro.ALinea de la Unity.
    pub fn a_linea(&self) -> Vec<u8> {
        let mut s = Vec::with_capacity(256);
        s.extend_from_slice(b"{\"tipo\":");
        json::escape(&Text::from(self.tipo), &mut s);
        escribir_campos(self.campos, &self.valores, &mut s);
        s.push(b'}');
        s
    }

    fn desde_linea(linea: &str) -> Option<Hecho> {
        let Value::Object(o) = json::parse(linea)? else {
            return None;
        };
        let Some(Value::Text(tipo)) = buscar(&o, "tipo") else {
            return None;
        };
        let (tipo, campos) = *TIPOS
            .iter()
            .find(|(t, _)| t.as_bytes() == tipo.as_bytes())?;
        let valores = campos
            .iter()
            .map(|c| normalizar(c.clase, buscar(&o, c.nombre)))
            .collect::<Option<_>>()?;
        Some(Hecho {
            tipo,
            campos,
            valores,
        })
    }
}

fn escribir_campos(campos: &[Campo], valores: &[Value], s: &mut Vec<u8>) {
    for (c, v) in campos.iter().zip(valores) {
        if c.omitir_nulo && *v == Value::Null {
            continue;
        }
        s.push(b',');
        s.push(b'"');
        s.extend_from_slice(c.nombre.as_bytes());
        s.extend_from_slice(b"\":");
        escribir(c.clase, v, s);
    }
}

fn escribir(clase: Clase, v: &Value, s: &mut Vec<u8>) {
    match v {
        Value::Null => s.extend_from_slice(b"null"),
        Value::Bool(b) => s.extend_from_slice(if *b { b"true" } else { b"false" }),
        Value::Integer(n) => s.extend_from_slice(n.to_string().as_bytes()),
        Value::Real(_) => unreachable!("ningún campo del registro es real"),
        Value::Text(t) => json::escape(t, s),
        Value::List(l) => {
            s.push(b'[');
            for (i, x) in l.iter().enumerate() {
                if i > 0 {
                    s.push(b',');
                }
                escribir(clase, x, s);
            }
            s.push(b']');
        }
        Value::Object(o) => {
            let (Objeto(sub) | ListaObjetos(sub)) = clase else {
                unreachable!("objeto fuera de esquema")
            };
            let valores: Vec<Value> = sub
                .iter()
                .map(|c| buscar(o, c.nombre).cloned().unwrap_or(Value::Null))
                .collect();
            let mut cuerpo = Vec::new();
            escribir_campos(sub, &valores, &mut cuerpo);
            s.push(b'{');
            s.extend_from_slice(cuerpo.strip_prefix(b",").unwrap_or(&cuerpo));
            s.push(b'}');
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LineaIlegible {
    pub numero: usize,
    /// Hasta 200 unidades UTF-16, como Substring(0, 200).
    pub contenido: Text,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct RegistroLeido {
    pub hechos: Vec<Hecho>,
    /// Se cuentan y se devuelven, nunca se saltean en silencio.
    pub lineas_ilegibles: Vec<LineaIlegible>,
    /// true si la ÚNICA ilegible es la última: la firma de un corte a mitad de escritura.
    pub ultima_linea_incompleta: bool,
}

/// Js.EsBlanco: la clase \s de JS.
pub(crate) fn es_blanco(c: char) -> bool {
    matches!(c, '\u{9}'..='\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

pub fn leer(contenido: &str) -> RegistroLeido {
    let mut r = RegistroLeido::default();
    let mut ultimo_no_vacio = None;
    for (i, linea) in contenido.split('\n').enumerate() {
        if linea.chars().all(es_blanco) {
            continue;
        }
        ultimo_no_vacio = Some(i);
        match Hecho::desde_linea(linea) {
            Some(h) => r.hechos.push(h),
            None => {
                let u: Vec<u16> = linea.encode_utf16().take(200).collect();
                r.lineas_ilegibles.push(LineaIlegible {
                    numero: i + 1,
                    contenido: Text::from_utf16(&u),
                });
            }
        }
    }
    r.ultima_linea_incompleta = r.lineas_ilegibles.len() == 1
        && Some(r.lineas_ilegibles[0].numero) == ultimo_no_vacio.map(|i| i + 1);
    r
}

/// Sufijo del archivo del registro vigente (D59): la app no lee ni escribe los `<id>.jsonl` de antes.
pub const SUFIJO_REGISTRO: &str = ".v2.jsonl";

/// conversaciones/<id>.v2.jsonl dentro de la carpeta de datos.
pub fn ruta_archivo(carpeta: &Path, conversacion_id: &str) -> PathBuf {
    carpeta
        .join("conversaciones")
        .join(format!("{conversacion_id}{SUFIJO_REGISTRO}"))
}

/// El registro de una conversación; vacío si el archivo no existe. Los bytes se decodifican tal cual:
/// un BOM queda como U+FEFF y cuenta como línea ilegible, igual que en la Unity.
pub fn leer_archivo(carpeta: &Path, conversacion_id: &str) -> io::Result<RegistroLeido> {
    match fs::read(ruta_valida(carpeta, conversacion_id)?) {
        Ok(b) => Ok(leer(&String::from_utf8_lossy(&b))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(RegistroLeido::default()),
        Err(e) => Err(e),
    }
}

/// El único modo de abrir un registro para escribir: solo agregar al final. En Windows este handle
/// manda toda escritura al final y rechaza truncar.
fn abrir_para_agregar(ruta: &Path) -> io::Result<File> {
    OpenOptions::new()
        .append(true)
        .read(true)
        .create(true)
        .open(ruta)
}

/// D21: pide al disco que asiente lo agregado; la Puerta lo llama una vez por operación.
pub fn asentar(carpeta: &Path, conversacion_id: &str) -> io::Result<()> {
    abrir_para_agregar(&ruta_valida(carpeta, conversacion_id)?)?.sync_data()
}

/// El id es parte de la ruta: no puede salir de conversaciones/ (revisión PART-003).
fn ruta_valida(carpeta: &Path, conversacion_id: &str) -> io::Result<PathBuf> {
    if conversacion_id.is_empty()
        || conversacion_id.starts_with('.')
        || conversacion_id.contains(['/', '\\', ':'])
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "id de conversación inválido",
        ));
    }
    Ok(ruta_archivo(carpeta, conversacion_id))
}

/// Una línea completa por hecho, al final del archivo, en una sola escritura: el registro nunca se
/// reescribe. Si la última línea quedó cortada, el hecho empieza en una línea propia (revisión PART-003;
/// la Unity lo pegaba a la línea cortada y ambos quedaban ilegibles).
pub fn agregar(carpeta: &Path, conversacion_id: &str, hecho: &Hecho) -> io::Result<()> {
    let ruta = ruta_valida(carpeta, conversacion_id)?;
    fs::create_dir_all(carpeta.join("conversaciones"))?;
    let mut f = abrir_para_agregar(&ruta)?;
    let mut linea = Vec::new();
    if f.seek(SeekFrom::End(0))? > 0 {
        let mut ultimo = [0u8];
        f.seek(SeekFrom::End(-1))?;
        f.read_exact(&mut ultimo)?;
        if ultimo[0] != b'\n' {
            linea.push(b'\n');
        }
    }
    linea.extend(hecho.a_linea());
    linea.push(b'\n');
    f.write_all(&linea)
}

#[cfg(test)]
pub(crate) mod pruebas {
    use super::*;
    use crate::vector;

    pub(crate) fn texto_de(v: &Value) -> &Text {
        match v {
            Value::Text(t) => t,
            _ => panic!("se esperaba texto: {v:?}"),
        }
    }

    pub(crate) fn str_de(v: &Value) -> &str {
        texto_de(v).as_str().expect("texto con surrogates")
    }

    pub(crate) fn campo<'a>(v: &'a Value, nombre: &str) -> &'a Value {
        let Value::Object(o) = v else {
            panic!("se esperaba objeto")
        };
        buscar(o, nombre).expect(nombre)
    }

    pub(crate) fn lista(v: &Value) -> &[Value] {
        match v {
            Value::List(l) => l,
            _ => panic!("se esperaba lista"),
        }
    }

    #[test]
    fn cada_tipo_de_hecho_se_lee_y_se_reescribe_byte_a_byte() {
        let lineas = vector("RegistroLineas");
        let lineas = lista(&lineas);
        assert_eq!(lineas.len(), 29);
        let mut tipos = std::collections::BTreeSet::new();
        let mut con_surrogate = Vec::new();
        for (i, l) in lineas.iter().enumerate() {
            let l = str_de(l);
            if l.contains("\\ud800") {
                con_surrogate.push(i);
            }
            let r = leer(l);
            assert!(r.lineas_ilegibles.is_empty(), "{l}");
            assert_eq!(r.hechos.len(), 1, "{l}");
            assert_eq!(r.hechos[0].a_linea(), l.as_bytes(), "línea {i}");
            tipos.insert(r.hechos[0].tipo());
        }
        assert_eq!(tipos.len(), 16);
        assert_eq!(con_surrogate, [1, 5, 10]);
    }

    // PART-058 (AC7, A5): «noPasaron» es opcional y solo se agrega: la línea de un pegado de antes, sin él, se lee igual,
    // y las líneas de tests/vectores siguen idénticas (cada_tipo_de_hecho_se_lee_y_se_reescribe_byte_a_byte).
    #[test]
    fn el_pegado_lee_no_pasaron_y_una_linea_sin_el_se_lee_igual() {
        let base = r#"{"tipo":"pegado","esquema":1,"id":"00000000-0000-4000-8000-000000000031","rondaId":"00000000-0000-4000-8000-000000000002","etapa":"verificacion","proveedorId":"qwen","repetido":false,"bytesTexto":10,"pegadoEn":"2026-10-06T12:00:00.000Z""#;
        let sin = format!("{base}}}");
        let con = format!(
            r#"{base},"noPasaron":[{{"nombre":"P7-2.pdf","motivo":"nombra a un proveedor"}}]}}"#
        );
        for l in [&sin, &con] {
            let r = leer(l);
            assert!(r.lineas_ilegibles.is_empty(), "{l}");
            assert_eq!(r.hechos[0].a_linea(), l.as_bytes());
        }
        let vectores = vector("RegistroLineas");
        let primera = str_de(&lista(&vectores)[0]);
        assert_eq!(leer(primera).hechos[0].a_linea(), primera.as_bytes());
    }

    #[test]
    fn el_surrogate_suelto_llega_al_hecho_sin_perderse() {
        let lineas = vector("RegistroLineas");
        let r = leer(str_de(&lista(&lineas)[1]));
        let prompt = r.hechos[0].texto("prompt").unwrap();
        assert!(prompt.to_utf16().contains(&0xD800));
        assert_eq!(prompt.as_str(), None);
    }

    #[test]
    fn leer_cuenta_las_ilegibles_y_detecta_la_ultima_linea_incompleta() {
        let casos = vector("Lecturas");
        let casos = lista(&casos);
        assert_eq!(casos.len(), 6);
        for caso in casos {
            let entrada = str_de(campo(caso, "entrada"));
            let r = leer(entrada);
            assert_eq!(
                Value::Integer(r.hechos.len() as i64),
                *campo(caso, "hechos"),
                "{entrada}"
            );
            let numeros: Vec<Value> = r
                .lineas_ilegibles
                .iter()
                .map(|l| Value::Integer(l.numero as i64))
                .collect();
            assert_eq!(numeros, lista(campo(caso, "numeros")), "{entrada}");
            let contenidos: Vec<Value> = r
                .lineas_ilegibles
                .iter()
                .map(|l| Value::Text(l.contenido.clone()))
                .collect();
            assert_eq!(contenidos, lista(campo(caso, "contenidos")), "{entrada}");
            assert_eq!(
                Value::Bool(r.ultima_linea_incompleta),
                *campo(caso, "ultima"),
                "{entrada}"
            );
        }
    }

    #[test]
    fn un_valor_que_no_es_de_la_clase_del_campo_no_construye_el_hecho() {
        // revisión PART-003: antes escribía una línea que el lector vuelve ilegible o llegaba a
        // unreachable! con un Valor::Real.
        let malos: &[(&str, &str, Value)] = &[
            ("ronda", "indice", Value::Text("3".into())),
            ("ronda", "indice", Value::Real(0.5)),
            ("ronda", "prompt", Value::Real(1.0)),
            ("conversacion", "esPrueba", Value::Null),
            ("intento", "ok", Value::Integer(1)),
            ("hallazgo", "etiquetas", Value::List(vec![Value::Real(2.0)])),
            (
                "respuesta",
                "procedencia",
                Value::Object(vec![("quiescenceMs".into(), Value::Real(1.5))]),
            ),
            (
                "respuesta-redactor",
                "selloVerificaciones",
                Value::List(vec![Value::Text("A".into())]),
            ),
        ];
        for (tipo, campo, v) in malos {
            let r = Hecho::nuevo(tipo, &[(campo, v.clone())]);
            assert!(r.is_err(), "{tipo}.{campo} = {v:?} construyó el hecho");
        }
        let bueno = Hecho::nuevo("ronda", &[("indice", Value::Integer(2))]).unwrap();
        let leido = leer(&String::from_utf8(bueno.a_linea()).unwrap());
        assert_eq!(leido.hechos, vec![bueno]);
    }

    #[test]
    fn un_hecho_nuevo_usa_los_valores_por_defecto_de_la_unity() {
        let h = Hecho::nuevo("pregunta-declarada", &[("id", Value::Text("p".into()))]).unwrap();
        assert_eq!(
            String::from_utf8(h.a_linea()).unwrap(),
            r#"{"tipo":"pregunta-declarada","esquema":1,"id":"p","rondaId":null,"texto":null,"declaradaEn":null,"procedencia":"declarado-por-usuario"}"#
        );
        let e = Hecho::nuevo("error-captura", &[]).unwrap();
        assert!(
            !String::from_utf8(e.a_linea())
                .unwrap()
                .contains("proveedorId")
        );
    }

    #[test]
    fn tipos_que_no_encajan_vuelven_ilegible_la_linea() {
        for malo in [
            r#"{"tipo":"otro"}"#,
            r#"{"tipo":3}"#,
            r#"[1]"#,
            r#"{"tipo":"intento","ok":null}"#,
            r#"{"tipo":"ronda","indice":"3"}"#,
            r#"{"tipo":"ronda","indice":3000000000}"#,
            r#"{"tipo":"respuesta","procedencia":"x"}"#,
        ] {
            assert_eq!(leer(malo).lineas_ilegibles.len(), 1, "{malo}");
        }
        // claves desconocidas se ignoran; un objeto sin campos sale con sus valores por defecto
        assert_eq!(
            leer(r#"{"tipo":"ronda","otra":1}"#).hechos[0].entero("esquema"),
            Some(1)
        );
    }

    #[test]
    fn agregar_escribe_una_linea_al_final_sin_bom() {
        let dir = std::env::temp_dir().join(format!("cc-registro-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let a = Hecho::nuevo("conversacion", &[("id", Value::Text("c".into()))]).unwrap();
        let b = Hecho::nuevo("ronda", &[("id", Value::Text("r".into()))]).unwrap();
        agregar(&dir, "c", &a).unwrap();
        agregar(&dir, "c", &b).unwrap();
        let bytes = fs::read(ruta_archivo(&dir, "c")).unwrap();
        let mut esperado = a.a_linea();
        esperado.push(b'\n');
        esperado.extend(b.a_linea());
        esperado.push(b'\n');
        assert_eq!(bytes, esperado);
        assert_eq!(leer_archivo(&dir, "c").unwrap().hechos, vec![a, b]);
        assert_eq!(
            leer_archivo(&dir, "no-existe").unwrap(),
            RegistroLeido::default()
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    fn sha256(b: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(b)
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect()
    }

    fn carpeta_temporal(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cc-registro-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn las_fechas_se_leen_como_texto_y_vuelven_identicas() {
        let l = r#"{"tipo":"conversacion","esquema":1,"id":"c","creadaEn":"2026-10-06T09:00:00.000-03:00","titulo":null,"esPrueba":false}"#;
        let h = &leer(l).hechos[0];
        assert_eq!(
            h.texto("creadaEn").unwrap().as_str(),
            Some("2026-10-06T09:00:00.000-03:00")
        );
        assert_eq!(h.a_linea(), l.as_bytes());
    }

    #[test]
    fn un_registro_con_bom_no_aporta_hechos() {
        let dir = carpeta_temporal("bom");
        let h = Hecho::nuevo("conversacion", &[("id", Value::Text("c".into()))]).unwrap();
        fs::create_dir_all(dir.join("conversaciones")).unwrap();
        let mut b = vec![0xEF, 0xBB, 0xBF];
        b.extend(h.a_linea());
        b.push(b'\n');
        fs::write(ruta_archivo(&dir, "c"), b).unwrap();
        let r = leer_archivo(&dir, "c").unwrap();
        assert!(r.hechos.is_empty());
        assert_eq!(r.lineas_ilegibles.len(), 1);
        assert!(
            r.lineas_ilegibles[0]
                .contenido
                .to_utf16()
                .starts_with(&[0xFEFF])
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Caso de falla del AC: modificar una línea ya escrita se rechaza con error y el archivo queda igual.
    #[cfg(windows)]
    #[test]
    fn modificar_una_linea_del_registro_se_rechaza_y_el_archivo_queda_igual() {
        use std::io::{Seek, SeekFrom};
        let dir = carpeta_temporal("falla");
        agregar(
            &dir,
            "c",
            &Hecho::nuevo("conversacion", &[("id", Value::Text("c".into()))]).unwrap(),
        )
        .unwrap();
        agregar(
            &dir,
            "c",
            &Hecho::nuevo("ronda", &[("id", Value::Text("r".into()))]).unwrap(),
        )
        .unwrap();
        let ruta = ruta_archivo(&dir, "c");
        let antes = sha256(&fs::read(&ruta).unwrap());
        println!("sha256 antes:   {antes}");
        // Reescribir la primera línea = truncar y volver a escribir; el handle del registro no deja truncar.
        let mut f = abrir_para_agregar(&ruta).unwrap();
        let error = f
            .set_len(0)
            .expect_err("truncar una línea del registro tiene que fallar");
        println!("set_len(0) rechazado: {error}");
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        f.seek(SeekFrom::Start(0)).unwrap();
        drop(f);
        let despues = sha256(&fs::read(&ruta).unwrap());
        println!("sha256 después: {despues}");
        assert_eq!(antes, despues);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// T3: un registro real de la Unity, copiado antes a una carpeta temporal (CC_REGISTRO_REAL = ruta
    /// del .jsonl copiado). Cada línea legible se reescribe byte a byte. No imprime contenido.
    #[test]
    #[ignore = "necesita CC_REGISTRO_REAL con una copia temporal de un registro real"]
    fn un_registro_real_se_reescribe_byte_a_byte() {
        let ruta = std::env::var("CC_REGISTRO_REAL").expect("CC_REGISTRO_REAL");
        let bytes = fs::read(&ruta).unwrap();
        let antes = sha256(&bytes);
        let texto = String::from_utf8_lossy(&bytes);
        let r = leer(&texto);
        // Solo números de línea y nombres de claves: nunca valores del registro real.
        let claves = |l: &[u8]| -> Vec<String> {
            match json::parse(std::str::from_utf8(l).unwrap_or("")) {
                Some(Value::Object(o)) => o
                    .iter()
                    .map(|(k, _)| k.to_string_lossy().into_owned())
                    .collect(),
                _ => vec!["(no es objeto)".into()],
            }
        };
        let (mut legibles, mut identicas) = (0, 0);
        let mut distintas: Vec<(usize, &str, Vec<String>, Vec<String>)> = Vec::new();
        for (i, linea) in texto
            .split('\n')
            .enumerate()
            .filter(|(_, l)| !l.chars().all(es_blanco))
        {
            if let Some(h) = Hecho::desde_linea(linea) {
                legibles += 1;
                let nueva = h.a_linea();
                if nueva == linea.as_bytes() {
                    identicas += 1;
                } else {
                    let releida = Hecho::desde_linea(std::str::from_utf8(&nueva).unwrap());
                    assert!(
                        releida.as_ref() == Some(&h),
                        "línea {}: la reescritura pierde un valor",
                        i + 1
                    );
                    distintas.push((i + 1, h.tipo(), claves(linea.as_bytes()), claves(&nueva)));
                }
            }
        }
        for (n, tipo, original, reescrita) in distintas.iter().take(5) {
            println!(
                "línea {n} ({tipo}): claves originales {original:?} · reescritas {reescrita:?}"
            );
        }
        println!(
            "líneas legibles que no se reescriben igual: {}",
            distintas.len()
        );
        let tipos: std::collections::BTreeSet<&str> = r.hechos.iter().map(Hecho::tipo).collect();
        println!(
            "bytes {} · hechos {} · reescritos idénticos {} · ilegibles {} · tipos distintos {}",
            bytes.len(),
            r.hechos.len(),
            identicas,
            r.lineas_ilegibles.len(),
            tipos.len()
        );
        assert_eq!(legibles, r.hechos.len());
        // Una línea de un esquema anterior (le falta un campo que se agregó después) la Unity también la
        // reescribe con ese campo en null: se acepta solo eso, sin perder ningún valor.
        for (n, _, original, reescrita) in &distintas {
            let mut resto = reescrita.iter();
            assert!(
                original.iter().all(|k| resto.any(|r| r == k)),
                "línea {n}: cambia algo más que un campo agregado"
            );
        }
        assert_eq!(sha256(&fs::read(&ruta).unwrap()), antes, "leer no escribe");
    }

    #[test]
    fn agregar_tras_una_linea_cortada_no_pega_el_hecho_nuevo() {
        // revisión PART-003: el hecho nuevo empieza en su propia línea aunque la anterior quedó cortada.
        let dir = std::env::temp_dir().join(format!("cc-registro-corte-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("conversaciones")).unwrap();
        fs::write(ruta_archivo(&dir, "c"), "{\"tipo\":\"ron").unwrap();
        let a = Hecho::nuevo("conversacion", &[("id", Value::Text("c".into()))]).unwrap();
        agregar(&dir, "c", &a).unwrap();
        let r = leer_archivo(&dir, "c").unwrap();
        assert_eq!(r.hechos, vec![a.clone()]);
        assert_eq!(r.lineas_ilegibles.len(), 1);
        // con el archivo bien terminado no se agrega ningún salto de más
        agregar(&dir, "c", &a).unwrap();
        let mut fin = a.a_linea();
        fin.push(b'\n');
        let bytes = fs::read(ruta_archivo(&dir, "c")).unwrap();
        assert!(bytes.ends_with(&[b"\n".as_slice(), &fin].concat()));
        assert!(!bytes.ends_with(&[b"\n\n".as_slice(), &fin].concat()));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn un_id_de_conversacion_no_sale_de_la_carpeta_del_registro() {
        // revisión PART-003: el id forma parte de la ruta.
        let dir = std::env::temp_dir().join(format!("cc-registro-id-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let a = Hecho::nuevo("conversacion", &[("id", Value::Text("c".into()))]).unwrap();
        for malo in ["../fuera", r"..\fuera", "a/b", r"C:\x", "..", ""] {
            let e = agregar(&dir, malo, &a).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{malo:?}");
            assert_eq!(
                leer_archivo(&dir, malo).unwrap_err().kind(),
                io::ErrorKind::InvalidInput
            );
        }
        assert!(!dir.join("fuera.jsonl").exists());
        agregar(&dir, "00000000-0000-4000-8000-000000000001", &a).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }
}

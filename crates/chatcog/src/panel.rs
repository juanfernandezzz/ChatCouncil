//! The panels: the providers' pages in webviews that are children of the program's window.
//! There is no loose click or key press on a page, and nothing reads cookies or storage.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use wry::dpi::{LogicalPosition, LogicalSize};
use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use wry::{Rect, WebContext, WebView, WebViewBuilder};

use crate::error::Error;
use crate::json::{self, Value};
use crate::reply::{Reply, ReplySender, channel, sleep};
use crate::{Text, only_adds_spaces, windows};

/// DAT-003: el script de página de la Unity, compilado; PART-043 (B1) le agregó a mano la invocación de skill (datos/pagina/ORIGEN.md).
const PAGINA_JS: &str = include_str!("../page/pagina.js");
/// ESC-016 (ADR-0011): el envío, aparte de pagina.js y nuevo (no viene de la Unity).
const ENVIAR_JS: &str = include_str!("../page/enviar.js");
/// PART-030: la lectura de pick «todosDesdeUsuario» (Muse), aparte de pagina.js; no viene de la Unity ni envía nada.
const LEER_TODOS_JS: &str = include_str!("../page/leer-todos.js");
/// PART-051 (CAP-017, CAP-018): las imágenes, descargas y fuentes del turno según la spec (datos/pagina/ORIGEN.md).
const BINARIOS_JS: &str = include_str!("../page/binarios.js");
/// Cuántos mensajes de la persona hay y si la última respuesta trae un enlace de descarga.
const SONDA_JS: &str = include_str!("../page/sonda.js");
const BINARIOS: (&str, &str, &str) = ("__chatcogFiles", BINARIOS_JS, "chatcog-binarios");
/// CAP-017: lo que se espera a que termine cada descarga. En las páginas de prueba, 3 s: la descarga que nunca
/// termina no alarga la prueba 30 s; el motivo que se dice es el mismo.
const TECHO_DESCARGA: Duration = Duration::from_secs(30);
const TECHO_DESCARGA_PRUEBA: Duration = Duration::from_secs(3);
/// PART-052 (CAP-017): lo que se espera a que la página empiece la descarga de cada candidato, y la captura entera
/// de una respuesta. En las páginas de prueba son más cortos; los motivos dicen los de verdad.
/// PART-061: con 1 s y 8 s la prueba de MiniMax (unos 7 s nominales) fallaba con la máquina cargada; con 2 s la
/// descarga tardía de prueba (3,5 s) sigue cayendo en la cuarentena (de 2 a 5 s).
const TECHO_EMPEZAR: Duration = Duration::from_secs(10);
const TECHO_EMPEZAR_PRUEBA: Duration = Duration::from_secs(2);
const TECHO_RESPUESTA: Duration = Duration::from_secs(90);
const TECHO_RESPUESTA_PRUEBA: Duration = Duration::from_secs(20);
/// Tras un candidato que no empezó, lo que se espera sin aceptar descargas: la tardía se cancela ahí y no pasa al
/// siguiente. En las páginas de prueba, 3 s: la descarga tardía de prueba empieza a los 3,5 s del clic.
const CUARENTENA: Duration = Duration::from_secs(5);
const CUARENTENA_PRUEBA: Duration = Duration::from_secs(3);
/// Después de terminar las descargas de un candidato, lo que se espera por una segunda del mismo clic.
const QUIETUD: Duration = Duration::from_millis(500);
/// Lo que espera un envío: el botón hasta submitReadyMs (8 s) más la comprobación de 15 s, con margen.
const ESPERA_ENVIAR: Duration = Duration::from_secs(40);

/// The switches that keep hidden panels running.
pub const BROWSER_SWITCHES: [&str; 3] = [
    "--disable-backgrounding-occluded-windows",
    "--disable-renderer-backgrounding",
    "--disable-background-timer-throttling",
];

/// The hosts that serve the test pages.
pub const TEST_HOSTS: [&str; 2] = ["chatcog.test", "chatcog-other.test"];

/// The longest a script may run in a page.
pub const SCRIPT_TIMEOUT: Duration = Duration::from_secs(90);
/// La espera de una navegación (Paneles.EsperaMs) y, por defecto, de una revisión de pares del script de página.
const ESPERA: Duration = Duration::from_secs(30);
/// Los techos de PantallaRonda.cs: leer 60 s, estado y chat vacío 5 s, diagnóstico 30 s.
const ESPERA_LEER: Duration = Duration::from_secs(60);
const ESPERA_CORTA: Duration = Duration::from_secs(5);
const ESPERA_DIAGNOSTICO: Duration = Duration::from_secs(30);
/// La sonda del chat es un agregado de la lectura: una página lenta no la demora.
const ESPERA_SONDA: Duration = Duration::from_secs(2);
/// How often to ask each page whether it is still answering.
pub const POLL_EVERY: Duration = Duration::from_millis(1500);

/// INV-ESC-001: las únicas operaciones del script de página que se piden. Ninguna envía.
pub(crate) const OPERACIONES: [&str; 7] = [
    "escribir",
    "leer",
    "leerCompositor",
    "chatVacio",
    "estado",
    "diagnostico",
    "inputArchivo",
];

/// El lector del informe en un iframe, tal cual Paneles.LectorInforme de la Unity.
const LECTOR_INFORME: &str = "(sel) => { const docs = [document]; for (const f of document.querySelectorAll('iframe')) { try { if (f.contentDocument) docs.push(f.contentDocument); } catch (e) {} } for (const d of docs) { const el = Array.from(d.querySelectorAll(sel)).pop(); if (!el) continue; const c = el.cloneNode(true); c.querySelectorAll('style, script').forEach((n) => n.remove()); const t = c.textContent || ''; if (t.trim().length > 0) return { texto: t, html: el.outerHTML }; } return null; }";

/// How an answer is known to be finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    /// The page showed that it was writing and then that it stopped.
    Seen,
    /// The answer has been still for long enough.
    Deduced,
}

/// What a page says about its chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageState {
    /// Whether it is writing an answer; None if it cannot tell.
    pub generating: Option<bool>,
    /// How the last answer finished; None while it has not.
    pub finished: Option<Finish>,
    /// The page's zoom, in percent; None if it does not say.
    pub zoom: Option<i64>,
    /// How many messages of the person the chat has.
    pub messages: i64,
    /// How many answers the chat has.
    pub answers: i64,
}

/// La descripción de una página, leída una vez: el texto va en cada pedido y el valor contesta lo demás.
pub(crate) struct Spec {
    texto: String,
    valor: Value,
}

impl Spec {
    /// Un texto que no es JSON queda igual, y la página dice qué falló, como siempre.
    pub(crate) fn new(texto: &str) -> Spec {
        Spec {
            texto: texto.into(),
            valor: json::parse(texto).unwrap_or(Value::Null),
        }
    }

    /// La dirección de un chat nuevo; sin ella, una página en blanco.
    pub(crate) fn url(&self) -> String {
        texto_de(campo(&self.valor, "newConversationUrl")).unwrap_or_else(|| "about:blank".into())
    }
}

impl Default for Spec {
    fn default() -> Spec {
        Spec::new("")
    }
}

impl From<Value> for Spec {
    fn from(valor: Value) -> Spec {
        let mut b = Vec::new();
        json::write(&valor, &mut b);
        Spec {
            texto: String::from_utf8_lossy(&b).into_owned(),
            valor,
        }
    }
}

fn fallida<T>(error: Error) -> Reply<T> {
    let (enviar, respuesta) = channel();
    enviar.fail(error);
    respuesta
}

// ------------------------------------------------------------------ navegador y panel

fn rectangulo(x: f64, y: f64, ancho: f64, alto: f64) -> Rect {
    Rect {
        position: LogicalPosition::new(x, y).into(),
        size: LogicalSize::new(ancho, alto).into(),
    }
}

/// D27, A2: a quién se avisa una caída de un proceso del navegador, con su tipo («ProcessFailed …»).
pub(crate) type AlFallar = Rc<dyn Fn(&str)>;

/// How the program wants its browser.
pub struct BrowserOptions {
    /// The browser's own folder: its profiles, sessions and cache.
    pub data: PathBuf,
    /// The title of the windows a page opens.
    pub popup_title: String,
    /// The virtual keys that go to the program even while a page has the keyboard.
    pub app_keys: Vec<u16>,
    /// The folder served as `TEST_HOSTS`; only for tests.
    pub test_pages: Option<PathBuf>,
}

/// One browser, shared by all its panels.
pub struct Browser {
    contexto: Rc<RefCell<WebContext>>,
    titulo: String,
    teclas: Vec<u16>,
    paginas_de_prueba: Option<PathBuf>,
    al_fallar: RefCell<Option<AlFallar>>,
}

impl Browser {
    /// Prepares the browser; it starts with the first panel.
    pub fn new(o: BrowserOptions) -> Browser {
        Browser {
            contexto: Rc::new(RefCell::new(WebContext::new(Some(o.data)))),
            titulo: o.popup_title,
            teclas: o.app_keys,
            paginas_de_prueba: o.test_pages,
            al_fallar: RefCell::default(),
        }
    }

    /// Panels created from now on report here each browser process that fails, only by its kind.
    pub fn on_failure(&self, f: impl Fn(&str) + 'static) {
        *self.al_fallar.borrow_mut() = Some(Rc::new(f));
    }

    /// A panel inside the window, at the given rectangle in logical pixels, still without a page.
    pub fn create_panel(
        &self,
        ventana: &impl HasWindowHandle,
        perfil: &str,
        (x, y, ancho, alto): (f64, f64, f64, f64),
    ) -> Result<Panel, Error> {
        let padre = match ventana.window_handle().map_err(Error::system)?.as_raw() {
            RawWindowHandle::Win32(h) => h.hwnd.get(),
            _ => 0,
        };
        let comun = Rc::new(Comun {
            contexto: self.contexto.clone(),
            titulo: self.titulo.clone(),
            teclas: self.teclas.clone(),
            paginas_de_prueba: self.paginas_de_prueba.clone(),
            perfil: perfil.to_string(),
            padre,
            al_fallar: self.al_fallar.borrow().clone(),
            descargas: Rc::new(RefCell::new(Descargas {
                // Paneles que capturan a la vez comparten la carpeta .parcial de la ronda.
                prefijo: perfil.chars().filter(char::is_ascii_alphanumeric).collect(),
                ..Default::default()
            })),
        });
        let emergente = Rc::default();
        let mut contexto = self.contexto.borrow_mut();
        let constructor = WebViewBuilder::new_with_web_context(&mut contexto)
            .with_bounds(rectangulo(x, y, ancho, alto))
            // PART-046: wry le da el teclado a cada webview al crearlo; un panel nace sin ser el visible.
            .with_focused(false);
        let webview = preparar(constructor, &comun, &emergente)
            .build_as_child(ventana)
            .map_err(Error::system)?;
        drop(contexto);
        enganchar(webview, &comun, emergente, None)
    }
}

/// Lo que comparten un panel y las emergentes que abre (PAN-004: el mismo perfil).
pub(crate) struct Comun {
    contexto: Rc<RefCell<WebContext>>,
    pub(crate) titulo: String,
    teclas: Vec<u16>,
    paginas_de_prueba: Option<PathBuf>,
    perfil: String,
    /// La ventana de la app: a ella vuelven el Tab que sale de la página y las teclas de la app (PAN-012).
    pub(crate) padre: isize,
    al_fallar: Option<AlFallar>,
    /// PART-051: las descargas del panel y de sus emergentes, para la captura de binarios.
    descargas: Rc<RefCell<Descargas>>,
}

/// PART-051 (CAP-017): las descargas de una captura de binarios del panel. Fuera de una captura, sin carpeta.
#[derive(Default)]
pub(crate) struct Descargas {
    pub(crate) carpeta: Option<PathBuf>,
    prefijo: String,
    siguiente: u32,
    /// PART-052: el candidato que espera su descarga. En una captura, sin candidato que espere, toda descarga se
    /// cancela: así una tardía nunca pasa al siguiente.
    espera: Option<usize>,
    pub(crate) hechas: Vec<Descarga>,
}

pub(crate) struct Descarga {
    /// El candidato que esperaba cuando empezó: las dos descargas de un mismo clic son suyas.
    candidato: usize,
    /// El nombre que dio la página: solo texto, nunca forma la ruta.
    nombre: String,
    ruta: PathBuf,
    pub(crate) terminada: Option<bool>,
    /// Cancela su DownloadOperation (Windows).
    pub(crate) cancelar: Option<Box<dyn Fn()>>,
}

#[derive(Debug, PartialEq)]
pub(crate) enum AlEmpezar {
    /// AC8: fuera de una captura la descarga no se toca y sigue como en el navegador.
    DelNavegador,
    /// En una captura, sin candidato que la espere.
    Cancelar,
    /// La ruta propia en la carpeta .parcial.
    Guardar(PathBuf),
}

impl Descargas {
    /// Marca como no terminadas las descargas en curso del candidato (o de todos) y devuelve cómo cancelarlas. Se
    /// llaman con el préstamo suelto: WebView2 puede avisar el cambio de estado dentro de Cancel.
    #[must_use]
    fn cancelar_en_curso(&mut self, candidato: Option<usize>) -> Vec<Box<dyn Fn()>> {
        self.hechas
            .iter_mut()
            .filter(|x| x.terminada.is_none() && candidato.is_none_or(|c| c == x.candidato))
            .filter_map(|x| {
                x.terminada = Some(false);
                x.cancelar.take()
            })
            .collect()
    }
}

/// En una captura, la descarga va al candidato que espera, con la ruta propia en .parcial; el nombre que sugirió
/// la página solo se anota.
pub(crate) fn al_empezar_descarga(d: &mut Descargas, sugerida: &Path) -> AlEmpezar {
    let Some(carpeta) = d.carpeta.as_ref() else {
        return AlEmpezar::DelNavegador;
    };
    let Some(candidato) = d.espera else {
        return AlEmpezar::Cancelar;
    };
    d.siguiente += 1;
    // Con el pid: un temporal huérfano de otra ejecución nunca tiene el mismo nombre.
    let nueva = carpeta.join(format!(
        "{}-{}-{}.parcial",
        d.prefijo,
        std::process::id(),
        d.siguiente
    ));
    let nombre = sugerida
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    d.hechas.push(Descarga {
        candidato,
        nombre,
        ruta: nueva.clone(),
        terminada: None,
        cancelar: None,
    });
    AlEmpezar::Guardar(nueva)
}

pub(crate) fn al_terminar_descarga(d: &mut Descargas, ruta: &Path, ok: bool) {
    if let Some(x) = d
        .hechas
        .iter_mut()
        .find(|x| x.ruta == ruta && x.terminada.is_none())
    {
        x.terminada = Some(ok);
    }
}

/// La última emergente que abrió un panel. Débil: la emergente es de windows::EMERGENTES hasta que se cierra.
pub(crate) type Emergente = Rc<RefCell<Weak<Panel>>>;

/// Lo que se fija antes de crear el webview: perfil, switches y ventanas emergentes.
pub(crate) fn preparar<'a>(
    constructor: WebViewBuilder<'a>,
    comun: &Rc<Comun>,
    emergente: &Emergente,
) -> WebViewBuilder<'a> {
    {
        use wry::{NewWindowResponse, WebViewBuilderExtWindows};
        let (comun2, emergente) = (comun.clone(), emergente.clone());
        // Reemplaza los argumentos por defecto de wry: la Unity pasa solo los tres switches.
        constructor
            .with_additional_browser_args(BROWSER_SWITCHES.join(" "))
            .with_profile_name(&comun.perfil)
            // PART-044 (C5): las páginas en «automático» se ven oscuras; no se toca la configuración de cada una.
            .with_theme(wry::Theme::Dark)
            // IFZ-005: wry apaga el zoom con Ctrl + rueda por defecto; la Unity lo deja como WebView2.
            .with_hotkeys_zoom(true)
            .with_new_window_req_handler(move |_, pedido| {
                match windows::abrir_emergente(&comun2, pedido) {
                    Ok(panel) => {
                        let webview = panel.vista();
                        let panel = Rc::new(panel);
                        *emergente.borrow_mut() = Rc::downgrade(&panel);
                        windows::registrar(panel);
                        NewWindowResponse::Create { webview }
                    }
                    Err(e) => {
                        eprintln!("The window the page asked for could not be opened: {e}");
                        NewWindowResponse::Deny
                    }
                }
            })
    }
}

/// Lo que se engancha al webview ya creado: contadores, teclado y páginas de prueba.
pub(crate) fn enganchar(
    webview: WebView,
    comun: &Rc<Comun>,
    emergente: Emergente,
    ventana: Option<windows::VentanaPropia>,
) -> Result<Panel, Error> {
    let nav = Rc::<RefCell<Navegaciones>>::default();
    let caidas = Rc::<Caidas>::default();
    // Una emergente vive en su ventana propia y siempre está a la vista; un panel, solo desde que pasa al frente.
    let a_la_vista = Rc::new(Cell::new(ventana.is_some()));
    let marcos = windows::seguir_marcos(&webview)?;
    let contenedor = {
        windows::seguir_navegaciones(&webview, &nav)?;
        windows::al_fallar(&webview, comun.al_fallar.clone(), caidas.clone())?;
        windows::permitir_descargas(&webview, comun.descargas.clone())?;
        windows::seguir_descargas(&webview, comun.descargas.clone())?;
        windows::teclado(
            &webview,
            comun.padre,
            a_la_vista.clone(),
            comun.teclas.clone(),
        )?;
        if let Some(v) = &ventana {
            windows::cerrar_con_la_pagina(&webview, v)?;
        }
        if let Some(carpeta) = &comun.paginas_de_prueba {
            windows::servir_carpeta(&webview, carpeta)?;
        }
        windows::contenedor(&webview)?
    };
    Ok(Panel {
        webview,
        nav,
        siguiente_id: Cell::new(1),
        emergente,
        contenedor,
        a_la_vista,
        de_prueba: comun.paginas_de_prueba.is_some(),
        descargas: comun.descargas.clone(),
        caidas,
        marcos,
        _ventana: ventana,
        _gancho: windows::Gancho::nuevo(comun.padre),
        _contexto: comun.contexto.clone(),
    })
}

/// D27, A2: lo que el panel sabe de las caídas de sus procesos.
#[derive(Default)]
pub(crate) struct Caidas {
    pub(crate) renderer: Cell<u64>,
    pub(crate) navegador: Cell<bool>,
}

/// El tipo de ProcessFailed como lo nombra WebView2 (COREWEBVIEW2_PROCESS_FAILED_KIND).
pub(crate) fn tipo_de_caida(k: i32) -> &'static str {
    const TIPOS: [&str; 10] = [
        "BROWSER_PROCESS_EXITED",
        "RENDER_PROCESS_EXITED",
        "RENDER_PROCESS_UNRESPONSIVE",
        "FRAME_RENDER_PROCESS_EXITED",
        "UTILITY_PROCESS_EXITED",
        "SANDBOX_HELPER_PROCESS_EXITED",
        "GPU_PROCESS_EXITED",
        "PPAPI_PLUGIN_PROCESS_EXITED",
        "PPAPI_BROKER_PROCESS_EXITED",
        "UNKNOWN_PROCESS_EXITED",
    ];
    usize::try_from(k)
        .ok()
        .and_then(|i| TIPOS.get(i))
        .copied()
        .unwrap_or("UNKNOWN_PROCESS_EXITED")
}

/// Lo que un programa puede abrir en un panel: una página de internet o una en blanco, nunca un archivo ni un script.
fn se_puede_abrir(url: &str) -> bool {
    url.eq_ignore_ascii_case("about:blank")
        || url
            .get(..8)
            .is_some_and(|e| e.eq_ignore_ascii_case("https://"))
}

/// Si la página que se ve es una de prueba, o todavía ninguna.
fn es_de_prueba(url: &str) -> bool {
    matches!(url, "" | "about:blank")
        || TEST_HOSTS
            .iter()
            .any(|h| origen(url).is_ok_and(|o| o == format!("https://{h}")))
}

/// PAN-005: `/(logout|log-out|signout|sign-out)(\b|/|\?|$)`, sin distinguir mayúsculas, como panel.cpp.
pub(crate) fn es_cierre_de_sesion(url: &str) -> bool {
    let url = url.to_ascii_lowercase();
    let b = url.as_bytes();
    b.iter().enumerate().any(|(i, &c)| {
        c == b'/'
            && ["logout", "log-out", "signout", "sign-out"]
                .iter()
                .any(|w| {
                    let fin = i + 1 + w.len();
                    // \b de ECMAScript tras la palabra: lo que sigue no es [A-Za-z0-9_]; «/», «?» y el final ya lo cumplen.
                    b[i + 1..].starts_with(w.as_bytes())
                        && b.get(fin)
                            .is_none_or(|&s| !(s.is_ascii_alphanumeric() || s == b'_'))
                })
    })
}

/// Lo que cuentan los eventos de navegación del panel, como panel.cpp.
#[derive(Default)]
pub(crate) struct Navegaciones {
    iniciadas: u64,
    terminadas: u64,
    /// Navegaciones canceladas por ir a un cierre de sesión (PAN-005).
    pub(crate) bloqueadas: u64,
    pub(crate) ultima_bloqueada: String,
    /// La espera de `navegar` y el id de la navegación que le toca, en cuanto empieza.
    espera: Option<(Option<u64>, ReplySender<()>)>,
    /// La URL que pidió `navegar`: una navegación anterior que empieza tarde no se toma por la suya.
    url_esperada: Option<String>,
}

/// La URL como la compara la espera: esquema y host en minúsculas, sin el puerto por defecto ni la barra final.
// shortcut: no decodifica escapes %XX; si WebView2 los reescribe, la espera cae en su techo y avisa.
fn url_comparable(u: &str) -> String {
    let u = u.trim_end_matches('/');
    let Some((esquema, resto)) = u.split_once("://") else {
        return u.to_string();
    };
    let esquema = esquema.to_ascii_lowercase();
    let (host, camino) = resto.split_at(resto.find(['/', '?', '#']).unwrap_or(resto.len()));
    let mut host = host.to_ascii_lowercase();
    let defecto = if esquema == "https" { ":443" } else { ":80" };
    if host.ends_with(defecto) {
        host.truncate(host.len() - defecto.len());
    }
    format!("{esquema}://{host}{camino}")
}

impl Navegaciones {
    /// `url` None (recargar): vale la primera navegación que empiece.
    fn esperar(&mut self, url: Option<&str>, enviar: ReplySender<()>) {
        self.espera = Some((None, enviar));
        self.url_esperada = url.map(url_comparable);
    }

    /// Una navegación nueva (no una redirección) empezó.
    pub(crate) fn empezo(&mut self, id: u64, uri: &str) {
        self.iniciadas += 1;
        let suya = self
            .url_esperada
            .as_deref()
            .is_none_or(|u| u == url_comparable(uri));
        if let Some((esperada, _)) = &mut self.espera
            && suya
        {
            *esperada = Some(id);
        }
    }

    /// Una navegación terminó; si es la que espera `navegar`, devuelve a quién avisar.
    // Revisión PART-011, hallazgo 9: la de una navegación anterior trae otro id y no resuelve la nueva.
    pub(crate) fn termino(&mut self, id: u64) -> Option<ReplySender<()>> {
        self.terminadas += 1;
        match self.espera {
            Some((Some(esperada), _)) if esperada == id => self.espera.take().map(|(_, e)| e),
            _ => None,
        }
    }
}

/// Un envío que falló. `tras_el_pedido`: el pedido ya salió hacia la página, así que el clic pudo ocurrir; antes
/// del pedido (panel sin abrir, guarda de pruebas, script que no cargó) se sabe que no se pulsó nada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ErrorEnvio {
    pub(crate) error: Error,
    pub(crate) tras_el_pedido: bool,
}

/// One page of a provider, inside the program's window.
pub struct Panel {
    webview: WebView,
    nav: Rc<RefCell<Navegaciones>>,
    siguiente_id: Cell<u64>,
    /// La última ventana emergente que abrió (window.open), en su mismo perfil.
    emergente: Emergente,
    /// La ventana hija donde wry pone el webview: con ella se apila, se mide y se sabe si sigue abierto.
    contenedor: isize,
    /// Si es el que se ve. Un panel que no se ve no se queda con el teclado (PART-046).
    a_la_vista: Rc<Cell<bool>>,
    /// Abierto con las páginas de prueba: solo así se puede borrar el perfil entero.
    de_prueba: bool,
    /// PART-051: las descargas del panel (las mismas de Comun).
    descargas: Rc<RefCell<Descargas>>,
    /// D27, A2: las veces que cayó el proceso de su página y si cayó el del navegador entero.
    caidas: Rc<Caidas>,
    /// Los iframes del marco principal con su URL, para leer el informe en uno de otro origen.
    marcos: windows::Marcos,
    /// Revisión PART-011, hallazgo 5: los campos se sueltan en orden, así el contexto sobrevive al webview,
    /// y la ventana propia de una emergente se cierra después de soltar su webview.
    pub(crate) _ventana: Option<windows::VentanaPropia>,
    _gancho: windows::Gancho,
    _contexto: Rc<RefCell<WebContext>>,
}

/// What a page gave when its answer was read.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Reading {
    /// The answer, as text.
    pub text: Text,
    /// The answer, as the page's own HTML.
    pub html: Option<Text>,
    /// The sources the page shows apart from the answer: title and address.
    pub sources: Vec<(String, String)>,
    /// Whether the page was still writing.
    pub generating: Option<bool>,
    /// How the page tells that it finished, from its spec.
    pub completion_kind: Option<String>,
    /// How long the answer had been still, in milliseconds.
    pub quiescence_ms: Option<i64>,
    /// The model the page says it used.
    pub model_label: Option<Text>,
    /// The person's message the answer belongs to.
    pub user_text: Option<Text>,
    /// The person's last message in the chat.
    pub last_user_text: Option<Text>,
    /// How many links the answer has.
    pub source_links: Option<i64>,
    /// The files the answer shows in cards: title and content, or None if it could not be read in 15 s.
    pub files: Vec<(String, Option<Text>)>,
    /// How many messages of the person the chat has; None if the page cannot tell.
    pub user_messages: Option<i64>,
    /// Whether the last answer offers a download.
    pub download_link: bool,
    /// Why the reading is not good.
    pub problem: Option<Error>,
}

/// Where a file of an answer comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// An image shown in the answer.
    Image,
    /// A download the answer offers.
    Download,
}

/// Why a file of an answer could not be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileProblem {
    /// The answer had more than `MAX_FILES`.
    TooMany,
    /// The time for the whole answer ran out.
    OutOfTime,
    /// The page did not hand it over.
    NotDelivered,
    /// It is over the size limit.
    TooBig,
    /// The download did not start.
    NotStarted,
    /// The download did not finish.
    NotFinished,
}

/// A file of an answer, saved or not.
#[derive(Debug, Clone, PartialEq)]
pub struct AnswerFile {
    /// Where it comes from.
    pub origin: Origin,
    /// The name the page gives it.
    pub name: String,
    /// Where it was saved, or why it was not.
    pub file: Result<PathBuf, FileProblem>,
}

/// The most files taken from one answer.
pub const MAX_FILES: usize = 12;

/// What was left in the composer after pasting, in UTF-16 units.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Pasted {
    /// How long the text to paste was.
    pub written: i64,
    /// How long the text in the composer is.
    pub present: i64,
    /// The text in the composer.
    pub found: Text,
}

/// Lo que quedó al escribir y lo que hace falta para enviarlo después.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Escrito {
    pub(crate) pegado: Pasted,
    /// Lo que quedó en el compositor, sin la invocación de skill que ya estaba.
    pub(crate) para_enviar: Text,
    /// Los mensajes de la persona y las respuestas que había en el chat.
    pub(crate) mensajes: i64,
    pub(crate) respuestas: i64,
}

/// Why a paste is not good. Nothing was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasteError {
    /// The page has no composer.
    NoComposer,
    /// The composer already had text; it was left as it was.
    Draft { found: Text },
    /// The page changed the text.
    Changed {
        written: i64,
        present: i64,
        found: Text,
    },
    /// The page did not get to write.
    Failed(Error),
}

impl Panel {
    /// Places the page in the window, in logical pixels.
    pub fn set_rect(&self, x: f64, y: f64, ancho: f64, alto: f64) -> Result<(), Error> {
        self.webview
            .set_bounds(rectangulo(x, y, ancho, alto))
            .map_err(Error::system)
    }

    /// Opens an `https:` address or `about:blank`; it starts at once and the future ends when the page loaded.
    // Un cierre de sesión se bloquea antes de navegar: WebView2 cuenta Navigate como iniciada por la persona.
    pub fn navigate(&self, url: &str) -> impl Future<Output = Result<(), Error>> + use<> {
        let bloqueada = Error::SignOutBlocked { url: url.into() };
        let (nav, antes) = (self.nav.clone(), self.blocked());
        let carga = if !se_puede_abrir(url) {
            fallida(Error::AddressNotAllowed { url: url.into() })
        } else if es_cierre_de_sesion(url) {
            let mut n = self.nav.borrow_mut();
            n.bloqueadas += 1;
            n.ultima_bloqueada = url.to_string();
            fallida(bloqueada.clone())
        } else {
            let (enviar, respuesta) = channel();
            self.nav.borrow_mut().esperar(Some(url), enviar);
            match self.webview.load_url(url) {
                Ok(()) => respuesta.with_timeout(
                    ESPERA,
                    Error::NavigateTimeout {
                        url: url.into(),
                        wait: ESPERA,
                    },
                ),
                Err(e) => {
                    self.nav.borrow_mut().espera.take();
                    fallida(Error::system(e))
                }
            }
        };
        async move {
            carga.await?;
            // WebView2 da por terminada también la navegación cancelada: sin esto, una bloqueada pasaría por éxito.
            if nav.borrow().bloqueadas > antes {
                return Err(bloqueada);
            }
            Ok(())
        }
    }

    /// Reloads the page and ends when it loaded; it works on a page that does not answer.
    pub fn reload(&self) -> Reply<()> {
        let (enviar, respuesta) = channel();
        self.nav.borrow_mut().esperar(None, enviar);
        if let Err(e) = self.webview.reload() {
            self.nav.borrow_mut().espera.take();
            return fallida(Error::system(e));
        }
        respuesta.with_timeout(ESPERA, Error::ReloadTimeout { wait: ESPERA })
    }

    /// Waits up to 30 s for the first page to load, for a window that a page opened.
    pub async fn wait_loaded(&self) {
        let limite = Instant::now() + ESPERA;
        while self.nav.borrow().terminadas == 0 && Instant::now() < limite {
            let _ = sleep(Duration::from_millis(50)).await;
        }
    }

    /// How many times the page started to go to an address; the blocked ones do not count.
    pub fn navigations(&self) -> u64 {
        self.nav.borrow().iniciadas
    }

    /// How many times the page's process failed; the page reloads by itself.
    pub fn crashes(&self) -> u64 {
        self.caidas.renderer.get()
    }

    /// Whether the whole browser failed: this panel is of no use and has to be opened again.
    pub fn browser_gone(&self) -> bool {
        self.caidas.navegador.get()
    }

    /// How many times the page was kept from signing out.
    pub fn blocked(&self) -> u64 {
        self.nav.borrow().bloqueadas
    }

    /// The last sign-out address that was blocked; empty if none was.
    pub fn last_blocked(&self) -> String {
        self.nav.borrow().ultima_bloqueada.clone()
    }

    /// The last window this page opened, while it is open.
    pub fn popup(&self) -> Option<Rc<Panel>> {
        self.emergente.borrow().upgrade()
    }

    /// Gives the keyboard to the page.
    pub fn focus(&self) -> Result<(), Error> {
        self.webview.focus().map_err(Error::system)
    }

    /// Runs a script and answers its result as JSON; only on the test pages.
    pub fn run_script(&self, js: &str) -> Reply<String> {
        if !self.en_pagina_de_prueba() {
            return fallida(Error::TestPagesOnly);
        }
        self.ejecutar(js)
    }

    /// Con las páginas de prueba y, además, en una de ellas: la app abierta con -paginasdeprueba puede ir a una real.
    fn en_pagina_de_prueba(&self) -> bool {
        self.de_prueba && self.webview.url().is_ok_and(|u| es_de_prueba(&u))
    }

    /// Como `run_script`, para lo que el motor hace en cualquier página.
    fn ejecutar(&self, js: &str) -> Reply<String> {
        let wait = SCRIPT_TIMEOUT;
        self.ejecutar_o(js, wait, Error::ScriptTimeout { wait })
    }

    /// Ejecuta con `techo`; si vence, responde `error`.
    fn ejecutar_o(&self, js: &str, techo: Duration, error: Error) -> Reply<String> {
        let (enviar, respuesta) = channel();
        let enviar = Mutex::new(Some(enviar));
        let r = self
            .webview
            .evaluate_script_with_callback(js, move |resultado| {
                if let Some(e) = enviar.lock().unwrap_or_else(|p| p.into_inner()).take() {
                    e.send(resultado);
                }
            });
        match r {
            Ok(()) => respuesta.with_timeout(techo, error),
            Err(e) => fallida(Error::system(e)),
        }
    }

    /// Pulsa el botón que abre un chat nuevo (`nuevaConversacion.boton` de la descripción): Muse abre en «Chat
    /// principal» y el suyo es un chat paralelo. false si todavía no está; true si se pulsó o no hay botón que pulsar.
    pub(crate) async fn pulsar_chat_nuevo(&self, spec: &Spec) -> bool {
        let Some(boton @ Value::Text(_)) =
            campo(&spec.valor, "nuevaConversacion").and_then(|n| campo(n, "boton"))
        else {
            return true;
        };
        // El selector va como literal JSON (escapado), no la descripción entera.
        let mut js = b"(()=>{const b=document.querySelector(".to_vec();
        json::write(boton, &mut js);
        js.extend_from_slice(b"); if(!b) return false; b.click(); return true;})()");
        self.ejecutar(&String::from_utf8_lossy(&js))
            .await
            .is_ok_and(|r| r == "true")
    }

    /// Cuántos mensajes de la persona tiene el chat y si la última respuesta trae un enlace de descarga. Sin
    /// selector o sin poder mirar, no se dice nada.
    // shortcut: ignora `exclude` de la descripción y no mira dentro de iframes; si un proveedor deja el enlace ahí,
    // ampliar.
    pub(crate) async fn sondear_chat(&self, spec: &Spec) -> (Option<i64>, bool) {
        if spec.valor == Value::Null {
            return (None, false);
        }
        let error = Error::ScriptTimeout { wait: ESPERA_SONDA };
        let js = SONDA_JS.trim_end().replace("__SPEC__", &spec.texto);
        let Ok(r) = self.ejecutar_o(&js, ESPERA_SONDA, error).await else {
            return (None, false);
        };
        let (n, enlace) = r.trim_matches('"').split_once(',').unwrap_or(("-1", "0"));
        (n.parse().ok().filter(|n| *n >= 0), enlace == "1")
    }

    /// Una operación del script de página (escribir, leerCompositor, chatVacio…), como Paneles.cs:
    /// inyecta el script si la página no lo tiene, lo pide y consulta cada 100 ms hasta el techo.
    async fn correr(
        &self,
        op: &str,
        spec: &Spec,
        texto: Option<&Text>,
        espera: Duration,
    ) -> Result<Value, Error> {
        if !OPERACIONES.contains(&op) {
            return Err(Error::UnknownOperation {
                operation: op.into(),
            });
        }
        let datos: Vec<_> = texto
            .map(|t| ("texto", Value::Text(t.clone())))
            .into_iter()
            .collect();
        self.pedir_al_script(None, op, spec, &datos, espera, &Cell::new(false))
            .await
    }

    /// ESC-016 y ESC-017: pulsa enviar con enviar.js solo si el compositor sigue con `texto` y el chat tiene
    /// `previos` mensajes, contando los de la persona y las respuestas (0 en un chat nuevo); responde el estado de
    /// enviar.js y si se comprobó que salió. Nunca reintenta.
    /// INV-ESC-001: en las pruebas, solo en las páginas de prueba.
    pub(crate) async fn pulsar_enviar(
        &self,
        spec: &Spec,
        texto: &Text,
        previos: i64,
    ) -> Result<(String, bool), ErrorEnvio> {
        let pedido_hecho = Cell::new(false);
        let error = |error: Error| ErrorEnvio {
            error,
            tras_el_pedido: pedido_hecho.get(),
        };
        if self.de_prueba {
            let host = self
                .ejecutar_o("location.hostname", ESPERA_CORTA, Error::NoHost)
                .await
                .map_err(error)?;
            if !TEST_HOSTS.iter().any(|h| host == format!("\"{h}\"")) {
                return Err(error(Error::SendOnTestPagesOnly { host }));
            }
        }
        let r = self
            .pedir_al_script(
                Some(("__chatcogSend", ENVIAR_JS, "chatcog-enviar")),
                "enviar",
                spec,
                &[
                    ("texto", Value::Text(texto.clone())),
                    ("previos", Value::Integer(previos)),
                ],
                ESPERA_ENVIAR,
                &pedido_hecho,
            )
            .await
            .map_err(error)?;
        Ok((
            texto_de(campo(&r, "estado")).unwrap_or_default(),
            campo(&r, "comprobado") == Some(&Value::Bool(true)),
        ))
    }

    /// Inyecta pagina.js (y, si viene, el script de `extra` con su objeto global) y hace el pedido al objeto.
    async fn pedir_al_script(
        &self,
        extra: Option<(&str, &str, &str)>,
        op: &str,
        spec: &Spec,
        datos: &[(&str, Value)],
        espera: Duration,
        pedido_hecho: &Cell<bool>,
    ) -> Result<Value, Error> {
        // Revisión PART-011, hallazgo 3: cada script de adentro corta en lo que le queda a la operación,
        // así una página colgada no estira la espera hasta el techo de 90 s de cada ejecutar.
        let limite = Instant::now() + espera;
        let vencida = Error::OperationTimeout {
            operation: op.into(),
            wait: espera,
        };
        let ejecutar = |js: &str| {
            let resta = limite.saturating_duration_since(Instant::now());
            self.ejecutar_o(js, resta.min(SCRIPT_TIMEOUT), vencida.clone())
        };
        while ejecutar("typeof window.__chatcog").await? != "\"object\"" {
            let r = ejecutar(&format!("{PAGINA_JS}\n;'ok'")).await?;
            // Vacío: el documento se estaba reemplazando (carga en curso). Se inyecta de nuevo, no se repite el pedido.
            if r.is_empty() && Instant::now() < limite {
                let _ = sleep(Duration::from_millis(100)).await;
                continue;
            }
            if r != "\"ok\"" {
                return Err(Error::PageScriptNotLoaded { answer: r });
            }
        }
        let objeto = extra.map_or("__chatcog", |(o, _, _)| o);
        if let Some((o, js, huella)) = extra
            && ejecutar(&format!("window.{o}?.huella")).await? != format!("\"{huella}\"")
        {
            let r = ejecutar(&format!("{js}\n;'ok'")).await?;
            if r != "\"ok\"" {
                return Err(Error::ScriptNotLoaded {
                    script: o.into(),
                    answer: r,
                });
            }
        }
        let id = format!("pedido-{}", self.siguiente_id.get());
        self.siguiente_id.set(self.siguiente_id.get() + 1);
        let mut pedido = b"{\"id\":".to_vec();
        json::escape(&id.as_str().into(), &mut pedido);
        pedido.extend_from_slice(b",\"op\":");
        json::escape(&op.into(), &mut pedido);
        pedido.extend_from_slice(b",\"spec\":");
        pedido.extend_from_slice(spec.texto.as_bytes());
        for (nombre, valor) in datos {
            pedido.push(b',');
            json::escape(&(*nombre).into(), &mut pedido);
            pedido.push(b':');
            // Cada surrogate suelto queda como \uXXXX: el pedido es UTF-8 válido y nada se pierde.
            json::write(valor, &mut pedido);
        }
        pedido.push(b'}');
        // Desde aquí el clic pudo ocurrir aunque la respuesta falle (revisión PART-021, hallazgo 6).
        pedido_hecho.set(true);
        let pedir = llamada("pedir", &String::from_utf8_lossy(&pedido), objeto);
        let r = ejecutar(&pedir).await?;
        if r != "\"ok\"" {
            let codigo = json::parse(&r).and_then(|v| texto_de(Some(&v)));
            return Err(Error::from_request(codigo.as_deref(), r));
        }
        let consultar = llamada("consultar", &id, objeto);
        loop {
            let crudo = ejecutar(&consultar).await?;
            let estado = json::parse(&crudo)
                .and_then(|v| match v {
                    Value::Text(t) => t.as_str().and_then(json::parse),
                    _ => None,
                })
                .ok_or(Error::AnswerNotJson { answer: crudo })?;
            match texto_de(campo(&estado, "estado")).as_deref() {
                Some("listo") => {
                    return Ok(campo(&estado, "resultado").cloned().unwrap_or(Value::Null));
                }
                Some("error") => {
                    return Err(Error::from_page(
                        texto_de(campo(&estado, "error")).unwrap_or_default(),
                    ));
                }
                _ => {}
            }
            let resta = limite.saturating_duration_since(Instant::now());
            if resta.is_zero() {
                return Err(vencida);
            }
            sleep(resta.min(Duration::from_millis(100))).await?;
        }
    }

    /// PART-051 (CAP-017): las imágenes (128 × 128 o más) y las descargas del turno según spec.binarios, una por
    /// una, a `parcial`. Solo pulsa lo que nombra la spec; nunca envía. Vacío si la spec no tiene «binarios».
    pub(crate) async fn capturar_binarios(
        &self,
        spec: &Spec,
        parcial: &Path,
    ) -> Result<Vec<AnswerFile>, Error> {
        let (empezar, terminar, respuesta, cuarentena) = if self.de_prueba {
            (
                TECHO_EMPEZAR_PRUEBA,
                TECHO_DESCARGA_PRUEBA,
                TECHO_RESPUESTA_PRUEBA,
                CUARENTENA_PRUEBA,
            )
        } else {
            (TECHO_EMPEZAR, TECHO_DESCARGA, TECHO_RESPUESTA, CUARENTENA)
        };
        // CAP-017: la captura de una respuesta no pasa de su techo, contando lo que tarda la página en contestar.
        let vence = Instant::now() + respuesta;
        let resta = || vence.saturating_duration_since(Instant::now());
        let o_vencido = |m| {
            if resta().is_zero() {
                FileProblem::OutOfTime
            } else {
                m
            }
        };
        let pedir = |op: &'static str, k: Option<Text>| async move {
            self.pedir_al_script(
                Some(BINARIOS),
                op,
                spec,
                &k.map(|k| ("texto", Value::Text(k)))
                    .into_iter()
                    .collect::<Vec<_>>(),
                ESPERA_LEER.min(resta()),
                &Cell::new(false),
            )
            .await
        };
        let candidatos: Vec<(Origin, String)> = match pedir("listar", None).await? {
            Value::List(l) => l
                .iter()
                .map(|c| {
                    let origen = match texto_de(campo(c, "origen")).as_deref() {
                        Some("imagen") => Origin::Image,
                        _ => Origin::Download,
                    };
                    (origen, texto_de(campo(c, "nombre")).unwrap_or_default())
                })
                .collect(),
            _ => Vec::new(),
        };
        if candidatos.is_empty() {
            return Ok(Vec::new());
        }
        std::fs::create_dir_all(parcial).map_err(|e| Error::Folder {
            path: parcial.into(),
            message: e.to_string(),
        })?;
        {
            let mut d = self.descargas.borrow_mut();
            d.carpeta = Some(parcial.to_path_buf());
            d.espera = None;
            d.hechas.clear();
        }
        // Al salir, también por un error, se cancela lo que siga en curso y las descargas vuelven a ser las del
        // navegador.
        struct Fin<'a>(&'a RefCell<Descargas>);
        impl Drop for Fin<'_> {
            fn drop(&mut self) {
                let cancelar = {
                    let mut d = self.0.borrow_mut();
                    d.espera = None;
                    d.carpeta = None;
                    let c = d.cancelar_en_curso(None);
                    // Suelta las operaciones terminadas: su manejador guarda una referencia a las descargas.
                    d.hechas.iter_mut().for_each(|x| x.cancelar = None);
                    c
                };
                cancelar.iter().for_each(|c| c());
            }
        }
        let _fin = Fin(&self.descargas);
        let esperar = |hasta: Instant| {
            sleep(
                hasta
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(100)),
            )
        };
        let mut entregas = Vec::new();
        for (k, (origen, nombre)) in candidatos.into_iter().enumerate() {
            let con = |file| AnswerFile {
                origin: origen,
                name: nombre.clone(),
                file,
            };
            if k >= MAX_FILES {
                entregas.push(con(Err(FileProblem::TooMany)));
                continue;
            }
            if resta().is_zero() {
                entregas.push(con(Err(FileProblem::OutOfTime)));
                continue;
            }
            self.descargas.borrow_mut().espera = Some(k);
            let pedido = pedir("entregar", Some(k.to_string().into())).await;
            let motivo = match &pedido {
                Err(_) => Some(o_vencido(FileProblem::NotDelivered)),
                Ok(v) if matches!(campo(v, "omitir"), Some(Value::Bool(true))) => {
                    self.descargas.borrow_mut().espera = None;
                    continue;
                }
                Ok(v) => match texto_de(campo(v, "motivo")).as_deref() {
                    None => None,
                    Some("grande") => Some(FileProblem::TooBig),
                    Some(_) => Some(FileProblem::NotDelivered),
                },
            };
            // Sin candidato que espere, una descarga tardía de este (el clic pudo pedirla) se cancela al empezar.
            let aislar = async || {
                let hasta = (Instant::now() + cuarentena).min(vence);
                while Instant::now() < hasta {
                    esperar(hasta).await?;
                }
                Ok::<(), Error>(())
            };
            if let Some(m) = motivo {
                self.descargas.borrow_mut().espera = None;
                entregas.push(con(Err(m)));
                if origen == Origin::Download {
                    aislar().await?;
                }
                continue;
            }
            let suyas = |d: &Descargas| d.hechas.iter().filter(|x| x.candidato == k).count();
            // Que empiece: hasta 10 s (y nunca después del techo de la respuesta).
            let limite = (Instant::now() + empezar).min(vence);
            while suyas(&self.descargas.borrow()) == 0 && Instant::now() < limite {
                esperar(limite).await?;
            }
            if suyas(&self.descargas.borrow()) == 0 {
                self.descargas.borrow_mut().espera = None;
                entregas.push(con(Err(o_vencido(FileProblem::NotStarted))));
                aislar().await?;
                continue;
            }
            // Que terminen todas las suyas, con un momento de quietud por si el mismo clic baja otra.
            let limite = (Instant::now() + terminar).min(vence);
            let mut quieto: Option<(Instant, usize)> = None;
            while Instant::now() < limite {
                let (n, abiertas) = {
                    let d = self.descargas.borrow();
                    let n = suyas(&d);
                    let abiertas = d
                        .hechas
                        .iter()
                        .any(|x| x.candidato == k && x.terminada.is_none());
                    (n, abiertas)
                };
                quieto = match quieto {
                    _ if abiertas => None,
                    Some((desde, m)) if m == n => {
                        if desde.elapsed() >= QUIETUD {
                            break;
                        }
                        Some((desde, m))
                    }
                    _ => Some((Instant::now(), n)),
                };
                esperar(limite).await?;
            }
            let mut d = self.descargas.borrow_mut();
            d.espera = None;
            let vencida = o_vencido(FileProblem::NotFinished);
            for x in d.hechas.iter().filter(|x| x.candidato == k) {
                entregas.push(match x.terminada {
                    // La descarga trae el nombre que le da la página; la imagen, el de su alt.
                    Some(true) if origen == Origin::Download && !x.nombre.is_empty() => {
                        AnswerFile {
                            origin: origen,
                            name: x.nombre.clone(),
                            file: Ok(x.ruta.clone()),
                        }
                    }
                    Some(true) => con(Ok(x.ruta.clone())),
                    Some(false) => con(Err(FileProblem::NotDelivered)),
                    None => con(Err(vencida)),
                });
            }
            let cancelar = d.cancelar_en_curso(Some(k));
            drop(d);
            cancelar.iter().for_each(|c| c());
        }
        Ok(entregas)
    }

    /// The version of the browser.
    pub fn browser_version(&self) -> Result<String, Error> {
        windows::version(&self.webview)
    }

    /// The command line the browser is running with, as Windows gives it.
    pub fn browser_command_line(&self) -> Result<String, Error> {
        windows::linea_de_comandos(&self.webview)
    }

    /// The profile the browser says it is using.
    pub fn profile(&self) -> Result<String, Error> {
        windows::perfil(&self.webview)
    }

    /// Whether Ctrl and the wheel, or Ctrl and + or -, change the page's zoom.
    pub fn zoom_keys_enabled(&self) -> Result<bool, Error> {
        windows::zoom_con_teclas(&self.webview)
    }

    /// Puts the page above the other panels; they keep running.
    pub fn bring_to_front(&self) {
        self.a_la_vista.set(true);
        windows::apilar(self.contenedor, true);
    }

    /// Moves the page out of the window at that size, still running; the keyboard goes back to the program.
    pub fn move_out(&self, ancho: f64, alto: f64) -> Result<(), Error> {
        self.a_la_vista.set(false);
        let tenia = windows::con_teclado(self.contenedor);
        // El teclado vuelve aunque no se haya podido mover: ya no está a la vista.
        let movido = self.set_rect(-ancho - 100.0, 0.0, ancho, alto);
        if tenia {
            self.webview.focus_parent().map_err(Error::system)?;
        }
        movido
    }

    /// Whether it was brought to the front and not moved out since.
    pub fn is_shown(&self) -> bool {
        self.a_la_vista.get()
    }

    /// Puts the page below the other panels.
    pub fn send_to_back(&self) {
        windows::apilar(self.contenedor, false);
    }

    /// Whether it is the topmost panel, by the real order of the windows.
    pub fn is_front(&self) -> bool {
        windows::es_frente(self.contenedor)
    }

    /// Where it really is inside the window that holds it, in physical pixels: x, y, width and height.
    pub fn real_rect(&self) -> (i32, i32, i32, i32) {
        windows::rect_real(self.contenedor)
    }

    /// Whether it is still open; a window that a page opened can close itself.
    pub fn is_open(&self) -> bool {
        windows::existe(self.contenedor)
    }

    /// Calls a method of the DevTools protocol and answers its JSON; only on the test pages.
    pub fn devtools(&self, metodo: &str, parametros: &str) -> Reply<String> {
        if !self.en_pagina_de_prueba() {
            return fallida(Error::TestPagesOnly);
        }
        self.pedir_a_devtools(metodo, parametros)
    }

    /// Como `devtools`, para lo que el motor hace en cualquier página.
    fn pedir_a_devtools(&self, metodo: &str, parametros: &str) -> Reply<String> {
        match windows::devtools(&self.webview, metodo, parametros) {
            Ok(r) => r.with_timeout(
                SCRIPT_TIMEOUT,
                Error::DevToolsTimeout {
                    method: metodo.into(),
                    wait: SCRIPT_TIMEOUT,
                },
            ),
            Err(e) => fallida(e),
        }
    }

    /// A picture of the page as it looks now, in PNG.
    pub fn preview(&self) -> Reply<Vec<u8>> {
        match windows::capturar_vista(&self.webview) {
            Ok(r) => r.with_timeout(
                SCRIPT_TIMEOUT,
                Error::PreviewTimeout {
                    wait: SCRIPT_TIMEOUT,
                },
            ),
            Err(e) => fallida(e),
        }
    }

    /// Erases everything the profile of this panel stored; only on the test pages.
    pub fn forget_everything(&self) -> Reply<()> {
        if !self.en_pagina_de_prueba() {
            return fallida(Error::TestPagesOnly);
        }
        match windows::borrar_datos(&self.webview) {
            Ok(r) => r.with_timeout(
                SCRIPT_TIMEOUT,
                Error::ForgetTimeout {
                    wait: SCRIPT_TIMEOUT,
                },
            ),
            Err(e) => fallida(e),
        }
    }

    /// INV-PAN-003: borra solo lo que guardó el sitio de esa URL; en el perfil compartido, la sesión de un
    /// proveedor sin tocar la de Google ni la de los demás.
    pub(crate) fn borrar_sitio(&self, url: &str) -> Reply<String> {
        let origen = match origen(url) {
            Ok(o) => o,
            Err(e) => return fallida(e),
        };
        let mut p = b"{\"origin\":".to_vec();
        json::escape(&origen.as_str().into(), &mut p);
        p.extend_from_slice(b",\"storageTypes\":\"all\"}");
        self.pedir_a_devtools("Storage.clearDataForOrigin", &String::from_utf8_lossy(&p))
    }

    /// PAN-013 (D25): suelta el archivo sobre el compositor con un arrastre simulado de DevTools
    /// (dragEnter, dragOver, drop), como Paneles.Adjuntar: Gemini y Mistral no tienen `<input type=file>`
    /// hasta abrir su menú y Qwen ignora el suyo. Un solo camino.
    pub(crate) async fn adjuntar(&self, spec: &Spec, rutas: &[PathBuf]) -> Result<(), Error> {
        // PART-053: varios archivos en un solo arrastre, como los suelta una persona.
        if let Some(falta) = rutas.iter().find(|r| !r.is_file()) {
            return Err(Error::FileMissing {
                path: falta.clone(),
            });
        }
        let selector = campo(&spec.valor, "composer")
            .and_then(|c| texto_de(campo(c, "selector")))
            .unwrap_or_default();
        let mut js = b"JSON.stringify((() => { const el = document.querySelector(".to_vec();
        json::escape(&selector.as_str().into(), &mut js);
        js.extend_from_slice(
            b"); if (!el) return null; const r = el.getBoundingClientRect(); \
const arriba = Math.max(r.top, 0), abajo = Math.min(r.bottom, innerHeight); \
return { x: Math.round(r.left + r.width / 2), y: Math.round((arriba + abajo) / 2) }; })())",
        );
        let crudo = self.ejecutar(&String::from_utf8_lossy(&js)).await?;
        let punto = json::parse(&crudo).and_then(|v| match v {
            Value::Text(t) => t.as_str().and_then(json::parse),
            _ => None,
        });
        let xy = |k| match punto.as_ref().and_then(|p| campo(p, k)) {
            Some(Value::Integer(n)) => Some(*n),
            _ => None,
        };
        let (Some(x), Some(y)) = (xy("x"), xy("y")) else {
            return Err(Error::NoComposer);
        };
        let mut datos = b"{\"items\":[],\"files\":[".to_vec();
        for (i, ruta) in rutas.iter().enumerate() {
            let ruta = std::path::absolute(ruta).map_err(Error::system)?;
            if i > 0 {
                datos.push(b',');
            }
            json::escape(&ruta.to_string_lossy().as_ref().into(), &mut datos);
        }
        datos.extend_from_slice(b"],\"dragOperationsMask\":1}");
        let datos = String::from_utf8_lossy(&datos);
        for tipo in ["dragEnter", "dragOver", "drop"] {
            let p = format!("{{\"type\":\"{tipo}\",\"x\":{x},\"y\":{y},\"data\":{datos}}}");
            self.pedir_a_devtools("Input.dispatchDragEvent", &p).await?;
            sleep(Duration::from_millis(150)).await?;
        }
        Ok(())
    }

    /// ESC-001 a ESC-004: escribe sin enviar. El script no pisa un borrador y verifica que el texto asentó;
    /// responde lo que quedó en el compositor.
    pub(crate) async fn escribir(
        &self,
        spec: &Spec,
        texto: &Text,
        espera: Duration,
    ) -> Result<Escrito, PasteError> {
        let r = self
            .correr("escribir", spec, Some(texto), espera)
            .await
            .map_err(PasteError::Failed)?;
        let entero = |k| entero_de(campo(&r, k)).unwrap_or(0);
        let (written, present) = (entero("caracteresEscritos"), entero("caracteresPresentes"));
        let found = match campo(&r, "textoFinal") {
            Some(Value::Text(t)) => t.clone(),
            _ => Text::default(),
        };
        // El script no lanza: responde ok:false con su código (compositor ausente, borrador, texto que no asentó).
        let codigo = texto_de(campo(&r, "error"));
        let para_enviar = match campo(&r, "sinInvocacion") {
            Some(Value::Text(t)) => t.clone(),
            _ => Text::default(),
        };
        // Una página que agrega espacios junto a la puntuación (el chip que ChatGPT hace con cada enlace) no cambió
        // el texto: se acepta, y al enviar se compara con lo que quedó.
        if campo(&r, "ok") == Some(&Value::Bool(true))
            || codigo.as_deref() == Some("text-changed") && only_adds_spaces(texto, &para_enviar)
        {
            return Ok(Escrito {
                pegado: Pasted {
                    written,
                    present,
                    found,
                },
                para_enviar,
                mensajes: entero("mensajes"),
                respuestas: entero("respuestas"),
            });
        }
        Err(match codigo.as_deref() {
            Some("no-composer") => PasteError::NoComposer,
            Some("draft") => PasteError::Draft { found },
            Some("text-changed") => PasteError::Changed {
                written,
                present,
                found,
            },
            _ => PasteError::Failed(Error::WriteUnconfirmed {
                answer: format!("{r:?}"),
            }),
        })
    }

    /// El texto del compositor, sin pérdida; None si no está.
    pub(crate) async fn leer_compositor(&self, spec: &Spec) -> Result<Option<Text>, Error> {
        Ok(
            match self.correr("leerCompositor", spec, None, ESPERA).await? {
                Value::Text(t) => Some(t),
                _ => None,
            },
        )
    }

    /// Si el chat no tiene mensajes; None si la página no lo puede decir.
    pub(crate) async fn chat_vacio(&self, spec: &Spec) -> Result<Option<bool>, Error> {
        Ok(
            match self.correr("chatVacio", spec, None, ESPERA_CORTA).await? {
                Value::Bool(b) => Some(b),
                _ => None,
            },
        )
    }

    /// CAP-014: generando, fin y zoom, como los da la página.
    pub(crate) async fn estado(&self, spec: &Spec) -> Result<PageState, Error> {
        let e = self.correr("estado", spec, None, ESPERA_CORTA).await?;
        let entero = |k| entero_de(campo(&e, k));
        Ok(PageState {
            generating: bool_de(campo(&e, "generando")),
            finished: match texto_de(campo(&e, "fin")).as_deref() {
                Some("observado") => Some(Finish::Seen),
                Some("deducido") => Some(Finish::Deduced),
                _ => None,
            },
            zoom: entero("zoom"),
            messages: entero("mensajes").unwrap_or(0),
            answers: entero("respuestas").unwrap_or(0),
        })
    }

    /// DIA-001: el diagnóstico de selectores, de solo lectura, tal como lo arma el script.
    pub(crate) async fn diagnostico(&self, spec: &Spec) -> Result<Value, Error> {
        self.correr("diagnostico", spec, None, ESPERA_DIAGNOSTICO)
            .await
    }

    /// La operación leer de pagina.js o, con assistantMessage.pick = «todosDesdeUsuario», la de leer-todos.js (PART-030).
    async fn leer_crudo(&self, spec: &Spec) -> Result<Value, Error> {
        if pick_del_asistente(&spec.valor).as_deref() != Some("todosDesdeUsuario") {
            return self.correr("leer", spec, None, ESPERA_LEER).await;
        }
        let pedido_hecho = Cell::new(false);
        self.pedir_al_script(
            Some(("__chatcogAll", LEER_TODOS_JS, "chatcog-todos")),
            "leer",
            spec,
            &[],
            ESPERA_LEER,
            &pedido_hecho,
        )
        .await
    }

    /// CAP-001 y CAP-002, como PantallaRonda.Leer: la respuesta con su html crudo y, si el informe está en un
    /// iframe, el informe a continuación. Un fallo queda en el error de la lectura.
    pub(crate) async fn leer(&self, id: &str, spec: &Spec) -> Reading {
        let con_fallo = |e: Error| Reading {
            generating: Some(false),
            problem: Some(e),
            ..Default::default()
        };
        let j = match self.leer_crudo(spec).await {
            Ok(j) => j,
            Err(e) => return con_fallo(e),
        };
        let t = |k: &str| match campo(&j, k) {
            Some(Value::Text(t)) => Some(t.clone()),
            _ => None,
        };
        let mut l = Reading {
            text: t("text").unwrap_or_default(),
            generating: bool_de(campo(&j, "generating")),
            completion_kind: texto_de(campo(&j, "completionKind")),
            quiescence_ms: entero_de(campo(&j, "quiescenceMs")),
            model_label: t("modelLabel"),
            user_text: t("userText"),
            last_user_text: t("ultimoUserText"),
            source_links: entero_de(campo(&j, "fuentesHref")),
            html: t("html"),
            files: archivos_de(&j),
            problem: texto_de(campo(&j, "error")).map(Error::from_page),
            ..Default::default()
        };
        // PART-051 (CAP-018): las fuentes que la página muestra aparte, en cualquier etapa.
        if l.problem.is_none() && campo(&spec.valor, "fuentes").is_some() {
            match self
                .pedir_al_script(
                    Some(BINARIOS),
                    "fuentes",
                    spec,
                    &[],
                    ESPERA_LEER,
                    &Cell::new(false),
                )
                .await
            {
                Ok(Value::List(f)) => {
                    let t = |x, k| texto_de(campo(x, k)).unwrap_or_default();
                    l.sources = f.iter().map(|x| (t(x, "texto"), t(x, "url"))).collect();
                }
                Ok(_) => {}
                // Las fuentes son un agregado: si la página no las da, la respuesta se captura igual.
                Err(e) => eprintln!("The sources could not be read: {e}"),
            }
        }
        if campo(&j, "informeEnIframe") != Some(&Value::Bool(true)) {
            return l;
        }
        match self.leer_informe_en_iframe(spec).await {
            Err(e) => con_fallo(e),
            Ok(Some((texto, html))) if !en_blanco(&texto) => {
                l.text = if en_blanco(&l.text) {
                    texto
                } else {
                    unir(&[&l.text, &Text::from("\n\n"), &texto])
                };
                let antes = l.html.take().unwrap_or_default();
                l.html = Some(unir(&[&antes, &Text::from("\n"), &html]));
                l
            }
            Ok(_) => {
                let frame = campo(&spec.valor, "informeEnIframe")
                    .and_then(|i| texto_de(campo(i, "frameUrl")))
                    .unwrap_or_default();
                l.problem = Some(Error::ReportUnreadable {
                    id: id.into(),
                    frame,
                });
                l
            }
        }
    }

    /// CAP-002, como LeerInformeEnIframe de Paneles.cs: el lector corre en el último iframe vivo cuya URL
    /// contiene frameUrl, también de otro origen. Solo lee. None si la spec no lo pide o no hay ese iframe.
    async fn leer_informe_en_iframe(&self, spec: &Spec) -> Result<Option<(Text, Text)>, Error> {
        let Some(cfg) = campo(&spec.valor, "informeEnIframe") else {
            return Ok(None);
        };
        let frame = texto_de(campo(cfg, "frameUrl")).unwrap_or_default();
        let contenido = match campo(cfg, "contenido") {
            Some(Value::Text(t)) => t.clone(),
            _ => Text::default(),
        };
        let mut js = format!("JSON.stringify(({LECTOR_INFORME})(").into_bytes();
        json::escape(&contenido, &mut js);
        js.extend_from_slice(b"))");
        let Some(r) =
            windows::ejecutar_en_iframe(&self.marcos, &frame, &String::from_utf8_lossy(&js))?
        else {
            return Ok(None);
        };
        let crudo = r
            .with_timeout(
                SCRIPT_TIMEOUT,
                Error::FrameTimeout {
                    wait: SCRIPT_TIMEOUT,
                },
            )
            .await?;
        let v = json::parse(&crudo)
            .and_then(|v| match v {
                Value::Text(t) => t.as_str().and_then(json::parse),
                _ => None,
            })
            .ok_or(Error::FrameNotJson { answer: crudo })?;
        let t = |k: &str| match campo(&v, k) {
            Some(Value::Text(t)) => t.clone(),
            _ => Text::default(),
        };
        Ok((v != Value::Null).then(|| (t("texto"), t("html"))))
    }

    fn vista(&self) -> webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2 {
        use wry::WebViewExtWindows;
        self.webview.webview()
    }
}

/// Las tarjetas de archivo de la respuesta (`archivos.partes` de pagina.js).
fn archivos_de(lectura: &Value) -> Vec<(String, Option<Text>)> {
    match campo(lectura, "archivos").and_then(|a| campo(a, "partes")) {
        Some(Value::List(l)) => l
            .iter()
            .map(|x| {
                let texto = match campo(x, "texto") {
                    Some(Value::Text(t)) => Some(t.clone()),
                    _ => None,
                };
                (texto_de(campo(x, "titulo")).unwrap_or_default(), texto)
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn bool_de(v: Option<&Value>) -> Option<bool> {
    match v {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    }
}

/// Como (int?) de Newtonsoft: un real se redondea.
fn entero_de(v: Option<&Value>) -> Option<i64> {
    match v {
        Some(Value::Integer(n)) => Some(*n),
        Some(Value::Real(r)) => Some(r.round() as i64),
        _ => None,
    }
}

/// El iframe sirve si está vivo y su URL contiene el patrón de la spec, como CC_EjecutarEnIframe.
/// Un patrón vacío no sirve: contains("") daría cualquier iframe.
pub(crate) fn marco_sirve(vivo: bool, url: &str, patron: &str) -> bool {
    vivo && !patron.is_empty() && url.contains(patron)
}

/// string.IsNullOrWhiteSpace.
fn en_blanco(t: &Text) -> bool {
    t.to_string_lossy().trim().is_empty()
}

/// La concatenación de string de C#, por unidades UTF-16: un surrogate suelto se conserva.
fn unir(partes: &[&Text]) -> Text {
    let u: Vec<u16> = partes.iter().flat_map(|t| t.to_utf16()).collect();
    Text::from_utf16(&u)
}

/// El origen de una URL (esquema y autoridad), como Uri.GetLeftPart(UriPartial.Authority).
/// Sin usuario ni clave y sin el puerto por defecto, que Uri también quita; sin esquema o sin host, error.
fn origen(url: &str) -> Result<String, Error> {
    let error = || Error::BadAddress { url: url.into() };
    let (esquema, resto) = url.split_once("://").ok_or_else(error)?;
    let autoridad = resto.split(['/', '?', '#']).next().unwrap_or_default();
    let host = autoridad.rsplit_once('@').map_or(autoridad, |(_, h)| h);
    let (esquema, host) = (esquema.to_ascii_lowercase(), host.to_ascii_lowercase());
    let host = match esquema.as_str() {
        "https" => host.strip_suffix(":443"),
        "http" => host.strip_suffix(":80"),
        _ => None,
    }
    .unwrap_or(&host);
    if esquema.is_empty() || host.is_empty() || host.starts_with(':') {
        return Err(error());
    }
    Ok(format!("{esquema}://{host}"))
}

/// `window.<objeto>.<funcion>("<argumento>")`, con el argumento escapado como JSON.stringify.
fn llamada(funcion: &str, argumento: &str, objeto: &str) -> String {
    let mut js = format!("window.{objeto}.{funcion}(").into_bytes();
    json::escape(&Text::from(argumento), &mut js);
    js.push(b')');
    String::from_utf8_lossy(&js).into_owned()
}

fn campo<'a>(objeto: &'a Value, nombre: &str) -> Option<&'a Value> {
    match objeto {
        Value::Object(campos) => campos
            .iter()
            .find(|(k, _)| k.as_str() == Some(nombre))
            .map(|(_, v)| v),
        _ => None,
    }
}

/// assistantMessage.pick de una spec («last» por defecto; «todosDesdeUsuario» para los que responden en varios mensajes).
fn pick_del_asistente(spec: &Value) -> Option<String> {
    texto_de(campo(campo(spec, "assistantMessage")?, "pick"))
}

fn texto_de(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::Text(t)) => Some(t.to_string_lossy().into_owned()),
        _ => None,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn fuera_de_una_captura_la_descarga_sigue_como_en_el_navegador() {
        // AC8: sin captura, la ruta intacta; nada queda anotado.
        let guardar = |a| match a {
            AlEmpezar::Guardar(r) => r,
            otro => panic!("{otro:?}"),
        };
        let mut d = Descargas::default();
        let original = PathBuf::from(r"C:\Users\x\Downloads\informe.pdf");
        assert_eq!(
            al_empezar_descarga(&mut d, &original),
            AlEmpezar::DelNavegador
        );
        assert!(d.hechas.is_empty());
        // PART-052: en una captura sin candidato que espere, se cancela y no se anota.
        let parcial = PathBuf::from(r"C:\datos\archivos\r1\.parcial");
        d.carpeta = Some(parcial.clone());
        d.prefijo = "grok".into();
        assert_eq!(al_empezar_descarga(&mut d, &original), AlEmpezar::Cancelar);
        assert!(d.hechas.is_empty());
        // Con un candidato esperando va a .parcial con un nombre propio: el de la página no forma la ruta.
        d.espera = Some(2);
        let malo = PathBuf::from(r"C:\Users\x\Downloads\..\..\malo.exe");
        let ruta = guardar(al_empezar_descarga(&mut d, &malo));
        assert_eq!(
            ruta,
            parcial.join(format!("grok-{}-1.parcial", std::process::id()))
        );
        assert_eq!(d.hechas[0].nombre, "malo.exe");
        // Las dos descargas de un mismo clic son del candidato que esperaba.
        let otra = guardar(al_empezar_descarga(&mut d, &original));
        assert_eq!((d.hechas[0].candidato, d.hechas[1].candidato), (2, 2));
        // Una descarga ajena que termina no se toma por la de la captura; la fallida se reconoce por su ruta.
        al_terminar_descarga(&mut d, &original, true);
        assert_eq!(d.hechas[0].terminada, None);
        al_terminar_descarga(&mut d, &otra, false);
        al_terminar_descarga(&mut d, &ruta, true);
        assert_eq!(d.hechas[0].terminada, Some(true));
        assert_eq!(d.hechas[1].terminada, Some(false));
        // Al vencer un techo, solo la que sigue en curso se cancela, y la cancelada no vuelve a terminar bien.
        let tercera = guardar(al_empezar_descarga(&mut d, &original));
        let canceladas = Rc::new(Cell::new(0));
        let c = canceladas.clone();
        d.hechas[2].cancelar = Some(Box::new(move || c.set(c.get() + 1)));
        d.cancelar_en_curso(Some(2)).iter().for_each(|c| c());
        al_terminar_descarga(&mut d, &tercera, true);
        assert_eq!((d.hechas[2].terminada, canceladas.get()), (Some(false), 1));
        assert!(d.cancelar_en_curso(None).is_empty());
        assert_eq!(canceladas.get(), 1);
    }

    /// PART-043 (B1): la regla de invocaciones de skill de pagina.js y de enviar.js es la misma, y la misma
    /// de la app que compara lo pegado; el comportamiento en la página lo prueba la app.
    #[test]
    fn la_regla_de_invocaciones_es_la_misma_en_pagina_y_enviar() {
        let regla = r"/^[/@][\p{Alphabetic}\p{N}][\p{Alphabetic}\p{N}\-_.:]*\s+/u";
        assert_eq!(PAGINA_JS.matches(regla).count(), 2);
        assert_eq!(ENVIAR_JS.matches(regla).count(), 2);
    }

    #[test]
    fn solo_se_abre_https_o_una_pagina_en_blanco() {
        for si in ["https://x.test/a", "HTTPS://x.test", "about:blank"] {
            assert!(se_puede_abrir(si), "{si}");
        }
        for no in [
            "http://x.test/",
            "file:///C:/x.html",
            "javascript:alert(1)",
            "data:text/html,x",
            "about:blank2",
            "https:x",
            " https://x.test",
            "",
            "ñññññ",
        ] {
            assert!(!se_puede_abrir(no), "{no}");
        }
    }

    #[test]
    fn una_pagina_de_prueba_se_reconoce_por_su_host_entero() {
        for si in [
            "https://chatcog.test/ronda.html?chip=1",
            "https://chatcog-other.test/informe.html",
            "about:blank",
            "",
        ] {
            assert!(es_de_prueba(si), "{si}");
        }
        for no in [
            "https://claude.ai/new",
            "https://chatcog.test.x.com/",
            "https://x.com/chatcog.test",
            "https://chatcog.test@x.com/",
            "https://x.com/?a=https://chatcog.test/",
            "file:///C:/chatcog.test",
        ] {
            assert!(!es_de_prueba(no), "{no}");
        }
    }

    #[test]
    fn un_patron_vacio_no_elige_cualquier_iframe() {
        // Revisión PART-013, hallazgo 8: sin frameUrl no se lee el último iframe que haya (un anuncio, por ejemplo).
        assert!(!marco_sirve(true, "https://anuncios.test/x.html", ""));
        assert!(marco_sirve(
            true,
            "https://chatcog-other.test/informe.html",
            "chatcog-other.test"
        ));
        assert!(!marco_sirve(
            false,
            "https://chatcog-other.test/informe.html",
            "chatcog-other.test"
        ));
    }

    #[test]
    fn la_carga_de_una_navegacion_anterior_no_resuelve_la_nueva() {
        // Revisión PART-011, hallazgo 9.
        let mut n = Navegaciones::default();
        n.empezo(1, "https://x.test/a");
        let (enviar, _respuesta) = channel::<()>();
        n.esperar(None, enviar);
        assert!(
            n.termino(1).is_none(),
            "terminó la anterior antes de que empiece la nueva"
        );
        n.empezo(2, "https://x.test/b");
        assert!(n.termino(1).is_none(), "una carga vieja tardía");
        assert!(n.termino(2).is_some());
        assert_eq!((n.iniciadas, n.terminadas), (2, 3));
    }

    #[test]
    fn la_anterior_que_empieza_tarde_no_toma_la_espera_de_la_nueva() {
        // D27, A1: la release dio «/textarea.html|loading» 1 de 4 veces; la anterior empezó y terminó
        // después de pedir la nueva.
        let mut n = Navegaciones::default();
        let (enviar, _respuesta) = channel::<()>();
        n.esperar(Some("https://chatcog.test/textarea.html"), enviar);
        n.empezo(1, "https://chatcog.test/cierre.html");
        assert!(
            n.termino(1).is_none(),
            "resolvió con la carga de la anterior"
        );
        n.empezo(2, "https://chatcog.test/textarea.html");
        assert!(n.termino(2).is_some());
        // Sin URL (recargar) vale la primera que empieza; la barra final no distingue.
        let (enviar, _respuesta) = channel::<()>();
        n.esperar(None, enviar);
        n.empezo(3, "https://x.test/a");
        assert!(n.termino(3).is_some());
        let (enviar, _respuesta) = channel::<()>();
        n.esperar(Some("https://x.test"), enviar);
        n.empezo(4, "https://x.test/");
        assert!(n.termino(4).is_some());
        // Revisión PART-016: WebView2 puede normalizar el host y el puerto por defecto.
        let (enviar, _respuesta) = channel::<()>();
        n.esperar(Some("https://X.test:443/b"), enviar);
        n.empezo(5, "https://x.test/b");
        assert!(n.termino(5).is_some());
    }

    #[test]
    fn los_cierres_de_sesion_se_reconocen_como_en_panel_cpp() {
        // PAN-005: /(logout|log-out|signout|sign-out)(\b|/|\?|$), sin distinguir mayúsculas.
        for si in [
            "https://chatcog.test/logout",
            "https://chatcog.test/auth/sign-out?vuelta=1",
            "https://chatcog.test/signout",
            "https://x.test/Log-Out/",
            "https://x.test/LOGOUT#a",
            "https://x.test/sign-out.html",
            // Revisión PART-012: la regex de panel.cpp mira la URL entera, también la consulta con «/» literal.
            "https://x.test/a?next=/logout",
        ] {
            assert!(es_cierre_de_sesion(si), "{si}");
        }
        for no in [
            "https://chatcog.test/cierre.html?ir=%2Flogout",
            "https://x.test/logouts",
            "https://x.test/signout_x",
            "https://x.test/logout1",
            "https://x.test/milogout",
            "https://x.test/new",
            // Revisión PART-012: como la regex, no decodifica: %6C no es «l».
            "https://x.test/%6Cogout",
        ] {
            assert!(!es_cierre_de_sesion(no), "{no}");
        }
    }

    #[test]
    fn el_origen_es_esquema_y_autoridad() {
        assert_eq!(
            origen("https://ChatCog.test/textarea.html?x=1").as_deref(),
            Ok("https://chatcog.test")
        );
        assert_eq!(
            origen("https://x.test:8443").as_deref(),
            Ok("https://x.test:8443")
        );
        // Revisión PART-012, hallazgo 2: un origen de DevTools no lleva usuario ni el puerto por defecto,
        // y una URL sin esquema es un error, como new Uri(url) en la Unity.
        assert_eq!(
            origen("https://u:clave@x.test/a").as_deref(),
            Ok("https://x.test")
        );
        assert_eq!(
            origen("https://x.test:443/").as_deref(),
            Ok("https://x.test")
        );
        assert_eq!(origen("http://x.test:80").as_deref(), Ok("http://x.test"));
        assert!(origen("x.test/p").is_err());
        assert!(origen("https:///p").is_err());
    }
}

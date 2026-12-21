//! Los paneles: las páginas de los proveedores en webviews hijos de la ventana de la app (ADR-0010).
//! Solo ejecuta. El único envío es `Panel::pulsar_enviar` (ADR-0011, INV-ESC-001); no expone clic ni teclas
//! sueltos sobre la página, ni lectura de cookies o de almacenamiento (ADR-0010, puntos 7 y 8): fuera de este
//! crate solo existen las funciones de abajo.

use std::cell::{Cell, RefCell};
use std::collections::{BinaryHeap, HashMap};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::rc::{Rc, Weak};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use nucleo::archivos::{self, Entrega};
use nucleo::json::{self, Valor};
use nucleo::puerta::Lectura;
use nucleo::texto::Texto;
use wry::dpi::{LogicalPosition, LogicalSize};
pub use wry::raw_window_handle;
use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use wry::{Rect, WebContext, WebView, WebViewBuilder};

/// DAT-003: el script de página de la Unity, compilado; PART-043 (B1) le agregó a mano la invocación de skill (datos/pagina/ORIGEN.md).
pub const PAGINA_JS: &str = include_str!("../../../datos/pagina/pagina.js");
/// ESC-016 (ADR-0011): el envío, aparte de pagina.js y nuevo (no viene de la Unity).
const ENVIAR_JS: &str = include_str!("../../../datos/pagina/enviar.js");
/// PART-030: la lectura de pick «todosDesdeUsuario» (Muse), aparte de pagina.js; no viene de la Unity ni envía nada.
const LEER_TODOS_JS: &str = include_str!("../../../datos/pagina/leer-todos.js");
/// PART-051 (CAP-017, CAP-018): las imágenes, descargas y fuentes del turno según la spec (datos/pagina/ORIGEN.md).
const BINARIOS_JS: &str = include_str!("../../../datos/pagina/binarios.js");
const BINARIOS: (&str, &str, &str) = ("__ccBinarios", BINARIOS_JS, "cc-binarios");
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

/// PAN-001: los switches que mantienen activos los paneles ocultos, como en la Unity.
pub const SWITCHES: [&str; 3] = [
    "--disable-backgrounding-occluded-windows",
    "--disable-renderer-backgrounding",
    "--disable-background-timer-throttling",
];

/// Los hosts con que se sirven las páginas de prueba (PRU-001).
pub const HOSTS_DE_PRUEBA: [&str; 2] = ["cc-prueba.test", "cc-otro.test"];

/// Techo de una ejecución de script y de una operación del script de página, como en la Unity.
pub const TECHO_EJECUTAR: Duration = Duration::from_secs(90);
/// La espera de una navegación (Paneles.EsperaMs) y, por defecto, de una revisión de pares del script de página.
const ESPERA: Duration = Duration::from_secs(30);
pub const ESPERA_CORRER: Duration = ESPERA;
/// Los techos de PantallaRonda.cs: escribir la pregunta 60 s (la revisión de pares, 90 s), leer 60 s, estado y chat
/// vacío 5 s, diagnóstico 30 s.
pub const ESPERA_ESCRIBIR: Duration = Duration::from_secs(60);
pub const ESPERA_ESCRIBIR_REVISION_PARES: Duration = Duration::from_secs(90);
const ESPERA_LEER: Duration = Duration::from_secs(60);
const ESPERA_CORTA: Duration = Duration::from_secs(5);
const ESPERA_DIAGNOSTICO: Duration = Duration::from_secs(30);
/// CAP-014: cada cuánto se pregunta a cada página si sigue respondiendo (PantallaRonda.SondeoMs).
pub const SONDEO: Duration = Duration::from_millis(1500);

/// INV-ESC-001: las únicas operaciones del script de página que la app pide. Ninguna envía.
pub const OPERACIONES: [&str; 7] = [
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

/// CAP-014: lo que la página dice de su generación. Sin dato de la página no hay estado (INV-CAP-003).
#[derive(Debug, Clone, PartialEq)]
pub struct EstadoPagina {
    pub generando: Option<bool>,
    /// «observado» o «deducido»; None mientras no hay fin.
    pub fin: Option<String>,
    /// El zoom que la página informa; None si no lo dijo (PantallaRonda toma 100).
    pub zoom: Option<i64>,
}

// ------------------------------------------------------------------ esperas sin tokio (ADR-0010, 2)

struct Estado<T> {
    valor: Option<Result<T, String>>,
    waker: Option<Waker>,
    /// Ya se entregó el valor: lo que llegue después (un techo vencido) se descarta.
    entregada: bool,
}

fn completar<T>(estado: &Mutex<Estado<T>>, valor: Result<T, String>) {
    let mut e = estado.lock().unwrap_or_else(|p| p.into_inner());
    if e.valor.is_none() && !e.entregada {
        e.valor = Some(valor);
        if let Some(w) = e.waker.take() {
            w.wake();
        }
    }
}

/// El lado que responde. Si se suelta sin responder, la espera termina en error.
pub struct Enviador<T>(Arc<Mutex<Estado<T>>>);

/// Una espera de un solo valor que se puede `await` en el hilo de la interfaz.
pub struct Respuesta<T>(Arc<Mutex<Estado<T>>>);

pub fn canal<T>() -> (Enviador<T>, Respuesta<T>) {
    let estado = Arc::new(Mutex::new(Estado {
        valor: None,
        waker: None,
        entregada: false,
    }));
    (Enviador(estado.clone()), Respuesta(estado))
}

impl<T> Enviador<T> {
    pub fn enviar(self, valor: T) {
        completar(&self.0, Ok(valor));
    }

    pub fn fallar(self, error: impl Into<String>) {
        completar(&self.0, Err(error.into()));
    }
}

impl<T> Drop for Enviador<T> {
    fn drop(&mut self) {
        completar(&self.0, Err("se cortó sin respuesta".into()));
    }
}

impl<T> Future for Respuesta<T> {
    type Output = Result<T, String>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut e = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if e.entregada {
            // Revisión PART-011, hallazgo 7: sondear de nuevo no deja la espera colgada.
            return Poll::Ready(Err("la respuesta ya se entregó".into()));
        }
        match e.valor.take() {
            Some(v) => {
                e.entregada = true;
                Poll::Ready(v)
            }
            None => {
                e.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

impl<T: Send + 'static> Respuesta<T> {
    /// Termina en error si no llegó nada antes del techo.
    pub fn con_techo(self, techo: Duration, error: String) -> Respuesta<T> {
        let estado = self.0.clone();
        programar(techo, move || completar(&estado, Err(error)));
        self
    }
}

/// Una pausa que no bloquea el hilo de la interfaz.
pub fn dormir(d: Duration) -> Respuesta<()> {
    let (enviar, respuesta) = canal();
    programar(d, move || enviar.enviar(()));
    respuesta
}

// Revisión PART-011, hallazgo 2: todas las pausas y los techos comparten un solo hilo «temporizador».
struct Alarma {
    cuando: Instant,
    orden: u64,
    accion: Box<dyn FnOnce() + Send>,
}

impl PartialEq for Alarma {
    fn eq(&self, otra: &Self) -> bool {
        (self.cuando, self.orden) == (otra.cuando, otra.orden)
    }
}
impl Eq for Alarma {}
impl PartialOrd for Alarma {
    fn partial_cmp(&self, otra: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(otra))
    }
}
impl Ord for Alarma {
    /// Al revés: el montículo de la biblioteca da primero la mayor, y aquí va primero la que vence antes.
    fn cmp(&self, otra: &Self) -> std::cmp::Ordering {
        (otra.cuando, otra.orden).cmp(&(self.cuando, self.orden))
    }
}

type Alarmas = (Mutex<(BinaryHeap<Alarma>, u64)>, Condvar);

fn programar(en: Duration, accion: impl FnOnce() + Send + 'static) {
    static RELOJ: OnceLock<Alarmas> = OnceLock::new();
    let mut nuevo = false;
    let reloj = RELOJ.get_or_init(|| {
        nuevo = true;
        Default::default()
    });
    if nuevo {
        // Sin el hilo ninguna espera vencería: es un fallo del sistema, no algo que la app pueda seguir sin él.
        std::thread::Builder::new()
            .name("temporizador".into())
            .spawn(|| sonar(reloj))
            .expect("no se pudo crear el hilo del temporizador");
    }
    let (alarmas, aviso) = reloj;
    let mut g = alarmas.lock().unwrap_or_else(|p| p.into_inner());
    let orden = g.1;
    g.1 += 1;
    g.0.push(Alarma {
        cuando: Instant::now() + en,
        orden,
        accion: Box::new(accion),
    });
    aviso.notify_one();
}

fn sonar((alarmas, aviso): &Alarmas) -> ! {
    loop {
        let mut g = alarmas.lock().unwrap_or_else(|p| p.into_inner());
        let alarma = loop {
            let ahora = Instant::now();
            match g.0.peek().map(|a| a.cuando) {
                None => g = aviso.wait(g).unwrap_or_else(|p| p.into_inner()),
                Some(cuando) if cuando > ahora => {
                    g = aviso
                        .wait_timeout(g, cuando - ahora)
                        .unwrap_or_else(|p| p.into_inner())
                        .0;
                }
                Some(_) => break g.0.pop(),
            }
        };
        drop(g);
        if let Some(a) = alarma {
            (a.accion)();
        }
    }
}

fn fallida<T>(error: impl ToString) -> Respuesta<T> {
    let (enviar, respuesta) = canal();
    enviar.fallar(error.to_string());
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
pub type AlFallar = Rc<dyn Fn(&str)>;

/// PAN-001: un solo navegador, con su carpeta en `<datos>/navegador`.
pub struct Navegador {
    contexto: Rc<RefCell<WebContext>>,
    paginas_de_prueba: Option<PathBuf>,
    al_fallar: RefCell<Option<AlFallar>>,
}

impl Navegador {
    /// `paginas_de_prueba`: la carpeta que se sirve como cc-prueba.test y cc-otro.test (solo las pruebas).
    pub fn new(datos: &Path, paginas_de_prueba: Option<PathBuf>) -> Navegador {
        Navegador {
            contexto: Rc::new(RefCell::new(WebContext::new(Some(datos.join("navegador"))))),
            paginas_de_prueba,
            al_fallar: RefCell::default(),
        }
    }

    /// D27, A2: los paneles que se creen desde ahora avisan aquí cada ProcessFailed, solo con su tipo.
    pub fn al_fallar(&self, f: impl Fn(&str) + 'static) {
        *self.al_fallar.borrow_mut() = Some(Rc::new(f));
    }

    /// Un panel hijo de la ventana, en el rectángulo dado en píxeles lógicos, todavía sin página.
    pub fn crear_panel(
        &self,
        ventana: &impl HasWindowHandle,
        perfil: &str,
        (x, y, ancho, alto): (f64, f64, f64, f64),
    ) -> Result<Panel, String> {
        let padre = match ventana.window_handle().map_err(|e| e.to_string())?.as_raw() {
            RawWindowHandle::Win32(h) => h.hwnd.get(),
            _ => 0,
        };
        let comun = Rc::new(Comun {
            contexto: self.contexto.clone(),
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
            .map_err(|e| e.to_string())?;
        drop(contexto);
        enganchar(webview, &comun, emergente, None)
    }
}

/// Lo que comparten un panel y las emergentes que abre (PAN-004: el mismo perfil).
struct Comun {
    contexto: Rc<RefCell<WebContext>>,
    paginas_de_prueba: Option<PathBuf>,
    perfil: String,
    /// La ventana de la app: a ella vuelven el Tab que sale de la página y F1 a F5 (PAN-012).
    padre: isize,
    al_fallar: Option<AlFallar>,
    /// PART-051: las descargas del panel y de sus emergentes, para la captura de binarios.
    descargas: Rc<RefCell<Descargas>>,
}

/// PART-051 (CAP-017): las descargas de una captura de binarios del panel. Fuera de una captura, sin carpeta.
#[derive(Default)]
struct Descargas {
    carpeta: Option<PathBuf>,
    prefijo: String,
    siguiente: u32,
    /// PART-052: el candidato que espera su descarga. En una captura, sin candidato que espere, toda descarga se
    /// cancela: así una tardía nunca pasa al siguiente.
    espera: Option<usize>,
    hechas: Vec<Descarga>,
}

struct Descarga {
    /// El candidato que esperaba cuando empezó: las dos descargas de un mismo clic son suyas.
    candidato: usize,
    /// El nombre que dio la página: solo texto, nunca forma la ruta.
    nombre: String,
    ruta: PathBuf,
    terminada: Option<bool>,
    /// Cancela su DownloadOperation (Windows).
    cancelar: Option<Box<dyn Fn()>>,
}

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, PartialEq)]
enum AlEmpezar {
    /// AC8: fuera de una captura la descarga no se toca y sigue como en el navegador.
    Navegador,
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
#[cfg_attr(not(windows), allow(dead_code))]
fn al_empezar_descarga(d: &mut Descargas, sugerida: &Path) -> AlEmpezar {
    let Some(carpeta) = d.carpeta.as_ref() else {
        return AlEmpezar::Navegador;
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

#[cfg_attr(not(windows), allow(dead_code))]
fn al_terminar_descarga(d: &mut Descargas, ruta: &Path, ok: bool) {
    if let Some(x) = d
        .hechas
        .iter_mut()
        .find(|x| x.ruta == ruta && x.terminada.is_none())
    {
        x.terminada = Some(ok);
    }
}

/// La última emergente que abrió un panel. Débil: la emergente es de windows::EMERGENTES hasta que se cierra.
type Emergente = Rc<RefCell<Weak<Panel>>>;

/// Lo que se fija antes de crear el webview: perfil, switches y ventanas emergentes.
fn preparar<'a>(
    constructor: WebViewBuilder<'a>,
    comun: &Rc<Comun>,
    emergente: &Emergente,
) -> WebViewBuilder<'a> {
    #[cfg(windows)]
    {
        use wry::{NewWindowResponse, WebViewBuilderExtWindows};
        let (comun2, emergente) = (comun.clone(), emergente.clone());
        // Reemplaza los argumentos por defecto de wry: la Unity pasa solo los tres switches.
        constructor
            .with_additional_browser_args(SWITCHES.join(" "))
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
                        eprintln!("No se pudo abrir la ventana emergente: {e}");
                        NewWindowResponse::Deny
                    }
                }
            })
    }
    #[cfg(not(windows))]
    {
        let _ = (comun, emergente);
        constructor
    }
}

/// Lo que se engancha al webview ya creado: contadores, teclado y páginas de prueba.
fn enganchar(
    webview: WebView,
    comun: &Rc<Comun>,
    emergente: Emergente,
    #[cfg(windows)] ventana: Option<windows::VentanaPropia>,
    #[cfg(not(windows))] ventana: Option<()>,
) -> Result<Panel, String> {
    let nav = Rc::<RefCell<Navegaciones>>::default();
    let caidas = Rc::<Caidas>::default();
    // Una emergente vive en su ventana propia y siempre está a la vista; un panel, solo desde que pasa al frente.
    let a_la_vista = Rc::new(Cell::new(ventana.is_some()));
    #[cfg(windows)]
    let marcos = windows::seguir_marcos(&webview)?;
    #[cfg(windows)]
    let contenedor = {
        windows::seguir_navegaciones(&webview, &nav)?;
        windows::al_fallar(&webview, comun.al_fallar.clone(), caidas.clone())?;
        windows::permitir_descargas(&webview, comun.descargas.clone())?;
        windows::seguir_descargas(&webview, comun.descargas.clone())?;
        windows::teclado(&webview, comun.padre, a_la_vista.clone())?;
        if let Some(v) = &ventana {
            windows::cerrar_con_la_pagina(&webview, v)?;
        }
        if let Some(carpeta) = &comun.paginas_de_prueba {
            windows::servir_carpeta(&webview, carpeta)?;
        }
        windows::contenedor(&webview)?
    };
    #[cfg(not(windows))]
    let contenedor = 0;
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
        #[cfg(windows)]
        marcos,
        _ventana: ventana,
        _contexto: comun.contexto.clone(),
    })
}

/// D27, A2: lo que el panel sabe de las caídas de sus procesos.
#[derive(Default)]
struct Caidas {
    renderer: Cell<u64>,
    navegador: Cell<bool>,
}

/// El tipo de ProcessFailed como lo nombra WebView2 (COREWEBVIEW2_PROCESS_FAILED_KIND).
fn tipo_de_caida(k: i32) -> &'static str {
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

/// PAN-005: `/(logout|log-out|signout|sign-out)(\b|/|\?|$)`, sin distinguir mayúsculas, como panel.cpp.
fn es_cierre_de_sesion(url: &str) -> bool {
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
struct Navegaciones {
    iniciadas: u64,
    terminadas: u64,
    /// Navegaciones canceladas por ir a un cierre de sesión (PAN-005).
    bloqueadas: u64,
    ultima_bloqueada: String,
    /// La espera de `navegar` y el id de la navegación que le toca, en cuanto empieza.
    espera: Option<(Option<u64>, Enviador<()>)>,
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
    fn esperar(&mut self, url: Option<&str>, enviar: Enviador<()>) {
        self.espera = Some((None, enviar));
        self.url_esperada = url.map(url_comparable);
    }

    /// Una navegación nueva (no una redirección) empezó.
    fn empezo(&mut self, id: u64, uri: &str) {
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
    fn termino(&mut self, id: u64) -> Option<Enviador<()>> {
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
pub struct ErrorEnvio {
    pub mensaje: String,
    pub tras_el_pedido: bool,
}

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
    #[cfg(windows)]
    marcos: windows::Marcos,
    /// Revisión PART-011, hallazgo 5: los campos se sueltan en orden, así el contexto sobrevive al webview,
    /// y la ventana propia de una emergente se cierra después de soltar su webview.
    #[cfg(windows)]
    _ventana: Option<windows::VentanaPropia>,
    #[cfg(not(windows))]
    _ventana: Option<()>,
    _contexto: Rc<RefCell<WebContext>>,
}

/// Un pegado que no asentó, con lo que la página devolvió (pagina.js escribir).
#[derive(Debug, Default, Clone)]
pub struct FalloEscritura {
    pub error: String,
    /// Lo que quedó en el compositor al terminar.
    pub texto_final: String,
    pub escritos: i64,
    pub presentes: i64,
}

impl Panel {
    pub fn rect(&self, x: f64, y: f64, ancho: f64, alto: f64) -> Result<(), String> {
        self.webview
            .set_bounds(rectangulo(x, y, ancho, alto))
            .map_err(|e| e.to_string())
    }

    /// Navega y termina cuando esta navegación terminó de cargar (Paneles.Navegar, 30 s). Un cierre de
    /// sesión se bloquea antes de navegar, porque WebView2 cuenta Navigate como iniciada por la persona.
    /// La navegación empieza al llamar, aunque no se espere el resultado.
    pub fn navegar(&self, url: &str) -> impl Future<Output = Result<(), String>> + 'static {
        let bloqueada = format!("La navegación a {url} se bloqueó: es un cierre de sesión.");
        let (nav, antes) = (self.nav.clone(), self.bloqueadas());
        let carga = if es_cierre_de_sesion(url) {
            let mut n = self.nav.borrow_mut();
            n.bloqueadas += 1;
            n.ultima_bloqueada = url.to_string();
            fallida(bloqueada.clone())
        } else {
            let (enviar, respuesta) = canal();
            self.nav.borrow_mut().esperar(Some(url), enviar);
            match self.webview.load_url(url) {
                Ok(()) => respuesta.con_techo(
                    ESPERA,
                    format!(
                        "No se pudo navegar a {url}: sin respuesta en {} s.",
                        segundos(ESPERA)
                    ),
                ),
                Err(e) => {
                    self.nav.borrow_mut().espera.take();
                    fallida(e)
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

    /// Recarga desde el navegador, sin depender de un script de la página, y espera a que termine.
    pub fn recargar(&self) -> Respuesta<()> {
        let (enviar, respuesta) = canal();
        self.nav.borrow_mut().esperar(None, enviar);
        if let Err(e) = self.webview.reload() {
            self.nav.borrow_mut().espera.take();
            return fallida(e);
        }
        respuesta.con_techo(
            ESPERA,
            format!(
                "No se pudo recargar: sin respuesta en {} s.",
                segundos(ESPERA)
            ),
        )
    }

    /// Espera la primera carga de un panel que abrió la página (una emergente). Si pasa la espera,
    /// el panel se queda y la página termina sola, como Panel.EsperarCarga.
    pub async fn esperar_carga(&self) {
        let limite = Instant::now() + ESPERA;
        while self.nav.borrow().terminadas == 0 && Instant::now() < limite {
            let _ = dormir(Duration::from_millis(50)).await;
        }
    }

    /// Navegaciones del marco principal que empezaron (las bloqueadas no cuentan).
    pub fn navegaciones(&self) -> u64 {
        self.nav.borrow().iniciadas
    }

    /// D27, A2: las veces que cayó el proceso de su página y el panel se recargó solo.
    pub fn caidas(&self) -> u64 {
        self.caidas.renderer.get()
    }

    /// D27, A2: cayó el proceso del navegador; este panel ya no sirve y hay que crearlo de nuevo.
    pub fn navegador_caido(&self) -> bool {
        self.caidas.navegador.get()
    }

    /// Navegaciones canceladas por ir a un cierre de sesión.
    pub fn bloqueadas(&self) -> u64 {
        self.nav.borrow().bloqueadas
    }

    pub fn ultima_bloqueada(&self) -> String {
        self.nav.borrow().ultima_bloqueada.clone()
    }

    /// La última ventana emergente que abrió este panel, o ninguna.
    pub fn emergente(&self) -> Option<Rc<Panel>> {
        self.emergente.borrow().upgrade()
    }

    /// Pone el foco del teclado dentro de la página (WCAG 2.1.1).
    pub fn foco(&self) -> Result<(), String> {
        self.webview.focus().map_err(|e| e.to_string())
    }
    /// Ejecuta un script en la página; responde el resultado como JSON. Un panel colgado corta a los 90 s.
    pub fn ejecutar(&self, js: &str) -> Respuesta<String> {
        self.ejecutar_con_techo(js, TECHO_EJECUTAR)
    }

    /// Como `ejecutar`, con otro techo (Paneles.Ejecutar con techoMs).
    pub fn ejecutar_con_techo(&self, js: &str, techo: Duration) -> Respuesta<String> {
        let error = format!(
            "No se pudo ejecutar un script: sin respuesta en {} s.",
            segundos(techo)
        );
        self.ejecutar_o(js, techo, error)
    }

    /// Ejecuta con `techo`; si vence, responde `error`.
    fn ejecutar_o(&self, js: &str, techo: Duration, error: String) -> Respuesta<String> {
        let (enviar, respuesta) = canal();
        let enviar = Mutex::new(Some(enviar));
        let r = self
            .webview
            .evaluate_script_with_callback(js, move |resultado| {
                if let Some(e) = enviar.lock().unwrap_or_else(|p| p.into_inner()).take() {
                    e.enviar(resultado);
                }
            });
        match r {
            Ok(()) => respuesta.con_techo(techo, error),

            Err(e) => fallida(e),
        }
    }

    /// Una operación del script de página (escribir, leerCompositor, chatVacio…), como Paneles.cs:
    /// inyecta el script si la página no lo tiene, lo pide y consulta cada 100 ms hasta el techo.
    pub async fn correr(
        &self,
        op: &str,
        spec: &str,
        texto: Option<&Texto>,
        espera: Duration,
    ) -> Result<Valor, String> {
        if !OPERACIONES.contains(&op) {
            return Err(format!(
                "{op} no es una operación permitida del script de página."
            ));
        }
        self.pedir_al_script(None, op, spec, texto, espera, &Cell::new(false))
            .await
    }

    /// ESC-016 y ESC-017: pulsa enviar con enviar.js solo si el compositor sigue con `texto` y el chat no tiene
    /// un mensaje enviado; responde el estado de enviar.js y si se comprobó que salió. Nunca reintenta.
    /// INV-ESC-001: en las pruebas, solo en las páginas de prueba.
    pub async fn pulsar_enviar(
        &self,
        spec: &str,
        texto: &Texto,
    ) -> Result<(String, bool), ErrorEnvio> {
        let pedido_hecho = Cell::new(false);
        let error = |mensaje: String| ErrorEnvio {
            mensaje,
            tras_el_pedido: pedido_hecho.get(),
        };
        if self.de_prueba {
            let host = self
                .ejecutar_o("location.hostname", ESPERA_CORTA, "sin host".into())
                .await
                .map_err(error)?;
            if !HOSTS_DE_PRUEBA.iter().any(|h| host == format!("\"{h}\"")) {
                return Err(error(format!(
                    "en las pruebas solo se envía en las páginas de prueba, no en {host}"
                )));
            }
        }
        let r = self
            .pedir_al_script(
                Some(("__ccEnviar", ENVIAR_JS, "cc-enviar")),
                "enviar",
                spec,
                Some(texto),
                ESPERA_ENVIAR,
                &pedido_hecho,
            )
            .await
            .map_err(error)?;
        Ok((
            texto_de(campo(&r, "estado")).unwrap_or_default(),
            campo(&r, "comprobado") == Some(&Valor::Bool(true)),
        ))
    }

    /// Inyecta pagina.js (y, si viene, el script de `extra` con su objeto global) y hace el pedido al objeto.
    async fn pedir_al_script(
        &self,
        extra: Option<(&str, &str, &str)>,
        op: &str,
        spec: &str,
        texto: Option<&Texto>,
        espera: Duration,
        pedido_hecho: &Cell<bool>,
    ) -> Result<Valor, String> {
        // Revisión PART-011, hallazgo 3: cada script de adentro corta en lo que le queda a la operación,
        // así una página colgada no estira la espera hasta el techo de 90 s de cada ejecutar.
        let limite = Instant::now() + espera;
        let vencida = format!("pagina.js, {op}: sin resultado en {} s.", espera.as_secs());
        let ejecutar = |js: &str| {
            let resta = limite.saturating_duration_since(Instant::now());
            self.ejecutar_o(js, resta.min(TECHO_EJECUTAR), vencida.clone())
        };
        while ejecutar("typeof window.__cc").await? != "\"object\"" {
            let r = ejecutar(&format!("{PAGINA_JS}\n;'ok'")).await?;
            // Vacío: el documento se estaba reemplazando (carga en curso). Se inyecta de nuevo, no se repite el pedido.
            if r.is_empty() && Instant::now() < limite {
                let _ = dormir(Duration::from_millis(100)).await;
                continue;
            }
            if r != "\"ok\"" {
                return Err(format!("el script de página no cargó: {r}"));
            }
        }
        let objeto = extra.map_or("__cc", |(o, _, _)| o);
        if let Some((o, js, huella)) = extra
            && ejecutar(&format!("window.{o}?.huella")).await? != format!("\"{huella}\"")
        {
            let r = ejecutar(&format!("{js}\n;'ok'")).await?;
            if r != "\"ok\"" {
                return Err(format!("{o} no cargó: {r}"));
            }
        }
        let id = format!("pedido-{}", self.siguiente_id.get());
        self.siguiente_id.set(self.siguiente_id.get() + 1);
        let mut pedido = b"{\"id\":".to_vec();
        json::escapar(&id.as_str().into(), &mut pedido);
        pedido.extend_from_slice(b",\"op\":");
        json::escapar(&op.into(), &mut pedido);
        pedido.extend_from_slice(b",\"spec\":");
        pedido.extend_from_slice(spec.as_bytes());
        if let Some(t) = texto {
            pedido.extend_from_slice(b",\"texto\":");
            // escapar deja cada surrogate suelto como \uXXXX: el pedido es UTF-8 válido y nada se pierde.
            json::escapar(t, &mut pedido);
        }
        pedido.push(b'}');
        // Desde aquí el clic pudo ocurrir aunque la respuesta falle (revisión PART-021, hallazgo 6).
        pedido_hecho.set(true);
        let pedir = llamada("pedir", &String::from_utf8_lossy(&pedido), objeto);
        let r = ejecutar(&pedir).await?;
        if r != "\"ok\"" {
            return Err(format!("el script de página no tomó el pedido: {r}"));
        }
        let consultar = llamada("consultar", &id, objeto);
        loop {
            let crudo = ejecutar(&consultar).await?;
            let estado = json::leer(&crudo)
                .and_then(|v| match v {
                    Valor::Texto(t) => t.como_str().and_then(json::leer),
                    _ => None,
                })
                .ok_or_else(|| format!("consultar respondió algo que no es JSON: {crudo}"))?;
            match texto_de(campo(&estado, "estado")).as_deref() {
                Some("listo") => {
                    return Ok(campo(&estado, "resultado").cloned().unwrap_or(Valor::Nulo));
                }
                Some("error") => {
                    return Err(texto_de(campo(&estado, "error")).unwrap_or_default());
                }
                _ => {}
            }
            let resta = limite.saturating_duration_since(Instant::now());
            if resta.is_zero() {
                return Err(vencida);
            }
            dormir(resta.min(Duration::from_millis(100))).await?;
        }
    }

    /// PART-051 (CAP-017): las imágenes (128 × 128 o más) y las descargas del turno según spec.binarios, una por
    /// una, a `parcial`. Solo pulsa lo que nombra la spec; nunca envía. Vacío si la spec no tiene «binarios».
    pub async fn capturar_binarios(
        &self,
        spec: &str,
        parcial: &Path,
    ) -> Result<Vec<Entrega>, String> {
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
                archivos::MOTIVO_TIEMPO_RESPUESTA
            } else {
                m
            }
        };
        let pedir = |op: &'static str, k: Option<Texto>| async move {
            self.pedir_al_script(
                Some(BINARIOS),
                op,
                spec,
                k.as_ref(),
                ESPERA_LEER.min(resta()),
                &Cell::new(false),
            )
            .await
        };
        let candidatos: Vec<(&'static str, String)> = match pedir("listar", None).await? {
            Valor::Lista(l) => l
                .iter()
                .map(|c| {
                    let origen = match texto_de(campo(c, "origen")).as_deref() {
                        Some("imagen") => "imagen",
                        _ => "descarga",
                    };
                    (origen, texto_de(campo(c, "nombre")).unwrap_or_default())
                })
                .collect(),
            _ => Vec::new(),
        };
        if candidatos.is_empty() {
            return Ok(Vec::new());
        }
        std::fs::create_dir_all(parcial)
            .map_err(|e| format!("no se pudo crear {}: {e}", parcial.display()))?;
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
            dormir(
                hasta
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(100)),
            )
        };
        let mut entregas = Vec::new();
        for (k, (origen, nombre)) in candidatos.into_iter().enumerate() {
            let con = |archivo| Entrega {
                origen,
                nombre: nombre.clone(),
                archivo,
            };
            if k >= archivos::TOPE_ARCHIVOS {
                entregas.push(con(Err(archivos::MOTIVO_TOPE)));
                continue;
            }
            if resta().is_zero() {
                entregas.push(con(Err(archivos::MOTIVO_TIEMPO_RESPUESTA)));
                continue;
            }
            self.descargas.borrow_mut().espera = Some(k);
            let pedido = pedir("entregar", Some(k.to_string().into())).await;
            let motivo = match &pedido {
                Err(_) => Some(o_vencido(archivos::MOTIVO_NO_ENTREGO)),
                Ok(v) if matches!(campo(v, "omitir"), Some(Valor::Bool(true))) => {
                    self.descargas.borrow_mut().espera = None;
                    continue;
                }
                Ok(v) => match texto_de(campo(v, "motivo")).as_deref() {
                    None => None,
                    Some("grande") => Some(archivos::MOTIVO_GRANDE),
                    Some(_) => Some(archivos::MOTIVO_NO_ENTREGO),
                },
            };
            // Sin candidato que espere, una descarga tardía de este (el clic pudo pedirla) se cancela al empezar.
            let aislar = async || {
                let hasta = (Instant::now() + cuarentena).min(vence);
                while Instant::now() < hasta {
                    esperar(hasta).await?;
                }
                Ok::<(), String>(())
            };
            if let Some(m) = motivo {
                self.descargas.borrow_mut().espera = None;
                entregas.push(con(Err(m)));
                if origen == "descarga" {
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
                entregas.push(con(Err(o_vencido(archivos::MOTIVO_NO_EMPEZO))));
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
            let vencida = o_vencido(archivos::MOTIVO_NO_TERMINO);
            for x in d.hechas.iter().filter(|x| x.candidato == k) {
                entregas.push(match x.terminada {
                    // La descarga trae el nombre que le da la página; la imagen, el de su alt.
                    Some(true) if origen == "descarga" && !x.nombre.is_empty() => Entrega {
                        origen,
                        nombre: x.nombre.clone(),
                        archivo: Ok(x.ruta.clone()),
                    },
                    Some(true) => con(Ok(x.ruta.clone())),
                    Some(false) => con(Err(archivos::MOTIVO_NO_ENTREGO)),
                    None => con(Err(vencida)),
                });
            }
            let cancelar = d.cancelar_en_curso(Some(k));
            drop(d);
            cancelar.iter().for_each(|c| c());
        }
        Ok(entregas)
    }

    /// La versión del navegador, como la informa WebView2.
    #[cfg(windows)]
    pub fn version_del_navegador(&self) -> Result<String, String> {
        windows::version(&self.webview)
    }

    /// La línea de comandos del proceso del navegador, leída del sistema operativo.
    #[cfg(windows)]
    pub fn linea_de_comandos_del_navegador(&self) -> Result<String, String> {
        windows::linea_de_comandos(&self.webview)
    }

    /// El perfil según WebView2, no el nombre que se pidió.
    #[cfg(windows)]
    pub fn perfil(&self) -> Result<String, String> {
        windows::perfil(&self.webview)
    }

    /// IFZ-005: si Ctrl + rueda (y Ctrl + y Ctrl -) cambian el zoom de la página, según WebView2.
    #[cfg(windows)]
    pub fn zoom_con_teclas(&self) -> Result<bool, String> {
        windows::zoom_con_teclas(&self.webview)
    }

    /// Los paneles se apilan en el mismo rectángulo: el activo pasa arriba, sin ocultar los demás.
    #[cfg(windows)]
    pub fn frente(&self) {
        self.a_la_vista.set(true);
        windows::apilar(self.contenedor, true);
    }

    /// Saca la página fuera de la ventana con ese tamaño; si tenía el teclado, vuelve a la app.
    #[cfg(windows)]
    pub fn sacar(&self, ancho: f64, alto: f64) -> Result<(), String> {
        self.a_la_vista.set(false);
        let tenia = windows::con_teclado(self.contenedor);
        // El teclado vuelve aunque no se haya podido mover: ya no está a la vista.
        let movido = self.rect(-ancho - 100.0, 0.0, ancho, alto);
        if tenia {
            self.webview.focus_parent().map_err(|e| e.to_string())?;
        }
        movido
    }

    pub fn a_la_vista(&self) -> bool {
        self.a_la_vista.get()
    }

    #[cfg(windows)]
    pub fn atras(&self) {
        windows::apilar(self.contenedor, false);
    }

    /// Medido con el orden real de las ventanas: ¿es el primer panel desde arriba?
    #[cfg(windows)]
    pub fn es_frente(&self) -> bool {
        windows::es_frente(self.contenedor)
    }

    /// El rectángulo de la ventana del panel en píxeles de la ventana que lo contiene.
    #[cfg(windows)]
    pub fn rect_real(&self) -> (i32, i32, i32, i32) {
        windows::rect_real(self.contenedor)
    }

    /// false cuando el panel se cerró (también una emergente con window.close()).
    #[cfg(windows)]
    pub fn abierto(&self) -> bool {
        windows::existe(self.contenedor)
    }

    /// Un método del protocolo de DevTools sobre este panel; responde el JSON de la respuesta.
    #[cfg(windows)]
    pub fn devtools(&self, metodo: &str, parametros: &str) -> Respuesta<String> {
        match windows::devtools(&self.webview, metodo, parametros) {
            Ok(r) => r.con_techo(
                TECHO_EJECUTAR,
                format!(
                    "No se pudo llamar a DevTools {metodo}: sin respuesta en {} s.",
                    segundos(TECHO_EJECUTAR)
                ),
            ),
            Err(e) => fallida(e),
        }
    }

    /// PART-059 (AC4): la página tal como se ve, en PNG (CapturePreview de WebView2).
    #[cfg(windows)]
    pub fn capturar_vista(&self) -> Respuesta<Vec<u8>> {
        match windows::capturar_vista(&self.webview) {
            Ok(r) => r.con_techo(
                TECHO_EJECUTAR,
                format!(
                    "No se pudo capturar la página: sin respuesta en {} s.",
                    segundos(TECHO_EJECUTAR)
                ),
            ),
            Err(e) => fallida(e),
        }
    }

    /// Borra todos los datos de navegación del perfil de este panel (cookies, almacenamiento, caché).
    #[cfg(windows)]
    pub fn borrar_datos(&self) -> Respuesta<()> {
        if !self.de_prueba {
            return fallida(
                "Borrar todos los datos del perfil solo se permite en las pruebas: en el perfil real cerraría todas las sesiones.",
            );
        }
        match windows::borrar_datos(&self.webview) {
            Ok(r) => r.con_techo(
                TECHO_EJECUTAR,
                format!(
                    "No se pudo borrar los datos del perfil: sin respuesta en {} s.",
                    segundos(TECHO_EJECUTAR)
                ),
            ),
            Err(e) => fallida(e),
        }
    }

    /// INV-PAN-003: borra solo lo que guardó el sitio de esa URL; en el perfil compartido, la sesión de un
    /// proveedor sin tocar la de Google ni la de los demás.
    #[cfg(windows)]
    pub fn borrar_sitio(&self, url: &str) -> Respuesta<String> {
        let origen = match origen(url) {
            Ok(o) => o,
            Err(e) => return fallida(e),
        };
        let mut p = b"{\"origin\":".to_vec();
        json::escapar(&origen.as_str().into(), &mut p);
        p.extend_from_slice(b",\"storageTypes\":\"all\"}");
        self.devtools("Storage.clearDataForOrigin", &String::from_utf8_lossy(&p))
    }

    /// PAN-013 (D25): suelta el archivo sobre el compositor con un arrastre simulado de DevTools
    /// (dragEnter, dragOver, drop), como Paneles.Adjuntar: Gemini y Mistral no tienen `<input type=file>`
    /// hasta abrir su menú y Qwen ignora el suyo. Un solo camino.
    #[cfg(windows)]
    pub async fn adjuntar(&self, spec: &str, rutas: &[PathBuf]) -> Result<(), String> {
        // PART-053: varios archivos en un solo arrastre, como los suelta una persona.
        if let Some(falta) = rutas.iter().find(|r| !r.is_file()) {
            return Err(format!(
                "No existe el archivo {}: no se puede adjuntar.",
                falta.display()
            ));
        }
        let selector = json::leer(spec)
            .and_then(|s| texto_de(campo(&s, "composer").and_then(|c| campo(c, "selector"))))
            .unwrap_or_default();
        let mut js = b"JSON.stringify((() => { const el = document.querySelector(".to_vec();
        json::escapar(&selector.as_str().into(), &mut js);
        js.extend_from_slice(
            b"); if (!el) return null; const r = el.getBoundingClientRect(); \
const arriba = Math.max(r.top, 0), abajo = Math.min(r.bottom, innerHeight); \
return { x: Math.round(r.left + r.width / 2), y: Math.round((arriba + abajo) / 2) }; })())",
        );
        let crudo = self.ejecutar(&String::from_utf8_lossy(&js)).await?;
        let punto = json::leer(&crudo).and_then(|v| match v {
            Valor::Texto(t) => t.como_str().and_then(json::leer),
            _ => None,
        });
        let xy = |k| match punto.as_ref().and_then(|p| campo(p, k)) {
            Some(Valor::Entero(n)) => Some(*n),
            _ => None,
        };
        let (Some(x), Some(y)) = (xy("x"), xy("y")) else {
            return Err("No está el compositor: no hay dónde soltar el archivo.".into());
        };
        let mut datos = b"{\"items\":[],\"files\":[".to_vec();
        for (i, ruta) in rutas.iter().enumerate() {
            let ruta = std::path::absolute(ruta).map_err(|e| e.to_string())?;
            if i > 0 {
                datos.push(b',');
            }
            json::escapar(&ruta.to_string_lossy().as_ref().into(), &mut datos);
        }
        datos.extend_from_slice(b"],\"dragOperationsMask\":1}");
        let datos = String::from_utf8_lossy(&datos);
        for tipo in ["dragEnter", "dragOver", "drop"] {
            let p = format!("{{\"type\":\"{tipo}\",\"x\":{x},\"y\":{y},\"data\":{datos}}}");
            self.devtools("Input.dispatchDragEvent", &p).await?;
            dormir(Duration::from_millis(150)).await?;
        }
        Ok(())
    }

    /// ESC-001 a ESC-004: escribe sin enviar. El script no pisa un borrador y verifica que el texto asentó.
    pub async fn escribir(
        &self,
        spec: &str,
        texto: &Texto,
        espera: Duration,
    ) -> Result<(), String> {
        self.escribir_detallado(spec, texto, espera)
            .await
            .map(|_| ())
            .map_err(|f| f.error)
    }

    /// Lo mismo que `escribir`, con lo que el script devolvió: PART-040 usa el texto que quedó para decir dónde
    /// cambió. Con éxito: (caracteres escritos, presentes).
    pub async fn escribir_detallado(
        &self,
        spec: &str,
        texto: &Texto,
        espera: Duration,
    ) -> Result<(i64, i64), FalloEscritura> {
        let r = self
            .correr("escribir", spec, Some(texto), espera)
            .await
            .map_err(|error| FalloEscritura {
                error,
                ..Default::default()
            })?;
        let (escritos, presentes) = (
            entero_de(campo(&r, "caracteresEscritos")).unwrap_or(0),
            entero_de(campo(&r, "caracteresPresentes")).unwrap_or(0),
        );
        // El script no lanza: responde ok:false con su error (compositor ausente, borrador, texto que no asentó).
        if campo(&r, "ok") == Some(&Valor::Bool(true)) {
            Ok((escritos, presentes))
        } else {
            Err(FalloEscritura {
                error: texto_de(campo(&r, "error"))
                    .unwrap_or_else(|| format!("escribir no dijo ok: {r:?}")),
                texto_final: texto_de(campo(&r, "textoFinal")).unwrap_or_default(),
                escritos,
                presentes,
            })
        }
    }

    /// El texto del compositor, sin pérdida; None si no está.
    pub async fn leer_compositor(&self, spec: &str) -> Result<Option<Texto>, String> {
        Ok(
            match self.correr("leerCompositor", spec, None, ESPERA).await? {
                Valor::Texto(t) => Some(t),
                _ => None,
            },
        )
    }

    /// Si el chat no tiene mensajes; None si la página no lo puede decir.
    pub async fn chat_vacio(&self, spec: &str) -> Result<Option<bool>, String> {
        Ok(
            match self.correr("chatVacio", spec, None, ESPERA_CORTA).await? {
                Valor::Bool(b) => Some(b),
                _ => None,
            },
        )
    }

    /// CAP-014: generando, fin y zoom, como los da la página.
    pub async fn estado(&self, spec: &str) -> Result<EstadoPagina, String> {
        let e = self.correr("estado", spec, None, ESPERA_CORTA).await?;
        Ok(EstadoPagina {
            generando: bool_de(campo(&e, "generando")),
            fin: texto_de(campo(&e, "fin")),
            zoom: entero_de(campo(&e, "zoom")),
        })
    }

    /// DIA-001: el diagnóstico de selectores, de solo lectura, tal como lo arma el script.
    pub async fn diagnostico(&self, spec: &str) -> Result<Valor, String> {
        self.correr("diagnostico", spec, None, ESPERA_DIAGNOSTICO)
            .await
    }

    /// La operación leer de pagina.js o, con assistantMessage.pick = «todosDesdeUsuario», la de leer-todos.js (PART-030).
    #[cfg(windows)]
    async fn leer_crudo(&self, spec: &str) -> Result<Valor, String> {
        if pick_del_asistente(spec).as_deref() != Some("todosDesdeUsuario") {
            return self.correr("leer", spec, None, ESPERA_LEER).await;
        }
        let pedido_hecho = Cell::new(false);
        self.pedir_al_script(
            Some(("__ccTodos", LEER_TODOS_JS, "cc-todos")),
            "leer",
            spec,
            None,
            ESPERA_LEER,
            &pedido_hecho,
        )
        .await
    }

    /// CAP-001 y CAP-002, como PantallaRonda.Leer: la respuesta con su html crudo y, si el informe está en un
    /// iframe, el informe a continuación. Un fallo queda en el error de la lectura.
    #[cfg(windows)]
    pub async fn leer(&self, id: &str, spec: &str) -> Lectura {
        let con_fallo = |e: String| Lectura {
            id: id.into(),
            generating: Some(false),
            error: Some(e.into()),
            ..Default::default()
        };
        let j = match self.leer_crudo(spec).await {
            Ok(j) => j,
            Err(e) => return con_fallo(e),
        };
        let t = |k: &str| match campo(&j, k) {
            Some(Valor::Texto(t)) => Some(t.clone()),
            _ => None,
        };
        let mut l = Lectura {
            id: id.into(),
            text: t("text").unwrap_or_default(),
            generating: bool_de(campo(&j, "generating")),
            completion_kind: texto_de(campo(&j, "completionKind")),
            quiescence_ms: entero_de(campo(&j, "quiescenceMs")),
            model_label: t("modelLabel"),
            user_text: t("userText"),
            fuentes_href: entero_de(campo(&j, "fuentesHref")),
            html: t("html"),
            error: t("error"),
        };
        // PART-051 (CAP-018): las fuentes que la página muestra aparte, al final del texto, en cualquier etapa.
        let sin_error = !l.error.as_ref().is_some_and(|e| e.largo_utf16() > 0);
        if sin_error && json::leer(spec).is_some_and(|s| campo(&s, "fuentes").is_some()) {
            match self
                .pedir_al_script(
                    Some(BINARIOS),
                    "fuentes",
                    spec,
                    None,
                    ESPERA_LEER,
                    &Cell::new(false),
                )
                .await
            {
                Ok(Valor::Lista(f)) if !f.is_empty() => {
                    let mut bloque = String::from("\n\nFuentes que la página muestra aparte:");
                    for x in &f {
                        bloque.push_str(&format!(
                            "\n- {} — {}",
                            texto_de(campo(x, "texto")).unwrap_or_default(),
                            texto_de(campo(x, "url")).unwrap_or_default()
                        ));
                    }
                    l.text = unir(&[&l.text, &Texto::from(bloque)]);
                }
                Ok(_) => {}
                // Las fuentes son un agregado: si la página no las da, la respuesta se captura igual.
                Err(e) => eprintln!("No se pudieron leer las fuentes: {e}"),
            }
        }
        if campo(&j, "informeEnIframe") != Some(&Valor::Bool(true)) {
            return l;
        }
        match self.leer_informe_en_iframe(spec).await {
            Err(e) => con_fallo(e),
            Ok(Some((texto, html))) if !en_blanco(&texto) => {
                l.text = if en_blanco(&l.text) {
                    texto
                } else {
                    unir(&[&l.text, &Texto::from("\n\n"), &texto])
                };
                let antes = l.html.take().unwrap_or_default();
                l.html = Some(unir(&[&antes, &Texto::from("\n"), &html]));
                l
            }
            Ok(_) => {
                let frame = json::leer(spec)
                    .and_then(|s| texto_de(campo(campo(&s, "informeEnIframe")?, "frameUrl")))
                    .unwrap_or_default();
                l.con_error(format!(
                    "el informe de {} está en un iframe ({frame}) que no se pudo leer: la burbuja sola no es la respuesta",
                    nucleo::dominio::nombre_proveedor(id)
                ))
            }
        }
    }

    /// CAP-002, como LeerInformeEnIframe de Paneles.cs: el lector corre en el último iframe vivo cuya URL
    /// contiene frameUrl, también de otro origen. Solo lee. None si la spec no lo pide o no hay ese iframe.
    #[cfg(windows)]
    pub async fn leer_informe_en_iframe(
        &self,
        spec: &str,
    ) -> Result<Option<(Texto, Texto)>, String> {
        let Some(cfg) = json::leer(spec).and_then(|s| campo(&s, "informeEnIframe").cloned()) else {
            return Ok(None);
        };
        let frame = texto_de(campo(&cfg, "frameUrl")).unwrap_or_default();
        let contenido = match campo(&cfg, "contenido") {
            Some(Valor::Texto(t)) => t.clone(),
            _ => Texto::default(),
        };
        let mut js = format!("JSON.stringify(({LECTOR_INFORME})(").into_bytes();
        json::escapar(&contenido, &mut js);
        js.extend_from_slice(b"))");
        let Some(r) =
            windows::ejecutar_en_iframe(&self.marcos, &frame, &String::from_utf8_lossy(&js))?
        else {
            return Ok(None);
        };
        let crudo = r
            .con_techo(
                TECHO_EJECUTAR,
                format!(
                    "No se pudo leer el iframe: sin respuesta en {} s.",
                    segundos(TECHO_EJECUTAR)
                ),
            )
            .await?;
        let v = json::leer(&crudo)
            .and_then(|v| match v {
                Valor::Texto(t) => t.como_str().and_then(json::leer),
                _ => None,
            })
            .ok_or_else(|| format!("el iframe respondió algo que no es JSON: {crudo}"))?;
        let t = |k: &str| match campo(&v, k) {
            Some(Valor::Texto(t)) => t.clone(),
            _ => Texto::default(),
        };
        Ok((v != Valor::Nulo).then(|| (t("texto"), t("html"))))
    }

    #[cfg(windows)]
    fn vista(&self) -> webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2 {
        use wry::WebViewExtWindows;
        self.webview.webview()
    }
}

/// CAP-014 e INV-CAP-003, una vuelta de PantallaRonda.Sondear: pide el estado a cada página (techo 5 s) y la
/// que no responde pierde su dato, en vez de quedarse con uno viejo.
pub async fn sondear(
    paneles: &[(&str, &Panel, &str)],
    estados: &mut HashMap<String, EstadoPagina>,
) {
    for (id, panel, spec) in paneles {
        match panel.estado(spec).await {
            Ok(e) => {
                estados.insert(id.to_string(), e);
            }
            Err(_) => {
                estados.remove(*id);
            }
        }
    }
}

fn bool_de(v: Option<&Valor>) -> Option<bool> {
    match v {
        Some(Valor::Bool(b)) => Some(*b),
        _ => None,
    }
}

/// Como (int?) de Newtonsoft: un real se redondea.
fn entero_de(v: Option<&Valor>) -> Option<i64> {
    match v {
        Some(Valor::Entero(n)) => Some(*n),
        Some(Valor::Real(r)) => Some(r.round() as i64),
        _ => None,
    }
}

/// El iframe sirve si está vivo y su URL contiene el patrón de la spec, como CC_EjecutarEnIframe.
/// Un patrón vacío no sirve: contains("") daría cualquier iframe.
#[cfg(any(windows, test))]
fn marco_sirve(vivo: bool, url: &str, patron: &str) -> bool {
    vivo && !patron.is_empty() && url.contains(patron)
}

/// string.IsNullOrWhiteSpace.
#[cfg(windows)]
fn en_blanco(t: &Texto) -> bool {
    t.para_mostrar().trim().is_empty()
}

/// La concatenación de string de C#, por unidades UTF-16: un surrogate suelto se conserva.
#[cfg(windows)]
fn unir(partes: &[&Texto]) -> Texto {
    let u: Vec<u16> = partes.iter().flat_map(|t| t.a_utf16()).collect();
    Texto::desde_utf16(&u)
}

/// El origen de una URL (esquema y autoridad), como Uri.GetLeftPart(UriPartial.Authority).
/// Sin usuario ni clave y sin el puerto por defecto, que Uri también quita; sin esquema o sin host, error.
fn origen(url: &str) -> Result<String, String> {
    let error = || format!("La URL {url} no tiene esquema y host: no se puede borrar su sitio.");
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

/// Los segundos como `{ms / 1000.0:0.#}` de C#: «3», «0.5», «90».
fn segundos(d: Duration) -> String {
    let s = format!("{:.1}", d.as_secs_f64());
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// `window.<objeto>.<funcion>("<argumento>")`, con el argumento escapado como JSON.stringify.
fn llamada(funcion: &str, argumento: &str, objeto: &str) -> String {
    let mut js = format!("window.{objeto}.{funcion}(").into_bytes();
    json::escapar(&Texto::from(argumento), &mut js);
    js.push(b')');
    String::from_utf8_lossy(&js).into_owned()
}

fn campo<'a>(objeto: &'a Valor, nombre: &str) -> Option<&'a Valor> {
    match objeto {
        Valor::Objeto(campos) => campos
            .iter()
            .find(|(k, _)| k.como_str() == Some(nombre))
            .map(|(_, v)| v),
        _ => None,
    }
}

/// assistantMessage.pick de una spec («last» por defecto; «todosDesdeUsuario» para los que responden en varios mensajes).
fn pick_del_asistente(spec: &str) -> Option<String> {
    let spec = json::leer(spec)?;
    texto_de(campo(campo(&spec, "assistantMessage")?, "pick"))
}

fn texto_de(v: Option<&Valor>) -> Option<String> {
    match v {
        Some(Valor::Texto(t)) => Some(t.para_mostrar().into_owned()),
        _ => None,
    }
}

#[cfg(windows)]
mod windows {
    use std::cell::{Cell, RefCell};
    use std::ffi::c_void;
    use std::num::NonZeroIsize;
    use std::path::Path;
    use std::rc::Rc;
    use std::sync::OnceLock;

    use ::windows::Wdk::System::Threading::{
        NtQueryInformationProcess, ProcessCommandLineInformation,
    };
    use ::windows::Win32::Foundation::{
        CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, UNICODE_STRING, WPARAM,
    };
    use ::windows::Win32::Graphics::Gdi::MapWindowPoints;
    use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use ::windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    use ::windows::Win32::UI::Input::KeyboardAndMouse::{
        GetFocus, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
        SendInput, SetFocus, VIRTUAL_KEY, VK_F1, VK_F5,
    };
    // IStream llega con Win32_System_Com, que webview2-com-sys ya activa en windows (su CapturePreview lo pide).
    use ::windows::Win32::System::Com::{IStream, STREAM_SEEK_END, STREAM_SEEK_SET};
    use ::windows::Win32::UI::Shell::{DefSubclassProc, SHCreateMemStream, SetWindowSubclass};
    use ::windows::Win32::UI::WindowsAndMessaging::{
        CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, GW_HWNDFIRST, GW_HWNDNEXT,
        GetClassNameW, GetParent, GetWindow, GetWindowRect, HWND_BOTTOM, HWND_TOP, IDC_ARROW,
        IsChild, IsWindow, LoadCursorW, PostMessageW, RegisterClassW, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, WINDOW_EX_STYLE, WM_CLOSE, WM_LBUTTONDOWN,
        WM_MBUTTONDOWN, WM_POINTERDOWN, WM_RBUTTONDOWN, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };
    use ::windows::core::{BOOL, HSTRING, Interface, PWSTR, w};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, COREWEBVIEW2_DOWNLOAD_STATE,
        COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS,
        COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW, COREWEBVIEW2_KEY_EVENT_KIND,
        COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_PERMISSION_KIND,
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS,
        COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PROCESS_FAILED_KIND,
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, ICoreWebView2_3, ICoreWebView2_4,
        ICoreWebView2_13, ICoreWebView2Frame2, ICoreWebView2PermissionRequestedEventArgs3,
        ICoreWebView2Profile2,
    };
    use webview2_com::{
        AcceleratorKeyPressedEventHandler, CallDevToolsProtocolMethodCompletedHandler,
        CapturePreviewCompletedHandler, ClearBrowsingDataCompletedHandler,
        DownloadStartingEventHandler, ExecuteScriptCompletedHandler, FocusChangedEventHandler,
        FrameCreatedEventHandler, FrameDestroyedEventHandler, FrameNavigationStartingEventHandler,
        MoveFocusRequestedEventHandler, NavigationCompletedEventHandler,
        NavigationStartingEventHandler, PermissionRequestedEventHandler, ProcessFailedEventHandler,
        StateChangedEventHandler, WindowCloseRequestedEventHandler,
    };
    use wry::raw_window_handle::{
        HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
    };
    use wry::{
        NewWindowFeatures, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows,
    };

    use super::{Navegaciones, Respuesta, canal};

    /// Los contadores de panel.cpp, con el id de cada navegación para que `navegar` espere la suya.
    pub(crate) fn seguir_navegaciones(
        webview: &WebView,
        nav: &Rc<RefCell<Navegaciones>>,
    ) -> Result<(), String> {
        let vista = webview.webview();
        let mut token = 0i64;
        let n = nav.clone();
        let empieza = NavigationStartingEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let (mut redirigida, mut persona, mut id) = (BOOL::default(), BOOL::default(), 0u64);
            let mut uri = PWSTR::null();
            // SAFETY: args es válido mientras dura el evento y los punteros son variables locales;
            // WebView2 escribe en uri una cadena propia, que take_pwstr libera.
            let uri = unsafe {
                args.IsRedirected(&mut redirigida)?;
                args.IsUserInitiated(&mut persona)?;
                args.NavigationId(&mut id)?;
                args.Uri(&mut uri)?;
                webview2_com::take_pwstr(uri)
            };
            // PAN-005: un cierre de sesión se cancela salvo que lo inicie la persona y no sea una redirección.
            if super::es_cierre_de_sesion(&uri) && !(persona.as_bool() && !redirigida.as_bool()) {
                // SAFETY: args es válido mientras dura el evento.
                unsafe { args.SetCancel(true)? };
                let mut n = n.borrow_mut();
                n.bloqueadas += 1;
                n.ultima_bloqueada = uri;
                return Ok(());
            }
            // Las redirecciones de una misma navegación no suman: el contador es de navegaciones nuevas.
            if !redirigida.as_bool() {
                n.borrow_mut().empezo(id, &uri);
            }
            Ok(())
        }));
        let n = nav.clone();
        let termina = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut id = 0u64;
            // SAFETY: args es válido mientras dura el evento y el puntero es una variable local.
            unsafe { args.NavigationId(&mut id)? };
            let avisar = n.borrow_mut().termino(id);
            if let Some(e) = avisar {
                e.enviar(());
            }
            Ok(())
        }));
        // SAFETY: la vista vive tanto como el webview, que es dueño de los manejadores.
        unsafe {
            vista
                .add_NavigationStarting(&empieza, &mut token)
                .and_then(|()| vista.add_NavigationCompleted(&termina, &mut token))
        }
        .map_err(|e| e.to_string())
    }

    /// D27, A2: cada ProcessFailed se avisa con su tipo. Si cayó el proceso de la página, se recarga como
    /// «Recargar la página» si terminó el proceso de la página (UNRESPONSIVE solo se anota); si cayó el
    /// del navegador, el panel queda marcado para crearlo de nuevo.
    pub(crate) fn al_fallar(
        webview: &WebView,
        aviso: Option<super::AlFallar>,
        caidas: Rc<super::Caidas>,
    ) -> Result<(), String> {
        let manejador = ProcessFailedEventHandler::create(Box::new(move |vista, args| {
            let Some(args) = args else { return Ok(()) };
            let mut tipo = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            // SAFETY: args es válido mientras dura el evento y el puntero es una variable local.
            unsafe { args.ProcessFailedKind(&mut tipo)? };
            if let Some(f) = &aviso {
                f(&format!("ProcessFailed {}", super::tipo_de_caida(tipo.0)));
            }
            // Revisión PART-016: una página que tarda (UNRESPONSIVE) no se recarga sola; perdería el borrador.
            if tipo == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                caidas.renderer.set(caidas.renderer.get() + 1);
                if let Some(v) = vista {
                    // SAFETY: la vista que manda el evento es válida mientras dura el evento.
                    unsafe { v.Reload()? };
                }
            } else if tipo == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                caidas.navegador.set(true);
            }
            Ok(())
        }));
        let mut token = 0i64;
        // SAFETY: la vista vive tanto como el webview, que es dueño del manejador; la vista llega como
        // argumento del evento, así el manejador no la retiene.
        unsafe { webview.webview().add_ProcessFailed(&manejador, &mut token) }
            .map_err(|e| e.to_string())
    }

    /// PART-051 (CAP-017, AC8): durante una captura, cada descarga va a la carpeta .parcial y se sigue hasta que
    /// termina. Fuera de una captura no se toca: WebView2 la muestra y la guarda como el navegador.
    pub(crate) fn seguir_descargas(
        webview: &WebView,
        descargas: Rc<RefCell<super::Descargas>>,
    ) -> Result<(), String> {
        let vista: ICoreWebView2_4 = webview.webview().cast().map_err(|e| e.to_string())?;
        let manejador = DownloadStartingEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut sugerida = PWSTR::null();
            // SAFETY: args es válido mientras dura el evento; WebView2 escribe en sugerida una cadena propia,
            // que take_pwstr libera.
            let sugerida = unsafe {
                args.ResultFilePath(&mut sugerida)?;
                webview2_com::take_pwstr(sugerida)
            };
            let nueva =
                match super::al_empezar_descarga(&mut descargas.borrow_mut(), Path::new(&sugerida))
                {
                    super::AlEmpezar::Navegador => return Ok(()),
                    // SAFETY: args es válido mientras dura el evento.
                    super::AlEmpezar::Cancelar => return unsafe { args.SetCancel(true) },
                    super::AlEmpezar::Guardar(n) => n,
                };
            let (d, ruta) = (descargas.clone(), nueva.clone());
            let cambia = StateChangedEventHandler::create(Box::new(move |op, _| {
                let Some(op) = op else { return Ok(()) };
                let mut estado = COREWEBVIEW2_DOWNLOAD_STATE::default();
                // SAFETY: la operación que manda el evento es válida mientras dura el evento.
                unsafe { op.State(&mut estado)? };
                if estado != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                    super::al_terminar_descarga(
                        &mut d.borrow_mut(),
                        &ruta,
                        estado == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED,
                    );
                }
                Ok(())
            }));
            let mut token = 0i64;
            // SAFETY: args y su operación son válidos mientras dura el evento; la operación es dueña del manejador.
            let seguida = unsafe { args.DownloadOperation() }.and_then(|op| unsafe {
                op.add_StateChanged(&cambia, &mut token)?;
                args.SetResultFilePath(&HSTRING::from(nueva.as_path()))?;
                Ok(op)
            });
            // PART-052: al_empezar_descarga acaba de anotarla al final (el evento es del mismo hilo). La captura
            // cancela la que pasa su techo; la referencia a la operación se suelta al terminar la captura.
            let mut d = descargas.borrow_mut();
            let x = d.hechas.last_mut();
            match seguida {
                Ok(op) => {
                    if let Some(x) = x {
                        x.cancelar = Some(Box::new(move || {
                            // SAFETY: la operación es un objeto COM con su referencia propia; Cancel en una terminada no hace nada.
                            let _ = unsafe { op.Cancel() };
                        }));
                    }
                    drop(d);
                    // SAFETY: args es válido mientras dura el evento.
                    unsafe { args.SetHandled(true) }
                }
                Err(e) => {
                    // Sin seguirla iría a la carpeta Descargas: se cancela y queda como no entregada.
                    if let Some(x) = x {
                        x.terminada = Some(false);
                    }
                    drop(d);
                    // SAFETY: args es válido mientras dura el evento.
                    unsafe { args.SetCancel(true)? };
                    Err(e)
                }
            }
        }));
        let mut token = 0i64;
        // SAFETY: la vista vive tanto como el webview, que es dueño del manejador.
        unsafe { vista.add_DownloadStarting(&manejador, &mut token) }.map_err(|e| e.to_string())
    }

    /// PART-051 (CAP-017): durante una captura de binarios la página puede descargar varios archivos seguidos; el
    /// permiso no se guarda en el perfil y fuera de una captura sigue como en el navegador.
    pub(crate) fn permitir_descargas(
        webview: &WebView,
        descargas: Rc<RefCell<super::Descargas>>,
    ) -> Result<(), String> {
        let manejador = PermissionRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut tipo = COREWEBVIEW2_PERMISSION_KIND::default();
            // SAFETY: args es válido mientras dura el evento y el puntero es una variable local.
            unsafe { args.PermissionKind(&mut tipo)? };
            if tipo != COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS
                || descargas.borrow().carpeta.is_none()
            {
                return Ok(());
            }
            let args3: ICoreWebView2PermissionRequestedEventArgs3 = args.cast()?;
            // SAFETY: args es válido mientras dura el evento.
            unsafe {
                args3.SetSavesInProfile(false)?;
                args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW)
            }
        }));
        let mut token = 0i64;
        // SAFETY: la vista vive tanto como el webview, que es dueño del manejador.
        unsafe {
            webview
                .webview()
                .add_PermissionRequested(&manejador, &mut token)
        }
        .map_err(|e| e.to_string())
    }

    pub(crate) fn servir_carpeta(webview: &WebView, carpeta: &Path) -> Result<(), String> {
        let wv: ICoreWebView2_3 = webview.webview().cast().map_err(|e| e.to_string())?;
        for host in super::HOSTS_DE_PRUEBA {
            // SAFETY: los HSTRING viven durante la llamada; la vista es válida mientras viva el webview.
            unsafe {
                wv.SetVirtualHostNameToFolderMapping(
                    &HSTRING::from(host),
                    &HSTRING::from(carpeta.as_os_str()),
                    COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW,
                )
            }
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub(crate) fn version(webview: &WebView) -> Result<String, String> {
        let mut v = PWSTR::null();
        // SAFETY: WebView2 escribe una cadena propia en v, que take_pwstr libera.
        unsafe { webview.environment().BrowserVersionString(&mut v) }.map_err(|e| e.to_string())?;
        Ok(webview2_com::take_pwstr(v))
    }

    /// Como LineaDeComandos de panel.cpp: NtQueryInformationProcess con ProcessCommandLineInformation.
    pub(crate) fn linea_de_comandos(webview: &WebView) -> Result<String, String> {
        let mut pid = 0u32;
        // SAFETY: el puntero es una variable local.
        unsafe { webview.webview().BrowserProcessId(&mut pid) }.map_err(|e| e.to_string())?;
        // SAFETY: OpenProcess no toma punteros; el handle se cierra abajo.
        let proceso = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
            .map_err(|e| e.to_string())?;
        // u64 para que UNICODE_STRING quede alineado al principio del búfer.
        let mut bufer = vec![0u64; 8192];
        let mut largo = 0u32;
        // SAFETY: el búfer es propio, escribible y del largo que se informa.
        let estado = unsafe {
            NtQueryInformationProcess(
                proceso,
                ProcessCommandLineInformation,
                bufer.as_mut_ptr().cast(),
                (bufer.len() * 8) as u32,
                &mut largo,
            )
        };
        let linea = if estado.is_ok() {
            // SAFETY: con éxito, el búfer empieza con un UNICODE_STRING alineado (búfer de u64).
            let u = unsafe { &*(bufer.as_ptr() as *const UNICODE_STRING) };
            // Revisión PART-011, hallazgo 6: from_raw_parts no acepta un puntero nulo, ni con largo 0.
            if u.Buffer.is_null() || u.Length == 0 {
                Ok(String::new())
            } else {
                // SAFETY: Buffer apunta dentro del mismo búfer, a Length bytes de UTF-16 que el sistema escribió.
                let unidades =
                    unsafe { std::slice::from_raw_parts(u.Buffer.0, usize::from(u.Length) / 2) };
                Ok(String::from_utf16_lossy(unidades))
            }
        } else {
            Err(format!(
                "NtQueryInformationProcess devolvió {:#x}",
                estado.0
            ))
        };
        // SAFETY: el handle es el que abrió OpenProcess y no se usa después.
        unsafe {
            let _ = CloseHandle(proceso);
        }
        linea
    }

    pub(crate) fn perfil(webview: &WebView) -> Result<String, String> {
        let mut nombre = PWSTR::null();
        // SAFETY: la vista es válida mientras viva el webview; WebView2 escribe una cadena propia en nombre.
        unsafe {
            let vista: ICoreWebView2_13 = webview.webview().cast().map_err(|e| e.to_string())?;
            vista
                .Profile()
                .and_then(|p| p.ProfileName(&mut nombre))
                .map_err(|e| e.to_string())?;
        }
        Ok(webview2_com::take_pwstr(nombre))
    }

    pub(crate) fn zoom_con_teclas(webview: &WebView) -> Result<bool, String> {
        let mut si = BOOL::default();
        // SAFETY: la vista es válida mientras viva el webview; WebView2 escribe en si; se llama en el hilo que creó la vista.
        unsafe {
            webview
                .webview()
                .Settings()
                .and_then(|c| c.IsZoomControlEnabled(&mut si))
                .map_err(|e| e.to_string())?;
        }
        Ok(si.as_bool())
    }

    pub(crate) fn contenedor(webview: &WebView) -> Result<isize, String> {
        let mut hwnd = HWND::default();
        // SAFETY: el puntero es una variable local.
        unsafe { webview.controller().ParentWindow(&mut hwnd) }.map_err(|e| e.to_string())?;
        Ok(hwnd.0 as isize)
    }

    fn hwnd(h: isize) -> HWND {
        HWND(h as *mut c_void)
    }

    /// CC_Frente y CC_Atras de panel.cpp.
    pub(crate) fn apilar(contenedor: isize, frente: bool) {
        let (lugar, mostrar) = if frente {
            (HWND_TOP, SWP_SHOWWINDOW)
        } else {
            (HWND_BOTTOM, SWP_NOACTIVATE)
        };
        // SAFETY: SetWindowPos no toma punteros; con una ventana que ya no existe solo falla.
        unsafe {
            let _ = SetWindowPos(
                hwnd(contenedor),
                Some(lugar),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | mostrar,
            );
        }
    }

    fn es_panel(h: HWND) -> bool {
        let mut clase = [0u16; 32];
        // SAFETY: el búfer es propio y se informa su largo.
        let n = unsafe { GetClassNameW(h, &mut clase) } as usize;
        String::from_utf16_lossy(&clase[..n]) == "WRY_WEBVIEW"
    }

    /// CC_EsFrente: el primer panel desde arriba entre las ventanas hermanas.
    pub(crate) fn es_frente(contenedor: isize) -> bool {
        // SAFETY: GetWindow solo lee el orden de las ventanas; sin más, devuelve un error que corta el recorrido.
        unsafe {
            let mut h = GetWindow(hwnd(contenedor), GW_HWNDFIRST).ok();
            while let Some(v) = h {
                if es_panel(v) {
                    return v == hwnd(contenedor);
                }
                h = GetWindow(v, GW_HWNDNEXT).ok();
            }
        }
        false
    }

    /// CC_RectReal: el rectángulo de la ventana del panel en coordenadas de la ventana que lo contiene.
    pub(crate) fn rect_real(contenedor: isize) -> (i32, i32, i32, i32) {
        let mut r = RECT::default();
        // SAFETY: r es una variable local, del tamaño de dos POINT como pide MapWindowPoints.
        unsafe {
            if GetWindowRect(hwnd(contenedor), &mut r).is_err() {
                return (0, 0, 0, 0);
            }
            let padre = GetParent(hwnd(contenedor)).ok();
            let puntos = std::slice::from_raw_parts_mut((&raw mut r).cast::<POINT>(), 2);
            MapWindowPoints(None, padre, puntos);
        }
        (r.left, r.top, r.right - r.left, r.bottom - r.top)
    }

    /// Si el teclado está en la ventana del panel o en una de las suyas.
    pub(crate) fn con_teclado(contenedor: isize) -> bool {
        // SAFETY: ninguna de las dos toma punteros; con una ventana que ya no existe responden que no.
        unsafe {
            let h = GetFocus();
            h == hwnd(contenedor) || IsChild(hwnd(contenedor), h).as_bool()
        }
    }

    pub(crate) fn existe(contenedor: isize) -> bool {
        // SAFETY: IsWindow acepta cualquier valor y solo responde si es una ventana viva.
        unsafe { IsWindow(Some(hwnd(contenedor))).as_bool() }
    }

    /// PAN-012, como panel.cpp: el Tab que sale de la página devuelve el foco a la app, y F1 a F5 se le
    /// entregan como teclas de verdad. Alt+F4 llega como tecla de sistema y sigue su camino.
    pub(crate) fn teclado(
        webview: &WebView,
        padre: isize,
        a_la_vista: Rc<Cell<bool>>,
    ) -> Result<(), String> {
        let controlador = webview.controller();
        // PART-046: una página que no se ve y toma el foco (al cargar o por script) lo devuelve a la app.
        let toma = FocusChangedEventHandler::create(Box::new(move |_, _| {
            if !a_la_vista.get() {
                // SAFETY: SetFocus no toma punteros; padre es la ventana de la app.
                unsafe {
                    let _ = SetFocus(Some(hwnd(padre)));
                }
            }
            Ok(())
        }));
        let sale = MoveFocusRequestedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                // SAFETY: SetFocus no toma punteros; args es válido mientras dura el evento.
                unsafe {
                    let _ = SetFocus(Some(hwnd(padre)));
                    args.SetHandled(true)?;
                }
            }
            Ok(())
        }));
        let tecla = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let (mut tipo, mut vk) = (COREWEBVIEW2_KEY_EVENT_KIND::default(), 0u32);
            // SAFETY: args es válido mientras dura el evento y los punteros son variables locales.
            unsafe {
                args.KeyEventKind(&mut tipo)?;
                args.VirtualKey(&mut vk)?;
            }
            if tipo == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                && (u32::from(VK_F1.0)..=u32::from(VK_F5.0)).contains(&vk)
            {
                let tecla = |arriba: bool| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VIRTUAL_KEY(vk as u16),
                            dwFlags: if arriba {
                                KEYEVENTF_KEYUP
                            } else {
                                KEYBD_EVENT_FLAGS(0)
                            },
                            ..Default::default()
                        },
                    },
                };
                // SAFETY: las entradas son locales y del tamaño que se informa; args vive durante el evento.
                unsafe {
                    let _ = SetFocus(Some(hwnd(padre)));
                    // Sin rojo posible: SendInput solo falla si otra app bloquea la entrada (UIPI).
                    if SendInput(&[tecla(false), tecla(true)], size_of::<INPUT>() as i32) != 2 {
                        eprintln!("No se pudo reenviar la tecla {vk} a la app.");
                    }
                    args.SetHandled(true)?;
                }
            }
            Ok(())
        }));
        let mut token = 0i64;
        // SAFETY: padre es la ventana viva de la app, de este hilo; con el mismo id, la segunda vez no
        // agrega otro gancho.
        if !unsafe { SetWindowSubclass(hwnd(padre), Some(clic_devuelve_el_foco), 1, 0) }.as_bool() {
            eprintln!("No se pudo enganchar el clic que devuelve el teclado a la app.");
        }
        // SAFETY: el controlador vive tanto como el webview, que es dueño de los manejadores.
        unsafe {
            controlador
                .add_MoveFocusRequested(&sale, &mut token)
                .and_then(|()| controlador.add_GotFocus(&toma, &mut token))
                .and_then(|()| controlador.add_AcceleratorKeyPressed(&tecla, &mut token))
        }
        .map_err(|e| e.to_string())
    }

    /// Un clic en la app, fuera de la página, le devuelve el teclado: Windows no lo hace solo y la
    /// interfaz marcaba el control tocado mientras lo escrito iba a la página.
    unsafe extern "system" fn clic_devuelve_el_foco(
        h: HWND,
        mensaje: u32,
        w: WPARAM,
        l: LPARAM,
        _: usize,
        _: usize,
    ) -> LRESULT {
        let clic = matches!(
            mensaje,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_POINTERDOWN
        );
        // SAFETY: Windows llama con una ventana viva de este hilo; las funciones no toman punteros.
        unsafe {
            if clic && GetFocus() != h {
                let _ = SetFocus(Some(h));
            }
            DefSubclassProc(h, mensaje, w, l)
        }
    }

    /// La ventana propia de una emergente; se cierra al soltarla.
    pub(crate) struct VentanaPropia(isize);

    impl Drop for VentanaPropia {
        fn drop(&mut self) {
            // SAFETY: es la ventana que creó abrir_emergente; IsWindow evita destruir un handle reusado.
            unsafe {
                if IsWindow(Some(hwnd(self.0))).as_bool() {
                    let _ = DestroyWindow(hwnd(self.0));
                }
            }
        }
    }

    impl HasWindowHandle for VentanaPropia {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let h = NonZeroIsize::new(self.0).ok_or(HandleError::Unavailable)?;
            // SAFETY: la ventana vive mientras viva self, que es su dueño.
            Ok(unsafe {
                WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(h)))
            })
        }
    }

    thread_local! {
        /// Las emergentes abiertas, como el mapa de panel.cpp: cada una vive hasta que se cierra su ventana.
        static EMERGENTES: RefCell<Vec<Rc<super::Panel>>> = const { RefCell::new(Vec::new()) };
    }

    pub(crate) fn registrar(panel: Rc<super::Panel>) {
        EMERGENTES.with_borrow_mut(|v| v.push(panel));
    }

    unsafe extern "system" fn proc_emergente(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m == WM_CLOSE {
            // Como Liberar(id) de panel.cpp: soltar el panel cierra el webview y destruye la ventana.
            let es =
                |p: &Rc<super::Panel>| p._ventana.as_ref().is_some_and(|v| v.0 == h.0 as isize);
            let panel =
                EMERGENTES.with_borrow_mut(|v| v.iter().position(es).map(|i| v.swap_remove(i)));
            if panel.is_some() {
                drop(panel);
                return LRESULT(0);
            }
        }
        // SAFETY: los argumentos son los que Windows pasó al procedimiento de la ventana.
        unsafe { DefWindowProcW(h, m, w, l) }
    }

    /// PAN-004, como NewWindowRequested de panel.cpp: una ventana propia de 520x680 (o el tamaño que pida la
    /// página, con mínimo 400x500), con la app como dueña, y en ella un webview del mismo perfil y entorno.
    pub(crate) fn abrir_emergente(
        comun: &Rc<super::Comun>,
        pedido: NewWindowFeatures,
    ) -> Result<super::Panel, String> {
        static CLASE: OnceLock<()> = OnceLock::new();
        let clase = w!("ChatCouncilEmergente");
        // SAFETY: GetModuleHandleW(None) es este ejecutable; la clase se registra una sola vez.
        let instancia = unsafe { GetModuleHandleW(None) }.map_err(|e| e.to_string())?;
        CLASE.get_or_init(|| {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(proc_emergente),
                hInstance: instancia.into(),
                // SAFETY: un cursor del sistema.
                hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
                lpszClassName: clase,
                ..Default::default()
            };
            // SAFETY: wc vive durante la llamada y su nombre es estático.
            unsafe { RegisterClassW(&wc) };
        });
        let (ancho, alto) = match pedido.size {
            Some(t) => ((t.width as i32).max(400), (t.height as i32).max(500)),
            None => (520, 680),
        };
        // SAFETY: la clase está registrada; los textos son estáticos; el dueño es la ventana de la app.
        let ventana = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                clase,
                w!("ChatCouncil"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                ancho,
                alto,
                Some(hwnd(comun.padre)),
                None,
                Some(instancia.into()),
                None,
            )
        }
        .map_err(|e| e.to_string())?;
        let ventana = VentanaPropia(ventana.0 as isize);
        let emergente = Rc::default();
        let constructor = WebViewBuilder::new().with_environment(pedido.opener.environment);
        // Sin with_bounds: wry llena la ventana propia y la sigue al cambiar de tamaño.
        let webview = super::preparar(constructor, comun, &emergente)
            .build(&ventana)
            .map_err(|e| e.to_string())?;
        super::enganchar(webview, comun, emergente, Some(ventana))
    }

    /// window.close() en una emergente cierra su ventana propia, como panel.cpp (wry solo cierra la hija).
    pub(crate) fn cerrar_con_la_pagina(
        webview: &WebView,
        ventana: &VentanaPropia,
    ) -> Result<(), String> {
        let v = ventana.0;
        let cierra = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            // SAFETY: PostMessageW no toma punteros; si la ventana ya no existe, solo falla.
            unsafe {
                let _ = PostMessageW(Some(hwnd(v)), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            Ok(())
        }));
        let mut token = 0i64;
        // SAFETY: la vista vive tanto como el webview, que es dueño del manejador.
        unsafe {
            webview
                .webview()
                .add_WindowCloseRequested(&cierra, &mut token)
        }
        .map_err(|e| e.to_string())
    }

    /// Un iframe del marco principal con la última URL a la que navegó (struct Marco de panel.cpp).
    pub(crate) struct Marco {
        marco: ICoreWebView2Frame2,
        url: RefCell<String>,
        vivo: Cell<bool>,
    }

    pub(crate) type Marcos = Rc<RefCell<Vec<Rc<Marco>>>>;

    /// FrameCreated de panel.cpp: cada iframe nuevo del marco principal, con su URL y si sigue vivo.
    pub(crate) fn seguir_marcos(webview: &WebView) -> Result<Marcos, String> {
        let vista: ICoreWebView2_4 = webview.webview().cast().map_err(|e| e.to_string())?;
        let marcos = Marcos::default();
        let m = marcos.clone();
        let creado = FrameCreatedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            // SAFETY: args es válido mientras dura el evento.
            let frame = unsafe { args.Frame()? };
            let Ok(marco) = frame.cast::<ICoreWebView2Frame2>() else {
                return Ok(());
            };
            let nuevo = Rc::new(Marco {
                marco: marco.clone(),
                url: RefCell::default(),
                vivo: Cell::new(true),
            });
            // Débiles: el iframe es dueño de sus manejadores y el Marco es dueño del iframe; uno fuerte haría un ciclo.
            let n = Rc::downgrade(&nuevo);
            let empieza = FrameNavigationStartingEventHandler::create(Box::new(move |_, args| {
                if let (Some(args), Some(n)) = (args, n.upgrade()) {
                    let mut uri = PWSTR::null();
                    // SAFETY: args es válido mientras dura el evento; take_pwstr libera la cadena de WebView2.
                    *n.url.borrow_mut() = unsafe {
                        args.Uri(&mut uri)?;
                        webview2_com::take_pwstr(uri)
                    };
                }
                Ok(())
            }));
            let n = Rc::downgrade(&nuevo);
            let fin = FrameDestroyedEventHandler::create(Box::new(move |_, _| {
                if let Some(n) = n.upgrade() {
                    n.vivo.set(false);
                }
                Ok(())
            }));
            let mut token = 0i64;
            // SAFETY: el iframe vive mientras lo tenga su Marco.
            unsafe {
                marco.add_NavigationStarting(&empieza, &mut token)?;
                frame.add_Destroyed(&fin, &mut token)?;
            }
            let mut lista = m.borrow_mut();
            lista.retain(|m| m.vivo.get());
            lista.push(nuevo);
            Ok(())
        }));
        let mut token = 0i64;
        // SAFETY: la vista vive tanto como el webview, que es dueño del manejador.
        unsafe { vista.add_FrameCreated(&creado, &mut token) }.map_err(|e| e.to_string())?;
        Ok(marcos)
    }

    /// CC_EjecutarEnIframe: ejecuta en el último iframe vivo cuya URL contiene `url_contiene`; None si no hay.
    pub(crate) fn ejecutar_en_iframe(
        marcos: &Marcos,
        url_contiene: &str,
        js: &str,
    ) -> Result<Option<Respuesta<String>>, String> {
        // Los iframes destruidos sueltan aquí su referencia COM, no solo al crearse otro.
        marcos.borrow_mut().retain(|m| m.vivo.get());
        let marco = marcos
            .borrow()
            .iter()
            .rev()
            .find(|m| super::marco_sirve(m.vivo.get(), &m.url.borrow(), url_contiene))
            .cloned();
        let Some(m) = marco else { return Ok(None) };
        let (enviar, respuesta) = canal();
        let listo = ExecuteScriptCompletedHandler::create(Box::new(move |r, json| {
            match r {
                Ok(()) => enviar.enviar(json),
                Err(e) => enviar.fallar(format!("ExecuteScript en el iframe falló: {e}")),
            }
            Ok(())
        }));
        // SAFETY: el HSTRING vive durante la llamada; el iframe vive mientras lo tenga su Marco.
        unsafe { m.marco.ExecuteScript(&HSTRING::from(js), &listo) }
            .map_err(|e| format!("ExecuteScript en el iframe falló: {e}"))?;
        Ok(Some(respuesta))
    }

    pub(crate) fn devtools(
        webview: &WebView,
        metodo: &str,
        parametros: &str,
    ) -> Result<Respuesta<String>, String> {
        let (enviar, respuesta) = canal();
        let listo = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |r, json| {
            match r {
                Ok(()) => enviar.enviar(json),
                Err(e) => enviar.fallar(format!("DevTools falló: {e}")),
            }
            Ok(())
        }));
        // SAFETY: los HSTRING viven durante la llamada; la vista es válida mientras viva el webview.
        unsafe {
            webview.webview().CallDevToolsProtocolMethod(
                &HSTRING::from(metodo),
                &HSTRING::from(parametros),
                &listo,
            )
        }
        .map_err(|e| format!("CallDevToolsProtocolMethod falló: {e}"))?;
        Ok(respuesta)
    }

    pub(crate) fn capturar_vista(webview: &WebView) -> Result<Respuesta<Vec<u8>>, String> {
        // SAFETY: sin datos iniciales; el flujo es nuestro y vive en el manejador hasta leerlo.
        let flujo =
            unsafe { SHCreateMemStream(None) }.ok_or("SHCreateMemStream no dio un flujo")?;
        let (enviar, respuesta) = canal();
        let leer = flujo.clone();
        let listo = CapturePreviewCompletedHandler::create(Box::new(move |r| {
            match r.and_then(|()| bytes_del_flujo(&leer)) {
                Ok(png) => enviar.enviar(png),
                Err(e) => enviar.fallar(format!("CapturePreview falló: {e}")),
            }
            Ok(())
        }));
        // SAFETY: la vista es válida mientras viva el webview; el flujo y el manejador los retiene WebView2.
        unsafe {
            webview.webview().CapturePreview(
                COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                &flujo,
                &listo,
            )
        }
        .map_err(|e| format!("CapturePreview falló: {e}"))?;
        Ok(respuesta)
    }

    fn bytes_del_flujo(flujo: &IStream) -> ::windows::core::Result<Vec<u8>> {
        let mut largo = 0u64;
        // SAFETY: el flujo es válido; Read escribe a lo sumo b.len() bytes en b.
        unsafe {
            flujo.Seek(0, STREAM_SEEK_END, Some(&mut largo))?;
            flujo.Seek(0, STREAM_SEEK_SET, None)?;
            let mut b = vec![0u8; usize::try_from(largo).unwrap_or(0)];
            let mut leidos = 0u32;
            let pedidos = u32::try_from(b.len()).unwrap_or(u32::MAX);
            flujo
                .Read(b.as_mut_ptr().cast(), pedidos, Some(&mut leidos))
                .ok()?;
            b.truncate(leidos as usize);
            Ok(b)
        }
    }

    pub(crate) fn borrar_datos(webview: &WebView) -> Result<Respuesta<()>, String> {
        let (enviar, respuesta) = canal();
        let listo = ClearBrowsingDataCompletedHandler::create(Box::new(move |r| {
            match r {
                Ok(()) => enviar.enviar(()),
                Err(e) => enviar.fallar(format!("ClearBrowsingDataAll falló: {e}")),
            }
            Ok(())
        }));
        // SAFETY: la vista es válida mientras viva el webview; el manejador vive hasta que WebView2 lo suelta.
        unsafe {
            let vista: ICoreWebView2_13 = webview.webview().cast().map_err(|e| e.to_string())?;
            let perfil: ICoreWebView2Profile2 = vista
                .Profile()
                .and_then(|p| p.cast())
                .map_err(|e| e.to_string())?;
            perfil.ClearBrowsingDataAll(&listo)
        }
        .map_err(|e| format!("ClearBrowsingDataAll falló: {e}"))?;
        Ok(respuesta)
    }
}
#[cfg(test)]
mod pruebas {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};

    #[test]
    fn binarios_js_tiene_el_sha256_de_origen() {
        // PART-051: el sha256 anotado en datos/pagina/ORIGEN.md.
        let sha: String = Sha256::digest(BINARIOS_JS.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            sha,
            "fcc311325c93d450a064d50c8efc0a5f168960ae590c4ca1e709cd24449f103d"
        );
    }

    #[test]
    fn fuera_de_una_captura_la_descarga_sigue_como_en_el_navegador() {
        // AC8: sin captura, la ruta intacta; nada queda anotado.
        let guardar = |a| match a {
            AlEmpezar::Guardar(r) => r,
            otro => panic!("{otro:?}"),
        };
        let mut d = Descargas::default();
        let original = PathBuf::from(r"C:\Users\x\Downloads\informe.pdf");
        assert_eq!(al_empezar_descarga(&mut d, &original), AlEmpezar::Navegador);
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

    #[test]
    fn pagina_js_es_identico_al_de_la_unity() {
        // DAT-003: el sha256 anotado en datos/pagina/ORIGEN.md.
        let sha: String = Sha256::digest(PAGINA_JS.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            sha,
            "303b8021d5a202ca3e9ff54c4ed7ff14e70c74cb5d8d72887b65a07818cd47d8"
        );
    }

    /// PART-043 (B1): la regla de invocaciones de skill de pagina.js y de enviar.js es la misma que la de Rust
    /// (sin_invocaciones_de_skill, probada en crates/nucleo); el comportamiento en la página lo prueba -pruebaronda.
    #[test]
    fn la_regla_de_invocaciones_es_la_misma_en_pagina_y_enviar() {
        let regla = r"/^[/@][\p{Alphabetic}\p{N}][\p{Alphabetic}\p{N}\-_.:]*\s+/u";
        assert_eq!(PAGINA_JS.matches(regla).count(), 2);
        assert_eq!(ENVIAR_JS.matches(regla).count(), 2);
    }

    #[test]
    fn la_app_envia_solo_con_confirmacion() {
        // INV-ESC-001 (ADR-0011): pagina.js sigue sin enviar; el único envío es pulsar_enviar (enviar.js), con la
        // guardia de host de las pruebas, y la app lo llama en un solo lugar: enviar_a_todos, que corre solo desde
        // la ventana de la etapa con «Sí, enviar».
        let codigo = |f: &'static str| f.split("#[cfg(test)]").next().unwrap_or_default();
        let lib = codigo(include_str!("lib.rs"));
        assert_eq!(lib.matches("ENVIAR_JS").count(), 2, "la constante y su uso");
        let cuerpo = &lib[lib
            .find("pub async fn pulsar_enviar(")
            .expect("pulsar_enviar")..];
        let cuerpo = &cuerpo[..cuerpo.find("\n    }\n").unwrap_or(cuerpo.len())];
        assert!(cuerpo.contains("ENVIAR_JS") && cuerpo.contains("HOSTS_DE_PRUEBA"));
        // Los patrones se arman en partes para que esta misma prueba no se encuentre a sí misma.
        let pulsar = concat!(".pulsar_", "enviar(");
        let a_todos = concat!("enviar_a_", "todos(");
        let app = [
            (
                "interfaz.rs",
                codigo(include_str!("../../app/src/interfaz.rs")),
            ),
            (
                "ventana.rs",
                codigo(include_str!("../../app/src/ventana.rs")),
            ),
            ("main.rs", codigo(include_str!("../../app/src/main.rs"))),
            (
                "autoprueba.rs",
                codigo(include_str!("../../app/src/autoprueba.rs")),
            ),
            (
                "pruebaronda.rs",
                codigo(include_str!("../../app/src/pruebaronda.rs")),
            ),
            (
                "pruebainterfaz.rs",
                codigo(include_str!("../../app/src/pruebainterfaz.rs")),
            ),
            ("lib.rs", lib),
        ];
        for (nombre, f) in app {
            // `invoke_enviar_a_todos()` pulsa el botón de la ventana: abre la confirmación, no envía.
            let t = f
                .match_indices(a_todos)
                .filter(|(i, _)| !f[..*i].ends_with("invoke_"))
                .count();
            let p = f.matches(pulsar).count();
            // autoprueba llama una vez a pulsar_enviar fuera de las páginas de prueba: comprueba que se niega.
            let (p_esperado, t_esperado) = match nombre {
                "interfaz.rs" => (1, 2),
                "autoprueba.rs" => (1, 0),
                _ => (0, 0),
            };
            assert_eq!(
                (p, t),
                (p_esperado, t_esperado),
                "{nombre}: pulsar_enviar y enviar_a_todos"
            );
        }
        let interfaz = app[0].1;
        let pulsa = interfaz.find(pulsar).unwrap();
        let def = interfaz.find(concat!("fn enviar_a_", "todos(")).unwrap();
        assert!(
            def < pulsa,
            "pulsar_enviar se llama dentro de enviar_a_todos"
        );
        let llamada_unica = interfaz
            .match_indices(a_todos)
            .map(|(i, _)| i)
            .find(|i| !interfaz[..*i].ends_with("fn "))
            .unwrap();
        let dialogo =
            &interfaz[interfaz[..llamada_unica].rfind("abrir_dialogo(").unwrap()..llamada_unica];
        assert!(
            dialogo.contains("\"Sí, enviar\""),
            "enviar_a_todos corre solo desde la ventana con «Sí, enviar»"
        );
    }

    #[test]
    fn la_app_solo_pide_operaciones_permitidas() {
        // La lista es exactamente la de pagina.js, ninguna envía, y todo correr del código pide una de ellas.
        let en_pagina: Vec<&str> = PAGINA_JS
            .split("case \"")
            .skip(1)
            .filter_map(|c| c.split('"').next())
            .collect();
        assert_eq!(en_pagina, OPERACIONES);
        assert!(
            OPERACIONES
                .iter()
                .all(|o| !o.to_lowercase().contains("enviar"))
        );
        let fuentes = [
            include_str!("lib.rs"),
            include_str!("../../app/src/autoprueba.rs"),
            include_str!("../../app/src/main.rs"),
        ];
        // Revisión PART-013, hallazgo 7: se saltan los espacios y saltos que deja rustfmt y se exige un literal.
        // Los patrones se arman en partes para que esta misma prueba no se encuentre a sí misma.
        let literales = |f: &'static str, patron: &str| -> Vec<&'static str> {
            f.match_indices(patron)
                .filter(|(i, _)| !f[..*i].ends_with("fn "))
                .map(|(i, _)| {
                    let c = f[i + patron.len()..].trim_start();
                    assert!(
                        c.starts_with('"'),
                        "{patron} sin un literal: {}",
                        c.chars().take(40).collect::<String>()
                    );
                    c[1..].split('"').next().unwrap_or_default()
                })
                .collect()
        };
        let mut pedidas = 0;
        for f in fuentes {
            for op in literales(f, concat!(".corr", "er(")) {
                assert!(OPERACIONES.contains(&op), "{op} no está en OPERACIONES");
                pedidas += 1;
            }
            for funcion in literales(f, concat!("llam", "ada(")) {
                assert!(
                    ["pedir", "consultar"].contains(&funcion),
                    "window.__cc.{funcion} no está permitida"
                );
            }
        }
        assert!(pedidas > 0);
    }

    #[test]
    fn un_patron_vacio_no_elige_cualquier_iframe() {
        // Revisión PART-013, hallazgo 8: sin frameUrl no se lee el último iframe que haya (un anuncio, por ejemplo).
        assert!(!marco_sirve(true, "https://anuncios.test/x.html", ""));
        assert!(marco_sirve(
            true,
            "https://cc-otro.test/informe.html",
            "cc-otro.test"
        ));
        assert!(!marco_sirve(
            false,
            "https://cc-otro.test/informe.html",
            "cc-otro.test"
        ));
    }

    struct Despertador(std::thread::Thread);
    impl Wake for Despertador {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    /// Espera una Respuesta en el hilo de la prueba, como lo haría el bucle de la interfaz.
    pub(crate) fn esperar_en_el_hilo<T>(mut r: Respuesta<T>) -> Result<T, String> {
        let waker = Waker::from(Arc::new(Despertador(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        loop {
            match std::pin::Pin::new(&mut r).poll(&mut cx) {
                Poll::Ready(v) => return v,
                Poll::Pending => std::thread::park(),
            }
        }
    }

    #[test]
    fn una_respuesta_llega_desde_otro_hilo() {
        let (enviar, respuesta) = canal::<u32>();
        std::thread::spawn(move || enviar.enviar(7));
        assert_eq!(esperar_en_el_hilo(respuesta), Ok(7));
    }

    #[test]
    fn una_respuesta_sin_enviador_es_un_error() {
        let (enviar, respuesta) = canal::<u32>();
        drop(enviar);
        assert!(esperar_en_el_hilo(respuesta).is_err());
    }

    /// Los hilos vivos de este proceso, contados por el sistema operativo.
    #[cfg(windows)]
    fn hilos_del_proceso() -> usize {
        use ::windows::Win32::Foundation::CloseHandle;
        use ::windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
        };
        let pid = std::process::id();
        // SAFETY: la foto es un handle propio que se cierra al final; THREADENTRY32 lleva su dwSize.
        unsafe {
            let foto = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0).unwrap();
            let mut e = THREADENTRY32 {
                dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
                ..Default::default()
            };
            let mut n = 0;
            let mut hay = Thread32First(foto, &mut e).is_ok();
            while hay {
                if e.th32OwnerProcessID == pid {
                    n += 1;
                }
                hay = Thread32Next(foto, &mut e).is_ok();
            }
            let _ = CloseHandle(foto);
            n
        }
    }

    #[cfg(windows)]
    #[test]
    fn las_esperas_comparten_un_solo_hilo() {
        // Revisión PART-011, hallazgo 2: 30 s de sondeo cada 100 ms dejaban unos 300 hilos dormidos.
        let antes = hilos_del_proceso();
        let pausas: Vec<_> = (0..300).map(|_| dormir(Duration::from_secs(5))).collect();
        let techos: Vec<_> = (0..300)
            .map(|_| {
                canal::<()>()
                    .1
                    .con_techo(Duration::from_secs(5), "techo".into())
            })
            .collect();
        let despues = hilos_del_proceso();
        assert!(
            despues <= antes + 10,
            "antes {antes} hilos, con 600 esperas {despues}"
        );
        drop((pausas, techos));
    }

    #[test]
    fn una_espera_corta_vence_antes_que_una_larga_anotada_primero() {
        let _larga = canal::<()>()
            .1
            .con_techo(Duration::from_secs(20), "larga".into());
        let inicio = Instant::now();
        assert_eq!(
            esperar_en_el_hilo(dormir(Duration::from_millis(50))),
            Ok(())
        );
        let ms = inicio.elapsed().as_millis();
        assert!((40..1000).contains(&ms), "la pausa de 50 ms tardó {ms} ms");
    }

    #[test]
    fn una_respuesta_ya_entregada_no_queda_pendiente_para_siempre() {
        // Revisión PART-011, hallazgo 7.
        let (enviar, mut respuesta) = canal::<u32>();
        enviar.enviar(7);
        let waker = Waker::from(Arc::new(Despertador(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        assert_eq!(Pin::new(&mut respuesta).poll(&mut cx), Poll::Ready(Ok(7)));
        assert!(matches!(
            Pin::new(&mut respuesta).poll(&mut cx),
            Poll::Ready(Err(_))
        ));
    }

    #[test]
    fn un_techo_corta_una_respuesta_que_no_llega() {
        let (enviar, respuesta) = canal::<u32>();
        let inicio = Instant::now();
        let r =
            esperar_en_el_hilo(respuesta.con_techo(Duration::from_millis(100), "venció".into()));
        assert_eq!(r, Err("venció".into()));
        assert!(inicio.elapsed() < Duration::from_secs(2));
        drop(enviar);
    }

    #[test]
    fn la_carga_de_una_navegacion_anterior_no_resuelve_la_nueva() {
        // Revisión PART-011, hallazgo 9.
        let mut n = Navegaciones::default();
        n.empezo(1, "https://x.test/a");
        let (enviar, _respuesta) = canal::<()>();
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
        let (enviar, _respuesta) = canal::<()>();
        n.esperar(Some("https://cc-prueba.test/textarea.html"), enviar);
        n.empezo(1, "https://cc-prueba.test/cierre.html");
        assert!(
            n.termino(1).is_none(),
            "resolvió con la carga de la anterior"
        );
        n.empezo(2, "https://cc-prueba.test/textarea.html");
        assert!(n.termino(2).is_some());
        // Sin URL (recargar) vale la primera que empieza; la barra final no distingue.
        let (enviar, _respuesta) = canal::<()>();
        n.esperar(None, enviar);
        n.empezo(3, "https://x.test/a");
        assert!(n.termino(3).is_some());
        let (enviar, _respuesta) = canal::<()>();
        n.esperar(Some("https://x.test"), enviar);
        n.empezo(4, "https://x.test/");
        assert!(n.termino(4).is_some());
        // Revisión PART-016: WebView2 puede normalizar el host y el puerto por defecto.
        let (enviar, _respuesta) = canal::<()>();
        n.esperar(Some("https://X.test:443/b"), enviar);
        n.empezo(5, "https://x.test/b");
        assert!(n.termino(5).is_some());
    }

    #[test]
    fn los_cierres_de_sesion_se_reconocen_como_en_panel_cpp() {
        // PAN-005: /(logout|log-out|signout|sign-out)(\b|/|\?|$), sin distinguir mayúsculas.
        for si in [
            "https://cc-prueba.test/logout",
            "https://cc-prueba.test/auth/sign-out?vuelta=1",
            "https://cc-prueba.test/signout",
            "https://x.test/Log-Out/",
            "https://x.test/LOGOUT#a",
            "https://x.test/sign-out.html",
            // Revisión PART-012: la regex de panel.cpp mira la URL entera, también la consulta con «/» literal.
            "https://x.test/a?next=/logout",
        ] {
            assert!(es_cierre_de_sesion(si), "{si}");
        }
        for no in [
            "https://cc-prueba.test/cierre.html?ir=%2Flogout",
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
            origen("https://CC-Prueba.test/textarea.html?x=1").as_deref(),
            Ok("https://cc-prueba.test")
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

    #[test]
    fn los_segundos_se_escriben_como_en_la_unity() {
        assert_eq!(segundos(Duration::from_secs(3)), "3");
        assert_eq!(segundos(Duration::from_millis(500)), "0.5");
        assert_eq!(segundos(Duration::from_secs(90)), "90");
    }
}

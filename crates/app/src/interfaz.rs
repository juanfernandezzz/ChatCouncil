//! PART-014: la interfaz de la app sobre la ventana de Slint. Los textos, las validaciones y la
//! apariencia salen de nucleo::ajustes y nucleo::ronda; el estado de la ronda, de la Puerta.
//! Es el port de Aplicacion.cs, Configuracion.cs y PantallaRonda.Armar de la Unity.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant, SystemTime};

use chatcog::specs::provider_name;
use chatcog::{Browser, Gateway, PageState, Panel, PasteError, Pasted, Text};
use nucleo::actualizacion as act;
use nucleo::ajustes::{self, Apariencia};
use nucleo::datos;
use nucleo::puerta::{self, Lectura, Paso, RevisionPares, Situacion};
use nucleo::ronda::{self, RolesElegidos};
use slint::{
    ComponentHandle, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel,
};

use crate::actualizador;
use crate::del_motor::{self, EnTexto};
use crate::diagnostico::J;
use crate::hilo::HiloNucleo;
use crate::ventana::{Anterior, CasillaDialogo, Cuenta, Fila, Plaza, Renglon, Ventana};

/// IFZ-016: los crates enlazados y su licencia, de `cargo tree -p app -e normal`.
const LICENCIAS: &str = include_str!("licencias.txt");

pub struct Opciones {
    pub datos: PathBuf,
    /// -pruebainterfaz: cada proveedor abre chatgpt.html o popup.html de chatcog.test.
    pub prueba: bool,
    /// -paginasdeprueba: los investigadores abren las siete páginas locales.
    pub paginas_de_prueba: bool,
    /// -pruebaronda: cada investigador abre ronda.html?p={id} con la spec de la prueba (PruebaRonda.cs).
    pub prueba_ronda: bool,
    /// ARR-008: busca version.txt del Release al abrir. Falso en toda prueba y con -datos (ARR-007).
    pub actualizar: bool,
}

/// PART-036 (A7): la clave de «abriendo» (una página que se está creando). Al soltar la guarda la clave queda libre,
/// también si la tarea termina antes de tiempo o no llega a correr.
struct Abriendo {
    claves: Rc<RefCell<HashSet<String>>>,
    clave: String,
}

impl Drop for Abriendo {
    fn drop(&mut self) {
        self.claves.borrow_mut().remove(&self.clave);
    }
}

impl Abriendo {
    /// None si esa página ya se está creando.
    fn tomar(claves: &Rc<RefCell<HashSet<String>>>, clave: &str) -> Option<Abriendo> {
        claves
            .borrow_mut()
            .insert(clave.to_string())
            .then(|| Abriendo {
                claves: claves.clone(),
                clave: clave.to_string(),
            })
    }
}

/// PART-036 (A2): un querySelectorAll responde en milisegundos; si la página no responde en 2 s, no se avisa nada
/// y la captura sigue sin esperar el techo de 90 s de `ejecutar`.
const TECHO_SONDA: Duration = Duration::from_secs(2);

/// Los techos de PantallaRonda.cs para escribir: la pregunta 60 s; la revisión de pares, 90 s.
const ESPERA_ESCRIBIR: Duration = Duration::from_secs(60);
const ESPERA_ESCRIBIR_REVISION_PARES: Duration = Duration::from_secs(90);

// shortcut: si el primer compuesto de una parte es un ancestro común de todos los mensajes (p. ej. `.chat .msg`),
// la cuenta colapsa a 1; las specs del repo no lo hacen, si una spec de la carpeta de datos sí, ampliar.
/// PART-033 (B2) y PART-036 (A3): el script de la sonda; responde «mensajes,enlace» o «-1,0». Cuenta mensajes, no
/// coincidencias: cada coincidencia sube a su contenedor (`closest` del primer compuesto de su parte de la unión),
/// los contenedores se juntan sin repetir y los que están dentro de otro se descartan.
pub fn script_de_la_sonda(spec: &str) -> String {
    SONDA_JS.replace("__SPEC__", spec)
}

const SONDA_JS: &str = r#"(function(){try{var s=__SPEC__;var n=-1,e=0;var u=s.userMessage&&s.userMessage.selector;if(u){var tz=function(t,f){var o=[''],d=0,q=null;for(var i=0;i<t.length;i++){var h=t[i];if(q){o[o.length-1]+=h;if(h==='\\'){o[o.length-1]+=t[++i]||''}else if(h===q)q=null;continue}if(h==='"'||h==="'")q=h;else if(h==='['||h==='(')d++;else if(h===']'||h===')')d--;else if(!d&&f(h)){o.push('');continue}o[o.length-1]+=h}return o};var cs=[];tz(u,function(h){return h===','}).map(function(p){return p.trim()}).filter(Boolean).forEach(function(p){var c1=tz(p,function(h){return /[\s>+~]/.test(h)})[0];document.querySelectorAll(p).forEach(function(m){var c=null;try{c=c1&&m.closest(c1)}catch(_){}c=c||m;if(cs.indexOf(c)<0)cs.push(c)})});n=cs.filter(function(c){return !cs.some(function(o){return o!==c&&o.contains(c)})}).length}var a=s.assistantMessage&&s.assistantMessage.selector;if(a){var xs=document.querySelectorAll(a);var x=s.assistantMessage.pick==='first'?xs[0]:xs[xs.length-1];if(x&&x.querySelector('a[download],a[href^="blob:"],a[href^="data:"]'))e=1}return n+','+e}catch(_){return '-1,0'}})()"#;

/// PART-033 (B2): cuántos mensajes de la persona tiene la conversación (el selector userMessage de la spec) y si la
/// última respuesta trae un enlace de descarga. Se mira con un script propio: pagina.js no cambia. Sin selector o
/// sin poder mirar, no se dice nada.
// shortcut: ignora `exclude` de la spec y no mira dentro de iframes; si un proveedor deja el enlace ahí, ampliar.
async fn lo_que_trae_la_conversacion(p: &Panel, spec: &str) -> (Option<i64>, bool) {
    if spec.is_empty() {
        return (None, false);
    }
    let Ok(r) = p
        .run_script_for(&script_de_la_sonda(spec), TECHO_SONDA)
        .await
    else {
        return (None, false);
    };
    let r = r.trim_matches('"');
    let (n, e) = r.split_once(',').unwrap_or(("-1", "0"));
    (n.parse::<i64>().ok().filter(|n| *n >= 0), e == "1")
}

/// PruebaRonda.Spec: la misma para los siete; el fin se observa porque desaparece el botón de detener.
pub const SPEC_DE_LA_PRUEBA: &str = "{\"composer\":{\"selector\":\"#compositor\",\"kind\":\"textarea\"},\"escritura\":\"insertText\",\"assistantMessage\":{\"selector\":\".respuesta\",\"pick\":\"last\"},\"userMessage\":{\"selector\":\".usuario\",\"pick\":\"first\"},\"completion\":{\"kind\":\"element-gone\",\"selector\":\"#detener\",\"quiescenceMs\":500},\"version\":1}";

/// La acción del diálogo abierto, con lo que quedó en el campo y en la casilla.
type Accion = Box<dyn FnOnce(&Rc<Interfaz>, String, bool)>;

/// El consejo de una ronda armada y sus paneles. La etapa y los estados no se guardan aquí: se le
/// piden a la Puerta cada vez (C2).
pub struct Ronda {
    pub nucleo: HiloNucleo,
    pub investigadores: Vec<String>,
    pub funciones: Vec<(String, &'static str)>,
    pub roles: RolesElegidos,
    paneles: RefCell<HashMap<String, Rc<Panel>>>,
    pub visible: RefCell<Option<String>>,
    /// CAP-014: lo último que dijo cada página; el sondeo lo renueva y lo que no responde se quita.
    pub(crate) pagina: RefCell<HashMap<String, PageState>>,
    /// Las navegaciones de cada panel en la última captura: la continuidad de hilo (PantallaRonda.Contexto).
    navegaciones: RefCell<HashMap<String, u64>>,
    /// «No volver a avisar en esta sesión» del aviso de capacidades.
    aviso_omitido: Cell<bool>,
    ocupado: Cell<bool>,
    /// D27, A2: las caídas del renderer de cada panel que la persona ya vio; las nuevas se avisan en la cabecera.
    caidas_vistas: RefCell<HashMap<String, u64>>,
    /// IFZ-004 (D42): los roles en el recorrido; fuera de él no ocupan la lista.
    roles_mostrados: RefCell<Vec<String>>,
    /// En la segunda parte (integración en adelante) las páginas de los investigadores se cierran.
    investigadores_cerrados: Cell<bool>,
    /// En la revisión de pares y en los roles la Puerta no conoce los pegados fallidos: los sabe la interfaz, que los intentó.
    falla_revision_pares: RefCell<HashMap<String, String>>,
    falla_rol: RefCell<HashMap<String, String>>,
    /// PART-053 (AC5): el aviso de los archivos de las respuestas que no pasaron a cada panel en su último pegado.
    aviso_adjuntos: RefCell<HashMap<String, String>>,
    pub(crate) falla_al_abrir: RefCell<HashMap<String, String>>,
    /// ESC-008: la ronda que ya vio el aviso de la revisión de pares y la vía que se eligió en él.
    aviso_revision_pares: RefCell<Option<String>>,
    revision_pares_por_texto: Cell<bool>,
    /// La ronda que se mostró la última vez: al cambiar se olvidan los fallos y las revisiones de pares de la anterior.
    ronda_vista: RefCell<Option<String>>,
    /// Lo pegado en cada investigador en esta ronda (PantallaRonda.revisiones_pares).
    pub revisiones_pares: RefCell<HashMap<String, RevisionPares>>,
    /// ESC-016: lo que quedó escrito en cada compositor, tal como se escribió (no el prompt registrado).
    pegados: RefCell<HashMap<String, Text>>,
    /// INV-ESC-001: los paneles en que «Enviar a todos» ya pulsó, comprobado o no; un pegado nuevo los quita.
    pulsados: RefCell<HashSet<String>>,
    /// ESC-016 y ESC-017: por qué no se envió; la cabecera lo dice mientras el panel siga pegado sin enviar.
    /// Ok: el texto de uno de los estados de enviar.js; Err: el error del panel o del script.
    falla_envio: RefCell<HashMap<String, Result<&'static str, String>>>,
    /// La etapa del último refresco: los menús y la lista la usan sin esperar a la Puerta.
    etapa: Cell<&'static str>,
    /// Lo último que dijo la Puerta: los menús se arman con esto, sin esperarla.
    vista: RefCell<Vista>,
}

/// Lo que los menús necesitan saber de la ronda, del último refresco.
#[derive(Default)]
struct Vista {
    accion_paso: &'static str,
    estados: HashMap<String, &'static str>,
    accion_visible: Option<&'static str>,
    sin_ronda: bool,
    sin_informe: bool,
    sin_verificacion: bool,
    /// PART-059 (AC3): la fase en que se registra una captura.
    fase: &'static str,
}

/// Integración en adelante: los roles en el recorrido y los investigadores cerrados.
fn etapa_de_roles(etapa: &str) -> bool {
    matches!(
        etapa,
        "integracion" | "verificacion" | "redaccion" | "informe"
    )
}

impl Ronda {
    /// El integrador, los verificadores y el redactor, sin repetir.
    pub fn roles_de_la_ronda(&self) -> Vec<String> {
        self.funciones.iter().map(|(id, _)| id.clone()).collect()
    }

    /// Los paneles del recorrido: los investigadores en la primera parte y los roles que están a la vista.
    pub fn en_la_vista(&self) -> Vec<String> {
        let mostrados = self.roles_mostrados.borrow();
        let mut v = if self.investigadores_cerrados.get() {
            Vec::new()
        } else {
            self.investigadores.clone()
        };
        for id in self.roles_de_la_ronda() {
            if mostrados.contains(&id) && !v.contains(&id) {
                v.push(id);
            }
        }
        v
    }

    /// ESC-016: lo escrito en ese compositor; un pegado nuevo lo vuelve a habilitar para enviar.
    fn anotar_pegado(&self, id: &str, t: &Text) {
        self.pegados.borrow_mut().insert(id.into(), t.clone());
        self.pulsados.borrow_mut().remove(id);
        self.falla_envio.borrow_mut().remove(id);
    }

    /// Los paneles cuyo pegado falló en la revisión de pares o en los roles.
    fn con_falla(&self) -> HashSet<String> {
        let mut v: HashSet<String> = self.falla_revision_pares.borrow().keys().cloned().collect();
        v.extend(self.falla_rol.borrow().keys().cloned());
        v
    }

    /// PantallaRonda.Situacion, lo que solo sabe la interfaz: la página que no abrió y los pegados que fallaron.
    fn situacion_de_la_interfaz(&self, id: Option<&str>, etapa: &str) -> Option<Situacion> {
        let id = id?;
        if let Some(f) = self.falla_al_abrir.borrow().get(id) {
            return Some(Situacion {
                problema: Some(format!(
                    "La página no se pudo abrir: {f} Prueba Más… → Recargar la página."
                )),
                corto: Some("La página no se abrió: Más… → Recargar."),
                accion: None,
            });
        }
        if self.roles.de_la_etapa(etapa).contains(&id) {
            return self.falla_rol.borrow().get(id).map(|f| Situacion {
                problema: Some(if puerta::es_aviso_completo(f) {
                    f.clone()
                } else {
                    format!("El prompt no se pegó: {f}.")
                }),
                corto: Some("No se pegó el prompt: pégalo otra vez desde «Más…»."),
                accion: Some(PEGAR_PROMPT_AQUI),
            });
        }
        if etapa == "revision-pares" && self.investigadores.iter().any(|o| o == id) {
            return self
                .falla_revision_pares
                .borrow()
                .get(id)
                .map(|f| Situacion {
                    problema: Some(if puerta::es_aviso_completo(f) {
                        f.clone()
                    } else {
                        format!("La revisión de pares no se pegó: {f}.")
                    }),
                    corto: Some("No se pegó la revisión de pares: pégala otra vez desde «Más…»."),
                    accion: Some(PEGAR_REVISION_PARES_AQUI),
                });
        }
        None
    }

    /// Capturar un rol: cuando está pegado o su captura falló (D7; PART-059, AC1).
    fn rol_listo(&self, id: &str) -> bool {
        self.paneles.borrow().contains_key(id)
            && self
                .vista
                .borrow()
                .estados
                .get(id)
                .is_some_and(|e| *e == "pegado" || *e == "con-problema")
    }

    /// Investigadores y roles, sin repetir: las filas de la lista.
    pub fn ids(&self) -> Vec<String> {
        let mut v = self.investigadores.clone();
        for (id, _) in &self.funciones {
            if !v.contains(id) {
                v.push(id.clone());
            }
        }
        v
    }
}

pub struct Interfaz {
    pub ui: Ventana,
    pub datos: PathBuf,
    pub(crate) specs: String,
    pub conocidos: Vec<String>,
    /// PART-030: los proveedores que son solo panel (Muse): sin rol ni lugar en la ronda.
    pub solo_panel: Vec<String>,
    prueba: bool,
    paginas_de_prueba: bool,
    prueba_ronda: bool,
    /// IFZ-024: la acción del diálogo abierto; cerrarlo sin aceptar la descarta (INV-IFZ-007).
    al_aceptar: RefCell<Option<Accion>>,
    yo: RefCell<Weak<Interfaz>>,
    primer_arranque: Cell<bool>,
    /// PART-044 (C1): los siete Elegir de investigadores; 0 es «Ninguno» y n es `ids_inv[n - 1]`.
    pub plazas: Rc<VecModel<Plaza>>,
    pub ids_inv: Vec<String>,
    /// PART-055 (AC5): los que pueden tener un rol (los de clase operador o sin clase), en el orden del pool.
    pub ids_op: Vec<String>,
    pub cuentas: Rc<VecModel<Cuenta>>,
    pub filas: Rc<VecModel<Fila>>,
    /// Las páginas de «Entrar», aparte de las de la ronda y con el mismo navegador.
    web_cuentas: Gateway,
    cuenta_visible: RefCell<Option<String>>,
    abriendo: Rc<RefCell<HashSet<String>>>,
    /// PART-032: las páginas de rol creadas, para que la prueba cuente que un doble clic abre una sola.
    pub(crate) paginas_de_rol_creadas: Cell<u32>,
    vueltas: RefCell<HashMap<String, u64>>,
    navegador: RefCell<Option<Rc<Browser>>>,
    apariencia: Cell<Apariencia>,
    /// PART-059 (AC5): el orden de la lista de paneles, de apariencia.json.
    orden: RefCell<Vec<String>>,
    /// PART-059 (AC4): cada velo tiene su número; una captura que llega tarde a un velo ya cerrado no entra.
    velo: Cell<u64>,
    /// PART-059 (AC4): cuándo entró la captura del velo, lo que pesó el PNG y lo que ocupa la captura reducida.
    pub velo_captura: RefCell<Option<(Instant, usize, usize)>>,
    pub ronda: RefCell<Option<Rc<Ronda>>>,
    pub(crate) region: Cell<Option<&'static str>>,
    tamano: Cell<(f64, f64)>,
    /// Los renglones del menú abierto y la acción de cada uno (D6, D7).
    pub menu: Rc<VecModel<Renglon>>,
    /// PART-037 (C2): las casillas del diálogo de las partes del informe.
    pub casillas: Rc<VecModel<CasillaDialogo>>,
    acciones_menu: RefCell<Vec<Option<AccionMenu>>>,
    /// -pruebaronda: los investigadores cuya conversación «nueva» llega con un mensaje (ronda.html?sucio=1).
    pub sucios: RefCell<HashSet<String>>,
    /// INF-013: en -pruebaronda la carpeta no se abre en el explorador: se anota aquí.
    pub carpeta_abierta: RefCell<Option<PathBuf>>,
    /// PART-040 (F): quién pidió seleccionar (clic, Enter, Espacio, F1, F2); solo lo lee el diagnóstico.
    origen: Cell<&'static str>,
}

/// Lo que hace un renglón del menú.
type AccionMenu = Rc<dyn Fn(&Rc<Interfaz>)>;
/// Grupo, texto, el motivo si está desactivado (D7) y lo que hace.
type RenglonMenu = (String, String, Option<String>, AccionMenu);
type AccionFutura = std::pin::Pin<Box<dyn std::future::Future<Output = ()>>>;

/// Las acciones de un panel en la revisión de pares y en los roles (PantallaRonda.cs:51-54).
use puerta::{PEGAR_PROMPT_AQUI, PEGAR_REVISION_PARES_AQUI};
pub const PEGAR_REVISION_PARES_TEXTO: &str = "Pegar la revisión de pares aquí como texto";
pub const USAR_ANTERIOR: &str = "Usar su revisión de pares anterior";
/// ESC-007: tres lecturas seguidas vacías, cada 300 ms, con un límite de 60 s.
const ESPERA_CHAT_NUEVO: Duration = Duration::from_secs(60);
pub const NO_QUEDO_VACIA: &str = "la conversación nueva no quedó vacía: no se pega, porque el modelo leería su propia respuesta. Abre una conversación nueva a mano y vuelve a pegar";

fn leer(ruta: &Path) -> Option<String> {
    std::fs::read_to_string(ruta).ok()
}

fn refs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

/// Como los navegadores, el zoom solo se muestra cuando no es el 100 %.
fn sufijo_zoom(zoom: Option<i64>) -> String {
    match zoom {
        Some(z) if z != 100 => format!(" · Zoom {z} %"),
        _ => String::new(),
    }
}

/// Los paneles abiertos de esos ids, en su orden.
fn abiertos<'a>(
    web: &Gateway,
    ids: impl IntoIterator<Item = &'a String>,
) -> Vec<(String, Rc<Panel>)> {
    ids.into_iter()
        .filter_map(|id| Some((id.clone(), web.panel(id)?)))
        .collect()
}

fn texto(s: &str) -> SharedString {
    SharedString::from(s)
}

fn modelo<T: Clone + 'static>(v: &Rc<VecModel<T>>) -> ModelRc<T> {
    ModelRc::from(v.clone())
}

/// AJU-008: el tema del sistema (AppsUseLightTheme).
fn sistema_oscuro() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;
    let mut valor: u32 = 1;
    let mut largo = std::mem::size_of::<u32>() as u32;
    // SAFETY: valor y largo viven durante la llamada y largo dice el tamaño de valor.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut valor).cast()),
            Some(&raw mut largo),
        )
    };
    ajustes::windows_en_oscuro(r.is_ok().then_some(valor))
}

/// Muse abre en «Chat principal»: su conversación nueva es un chat paralelo, que abre el botón
/// `nuevaConversacion.boton` de su spec con la página ya cargada (hasta 10 s). Sin ese campo, nada.
async fn abrir_con_boton(spec: &str, p: &Panel) {
    use chatcog::json::{self, Value};
    let campo = |v: &Value, k: &str| match v {
        Value::Object(o) => o
            .iter()
            .find(|(n, _)| n.to_string_lossy() == k)
            .map(|(_, v)| v.clone()),
        _ => None,
    };
    let Some(boton @ Value::Text(_)) = json::parse(spec)
        .and_then(|v| campo(&v, "nuevaConversacion"))
        .and_then(|v| campo(&v, "boton"))
    else {
        return;
    };
    // El selector va como literal JSON (escapado), no la spec entera.
    let mut selector = Vec::new();
    json::write(&boton, &mut selector);
    let selector = String::from_utf8_lossy(&selector);
    let js = format!(
        "(()=>{{const b=document.querySelector({selector}); if(!b) return false; b.click(); return true;}})()"
    );
    for _ in 0..50 {
        if p.run_script(&js).await.is_ok_and(|r| r == "true") {
            return;
        }
        if chatcog::sleep(Duration::from_millis(200)).await.is_err() {
            return;
        }
    }
}

/// Abre una carpeta o una dirección con el programa del sistema (Application.OpenURL).
fn abrir_en_el_sistema(destino: &str) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, w};
    // SAFETY: las cadenas viven durante la llamada; sin ventana dueña.
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(destino),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW: un valor de 32 o menos es un código de error.
    if r.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!("No se pudo abrir {destino}."))
    }
}

/// PART-040 (E): el explorador con el archivo ya seleccionado.
fn abrir_seleccionando(ruta: &Path) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, w};
    // SAFETY: las cadenas viven durante la llamada; sin ventana dueña.
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("explorer.exe"),
            &HSTRING::from(format!("/select,\"{}\"", ruta.display())),
            None,
            SW_SHOWNORMAL,
        )
    };
    if r.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!(
            "No se pudo abrir la carpeta de {}.",
            ruta.display()
        ))
    }
}

/// El resultado de un pegado fallido; los avisos que ya dicen todo (PART-040, C y D) no se envuelven.
fn no_se_pego_en(nombre: &str, e: &str) -> String {
    if puerta::es_aviso_completo(e) {
        e.to_string()
    } else {
        format!("No se pegó en {nombre}: {}.", e.trim_end_matches('.'))
    }
}

/// PART-040: un pegado que sí asentó, para el diagnóstico. PART-060 (AC4): con lo que tardó el texto y lo que
/// tardaron los adjuntos (el archivo propio y los arrastres); sin adjuntos que medir, ms_adjuntos va nulo.
fn diagnosticar_pegado_ok(
    id: &str,
    etapa: &str,
    n: &Pasted,
    ms_texto: u128,
    ms_adjuntos: Option<u128>,
) {
    let ms = |m: u128| J::N(i64::try_from(m).unwrap_or(i64::MAX));
    crate::diagnostico::evento("pegado", || {
        vec![
            ("panel", J::t(id)),
            ("etapa", J::t(etapa)),
            ("ok", J::B(true)),
            ("caracteresEscritos", J::N(n.written)),
            ("caracteresPresentes", J::N(n.present)),
            ("ms_texto", ms(ms_texto)),
            ("ms_adjuntos", ms_adjuntos.map_or(J::Nulo, ms)),
        ]
    });
}

/// IFZ-011: qué ítems aplican, en orden: Deshacer, Cortar, Copiar, Pegar, Eliminar, Seleccionar todo.
fn items_de_edicion(
    vacio: bool,
    seleccion: bool,
    portapapeles: bool,
    hay_anterior: bool,
) -> [bool; 6] {
    [
        hay_anterior,
        seleccion,
        seleccion,
        portapapeles,
        seleccion,
        !vacio,
    ]
}

fn hay_portapapeles() -> bool {
    use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
    // 13 es CF_UNICODETEXT. SAFETY: no toma punteros.
    unsafe { IsClipboardFormatAvailable(13).is_ok() }
}

fn plazas_de(ids_inv: &[String], ids: &[&str]) -> Vec<Plaza> {
    (0..ronda::MAX_INVESTIGADORES)
        .map(|n| Plaza {
            indice: ids
                .get(n)
                .and_then(|id| ids_inv.iter().position(|x| x == id))
                .map_or(0, |p| p as i32 + 1),
        })
        .collect()
}

/// El menú nativo, con los textos de Windows; 0 si se cierra sin elegir. junto: el punto en píxeles de la
/// ventana donde abrirlo (A2, con el teclado); sin él, junto al puntero.
fn mostrar_menu_de_edicion(activos: [bool; 6], junto: Option<(i32, i32)>) -> i32 {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, MF_GRAYED, MF_SEPARATOR,
        MF_STRING, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx,
    };
    use windows::core::{HSTRING, PCWSTR};
    const TEXTOS: [&str; 6] = [
        "&Deshacer",
        "Cor&tar",
        "&Copiar",
        "&Pegar",
        "&Eliminar",
        "Seleccionar &todo",
    ];
    // SAFETY: el menú se crea y se destruye acá; las cadenas viven durante cada llamada.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return 0;
        };
        for (i, (t, activo)) in TEXTOS.iter().zip(activos).enumerate() {
            if i == 1 || i == 5 {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            }
            let banderas = if activo {
                MF_STRING
            } else {
                MF_STRING | MF_GRAYED
            };
            let _ = AppendMenuW(menu, banderas, i + 1, &HSTRING::from(*t));
        }
        let mut p = POINT::default();
        match junto {
            Some((x, y)) => {
                p = POINT { x, y };
                // Sin ventana activa no hay a qué referir el punto: el menú va junto al puntero.
                if !ClientToScreen(GetActiveWindow(), &mut p).as_bool() {
                    let _ = GetCursorPos(&mut p);
                }
            }
            None => {
                let _ = GetCursorPos(&mut p);
            }
        }
        let r = TrackPopupMenuEx(
            menu,
            (TPM_RETURNCMD | TPM_RIGHTBUTTON).0,
            p.x,
            p.y,
            GetActiveWindow(),
            None,
        );
        let _ = DestroyMenu(menu);
        r.0
    }
}

/// AJU-006 y AJU-008: la escala se fija antes de crear la ventana; con «El del sistema», la de Windows.
fn fijar_escala(texto: i64) {
    if texto == 0 {
        return;
    }
    // SAFETY: GetDpiForSystem no toma punteros.
    let ppp = unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() };
    let escala = ppp as f32 / 96.0 * ajustes::escala(texto, 1.0);
    // SAFETY: se llama al arrancar, antes de crear la ventana y el hilo del núcleo: no hay otros hilos que lean el entorno.
    unsafe { std::env::set_var("SLINT_SCALE_FACTOR", escala.to_string()) };
}

/// IFZ-016: «ChatCouncil, versión {v}.» y el aviso si las specs vienen de la carpeta de datos (ARR-004).
pub fn texto_de_version(specs_calientes: bool) -> String {
    format!(
        "ChatCouncil, versión {}.{}",
        env!("CARGO_PKG_VERSION"),
        if specs_calientes {
            " Usa el specs.json de la carpeta de datos (pruebas)."
        } else {
            ""
        }
    )
}

/// IFZ-016: las licencias de los crates enlazados y de las dos fuentes del PDF.
pub fn texto_de_licencias() -> String {
    let mut t = String::from(
        "ChatCouncil usa estas bibliotecas y fuentes de terceros. Cada una conserva su licencia, que se reproduce abajo.\n\nFuentes del informe en PDF: Libertinus Serif (SIL Open Font License 1.1) y DejaVu Sans Mono (licencia Bitstream Vera).\n\n",
    );
    for l in LICENCIAS.lines().filter(|l| !l.is_empty()) {
        t.push_str(&l.replacen('|', ": ", 1));
        t.push('\n');
    }
    t
}

impl Interfaz {
    pub fn armar(o: Opciones) -> Result<Rc<Interfaz>, String> {
        let archivo_apariencia = leer(&o.datos.join(ajustes::ARCHIVO_APARIENCIA));
        let apariencia = ajustes::leer_apariencia(archivo_apariencia.as_deref());
        fijar_escala(apariencia.texto);
        let ui = Ventana::new().map_err(|e| format!("No se pudo crear la ventana: {e}"))?;

        let calientes = chatcog::specs::from_folder(&o.datos);
        let specs = calientes
            .clone()
            .unwrap_or_else(|| datos::SPECS_JSON.to_string());
        let conocidos = datos::ids_de_la_ronda(&specs);
        let solo_panel = datos::ids_solo_panel(&specs);
        let contenido = leer(&o.datos.join(ronda::ARCHIVO_SELECCION));
        let primer_arranque = !o.datos.join(ronda::ARCHIVO_SELECCION).exists();
        let c = refs(&conocidos);
        // PART-055 (AC5): cada lista ofrece los de su clase; al leer, uno fuera de su clase es un id desconocido.
        let (investigan, operan) = (
            datos::ids_de_clase(&specs, "investigador"),
            datos::ids_de_clase(&specs, "operador"),
        );
        let ids_inv: Vec<String> = datos::ids_en_orden_del_archivo(&specs)
            .into_iter()
            .filter(|id| !operan.contains(id))
            .collect();
        let ids_op: Vec<String> = conocidos
            .iter()
            .filter(|id| !investigan.contains(id))
            .cloned()
            .collect();
        let roles = ronda::leer_roles(contenido.as_deref(), &refs(&ids_op));
        let investigadores =
            ronda::leer_investigadores(contenido.as_deref(), &refs(&ids_inv), &roles);
        let activos = ronda::consejo(&c, &refs(&investigadores), &roles);
        let plazas = Rc::new(VecModel::from(plazas_de(&ids_inv, &refs(&investigadores))));
        let web_cuentas = Gateway::new(&specs);
        let i = Interfaz {
            ui,
            datos: o.datos,
            specs,
            conocidos,
            solo_panel,
            prueba: o.prueba,
            paginas_de_prueba: o.paginas_de_prueba,
            prueba_ronda: o.prueba_ronda,
            al_aceptar: RefCell::default(),
            yo: RefCell::default(),
            primer_arranque: Cell::new(primer_arranque),
            plazas,
            ids_inv,
            ids_op,
            cuentas: Rc::new(VecModel::default()),
            filas: Rc::new(VecModel::default()),
            web_cuentas,
            cuenta_visible: RefCell::default(),
            abriendo: Rc::default(),
            paginas_de_rol_creadas: Cell::new(0),
            vueltas: RefCell::default(),
            navegador: RefCell::default(),
            menu: Rc::new(VecModel::default()),
            casillas: Rc::new(VecModel::default()),
            acciones_menu: RefCell::default(),
            sucios: RefCell::default(),
            carpeta_abierta: RefCell::default(),
            origen: Cell::new("otro"),
            apariencia: Cell::new(apariencia),
            orden: RefCell::new(ajustes::leer_orden(archivo_apariencia.as_deref())),
            velo: Cell::new(0),
            velo_captura: RefCell::default(),
            ronda: RefCell::default(),
            region: Cell::new(None),
            tamano: Cell::new((1000.0, 700.0)),
        };
        let ui = &i.ui;
        ui.set_primer_arranque(primer_arranque);
        ui.set_titulo_ajustes(texto(if primer_arranque {
            ajustes::TITULO_BIENVENIDA
        } else {
            ajustes::TITULO
        }));
        ui.set_bienvenida(texto(ajustes::BIENVENIDA));
        i.mostrar_paso(if primer_arranque { 1 } else { 0 });
        ui.set_plazas(modelo(&i.plazas));
        ui.set_nombres_investigador(ModelRc::new(VecModel::from(
            std::iter::once(texto("Ninguno"))
                .chain(i.ids_inv.iter().map(|id| texto(&provider_name(id))))
                .collect::<Vec<SharedString>>(),
        )));
        let nombres: Vec<SharedString> = i
            .ids_op
            .iter()
            .map(|id| texto(&provider_name(id)))
            .collect();
        ui.set_nombres(ModelRc::new(VecModel::from(nombres)));
        ui.set_nombres_rol(ModelRc::new(VecModel::from(
            i.ids_de_rol()
                .iter()
                .map(|id| texto(&provider_name(id)))
                .collect::<Vec<SharedString>>(),
        )));
        let indice = |id: &str| {
            i.ids_de_rol()
                .iter()
                .position(|c| c == id)
                .map_or(-1, |p| p as i32)
        };
        ui.set_idx_integrador(indice(&roles.integrador));
        ui.set_idx_verificador1(indice(&roles.verificador1));
        ui.set_idx_verificador2(indice(&roles.verificador2));
        ui.set_nombres_verificador3(ModelRc::new(VecModel::from(
            std::iter::once(texto("Ninguno"))
                .chain(i.ids_op.iter().map(|id| texto(&provider_name(id))))
                .collect::<Vec<SharedString>>(),
        )));
        ui.set_idx_verificador3(if roles.verificador3.is_empty() {
            0
        } else {
            indice(&roles.verificador3) + 1
        });
        ui.set_idx_redactor(indice(&roles.redactor));
        ui.set_etiquetas_rol(ModelRc::new(VecModel::from(
            ajustes::ETIQUETAS_DE_ROL.map(texto).to_vec(),
        )));
        ui.set_aviso_reabrir(texto(ajustes::AVISO_REABRIR));
        ui.set_texto_cuentas(texto(ajustes::TEXTO_CUENTAS));
        ui.set_texto_entrar(texto(ajustes::ENTRAR));
        ui.set_texto_ir_a_la_ronda(texto(ajustes::IR_A_LA_RONDA));
        i.armar_cuentas(&activos);
        ui.set_cuentas(modelo(&i.cuentas));
        ui.set_etiqueta_tema(texto(ajustes::ETIQUETA_TEMA));
        ui.set_etiqueta_tamano(texto(ajustes::ETIQUETA_TAMANO));
        ui.set_nombres_tema(ModelRc::new(VecModel::from(
            ajustes::NOMBRES_TEMA.map(texto).to_vec(),
        )));
        ui.set_nombres_tamano(ModelRc::new(VecModel::from(
            ajustes::TAMANOS
                .iter()
                .map(|t| texto(&ajustes::nombre_tamano(*t)))
                .collect::<Vec<_>>(),
        )));
        let pos = |v: &[&str], x: &str| v.iter().position(|t| *t == x).unwrap_or(0) as i32;
        ui.set_idx_tema(pos(&ajustes::TEMAS, apariencia.tema));
        ui.set_idx_tamano(
            ajustes::TAMANOS
                .iter()
                .position(|t| *t == apariencia.texto)
                .unwrap_or(0) as i32,
        );
        ui.invoke_aplicar_tema(ajustes::es_oscuro(apariencia.tema, sistema_oscuro()));
        let (que, como) = ajustes::textos_de_datos(false);
        ui.set_que_se_guarda(texto(que));
        ui.set_como_copiar(texto(como));
        ui.set_ruta_datos(texto(&i.datos.display().to_string()));
        ui.set_texto_copiar(texto(ajustes::COPIAR_LA_RUTA));
        ui.set_texto_abrir(texto(ajustes::ABRIR_LA_CARPETA));
        ui.set_puede_abrir(ajustes::se_puede_abrir_la_carpeta(false));
        ui.set_version(texto(&texto_de_version(calientes.is_some())));
        ui.set_licencias(texto(&texto_de_licencias()));
        ui.set_filas(modelo(&i.filas));
        ui.set_menu_items(modelo(&i.menu));
        ui.set_seccion(texto(if primer_arranque { "ajustes" } else { "ronda" }));

        let i = Rc::new(i);
        *i.yo.borrow_mut() = Rc::downgrade(&i);
        Interfaz::conectar_eventos(&i);
        if !primer_arranque {
            i.armar_ronda();
        }
        Ok(i)
    }

    fn conectar_eventos(i: &Rc<Interfaz>) {
        let ui = &i.ui;
        macro_rules! al {
            ($metodo:ident, |$x:ident $(, $a:ident: $t:ty)*| $cuerpo:expr) => {{
                let w: Weak<Interfaz> = Rc::downgrade(i);
                ui.$metodo(move |$($a: $t),*| {
                    if let Some($x) = w.upgrade() {
                        $cuerpo
                    }
                });
            }};
        }
        al!(on_guardar, |x| x.guardar());
        al!(on_entrar, |x, id: SharedString| x.entrar(id.to_string()));
        al!(on_comprobar, |x| {
            if let Some(id) = x.cuenta_visible.borrow().clone() {
                let x = x.clone();
                let _ = slint::spawn_local(async move { x.comprobar(&id).await });
            }
        });
        al!(on_volver, |x| x.volver());
        al!(on_empezar, |x| x.empezar());
        al!(on_apariencia_elegida, |x| x.apariencia_elegida());
        al!(on_copiar_ruta, |x| {
            x.ui.invoke_copiar();
            x.ui.set_texto_copiar(texto(ajustes::RUTA_COPIADA));
        });
        al!(on_abrir_carpeta, |x| {
            let _ = std::fs::create_dir_all(&x.datos);
            // La ruta tal cual: el file:// escapado de «Fernández» Windows no lo encuentra.
            if let Err(e) = abrir_en_el_sistema(&x.datos.display().to_string()) {
                x.ui.set_mensaje(texto(&e));
                x.ui.set_mensaje_problema(true);
            }
        });
        al!(on_abrir_informe, |x, carpeta: SharedString| x
            .abrir_carpeta(Path::new(carpeta.as_str())));
        al!(on_buscar_actualizaciones, |x| actualizador::buscar(&x.ui));
        al!(on_version_encontrada, |x, nueva: SharedString| x
            .dialogo_version_nueva(&nueva));
        al!(on_seccion_cambiada, |x, s: SharedString| x
            .seccion_cambiada(&s));
        al!(on_tecla, |x, t: SharedString| x.tecla(&t));
        al!(on_origen_fila, |x, o: SharedString| x.origen.set(
            match o.as_str() {
                "Enter" => "Enter",
                "Espacio" => "Espacio",
                "clic" => "clic",
                _ => "lector",
            }
        ));
        al!(on_seleccionar, |x, id: SharedString| x.seleccionar(&id));
        al!(on_mover_fila, |x, id: SharedString, pasos: i32| x
            .mover_fila(&id, pasos));
        al!(on_area_cambio, |x| x.ubicar_ronda());
        al!(on_paso, |x| x.paso());
        al!(on_accion_panel, |x| x.accion_panel());
        al!(on_enviar_a_todos, |x| x.enviar());
        al!(on_mover, |x, paso: i32| x.mover(paso));
        al!(on_dialogo_aceptar, |x| x.aceptar_dialogo());
        al!(on_dialogo_cancelar, |x| x.cerrar_capa());
        al!(on_dialogo_casilla_cambio, |x, i: i32, v: bool| x
            .casilla_cambio(i, v));
        al!(on_cuenta_area_cambio, |x| x.ubicar_cuenta());
        al!(on_abrir_menu, |x, cual: SharedString| x.abrir_menu(&cual));
        al!(on_menu_item, |x, i: i32| x.menu_item(i));
        let w: Weak<Interfaz> = Rc::downgrade(i);
        ui.on_menu_contextual(move |a, b, hay_anterior, x, y| {
            w.upgrade()
                .map_or(0, |i| i.menu_de_edicion(a, b, hay_anterior, x, y))
        });
    }

    // ---------------------------------------------------------------- ajustes

    /// 0: ajustes, todo a la vista. 1 y 2: los pasos del primer arranque.
    fn mostrar_paso(&self, paso: u8) {
        self.ui.set_paso_guia(i32::from(paso));
        self.ui.set_texto_paso_guia(texto(ajustes::paso_guia(paso)));
    }

    /// Los de la ronda marcados y, al final, los que son solo panel (Muse): se puede entrar a su cuenta.
    fn armar_cuentas(&self, ids: &[String]) {
        self.cuentas.set_vec(
            ids.iter()
                .chain(&self.solo_panel)
                .map(|id| Cuenta {
                    id: texto(id),
                    nombre: texto(&provider_name(id)),
                    estado: texto(ajustes::SIN_COMPROBAR),
                })
                .collect::<Vec<_>>(),
        );
    }

    fn id_de(&self, indice: i32) -> String {
        usize::try_from(indice)
            .ok()
            .and_then(|i| self.ids_op.get(i))
            .cloned()
            .unwrap_or_default()
    }

    /// Quién puede ser integrador o redactor: los mismos que verifican (PART-055 AC5).
    fn ids_de_rol(&self) -> Vec<String> {
        self.ids_op.clone()
    }

    fn id_de_rol(&self, indice: i32) -> String {
        usize::try_from(indice)
            .ok()
            .and_then(|i| self.ids_de_rol().get(i).cloned())
            .unwrap_or_default()
    }

    /// Los investigadores elegidos en Ajustes, en su orden.
    pub fn investigadores_elegidos(&self) -> Vec<String> {
        self.plazas
            .iter()
            .filter_map(|p| usize::try_from(p.indice - 1).ok())
            .filter_map(|n| self.ids_inv.get(n).cloned())
            .collect()
    }

    /// Para las pruebas internas: pone estos investigadores en los siete Elegir.
    pub fn poner_investigadores(&self, ids: &[&str]) {
        for (n, p) in plazas_de(&self.ids_inv, ids).into_iter().enumerate() {
            self.plazas.set_row_data(n, p);
        }
    }

    /// AJU-002: valida con las reglas de nucleo::ronda; si pasan, escribe el archivo de selección.
    pub fn guardar(&self) {
        let investigadores = self.investigadores_elegidos();
        let ui = &self.ui;
        let roles = RolesElegidos::new(
            &self.id_de_rol(ui.get_idx_integrador()),
            &self.id_de(ui.get_idx_verificador1()),
            &self.id_de(ui.get_idx_verificador2()),
            &self.id_de_rol(ui.get_idx_redactor()),
        )
        .con_verificador3(&self.id_de(ui.get_idx_verificador3() - 1));
        let ahora = puerta::formatear_utc(SystemTime::now());
        match ajustes::guardar_seleccion_con(
            &self.datos,
            &refs(&self.conocidos),
            &refs(&investigadores),
            &roles,
            &ahora,
            &refs(&datos::ids_de_clase(&self.specs, "investigador")),
            &refs(&datos::ids_de_clase(&self.specs, "operador")),
        ) {
            Err(e) => {
                ui.set_mensaje(texto(&e));
                ui.set_mensaje_problema(true);
            }
            Ok(()) => {
                let (mensaje, paso) = ajustes::tras_guardar(self.primer_arranque.get());
                ui.set_mensaje(texto(mensaje));
                ui.set_mensaje_problema(false);
                self.armar_cuentas(&ronda::consejo(
                    &refs(&self.conocidos),
                    &refs(&investigadores),
                    &roles,
                ));
                self.mostrar_paso(paso);
            }
        }
    }

    /// D25: la apariencia se guarda al elegir y se aplica la próxima vez que se abra la app.
    fn apariencia_elegida(&self) {
        let tema = ajustes::TEMAS[usize::try_from(self.ui.get_idx_tema()).unwrap_or(0).min(2)];
        let t = usize::try_from(self.ui.get_idx_tamano()).unwrap_or(0);
        let a = Apariencia {
            tema,
            texto: ajustes::TAMANOS[t.min(ajustes::TAMANOS.len() - 1)],
        };
        // Al cargar los valores del archivo también cambia el índice: eso no es una elección.
        if a == self.apariencia.get() {
            return;
        }
        // Solo lo que quedó en disco cuenta: si falla, elegir lo mismo de nuevo reintenta.
        let m = match ajustes::guardar_apariencia(&self.datos, a) {
            Ok(()) => {
                self.apariencia.set(a);
                ajustes::GUARDADO.to_string()
            }
            Err(e) => format!("No se pudo guardar en la carpeta de datos: {e}"),
        };
        self.ui.set_mensaje_apariencia(texto(&m));
    }

    /// PART-059 (AC5): arrastrar una fila la mueve {pasos} lugares entre las de su grupo a la vista y guarda el orden
    /// en apariencia.json, para todas las rondas. El pool, la semilla y los códigos no cambian.
    fn mover_fila(&self, id: &str, pasos: i32) {
        let v: Vec<Fila> = self.filas.iter().collect();
        let Some(desde) = v.iter().position(|f| f.id == id) else {
            return;
        };
        let rol = v[desde].rol;
        let lugares: Vec<usize> = (0..v.len())
            .filter(|&k| v[k].rol == rol && v[k].visible)
            .collect();
        let Some(p) = lugares.iter().position(|&k| k == desde) else {
            return;
        };
        let hasta = (p as i64 + i64::from(pasos)).clamp(0, lugares.len() as i64 - 1) as usize;
        if hasta == p {
            return;
        }
        // Hacia abajo queda después de la fila de destino; hacia arriba, antes.
        let f = self.filas.remove(desde);
        self.filas.insert(lugares[hasta], f);
        let ids: Vec<String> = self.filas.iter().map(|f| f.id.to_string()).collect();
        let orden = ajustes::con_orden(&self.orden.borrow(), &ids);
        match ajustes::guardar_orden(&self.datos, &orden) {
            Ok(()) => *self.orden.borrow_mut() = orden,
            Err(e) => self.resultado(
                &format!("No se pudo guardar el orden de la lista en la carpeta de datos: {e}"),
                true,
            ),
        }
    }

    fn navegador(&self) -> Result<Rc<Browser>, String> {
        if let Some(n) = self.navegador.borrow().as_ref() {
            return Ok(n.clone());
        }
        let paginas = if self.prueba || self.paginas_de_prueba || self.prueba_ronda {
            Some(crate::escribir_paginas_de_prueba(&self.datos)?)
        } else {
            None
        };
        let n = Rc::new(crate::navegador(&self.datos, paginas));
        let datos = self.datos.clone();
        n.on_failure(move |tipo| crate::anotar_fallo(&datos, tipo));
        *self.navegador.borrow_mut() = Some(n.clone());
        Ok(n)
    }

    /// La página de cada proveedor: la de su spec, o una de prueba.
    fn url_de(&self, id: &str, indice: usize) -> String {
        if self.prueba_ronda {
            let sucio = if self.sucios.borrow().contains(id) {
                "&sucio=1"
            } else {
                ""
            };
            return format!("https://chatcog.test/ronda.html?p={id}{sucio}");
        }
        if self.prueba {
            let pagina = if id == "chatgpt" {
                "chatgpt.html"
            } else {
                "popup.html"
            };
            return format!("https://chatcog.test/{pagina}");
        }
        if self.paginas_de_prueba {
            let p = crate::PAGINAS_LOCALES[indice % crate::PAGINAS_LOCALES.len()];
            return format!("https://chatcog.test/{p}");
        }
        chatcog::specs::url(&self.specs, id).unwrap_or_else(|| "about:blank".into())
    }

    /// En las pruebas, la descripción de `id` lleva la dirección de su página de prueba.
    fn dar_direccion(&self, web: &Gateway, id: &str, spec: &str, indice: usize) {
        use chatcog::json::{self, Value};
        if !(self.prueba || self.paginas_de_prueba || self.prueba_ronda) {
            return;
        }
        let mut campos = match json::parse(spec) {
            Some(Value::Object(o)) => o,
            _ => Vec::new(),
        };
        campos.retain(|(k, _)| k.as_str() != Some("newConversationUrl"));
        let url = self.url_de(id, indice);
        campos.push((
            "newConversationUrl".into(),
            Value::Text(url.as_str().into()),
        ));
        let mut b = Vec::new();
        json::write(&Value::Object(campos), &mut b);
        web.set_spec(id, &String::from_utf8_lossy(&b));
    }

    fn estado_cuenta(&self, id: &str, estado: &str) {
        for i in 0..self.cuentas.row_count() {
            if let Some(mut c) = self.cuentas.row_data(i)
                && c.id == id
            {
                c.estado = texto(estado);
                self.cuentas.set_row_data(i, c);
            }
        }
        if self.cuenta_visible.borrow().as_deref() == Some(id) {
            self.ui.set_cuenta_estado(texto(estado));
        }
    }

    /// PAN-007: muestra la página del proveedor para entrar a la cuenta, y comprueba la sesión.
    pub fn entrar(self: &Rc<Self>, id: String) {
        *self.cuenta_visible.borrow_mut() = Some(id.clone());
        self.ui.set_vista_cuenta(true);
        self.ui.set_cuenta_titulo(texto(&provider_name(&id)));
        self.estado_cuenta(&id, ajustes::ABRIENDO);
        let x = self.clone();
        let _ = slint::spawn_local(async move {
            if x.web_cuentas.panel(&id).is_none() {
                // Un segundo «Entrar» mientras se crea la página no abre otra encima.
                let r = {
                    let Some(_marca) = Abriendo::tomar(&x.abriendo, &id) else {
                        return;
                    };
                    x.abrir_cuenta(&id).await
                };
                if let Err(e) = r {
                    x.estado_cuenta(&id, &ajustes::no_se_pudo_abrir(&e));
                    return;
                }
            }
            x.ubicar_cuenta();
            x.comprobar(&id).await;
        });
    }

    /// La página queda registrada en cuanto existe, antes de cargar: así se aparta o se reubica mientras
    /// carga. Si la carga falla se quita, y el próximo «Entrar» la abre de nuevo.
    async fn abrir_cuenta(&self, id: &str) -> Result<(), String> {
        let nav = self.navegador()?;
        let ventana = self.ui.window();
        let spec = chatcog::specs::page(&self.specs, id).unwrap_or_default();
        self.dar_direccion(&self.web_cuentas, id, &spec, 0);
        let carga = crate::con_ventana(|| {
            let (h, area) = (ventana.window_handle(), self.area_cuenta());
            self.web_cuentas.open(&nav, &h, "proveedores", id, area)
        })
        .await?;
        self.ubicar_cuenta();
        // PART-046: la página que se abre a la vista recibe el teclado; antes se lo daba wry al crearla.
        if let Some(p) = self.web_cuentas.panel(id)
            && p.is_shown()
            && let Err(e) = p.focus().en_texto()
        {
            eprintln!("La página de {id} no recibió el teclado: {e}");
        }
        let r = carga.await;
        if r.is_err() {
            self.web_cuentas.close(id);
        }
        r.en_texto()
    }

    /// PAN-006: con sesión si la página muestra el compositor de su spec; se le da un margen para montarlo.
    pub async fn comprobar(&self, id: &str) {
        if self.web_cuentas.panel(id).is_none() {
            return;
        }
        // Una comprobación más vieja que termina después de una nueva no pisa el estado.
        let vuelta = {
            let mut v = self.vueltas.borrow_mut();
            let n = v.entry(id.to_string()).or_insert(0);
            *n += 1;
            *n
        };
        self.estado_cuenta(id, ajustes::COMPROBANDO);
        let espera = Duration::from_millis(ajustes::ESPERA_COMPOSITOR_MS);
        let sesion = self.web_cuentas.signed_in(id, espera).await.en_texto();
        if self.vueltas.borrow().get(id) != Some(&vuelta) {
            return;
        }
        match sesion {
            Ok(true) => self.estado_cuenta(id, ajustes::texto_de_sesion("con-sesion")),
            Ok(false) => self.estado_cuenta(id, ajustes::texto_de_sesion("sin-sesion")),
            Err(e) => self.estado_cuenta(id, &ajustes::no_se_pudo_comprobar(&e)),
        }
    }

    /// Las páginas de cuenta abiertas.
    fn cuentas_abiertas(&self) -> Vec<(String, Rc<Panel>)> {
        abiertos(
            &self.web_cuentas,
            self.conocidos.iter().chain(&self.solo_panel),
        )
    }

    fn area_cuenta(&self) -> (f64, f64, f64, f64) {
        let ui = &self.ui;
        (
            f64::from(ui.get_cuenta_x()),
            f64::from(ui.get_cuenta_y()),
            f64::from(ui.get_cuenta_ancho()),
            f64::from(ui.get_cuenta_alto()),
        )
    }

    /// La página de la cuenta va encima del rectángulo de la vista; las demás, fuera de la ventana.
    fn ubicar_cuenta(&self) {
        let visible = self.cuenta_visible.borrow().clone();
        let (x, y, w, h) = self.area_cuenta();
        // PART-059 (AC4): con un menú, un diálogo o el cajón abiertos, ninguna página va al frente.
        let mostrar = self.ui.get_seccion() == "ajustes"
            && self.ui.get_vista_cuenta()
            && !self.ui.get_cajon_abierto()
            && !self.ui.get_capa_abierta()
            && !self.ui.get_menu_abierto()
            && w > 0.0;
        for (id, p) in &self.cuentas_abiertas() {
            let r = if mostrar && visible.as_deref() == Some(id) {
                p.set_rect(x, y, w, h)
                    .map(|()| p.bring_to_front())
                    .en_texto()
            } else {
                apartar(p)
            };
            if let Err(e) = r {
                eprintln!("No se pudo reacomodar la página de {id}: {e}");
            }
        }
    }

    /// Las páginas nativas no son parte del árbol: al salir de la vista se esconden.
    fn ocultar_cuentas(&self) {
        for (_, p) in &self.cuentas_abiertas() {
            let _ = apartar(p);
        }
    }

    pub fn volver(&self) {
        self.ocultar_cuentas();
        *self.cuenta_visible.borrow_mut() = None;
        self.ui.set_vista_cuenta(false);
    }

    /// Desde acá la sección es Ajustes: los cambios siguientes se aplican al reabrir.
    pub fn empezar(&self) {
        self.ocultar_cuentas();
        self.primer_arranque.set(false);
        self.ui.set_primer_arranque(false);
        self.ui.set_titulo_ajustes(texto(ajustes::TITULO));
        self.ui.set_mensaje(SharedString::new());
        self.mostrar_paso(0);
        self.armar_ronda();
        self.ui.invoke_ir(texto("ronda"));
    }

    fn seccion_cambiada(&self, seccion: &str) {
        if seccion != "ajustes" {
            self.ocultar_cuentas();
        }
        if seccion != "ayuda" {
            actualizador::al_salir_de_ayuda(&self.ui);
        }
        if seccion == "historial" {
            self.armar_historial();
        }
        self.ubicar_ronda();
        self.ubicar_cuenta();
    }

    /// IFZ-014: las rondas de este aparato, la más nueva primero.
    fn armar_historial(&self) {
        let Some(r) = self.ronda.borrow().clone() else {
            self.ui
                .set_anteriores(ModelRc::new(VecModel::<Anterior>::default()));
            return;
        };
        let w = self.ui.as_weak();
        let respuesta = r.nucleo.pedir(|p| p.rondas_anteriores());
        let _ = slint::spawn_local(async move {
            let Ok(rondas) = respuesta.await else { return };
            let Some(ui) = w.upgrade() else { return };
            let filas: Vec<Anterior> = rondas
                .iter()
                .map(|a| {
                    let (pregunta, detalle) = a.lineas(puerta::desfase_local_del_sistema, false);
                    Anterior {
                        id: texto(
                            &a.ronda_id
                                .as_ref()
                                .map(|t| t.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        ),
                        pregunta: texto(&pregunta),
                        detalle: texto(&detalle),
                        carpeta: texto(
                            &a.carpeta_informe
                                .as_ref()
                                .map(|c| c.display().to_string())
                                .unwrap_or_default(),
                        ),
                    }
                })
                .collect();
            ui.set_anteriores(ModelRc::new(VecModel::from(filas)));
        });
    }

    // ---------------------------------------------------------------- teclado (D49)

    fn tecla(&self, t: &str) {
        // IFZ-008: F1 a F3, y Ctrl+Tab, son de la Ronda sin capa abierta; con un diálogo o un menú a la vista
        // no actúan.
        let en_ronda = self.ui.get_seccion() == "ronda"
            && !self.primer_arranque.get()
            && !self.ui.get_capa_abierta()
            && !self.ui.get_menu_abierto();
        match t {
            "F1" if en_ronda => self.mover(-1),
            "F2" if en_ronda => self.mover(1),
            "F3" if en_ronda => self.paso(),
            "F4" => self.region(1),
            "F5" => self.region(-1),
            "Ctrl+Tab" if en_ronda => self.mover(1),
            "Ctrl+Mayús+Tab" if en_ronda => self.mover(-1),
            _ => {}
        }
    }

    /// Las regiones a la vista, en orden: riel, guía, lista, cabecera, la página y abajo (IFZ-010).
    fn regiones(&self) -> Vec<&'static str> {
        let ui = &self.ui;
        let mut v = Vec::new();
        if ui.get_riel_visible() {
            v.push("riel");
        }
        match ui.get_seccion().as_str() {
            "ronda" if ui.get_ancha() => v.extend(["guia", "lista", "cabecera", "pagina"]),
            "ronda" => v.extend(["pagina", "abajo"]),
            "ajustes" if ui.get_vista_cuenta() => v.extend(["barra", "cuenta-pagina"]),
            "ajustes" => v.push("formulario"),
            _ => {}
        }
        v
    }

    /// F4 y F5: la región siguiente o la anterior. La página nativa recibe el foco del panel.
    fn region(&self, paso: i32) {
        let r = self.regiones();
        if r.is_empty() {
            return;
        }
        let n = r.len() as i32;
        let actual = self
            .region
            .get()
            .and_then(|a| r.iter().position(|x| *x == a))
            .map_or(if paso > 0 { -1 } else { 0 }, |a| a as i32);
        for i in 1..=n {
            let nombre = r[(actual + paso * i).rem_euclid(n) as usize];
            let ok = match nombre {
                "pagina" => self.panel_visible().is_some_and(|p| p.focus().is_ok()),
                "cuenta-pagina" => {
                    let id = self.cuenta_visible.borrow().clone();
                    id.and_then(|id| self.web_cuentas.panel(&id))
                        .is_some_and(|p| p.focus().is_ok())
                }
                otra => self.ui.invoke_enfocar(texto(otra)),
            };
            if ok {
                self.region.set(Some(nombre));
                return;
            }
        }
    }

    /// IFZ-011 (Aplicacion.MenuContextual): el menú de edición de Windows sobre «Tu pregunta». a y b son la
    /// selección en bytes; devuelve el ítem elegido y la ventana lo aplica.
    fn menu_de_edicion(&self, a: i32, b: i32, hay_anterior: bool, x: f32, y: f32) -> i32 {
        let t = self.ui.get_pregunta().to_string();
        let (a, b) = (a.max(0) as usize, b.max(0) as usize);
        let activos = items_de_edicion(t.is_empty(), b > a, hay_portapapeles(), hay_anterior);
        let escala = self.ui.window().scale_factor();
        let junto = (x >= 0.0).then_some(((x * escala) as i32, (y * escala) as i32));
        let elegido = mostrar_menu_de_edicion(activos, junto);
        // Eliminar no pasa por el portapapeles: la selección sale acá y la ventana deja el cursor en a.
        if elegido == 5
            && let (Some(x), Some(y)) = (t.get(..a), t.get(b..))
        {
            self.ui.set_pregunta(texto(&format!("{x}{y}")));
        }
        elegido
    }

    // ---------------------------------------------------------------- ronda

    /// El consejo del archivo de selección (o el de defecto) y la ronda activa del registro.
    fn armar_ronda(&self) {
        // Un diálogo abierto era de la ronda anterior: su acción no pasa a la nueva.
        self.cerrar_capa();
        let contenido = leer(&self.datos.join(ronda::ARCHIVO_SELECCION));
        let c = refs(&self.conocidos);
        let roles = ronda::leer_roles(contenido.as_deref(), &refs(&self.ids_op));
        // La pregunta va solo a los investigadores, nunca a los roles (historia 26); su orden es el de los P#.
        let investigadores =
            ronda::leer_investigadores(contenido.as_deref(), &refs(&self.ids_inv), &roles);
        let activos = ronda::consejo(&c, &refs(&investigadores), &roles);
        let pool = investigadores.clone();
        let funciones = ronda::funciones_de_roles(&roles);
        let nucleo = HiloNucleo::con_consejo(self.datos.clone(), activos, roles.clone(), pool);
        let r = Rc::new(Ronda {
            nucleo,
            visible: RefCell::new(investigadores.first().cloned()),
            investigadores,
            funciones,
            roles,
            paneles: RefCell::default(),
            pagina: RefCell::default(),
            navegaciones: RefCell::default(),
            aviso_omitido: Cell::new(false),
            ocupado: Cell::new(false),
            caidas_vistas: RefCell::default(),
            roles_mostrados: RefCell::default(),
            investigadores_cerrados: Cell::new(false),
            falla_revision_pares: RefCell::default(),
            falla_rol: RefCell::default(),
            aviso_adjuntos: RefCell::default(),
            falla_al_abrir: RefCell::default(),
            pegados: RefCell::default(),
            pulsados: RefCell::default(),
            falla_envio: RefCell::default(),
            aviso_revision_pares: RefCell::default(),
            revision_pares_por_texto: Cell::new(false),
            ronda_vista: RefCell::default(),
            revisiones_pares: RefCell::default(),
            etapa: Cell::new("pregunta"),
            vista: RefCell::default(),
        });
        let mut filas: Vec<Fila> = r
            .investigadores
            .iter()
            .map(|id| Fila {
                id: texto(id),
                nombre: texto(&provider_name(id)),
                estado: SharedString::new(),
                icono: SharedString::new(),
                rol: false,
                visible: true,
                actual: false,
            })
            .collect();
        filas.extend(r.funciones.iter().map(|(id, f)| Fila {
            id: texto(id),
            nombre: texto(&provider_name(id)),
            estado: texto(f),
            icono: SharedString::new(),
            rol: true,
            // Los roles en la lista solo mientras están en el recorrido (D42).
            visible: false,
            actual: false,
        }));
        // PART-059 (AC5): el orden que dejó la persona, en cada grupo; los que no están en él van al final.
        {
            let orden = self.orden.borrow();
            let lugar = |id: &str| orden.iter().position(|x| x == id).unwrap_or(usize::MAX);
            filas.sort_by_key(|f| (f.rol, lugar(&f.id)));
        }
        self.filas.set_vec(filas);
        self.ui.set_titulo_investigadores(texto(&format!(
            "Investigación ({})",
            r.investigadores.len()
        )));
        self.ui.set_roles_visibles(false);
        *self.ronda.borrow_mut() = Some(r);
        self.refrescar();
        self.abrir_paneles(true);
    }

    fn area_ronda(&self) -> (f64, f64, f64, f64) {
        let ui = &self.ui;
        (
            f64::from(ui.get_area_x()),
            f64::from(ui.get_area_y()),
            f64::from(ui.get_area_ancho()),
            f64::from(ui.get_area_alto()),
        )
    }

    pub fn panel_de(&self, id: &str) -> Option<Rc<Panel>> {
        let r = self.ronda.borrow().clone()?;
        r.paneles.borrow().get(id).cloned()
    }

    pub fn panel_visible(&self) -> Option<Rc<Panel>> {
        let r = self.ronda.borrow().clone()?;
        let id = r.visible.borrow().clone()?;
        r.paneles.borrow().get(&id).cloned()
    }

    /// PART-059 (AC4): pide la captura de la página mientras sigue a la vista; el velo sale ya y la captura entra
    /// cuando llega, si ese velo sigue abierto. Sin captura queda el velo solo.
    fn tomar_velo(&self, p: &Panel) {
        let n = self.velo.get() + 1;
        self.velo.set(n);
        *self.velo_captura.borrow_mut() = None;
        self.ui.set_velo_visible(true);
        let captura = p.preview();
        let w = self.yo();
        let _ = slint::spawn_local(async move {
            let png = captura.await;
            let Some(x) = w.upgrade() else { return };
            if x.velo.get() != n || !x.ui.get_velo_visible() {
                return;
            }
            match png.map(|b| (b.len(), reducir_captura(&b))) {
                Ok((largo, Some(reducida))) => {
                    let bytes = reducida.as_bytes().len();
                    x.ui.set_velo_imagen(slint::Image::from_rgba8(reducida));
                    *x.velo_captura.borrow_mut() = Some((Instant::now(), largo, bytes));
                }
                Ok((largo, None)) => {
                    eprintln!(
                        "La captura de la página para el velo no se pudo leer ({largo} bytes)."
                    );
                }
                Err(e) => eprintln!("{}", del_motor::error(&e)),
            }
        });
    }

    fn soltar_velo(&self) {
        self.velo.set(self.velo.get() + 1);
        self.ui.set_velo_visible(false);
        self.ui.set_velo_imagen(slint::Image::default());
    }

    /// Las páginas van apiladas sobre el área; la del panel visible, al frente. Fuera de la Ronda o con
    /// el cajón abierto se apartan: van encima de todo lo que dibuja Slint.
    pub fn ubicar_ronda(&self) {
        let Some(r) = self.ronda.borrow().clone() else {
            return;
        };
        let (x, y, w, h) = self.area_ronda();
        if w > 0.0 && h > 0.0 {
            self.tamano.set((w, h));
        }
        let mostrar = self.ui.get_seccion() == "ronda"
            && !self.ui.get_cajon_abierto()
            && !self.ui.get_capa_abierta()
            && !self.ui.get_menu_abierto()
            && w > 0.0;
        let visible = r.visible.borrow().clone();
        // PART-059 (AC4): con un menú, un diálogo o el cajón sobre la Ronda, la página a la vista se captura antes
        // de apartarla y la captura queda bajo el velo; al cerrar, la página vuelve y la captura se suelta.
        let capa = self.ui.get_seccion() == "ronda"
            && w > 0.0
            && (self.ui.get_cajon_abierto()
                || self.ui.get_capa_abierta()
                || self.ui.get_menu_abierto());
        if !capa && self.ui.get_velo_visible() {
            self.soltar_velo();
        }
        if capa && !self.ui.get_velo_visible() {
            let a_la_vista = visible
                .as_ref()
                .and_then(|v| r.paneles.borrow().get(v).cloned())
                .filter(|p| p.is_shown());
            if let Some(p) = a_la_vista {
                self.tomar_velo(&p);
            }
        }
        let (ancho, alto) = self.tamano.get();
        for (id, p) in r.paneles.borrow().iter() {
            let res = if mostrar && visible.as_deref() == Some(id) {
                p.set_rect(x, y, w, h).map(|()| p.bring_to_front())
            } else {
                // Fuera de la ventana con su tamaño, no a 0×0: así una SPA sigue montando (PantallaRonda.Ubicar).
                p.move_out(ancho, alto)
            };
            if let Err(e) = res.en_texto() {
                eprintln!("No se pudo reacomodar el panel de {id}: {e}");
            }
        }
        // PART-040: el rectángulo de la página contra el nativo del panel visible, ya reubicado.
        if mostrar && crate::diagnostico::activo() {
            let escala = f64::from(self.ui.window().scale_factor());
            let nativo = visible.as_deref().and_then(|v| self.nativo_de(v));
            crate::diagnostico::evento("area", || {
                let mut c = vec![
                    ("pagina_x", J::N(x.round() as i64)),
                    ("pagina_y", J::N(y.round() as i64)),
                    ("pagina_ancho", J::N(w.round() as i64)),
                    ("pagina_alto", J::N(h.round() as i64)),
                    ("escala_x100", J::N((escala * 100.0).round() as i64)),
                    ("panel", J::t(visible.clone().unwrap_or_default())),
                ];
                if let Some((frente, (nx, ny, nw, nh))) = nativo {
                    c.extend([
                        ("nativo_x", J::N(i64::from(nx))),
                        ("nativo_y", J::N(i64::from(ny))),
                        ("nativo_ancho", J::N(i64::from(nw))),
                        ("nativo_alto", J::N(i64::from(nh))),
                        ("es_frente", J::B(frente)),
                    ]);
                }
                c
            });
        }
    }

    /// Si el panel está abierto: si es el primero desde arriba y su rectángulo nativo real (píxeles).
    #[cfg(windows)]
    pub(crate) fn nativo_de(&self, id: &str) -> Option<(bool, (i32, i32, i32, i32))> {
        let p = self.panel_de(id)?;
        Some((p.is_front(), p.real_rect()))
    }

    #[cfg(not(windows))]
    pub(crate) fn nativo_de(&self, _id: &str) -> Option<(bool, (i32, i32, i32, i32))> {
        None
    }

    /// PART-040: «clic-fila» o «tecla-panel». Los campos de ahora se toman ya; el frente y el rectángulo nativo,
    /// a los 150 ms, cuando Windows ya aplicó el orden.
    fn diagnosticar_seleccion(
        &self,
        origen: &'static str,
        id: &str,
        antes: Option<String>,
        abre: bool,
    ) {
        if !crate::diagnostico::activo() {
            return;
        }
        let despues = self
            .ronda
            .borrow()
            .as_ref()
            .and_then(|r| r.visible.borrow().clone());
        let (x, y, w, h) = self.area_ronda();
        let ev = if matches!(origen, "F1" | "F2" | "Enter" | "Espacio") {
            "tecla-panel"
        } else {
            "clic-fila"
        };
        let id = id.to_string();
        let Some(yo) = self.yo().upgrade() else {
            return;
        };
        slint::Timer::single_shot(Duration::from_millis(150), move || {
            let nativo = yo.nativo_de(&id);
            crate::diagnostico::evento(ev, || {
                let opt = |o: &Option<String>| o.clone().map_or(J::Nulo, J::T);
                let mut c = vec![
                    ("origen", J::t(origen)),
                    ("id", J::t(id.clone())),
                    ("abre_pagina", J::B(abre)),
                    (
                        "marca_movida",
                        J::B(despues.as_deref() == Some(id.as_str())),
                    ),
                    ("visible_antes", opt(&antes)),
                    ("visible_despues", opt(&despues)),
                    ("ubicar_ronda", J::B(!abre)),
                    ("pedido_x", J::N(x.round() as i64)),
                    ("pedido_y", J::N(y.round() as i64)),
                    ("pedido_ancho", J::N(w.round() as i64)),
                    ("pedido_alto", J::N(h.round() as i64)),
                ];
                if let Some((frente, (nx, ny, nw, nh))) = nativo {
                    c.extend([
                        ("es_frente", J::B(frente)),
                        ("nativo_x", J::N(i64::from(nx))),
                        ("nativo_y", J::N(i64::from(ny))),
                        ("nativo_ancho", J::N(i64::from(nw))),
                        ("nativo_alto", J::N(i64::from(nh))),
                    ]);
                }
                c
            });
        });
    }

    pub fn seleccionar(&self, id: &str) {
        let origen = self.origen.replace("otro");
        let antes = self
            .ronda
            .borrow()
            .as_ref()
            .and_then(|r| r.visible.borrow().clone());
        // Un clic en un rol cuya página todavía no está la abre (D49.3); si ya falló al abrir, no se reintenta aquí.
        let sin_pagina = self.ronda.borrow().clone().filter(|r| {
            r.roles_de_la_ronda().iter().any(|x| x == id)
                && !r.paneles.borrow().contains_key(id)
                && !r.falla_al_abrir.borrow().contains_key(id)
        });
        if let (Some(r), Some(x)) = (sin_pagina, self.yo().upgrade()) {
            let id = id.to_string();
            // PART-032: un segundo clic mientras la página se crea no abre otra encima.
            let clave = format!("rol:{id}");
            let Some(marca) = Abriendo::tomar(&self.abriendo, &clave) else {
                return;
            };
            let id2 = id.clone();
            let _ = slint::spawn_local(async move {
                let _marca = marca;
                x.mostrar_rol(&r, &id, true).await;
            });
            self.diagnosticar_seleccion(origen, &id2, antes, true);
            return;
        }
        if let Some(r) = self.ronda.borrow().as_ref() {
            *r.visible.borrow_mut() = Some(id.to_string());
        }
        self.ui.set_accion_texto(SharedString::new());
        self.ubicar_ronda();
        self.refrescar();
        self.diagnosticar_seleccion(origen, id, antes, false);
    }

    /// F1 y F2: el panel anterior o el siguiente de los que están en el recorrido.
    pub fn mover(&self, paso: i32) {
        let Some(r) = self.ronda.borrow().clone() else {
            return;
        };
        let en_la_vista = &r.en_la_vista();
        if en_la_vista.is_empty() {
            return;
        }
        let n = en_la_vista.len() as i32;
        let actual = r
            .visible
            .borrow()
            .as_ref()
            .and_then(|v| en_la_vista.iter().position(|x| x == v))
            .map_or(-1, |i| i as i32);
        let i = (actual + paso).rem_euclid(n);
        self.origen.set(if paso < 0 { "F1" } else { "F2" });
        self.seleccionar(&en_la_vista[i as usize]);
    }

    /// Pide a la Puerta el paso y el estado de cada panel y los pone a la vista (C2: nada se guarda aquí).
    pub fn refrescar(&self) {
        let Some(r) = self.ronda.borrow().clone() else {
            return;
        };
        let ids = r.ids();
        let pedido = ids.clone();
        let visible = r.visible.borrow().clone();
        let fallidos = r.con_falla();
        let respuesta = r.nucleo.pedir(move |p| {
            let paso = p.paso_siguiente()?;
            let fase = p.fase_de_captura(paso.etapa)?;
            let estados = pedido
                .iter()
                .map(|id| {
                    let e = p.estado_de_panel(id)?;
                    // En la revisión de pares y en los roles la Puerta no conoce los pegados fallidos: los sabe la interfaz.
                    Ok(if e == "por-pegar" && fallidos.contains(id) {
                        "con-problema"
                    } else {
                        e
                    })
                })
                .collect::<std::io::Result<Vec<&'static str>>>()?;
            let situacion = match visible.and_then(|v| pedido.iter().position(|x| *x == v)) {
                Some(i) => p.situacion_de_panel(&pedido[i], paso.etapa, estados[i])?,
                None => Situacion::default(),
            };
            let ronda_actual = p.ronda_actual().map(String::from);
            let (sin_informe, sin_verificacion) = match &ronda_actual {
                None => (true, true),
                Some(id) => {
                    let id = Text::from(id.as_str());
                    let hechos = &p.leer_registro()?.hechos;
                    let sin = |tipo: &str| {
                        !hechos
                            .iter()
                            .any(|h| h.tipo() == tipo && h.texto("rondaId") == Some(&id))
                    };
                    (sin("informe-integrador"), sin("salida-verificador"))
                }
            };
            Ok::<_, std::io::Error>((
                paso,
                estados,
                situacion,
                ronda_actual,
                sin_informe,
                sin_verificacion,
                fase,
            ))
        });
        let w = self.ui.as_weak();
        let filas = self.filas.clone();
        let yo = self.yo();
        let _ = slint::spawn_local(async move {
            let Some(ui) = w.upgrade() else { return };
            match respuesta.await.and_then(|x| x.map_err(|e| e.to_string())) {
                Ok((
                    paso,
                    estados,
                    situacion,
                    ronda_actual,
                    sin_informe,
                    sin_verificacion,
                    fase,
                )) => {
                    let Some(x) = yo.upgrade() else { return };
                    if *r.ronda_vista.borrow() != ronda_actual {
                        *r.ronda_vista.borrow_mut() = ronda_actual.clone();
                        r.revisiones_pares.borrow_mut().clear();
                        r.falla_revision_pares.borrow_mut().clear();
                        r.falla_rol.borrow_mut().clear();
                        r.pegados.borrow_mut().clear();
                        r.pulsados.borrow_mut().clear();
                        r.falla_envio.borrow_mut().clear();
                        // En una ronda nueva los roles muestran la conversación de la anterior: salen hasta su etapa.
                        x.sacar_roles(&r);
                    }
                    // ESC-016 y ESC-017: por qué no se envió vale para el pegado de su etapa. PART-059 (AC1): sin leer la
                    // página, el «Pegado» de la etapa siguiente mostraba la falla de envío de la anterior.
                    if r.etapa.get() != paso.etapa {
                        r.falla_envio.borrow_mut().clear();
                    }
                    r.etapa.set(paso.etapa);
                    if etapa_de_roles(paso.etapa) != r.investigadores_cerrados.get() {
                        x.cambiar_de_parte(&r, !r.investigadores_cerrados.get());
                    }
                    let situacion = r
                        .situacion_de_la_interfaz(r.visible.borrow().as_deref(), paso.etapa)
                        .unwrap_or(situacion);
                    // ESC-016 y ESC-017: por qué no se envió, mientras el panel siga pegado.
                    let sin_enviar = r.visible.borrow().as_ref().and_then(|v| {
                        let i = ids.iter().position(|x| x == v)?;
                        (estados[i] == "pegado")
                            .then(|| r.falla_envio.borrow().get(v).cloned())
                            .flatten()
                    });
                    let situacion = match sin_enviar {
                        Some(f) => Situacion {
                            problema: Some(match &f {
                                Ok(t) => t.to_string(),
                                Err(e) => e.clone(),
                            }),
                            corto: f.ok(),
                            accion: None,
                        },
                        None => situacion,
                    };
                    *r.vista.borrow_mut() = Vista {
                        accion_paso: paso.accion,
                        estados: ids.iter().cloned().zip(estados.iter().copied()).collect(),
                        accion_visible: situacion.accion,
                        sin_ronda: ronda_actual.is_none(),
                        sin_informe,
                        sin_verificacion,
                        fase,
                    };
                    mostrar_ronda(&ui, &filas, &r, &ids, &paso, &estados, &situacion)
                }
                Err(e) => {
                    ui.set_resultado(texto(&e));
                    ui.set_resultado_problema(true);
                }
            }
        });
    }

    /// Abre una página por investigador, apiladas en el área de la página.
    /// `sondeo`: al reabrir tras la caída del navegador el sondeo de la ronda ya corre; no se arma otro.
    fn abrir_paneles(&self, sondeo: bool) {
        let Some(r) = self.ronda.borrow().clone() else {
            return;
        };
        let nav = match self.navegador() {
            Ok(n) => n,
            Err(e) => {
                let m = format!("No se pudieron abrir los paneles: {e}");
                self.ui.set_resultado(texto(&m));
                self.ui.set_resultado_problema(true);
                return;
            }
        };
        let todos = r.ids();
        let urls: Vec<(String, String, String)> = r
            .en_la_vista()
            .into_iter()
            .map(|id| {
                let i = todos.iter().position(|x| *x == id).unwrap_or(0);
                let url = self.url_de(&id, i);
                let spec = self.spec_de(&id);
                (id, url, spec)
            })
            .collect();
        let w = self.ui.as_weak();
        let yo = self.yo();
        let _ = slint::spawn_local(async move {
            let mut cargas = Vec::new();
            for (id, url, spec) in &urls {
                let Some(ui) = w.upgrade() else { return };
                let area = (
                    f64::from(ui.get_area_x()),
                    f64::from(ui.get_area_y()),
                    f64::from(ui.get_area_ancho()).max(1.0),
                    f64::from(ui.get_area_alto()).max(1.0),
                );
                match crate::crear_panel(&nav, ui.window(), "proveedores", area).await {
                    Ok(p) => {
                        let p = Rc::new(p);
                        cargas.push((url.clone(), spec.clone(), p.clone(), p.navigate(url)));
                        r.paneles.borrow_mut().insert(id.clone(), p);
                        ui.invoke_area_cambio();
                    }
                    Err(e) => {
                        let m = format!("No se pudo abrir la página de {}: {e}", provider_name(id));
                        ui.set_resultado(texto(&m));
                        ui.set_resultado_problema(true);
                    }
                }
            }
            // Como Paneles.EsperarCarga: una página que tarda no descarta su panel.
            for (url, spec, p, carga) in cargas {
                match carga.await.en_texto() {
                    Ok(()) => abrir_con_boton(&spec, &p).await,
                    Err(e) => eprintln!("{url}: {e}"),
                }
            }
            if let Some(x) = yo.upgrade() {
                x.refrescar();
            }
            if sondeo {
                sondear(yo, r).await;
            }
        });
    }

    /// D27, A2: cayó el proceso del navegador de los paneles. Se descartan sus páginas y se abren de nuevo,
    /// como «Recargar la página» pero con un navegador nuevo.
    fn reabrir_paneles(&self, r: &Rc<Ronda>) {
        r.paneles.borrow_mut().clear();
        for (id, _) in self.cuentas_abiertas() {
            self.web_cuentas.close(&id);
        }
        *self.navegador.borrow_mut() = None;
        self.resultado(
            "El navegador de los paneles se cerró solo y se volvió a abrir.",
            true,
        );
        self.abrir_paneles(false);
    }

    /// Un Weak de sí misma para las tareas que siguen después de esta llamada.
    fn yo(&self) -> Weak<Interfaz> {
        self.yo.borrow().clone()
    }

    pub(crate) fn spec_de(&self, id: &str) -> String {
        if self.prueba_ronda {
            // ESC-016: el envío con Enter (en la prueba, Muse) y con un div (DeepSeek).
            let submit = match id {
                "muse" => "{\"kind\":\"key\",\"key\":\"Enter\"}",
                "deepseek" => "{\"kind\":\"click\",\"selector\":\"#enviar-div\"}",
                _ => "{\"kind\":\"click\",\"selector\":\"#enviar\"}",
            };
            // PART-051: Grok y MiniMax con «binarios» (y Grok con «fuentes») sobre ronda.html.
            let glm: String;
            let binarios = match id {
                "grok" => {
                    ",\"binarios\":{\"imagenes\":\"img\",\"descargas\":[{\"boton\":\"button.bajar\"}]},\"fuentes\":{\"abrir\":\"button.fuentes\",\"enlaces\":\"#lista-fuentes a\"}"
                }
                "minimax" => {
                    ",\"binarios\":{\"imagenes\":\"img\",\"descargas\":[{\"boton\":\"button.bajar\"}]}"
                }
                // PART-060 (AC2): el redactor de la prueba, con los «binarios» de GLM de specs.json, sobre la
                // página falsa de GLM de ronda.html.
                "deepseek" => {
                    let spec = chatcog::specs::page(&self.specs, "glm").unwrap_or_default();
                    let mut b = Vec::new();
                    if let Some(chatcog::json::Value::Object(o)) = chatcog::json::parse(&spec)
                        && let Some((_, v)) = o.iter().find(|(k, _)| k.as_str() == Some("binarios"))
                    {
                        chatcog::json::write(v, &mut b);
                    }
                    glm = if b.is_empty() {
                        String::new()
                    } else {
                        format!(",\"binarios\":{}", String::from_utf8_lossy(&b))
                    };
                    glm.as_str()
                }
                _ => "",
            };
            // PART-059 (AC6): Muse pulsa su avatar antes de enviar.
            let antes = if id == "muse" {
                ",\"antesDeEnviar\":{\"selector\":\"#avatar\",\"esperaMs\":300}"
            } else {
                ""
            };
            return SPEC_DE_LA_PRUEBA.replacen(
                "\"version\"",
                &format!(
                    "\"submit\":{submit},\"timeouts\":{{\"submitReadyMs\":1500}}{binarios}{antes},\"version\""
                ),
                1,
            );
        }
        chatcog::specs::page(&self.specs, id).unwrap_or_default()
    }

    fn resultado(&self, texto_: &str, problema: bool) {
        self.ui.set_resultado(texto(texto_));
        self.ui.set_resultado_problema(problema);
    }

    fn ocupar(&self, r: &Ronda, si: bool) {
        r.ocupado.set(si);
        self.ui.set_ocupado(si);
    }

    /// Una acción de la persona a la vez: se toma antes del primer await, así un doble clic o una tecla
    /// repetida no abre dos rondas ni registra dos veces. Con un diálogo abierto no se toma.
    fn tomar(&self) -> Option<Rc<Ronda>> {
        let r = self.ronda.borrow().clone()?;
        if r.ocupado.get() || self.ui.get_capa_abierta() {
            return None;
        }
        // La persona actuó: el aviso de una caída ya vista se apaga.
        for (id, p) in r.paneles.borrow().iter() {
            r.caidas_vistas.borrow_mut().insert(id.clone(), p.crashes());
        }
        self.ocupar(&r, true);
        Some(r)
    }

    // ---------------------------------------------------------------- acciones (PantallaRonda.Paso)

    /// El botón del paso: lo que corresponde lo dice la Puerta.
    pub fn paso(&self) {
        let Some(r) = self.tomar() else {
            return;
        };
        let yo = self.yo();
        let respuesta = r.nucleo.pedir(|p| p.paso_siguiente());
        let _ = slint::spawn_local(async move {
            let Some(x) = yo.upgrade() else { return };
            match respuesta.await.and_then(|p| p.map_err(|e| e.to_string())) {
                Err(e) => x.resultado(&e, true),
                Ok(paso) => match paso.accion {
                    "pegar-pregunta" => x.clone().pegar_pregunta().await,
                    "capturar"
                        if paso.etapa == "investigacion" || paso.etapa == "revision-pares" =>
                    {
                        match x.estados(&r).await {
                            Ok(e) => {
                                // PART-059 (AC1): «Capturar todos» captura a los pegados sin capturar.
                                let pegados = e
                                    .into_iter()
                                    .filter(|(id, e)| {
                                        r.investigadores.contains(id) && *e == "pegado"
                                    })
                                    .map(|(id, _)| id)
                                    .collect();
                                x.capturar(pegados).await;
                            }
                            Err(e) => x.resultado(&e, true),
                        }
                    }
                    "declarar-pregunta" => {
                        x.ocupar(&r, false);
                        x.dialogo_declarar();
                    }
                    "pegar-revision-pares" => match x.estados(&r).await {
                        Ok(e) => {
                            let fallidos = r.con_falla();
                            let ids = e
                                .into_iter()
                                .filter(|(id, e)| {
                                    r.investigadores.contains(id)
                                        && (*e == "por-pegar"
                                            || *e == "con-problema"
                                            || fallidos.contains(id))
                                })
                                .map(|(id, _)| id)
                                .collect();
                            x.clone().con_aviso_de_revision_pares(&r, ids, None).await;
                        }
                        Err(e) => x.resultado(&e, true),
                    },
                    "pegar-integrador" | "pegar-verificacion" | "pegar-redactor" => {
                        x.pegar_rol(&r, paso.etapa).await
                    }
                    "capturar" => {
                        // PART-059 (AC2): los roles de la etapa pegados o con problema; un verificador ya capturado no.
                        let ids = r
                            .roles
                            .de_la_etapa(paso.etapa)
                            .into_iter()
                            .filter(|id| r.rol_listo(id))
                            .map(String::from)
                            .collect();
                        x.capturar(ids).await;
                    }
                    "armar-informe" => x.armar_informe(&r).await,
                    "abrir-carpeta" => {
                        let carpeta = r
                            .nucleo
                            .pedir(|p| p.carpeta_informe_armado().map(Path::to_path_buf))
                            .await;
                        if let Ok(Some(c)) = carpeta {
                            x.abrir_carpeta(&c);
                        }
                    }
                    _ => {}
                },
            }
            x.ocupar(&r, false);
            x.refrescar();
        });
    }

    /// El estado de cada panel, de la Puerta (PART-059: sin lo que diga la página).
    async fn estados(&self, r: &Ronda) -> Result<Vec<(String, &'static str)>, String> {
        let pedido = r.ids();
        r.nucleo
            .pedir(move |p| {
                pedido
                    .iter()
                    .map(|id| Ok((id.clone(), p.estado_de_panel(id)?)))
                    .collect::<std::io::Result<Vec<_>>>()
            })
            .await
            .and_then(|x| x.map_err(|e| e.to_string()))
    }

    /// El botón de la cabecera: pegar aquí o capturar este panel.
    pub fn accion_panel(&self) {
        let accion = self.ui.get_accion_texto();
        let Some(r) = self.tomar() else {
            return;
        };
        let Some(id) = r.visible.borrow().clone() else {
            return self.ocupar(&r, false);
        };
        let yo = self.yo();
        let _ = slint::spawn_local(async move {
            let Some(x) = yo.upgrade() else { return };
            if accion == puerta::PEGAR_AQUI {
                x.pegar_en_este(id).await;
            } else if accion.starts_with(puerta::CAPTURAR_ESTE) {
                // PART-059 (AC2): cada verificador se captura solo.
                x.capturar(vec![id]).await;
            } else if accion == PEGAR_REVISION_PARES_AQUI {
                x.clone()
                    .con_aviso_de_revision_pares(&r, vec![id], None)
                    .await;
            } else if accion == PEGAR_PROMPT_AQUI {
                x.pegar_rol(&r, r.etapa.get()).await;
            }
            x.ocupar(&r, false);
            x.refrescar();
        });
    }

    /// ESC-005: pegar en los investigadores, después del aviso de capacidades, que se puede omitir en esta sesión.
    async fn pegar_pregunta(self: Rc<Self>) {
        let Some(r) = self.ronda.borrow().clone() else {
            return;
        };
        let pregunta = self.ui.get_pregunta().to_string();
        if pregunta.trim().is_empty() {
            return self.resultado("Escribe la pregunta antes de pegarla.", true);
        }
        if r.aviso_omitido.get() {
            return self.difundir(pregunta).await;
        }
        // El diálogo suelta la acción; «Pegar en los n» la vuelve a tomar.
        self.ocupar(&r, false);
        let difundir = move |x: &Rc<Interfaz>| {
            let Some(r) = x.tomar() else { return };
            let x = x.clone();
            let _ = slint::spawn_local(async move {
                x.clone().difundir(pregunta).await;
                x.ocupar(&r, false);
                x.refrescar();
            });
        };
        let n = r.investigadores.len();
        self.abrir_dialogo(
            "Antes de pegar la pregunta",
            &format!("En cada panel, activa a mano la búsqueda web o la investigación profunda del proveedor. La app pega la pregunta en los {n} paneles; la revisas y la envías con «Enviar a todos» o a mano en cada uno. Captura cuando veas la respuesta completa."),
            false,
            Some("No volver a avisar en esta sesión"),
            &format!("Pegar en los {n}"),
            Box::new(move |x, _, marcada| {
                r.aviso_omitido.set(marcada);
                difundir(x);
            }),
        );
    }

    /// Escribe sin enviar en un panel; un fallo dice por qué.
    async fn escribir_en(&self, r: &Ronda, id: &str, pregunta: &Text) -> Result<(), String> {
        let Some(p) = r.paneles.borrow().get(id).cloned() else {
            return Err("el panel no está abierto".into());
        };
        let spec = self.spec_de(id);
        let t0 = Instant::now();
        match p.escribir_detallado(&spec, pregunta, ESPERA_ESCRIBIR).await {
            Ok(n) => {
                diagnosticar_pegado_ok(
                    id,
                    "La pregunta",
                    &n.pegado,
                    t0.elapsed().as_millis(),
                    None,
                );
                r.anotar_pegado(id, &n.para_enviar);
                Ok(())
            }
            Err(f) => Err(self
                .explicar_fallo(&p, &spec, id, "La pregunta", pregunta, f, false)
                .await),
        }
    }

    /// PART-040 (C y D): el aviso de un pegado que no asentó. Si la página cambió el texto, dice dónde; si el compositor
    /// ya tenía texto, dice cuál. Lo que no es ninguno de los dos queda como lo dio la página.
    #[allow(clippy::too_many_arguments)]
    async fn explicar_fallo(
        &self,
        p: &Panel,
        spec: &str,
        id: &str,
        etapa: &str,
        texto: &Text,
        f: PasteError,
        con_archivo: bool,
    ) -> String {
        let pegado = texto.to_string_lossy();
        let error = del_motor::al_pegar(&f);
        let (escritos, presentes) = match &f {
            PasteError::Changed {
                written, present, ..
            } => (*written, *present),
            PasteError::NoComposer | PasteError::Draft { .. } => (texto.len_utf16() as i64, 0),
            PasteError::Failed(_) => (0, 0),
        };
        let cambio = match &f {
            PasteError::Changed { found, .. } => Some(found.to_string_lossy()),
            _ => None,
        };
        let leido = if matches!(f, PasteError::Draft { .. }) {
            p.leer_compositor(spec)
                .await
                .ok()
                .flatten()
                .map(|t| t.to_string_lossy().into_owned())
        } else {
            None
        };
        crate::diagnostico::evento("pegado", || {
            let mut c = vec![
                ("panel", J::t(id)),
                ("etapa", J::t(etapa)),
                ("ok", J::B(false)),
                ("error", J::t(error.clone())),
                ("caracteresEscritos", J::N(escritos)),
                ("caracteresPresentes", J::N(presentes)),
            ];
            if let Some(quedo) = &cambio
                && let Some(d) = puerta::primera_diferencia(&pegado, quedo, 40)
            {
                c.extend([
                    ("posicion", J::N(d.posicion as i64)),
                    ("esperado", J::T(d.esperado)),
                    ("quedo", J::T(d.quedo)),
                    ("texto_pegado", J::t(pegado.to_string())),
                    ("texto_final", J::t(quedo.to_string())),
                ]);
            }
            c
        });
        if let Some(l) = &leido {
            crate::diagnostico::evento("compositor-ocupado", || {
                vec![
                    ("panel", J::t(id)),
                    ("etapa", J::t(etapa)),
                    ("leido", J::t(l.chars().take(200).collect::<String>())),
                ]
            });
        }
        if let Some(quedo) = &cambio
            && let Some(d) = puerta::primera_diferencia(&pegado, quedo, 20)
        {
            return puerta::aviso_texto_cambiado(etapa, escritos, presentes, &d, con_archivo);
        }
        if let Some(l) = leido {
            return puerta::aviso_compositor_ocupado(&l);
        }
        error
    }

    /// Pega en todos a la vez (techo de 60 s cada uno); un fallo no tumba a los demás. Después abre la ronda
    /// y registra un intento por proveedor.
    async fn difundir(self: Rc<Self>, pregunta: String) {
        let Some(r) = self.ronda.borrow().clone() else {
            return;
        };
        self.resultado("Pegando la pregunta…", false);
        self.refrescar();
        // PART-053 (AC2): lo que se pega, se compara y se registra es la pregunta con la línea de formatos.
        let pregunta = nucleo::archivos::con_linea_de_formatos(&pregunta);
        let t = Text::from(pregunta.as_str());
        let tareas: Vec<_> = r
            .investigadores
            .iter()
            .map(|id| {
                let (x, r, id, t) = (self.clone(), r.clone(), id.clone(), t.clone());
                slint::spawn_local(async move {
                    let res = x.escribir_en(&r, &id, &t).await;
                    (id, res.err())
                })
            })
            .collect();
        let mut resultados: Vec<(String, Option<String>)> = Vec::new();
        for (tarea, id) in tareas.into_iter().zip(&r.investigadores) {
            resultados.push(match tarea {
                Ok(t) => t.await,
                Err(e) => (id.clone(), Some(e.to_string())),
            });
        }
        let n = resultados.len();
        let ok = resultados.iter().filter(|(_, e)| e.is_none()).count();
        let registro = resultados.clone();
        let pegado = t.clone();
        let hecho = r
            .nucleo
            .pedir(move |p| -> std::io::Result<ronda::SinAnotar> {
                p.abrir_ronda(pregunta.as_str())?;
                let v: Vec<(&str, bool, Option<&str>)> = registro
                    .iter()
                    .map(|(id, e)| (id.as_str(), e.is_none(), e.as_deref()))
                    .collect();
                // PART-037 (D1): si los intentos no se anotan, la ronda ya está abierta: se dice y se sigue.
                let intentos = p.registrar_intentos(&v).err().map(|e| e.to_string());
                // PART-032: lo que se pegó, por panel, junto a los intentos. PART-036 (A5): si el registro no
                // anota alguno, la ronda ya está abierta: se devuelve cuáles, no se corta.
                let pegados: Vec<&str> = registro
                    .iter()
                    .filter(|(_, e)| e.is_none())
                    .map(|(id, _)| id.as_str())
                    .collect();
                Ok((
                    intentos,
                    p.registrar_pegados_de_la_pregunta(&pegados, &pegado),
                ))
            })
            .await
            .and_then(|x| x.map_err(|e| e.to_string()));
        let (dicho, problema) = ronda::cierre_del_pegado(&hecho, ok, n);
        self.resultado(&dicho, problema);
        self.refrescar();
    }

    /// ESC-006: repega en el panel visible la pregunta de la ronda, sin ronda nueva ni intento; nunca encima
    /// de un mensaje enviado ni de un borrador.
    pub(crate) async fn pegar_en_este(&self, id: String) {
        let Some(r) = self.ronda.borrow().clone() else {
            return;
        };
        let pregunta = match r
            .nucleo
            .pedir(|p| p.pregunta_de_la_ronda())
            .await
            .and_then(|x| x.map_err(|e| e.to_string()))
        {
            Ok(Some(t)) => t,
            Ok(None) => return self.resultado("Esta ronda no tiene una pregunta que pegar.", true),
            Err(e) => return self.resultado(&e, true),
        };
        self.refrescar();
        let panel = r.paneles.borrow().get(&id).cloned();
        // Sin poder mirar el chat queda la otra defensa: escribir no pisa un compositor con texto.
        let enviada = match &panel {
            Some(p) => p.chat_vacio(&self.spec_de(&id)).await == Ok(Some(false)),
            None => false,
        };
        let res = if enviada {
            Err("el chat ya tiene un mensaje enviado: no se vuelve a pegar para no duplicar la pregunta".into())
        } else {
            match self.escribir_en(&r, &id, &pregunta).await {
                Ok(()) => self
                    .anotar_pegado_en_el_registro(
                        &r,
                        &id,
                        &pregunta,
                        None,
                        false,
                        Vec::new(),
                        Vec::new(),
                    )
                    .await
                    .map_or(Ok(()), Err),
                e => e,
            }
        };
        let nombre = provider_name(&id);
        match res {
            Ok(()) => self.resultado(&format!("Pegada en {nombre}. Revísala y envíala."), false),
            Err(e) if puerta::es_aviso_completo(&e) => self.resultado(&e, true),
            Err(e) => self.resultado(&format!("No se pegó en {nombre}: {e}"), true),
        }
        self.refrescar();
    }

    /// ESC-014 y ESC-015: «Enviar a todos» abre siempre la ventana de la etapa; solo «Sí, enviar» envía, y solo
    /// en los paneles pegados sin enviar en que todavía no pulsó (INV-ESC-001).
    pub fn enviar(&self) {
        let Some(r) = self.tomar() else { return };
        let yo = self.yo();
        let _ = slint::spawn_local(async move {
            let Some(x) = yo.upgrade() else { return };
            // La acción sigue tomada mientras se sondean los estados (revisión PART-021, hallazgo 5): un doble clic
            // no abre dos tareas. Se suelta en cada salida temprana y justo antes de abrir la ventana.
            let Some((titulo, indicacion)) = confirmacion_de_envio(r.etapa.get()) else {
                return x.ocupar(&r, false);
            };
            let pegados: Vec<String> = match x.estados(&r).await {
                Ok(e) => e
                    .into_iter()
                    .filter(|(id, e)| *e == "pegado" && !r.pulsados.borrow().contains(id))
                    .map(|(id, _)| id)
                    .collect(),
                Err(e) => {
                    x.ocupar(&r, false);
                    return x.resultado(&e, true);
                }
            };
            // PART-059 (AC1): «pegado» también es lo que ya se envió a mano; un compositor vacío no tiene qué enviar.
            // Uno con otro texto sí entra: enviar.js lo rechaza y dice por qué (ESC-016).
            let mut ids = Vec::new();
            for id in pegados {
                let panel = r.paneles.borrow().get(&id).cloned();
                let vacio = match panel {
                    Some(p) => p
                        .leer_compositor(&x.spec_de(&id))
                        .await
                        .ok()
                        .flatten()
                        .is_some_and(|t| t.to_string_lossy().trim().is_empty()),
                    None => false,
                };
                if !vacio {
                    ids.push(id);
                }
            }
            if ids.is_empty() {
                x.ocupar(&r, false);
                return x.resultado("No hay nada pegado sin enviar en esta etapa.", false);
            }
            let nombres: Vec<String> = ids.iter().map(|id| provider_name(id)).collect();
            // El diálogo suelta la acción; «Sí, enviar» la vuelve a tomar.
            x.ocupar(&r, false);
            x.abrir_dialogo(
                titulo,
                &format!(
                    "{indicacion}\n\nSe envía en: {}. La app pulsa enviar solo donde el texto sigue tal como lo pegó.\n\n¿Está activado lo necesario en cada panel?",
                    nombres.join(", ")
                ),
                false,
                None,
                "Sí, enviar",
                Box::new(move |x, _, _| {
                    x.en_accion(move |x, r| async move { x.enviar_a_todos(&r, ids).await })
                }),
            );
            x.ui.set_dialogo_cancelar_texto("No, todavía no".into());
            x.ui.set_dialogo_foco_en_cancelar(true);
            x.ui.set_capa_cual("enviar".into());
        });
    }

    /// ESC-016 y ESC-017: en paralelo, como el pegado de la pregunta. Un fallo no detiene a los demás; nunca se
    /// reintenta, y el estado de cada panel sale del sondeo, como tras enviar a mano.
    async fn enviar_a_todos(&self, r: &Rc<Ronda>, ids: Vec<String>) {
        let n = ids.len();
        self.resultado(
            &if n == 1 {
                format!("Enviando en {}…", provider_name(&ids[0]))
            } else {
                format!("Enviando en {n} paneles…")
            },
            false,
        );
        // Tras reabrir la app la pregunta pegada no está en memoria: es la de la ronda.
        let pregunta = match r.etapa.get() {
            "investigacion" => r
                .nucleo
                .pedir(|p| p.pregunta_de_la_ronda())
                .await
                .ok()
                .and_then(Result::ok)
                .flatten(),
            _ => None,
        };
        let tareas: Vec<_> = ids
            .iter()
            .map(|id| {
                let texto = r
                    .pegados
                    .borrow()
                    .get(id)
                    .cloned()
                    .or_else(|| pregunta.clone());
                let panel = r.paneles.borrow().get(id).cloned();
                let spec = self.spec_de(id);
                slint::spawn_local(async move {
                    match (panel, texto) {
                        (Some(p), Some(t)) => p
                            .pulsar_enviar(&spec, &t, 0)
                            .await
                            .map_err(|e| (del_motor::error(&e.error), e.tras_el_pedido)),
                        (None, _) => Err(("el panel no está abierto".into(), false)),
                        // Sin saber qué se pegó no se puede comprobar que el compositor sigue igual.
                        (_, None) => {
                            Err(("la app no tiene registrado qué pegó en este panel: no se envía. Envíalo a mano.".into(), false))
                        }
                    }
                })
            })
            .collect();
        let mut ok = 0;
        for (tarea, id) in tareas.into_iter().zip(&ids) {
            let res = match tarea {
                Ok(t) => t.await,
                Err(e) => Err((e.to_string(), false)),
            };
            let falla = match res {
                Ok((estado, comprobado)) => {
                    if estado == "enviado-pulsado" {
                        r.pulsados.borrow_mut().insert(id.clone());
                    }
                    match (estado.as_str(), comprobado) {
                        ("enviado-pulsado", true) => None,
                        ("enviado-pulsado", false) => texto_de_envio("sin-comprobar").map(Ok),
                        (e, _) => Some(
                            texto_de_envio(e).ok_or_else(|| format!("enviar.js respondió «{e}».")),
                        ),
                    }
                }
                // Solo un error posterior al pedido pudo llegar después del clic (la página se recargó y perdió el
                // script): ese se cuenta como pulsado para no ofrecerlo otra vez. Uno anterior no pulsó nada y el
                // panel sigue ofreciéndose (revisión PART-021, hallazgo 6).
                Err((mensaje, tras_el_pedido)) => {
                    if tras_el_pedido {
                        r.pulsados.borrow_mut().insert(id.clone());
                    }
                    Some(Err(mensaje))
                }
            };
            match falla {
                None => {
                    r.falla_envio.borrow_mut().remove(id);
                    ok += 1;
                }
                Some(f) => {
                    r.falla_envio.borrow_mut().insert(id.clone(), f);
                }
            }
        }
        let t = if ok == n && n == 1 {
            format!(
                "Enviado en {}. Captura cuando termine.",
                provider_name(&ids[0])
            )
        } else if ok == n {
            format!("Enviado en los {n} paneles. Captura cuando terminen.")
        } else {
            format!(
                "Enviado en {ok} de {n}. Revisa la cabecera de cada uno de los demás: si dice que no se pudo comprobar, mira el panel antes de volver a enviar; si dice que no se envió, envíalo a mano."
            )
        };
        self.resultado(&t, ok < n);
    }

    /// CAP-003 e INV-CAP-002: lee esos paneles en paralelo (techo de 60 s) y los registra según la etapa del
    /// registro. Solo se llama desde un pedido de la persona.
    pub async fn capturar(&self, ids: Vec<String>) {
        let Some(r) = self.ronda.borrow().clone() else {
            return;
        };
        if ids.is_empty() {
            return;
        }
        self.resultado("Capturando…", false);
        self.refrescar();
        let tareas: Vec<_> = ids
            .iter()
            .map(|id| {
                let panel = r.paneles.borrow().get(id).cloned();
                let (id, spec) = (id.clone(), self.spec_de(id));
                slint::spawn_local(async move {
                    match panel {
                        Some(p) => del_motor::lectura(&id, p.leer(&id, &spec).await),
                        None => sin_panel(&id),
                    }
                })
            })
            .collect();
        let mut lecturas = Vec::new();
        for (t, id) in tareas.into_iter().zip(&ids) {
            lecturas.push(match t {
                Ok(t) => t.await,
                Err(e) => sin_panel(id).con_error(e.to_string()),
            });
        }
        // PART-033 (B2): lo que trae cada conversación, mirado desde acá, sin tocar pagina.js.
        // PART-036 (A2): las sondas corren a la vez, cada una con su techo de 2 s.
        let sondas: Vec<_> = ids
            .iter()
            .zip(&lecturas)
            .filter(|(_, l)| !l.error.as_ref().is_some_and(|e| e.len_utf16() > 0))
            .filter_map(|(id, _)| {
                let p = r.paneles.borrow().get(id).cloned()?;
                let spec = self.spec_de(id);
                Some((
                    id.clone(),
                    slint::spawn_local(async move { lo_que_trae_la_conversacion(&p, &spec).await }),
                ))
            })
            .collect();
        let mut avisos: Vec<(String, Option<i64>, bool)> = Vec::new();
        for (id, t) in sondas {
            let (mensajes, enlace) = match t {
                Ok(t) => t.await,
                Err(_) => (None, false),
            };
            avisos.push((id, mensajes, enlace));
        }
        // La continuidad de hilo y el tamaño del panel al capturar (PantallaRonda.Contexto).
        let contexto: HashMap<String, (Option<String>, Option<String>)> = {
            let paneles = r.paneles.borrow();
            let previas = r.navegaciones.borrow();
            ids.iter()
                .map(|id| {
                    let c = match paneles.get(id) {
                        None => (Some("indeterminada".into()), None),
                        Some(p) => {
                            let continuidad = match previas.get(id) {
                                None => "indeterminada",
                                Some(n) if *n == p.navigations() => "confirmada",
                                Some(_) => "refutada",
                            };
                            let (_, _, w, h) = p.real_rect();
                            (
                                Some(continuidad.into()),
                                (w > 0).then(|| format!("{w}x{h}")),
                            )
                        }
                    };
                    (id.clone(), c)
                })
                .collect()
        };
        // PART-052 (E1 B): antes de armar la revisión de pares, capturar recaptura la investigación (gana la última),
        // así que también vuelve a buscar los archivos. Se pregunta antes de registrar: después la etapa avanza.
        let etapa = r.etapa.get();
        let de_la_investigacion = etapa == "investigacion"
            || (etapa == "revision-pares"
                && matches!(
                    r.nucleo.pedir(|p| p.revision_pares_armada()).await,
                    Ok(Ok(false))
                ));
        let enviadas = lecturas.clone();
        let registro = r
            .nucleo
            .pedir(move |p| {
                let c = |id: &str| {
                    contexto
                        .get(id)
                        .cloned()
                        .unwrap_or((Some("indeterminada".into()), None))
                };
                p.registrar_capturas(&enviadas, &c)
            })
            .await
            .and_then(|x| x.map_err(|e| e.to_string()));
        let mut avisos_dichos: Vec<String> = Vec::new();
        // PART-051 (CAP-017): los avisos de los archivos; el de éxito no pinta el resultado como problema.
        let (mut avisos_archivos, mut archivos_problema) = (Vec::<String>::new(), false);
        if registro.is_ok() {
            for (id, p) in r.paneles.borrow().iter() {
                r.navegaciones
                    .borrow_mut()
                    .insert(id.clone(), p.navigations());
            }
            // PART-051 (CAP-017): las imágenes y archivos de cada investigador cuya spec trae «binarios», de a uno:
            // las descargas de todos los paneles pasan por el mismo manejador.
            let mut con_archivos: Vec<String> = Vec::new();
            // PART-060 (INF-016): en la redacción, los del redactor, que solo van al informe.
            let del_redactor = etapa == "redaccion";
            if de_la_investigacion || del_redactor {
                for l in lecturas.iter().filter(|l| {
                    !l.error.as_ref().is_some_and(|e| e.len_utf16() > 0)
                        && (de_la_investigacion || l.id == r.roles.redactor)
                }) {
                    let spec = self.spec_de(&l.id);
                    let con_binarios = matches!(
                        chatcog::json::parse(&spec),
                        Some(chatcog::json::Value::Object(o))
                            if o.iter().any(|(k, _)| k.as_str() == Some("binarios"))
                    );
                    if !con_binarios {
                        continue;
                    }
                    let Some(panel) = r.paneles.borrow().get(&l.id).cloned() else {
                        continue;
                    };
                    let Ok(Some(parcial)) = r.nucleo.pedir(|p| p.carpeta_parcial()).await else {
                        continue;
                    };
                    let quien = provider_name(&l.id);
                    let entregas = match panel.capturar_binarios(&spec, &parcial).await.en_texto() {
                        Ok(e) if e.is_empty() => continue,
                        Ok(e) => e.into_iter().map(del_motor::entrega).collect::<Vec<_>>(),
                        Err(e) => {
                            avisos_dichos.push(format!(
                                "No se pudieron revisar los archivos de {quien}: {e}"
                            ));
                            continue;
                        }
                    };
                    let id = l.id.clone();
                    match r
                        .nucleo
                        .pedir(move |p| {
                            if del_redactor {
                                p.registrar_archivos_redactor(&id, &entregas)
                            } else {
                                p.registrar_archivos(&id, &entregas)
                            }
                        })
                        .await
                        .and_then(|x| x.map_err(|e| e.to_string()))
                    {
                        Ok(Some(aviso)) => {
                            archivos_problema |= aviso.contains(" No se guardaron: ");
                            avisos_archivos.push(aviso);
                            con_archivos.push(l.id.clone());
                        }
                        Ok(None) => {}
                        Err(e) => avisos_dichos.push(format!(
                            "No se pudieron guardar los archivos de {quien}: {e}"
                        )),
                    }
                }
            }
            for (id, mensajes, enlace) in &avisos {
                let mut dichos: Vec<String> = Vec::new();
                if let Some(n) = mensajes.filter(|n| *n > 1) {
                    dichos.push(format!(
                        "La conversación de {} tiene {n} mensajes tuyos. El registro guarda el que pegó la app y la última respuesta.",
                        provider_name(id)
                    ));
                }
                // PART-051: si la app ya guardó sus archivos, el aviso de los archivos reemplaza a este.
                if *enlace && !con_archivos.contains(id) {
                    dichos.push(format!(
                        "La respuesta de {} trae un archivo o un enlace de descarga. La app solo recoge el texto del mensaje: si lo que pediste está en el archivo, pídele que lo escriba en el chat y vuelve a capturar.",
                        provider_name(id)
                    ));
                }
                for dicho in dichos {
                    if !avisos_dichos.contains(&dicho) {
                        avisos_dichos.push(dicho);
                    }
                }
            }
            let (etapa, v) = (r.etapa.get(), avisos.clone());
            let anotado = r
                .nucleo
                .pedir(move |p| {
                    let v: Vec<(&str, Option<i64>, bool)> =
                        v.iter().map(|(i, m, e)| (i.as_str(), *m, *e)).collect();
                    p.registrar_avisos_captura(etapa, &v)
                })
                .await
                .and_then(|x| x.map_err(|e| e.to_string()));
            if let Err(e) = anotado {
                avisos_dichos.push(format!("No se pudo registrar el aviso de la captura: {e}"));
            }
        }
        match registro {
            Err(e) => self.resultado(&e, true),
            Ok((_, aviso)) => {
                let filas: Vec<(String, usize, bool)> = lecturas
                    .iter()
                    .map(|l| {
                        let largo = l.text.len_utf16();
                        let fallida = l.error.as_ref().is_some_and(|e| e.len_utf16() > 0)
                            || largo < puerta::UMBRAL_LECTURA_MINIMO;
                        (provider_name(&l.id), largo, fallida)
                    })
                    .collect();
                let (mut t, problema) = texto_de_captura(&filas, &aviso);
                for dicho in avisos_archivos.iter().chain(&avisos_dichos) {
                    t.push(' ');
                    t.push_str(dicho);
                }
                self.resultado(
                    &t,
                    problema || !avisos_dichos.is_empty() || archivos_problema,
                );
            }
        }
        // PART-037 (C2): la primera vez que todos los investigadores quedan capturados sin error, y la ronda
        // todavía no tiene su elección de partes, se pregunta qué partes conservar en el informe.
        if ids.iter().any(|i| r.investigadores.contains(i)) {
            let pendiente = r
                .nucleo
                .pedir(|p| p.investigacion_capturada_sin_partes())
                .await;
            if let (Ok(Ok(true)), Some(x)) = (pendiente, self.yo().upgrade()) {
                self.refrescar();
                x.dialogo_partes(&r, false).await;
            }
        }
        self.refrescar();
    }

    /// «Capturar lo que ya está en los paneles»: todos los investigadores, aunque no se haya pegado nada.
    /// La entrada del menú «Ronda…» llega con PART-016.
    pub async fn capturar_todo(&self) {
        let Some(r) = self.tomar() else {
            return;
        };
        self.capturar(r.investigadores.clone()).await;
        self.ocupar(&r, false);
        self.refrescar();
    }

    pub fn dialogo_declarar(&self) {
        if self
            .ronda
            .borrow()
            .as_ref()
            .is_some_and(|r| r.ocupado.get())
        {
            return;
        }
        self.abrir_dialogo(
            ronda::DIALOGO_DECLARAR_TITULO,
            ronda::DIALOGO_DECLARAR_TEXTO,
            true,
            None,
            ronda::DIALOGO_DECLARAR_BOTON,
            Box::new(|x, campo, _| {
                if campo.trim().is_empty() {
                    return x.resultado(ronda::DECLARADA_VACIA, true);
                }
                let Some(r) = x.ronda.borrow().clone() else {
                    return;
                };
                let x = x.clone();
                let respuesta = r
                    .nucleo
                    .pedir(move |p| p.declarar_pregunta(campo.as_str()).map(|_| ()));
                let _ = slint::spawn_local(async move {
                    match respuesta.await.and_then(|v| v.map_err(|e| e.to_string())) {
                        Ok(()) => x.resultado(ronda::DECLARADA, false),
                        Err(e) => x.resultado(&e, true),
                    }
                    x.refrescar();
                });
            }),
        );
    }

    /// D13: la ronda queda en el registro tal como está y se vuelve a Pregunta. La entrada del menú
    /// «Ronda…» llega con PART-016.
    pub fn dialogo_abandonar(&self) {
        if self
            .ronda
            .borrow()
            .as_ref()
            .is_some_and(|r| r.ocupado.get())
        {
            return;
        }
        self.abrir_dialogo(
            ronda::DIALOGO_ABANDONAR_TITULO,
            ronda::DIALOGO_ABANDONAR_TEXTO,
            false,
            None,
            ronda::DIALOGO_ABANDONAR_BOTON,
            Box::new(|x, _, _| {
                let Some(r) = x.ronda.borrow().clone() else {
                    return;
                };
                let x = x.clone();
                let respuesta = r.nucleo.pedir(|p| p.abandonar_ronda());
                let _ = slint::spawn_local(async move {
                    match respuesta.await {
                        Ok(()) => {
                            r.navegaciones.borrow_mut().clear();
                            r.pagina.borrow_mut().clear();
                            x.resultado(ronda::ABANDONADA, false);
                        }
                        Err(e) => x.resultado(&e, true),
                    }
                    x.refrescar();
                });
            }),
        );
    }

    /// Lo que se pide desde un menú: toma la acción, corre `f` y la suelta.
    fn en_accion<F, Fut>(&self, f: F)
    where
        F: FnOnce(Rc<Interfaz>, Rc<Ronda>) -> Fut + 'static,
        Fut: std::future::Future<Output = ()> + 'static,
    {
        let Some(r) = self.tomar() else { return };
        let Some(x) = self.yo().upgrade() else {
            return self.ocupar(&r, false);
        };
        let _ = slint::spawn_local(async move {
            f(x.clone(), r.clone()).await;
            x.ocupar(&r, false);
            x.refrescar();
        });
    }

    // ---------------------------------------------------------------- revisión de pares (ESC-007 a ESC-009)

    /// ESC-008: el aviso antes de pegar la revisión de pares, una vez por ronda; en él se elige la vía de la ronda
    /// (archivo, la predeterminada, o texto). `por_texto` fuerza la vía de un solo panel. Quien llama tiene la
    /// acción tomada; si se abre el aviso, la suelta y «Entendido, pegar» la vuelve a tomar.
    async fn con_aviso_de_revision_pares(
        self: Rc<Self>,
        r: &Rc<Ronda>,
        ids: Vec<String>,
        por_texto: Option<bool>,
    ) {
        if ids.is_empty() {
            return;
        }
        let ronda = r.ronda_vista.borrow().clone();
        if ronda.is_some() && *r.aviso_revision_pares.borrow() == ronda {
            let t = por_texto.unwrap_or(r.revision_pares_por_texto.get());
            return self.pegar_revisiones_pares(r, ids, t).await;
        }
        self.ocupar(r, false);
        let r = r.clone();
        self.abrir_dialogo(
            "Antes de pegar la revisión de pares",
            "La app abre una conversación nueva en cada panel (si siguiera el hilo anterior, el investigador leería su propia respuesta y la evaluación dejaría de ser ciega), comprueba que quede vacía, pega solo el prompt y adjunta el archivo de ese proveedor. Antes de enviar, activa en cada panel la búsqueda web y el razonamiento si el proveedor lo tiene: la revisión de pares comprueba lo que afirman las respuestas. Revisa que el archivo quedó adjunto; después envía con «Enviar a todos» o a mano en cada panel.",
            false,
            Some("Pegarla como texto, sin archivo"),
            "Entendido, pegar",
            Box::new(move |x, _, marcada| {
                *r.aviso_revision_pares.borrow_mut() = ronda;
                r.revision_pares_por_texto.set(marcada);
                let t = por_texto.unwrap_or(marcada);
                x.en_accion(move |x, r| async move { x.pegar_revisiones_pares(&r, ids, t).await });
            }),
        );
    }

    /// De a un panel por vez y con ese panel al frente (la única forma medida con textos largos).
    async fn pegar_revisiones_pares(&self, r: &Rc<Ronda>, ids: Vec<String>, por_texto: bool) {
        let n = ids.len();
        let mut ok = 0;
        for (i, id) in ids.iter().enumerate() {
            self.resultado(
                &format!(
                    "Pegando la revisión de pares: {} de {n} ({})…",
                    i + 1,
                    provider_name(id)
                ),
                false,
            );
            self.seleccionar(id);
            match self.pegar_revision_pares(r, id, por_texto, false).await {
                None => {
                    r.falla_revision_pares.borrow_mut().remove(id);
                    ok += 1;
                }
                Some(e) => {
                    r.falla_revision_pares.borrow_mut().insert(id.clone(), e);
                }
            }
            self.refrescar();
        }
        let fallaron: Vec<String> = ids
            .iter()
            .filter(|id| r.falla_revision_pares.borrow().contains_key(*id))
            .map(|id| provider_name(id))
            .collect();
        let mut t = format!("Revisión de pares pegada en {ok} de {n}.");
        if !fallaron.is_empty() {
            t.push_str(&format!(
                " No se pegó en: {}; cada uno dice qué pasó.",
                fallaron.join(", ")
            ));
        }
        if ok > 0 {
            t.push_str(if por_texto {
                " Revísala y envíala."
            } else {
                " Comprueba que el archivo quedó adjunto, revísala y envíala."
            });
        }
        if let Some(a) = self.avisos_de_adjuntos(r, &ids) {
            t.push(' ');
            t.push_str(&a);
        }
        self.resultado(&t, !fallaron.is_empty());
    }

    /// ESC-007 y ESC-009: la conversación nueva comprobada vacía, la revisión de pares por la vía elegida, lo escrito
    /// verificado contra lo armado y, con archivo, el adjunto. El error, o None si quedó pegada.
    async fn pegar_revision_pares(
        &self,
        r: &Rc<Ronda>,
        id: &str,
        por_texto: bool,
        repetir: bool,
    ) -> Option<String> {
        let Some(p) = r.paneles.borrow().get(id).cloned() else {
            return Some("el panel no está abierto".into());
        };
        // Si ya está vacía no se recarga: recargar restaura borradores y una página pesada tarda en volver.
        let vacia = p.chat_vacio(&self.spec_de(id)).await == Ok(Some(true));
        if !vacia && let Some(e) = self.abrir_chat_nuevo(r, id).await {
            return Some(e);
        }
        let investigador = id.to_string();
        let op = match r
            .nucleo
            .pedir(move |p| p.armar_revision_pares(&investigador, !por_texto))
            .await
            .and_then(|x| x.map_err(|e| e.to_string()))
        {
            Ok(op) => op,
            Err(e) => return Some(e),
        };
        let ruta = op
            .nombre_archivo
            .as_ref()
            .filter(|_| !por_texto)
            .map(|n| self.datos.join("revisiones-pares").join(n));
        let cuerpo = op.cuerpo_archivo.as_ref().filter(|_| !por_texto);
        if let Some(e) = self
            .escribir_y_adjuntar(
                r,
                id,
                &op.texto,
                true,
                cuerpo,
                ruta.as_deref(),
                " o pega la revisión de pares como texto",
                repetir,
                Some("revision-pares"),
            )
            .await
        {
            return Some(e);
        }
        let pegada = op.clone();
        if let Err(e) = r
            .nucleo
            .pedir(move |p| p.revision_pares_pegada(&pegada))
            .await
        {
            return Some(e);
        }
        // PART-026 (4.3): las marcas quedan junto al archivo para el control de lectura del investigador
        // (lo usa medicion_e9; la captura en vivo aún no lo tiene). Un fallo aquí no es de la revisión de pares,
        // que ya quedó pegada y registrada: reintentar pegaría dos veces. Sin .marcas la lectura sigue
        // siendo «sin-marcas-registradas», que es lo honesto.
        if let Some(ruta) = ruta.as_deref() {
            let _ = nucleo::revision_pares::guardar_marcas(ruta, &op.marcas);
        }
        r.revisiones_pares.borrow_mut().insert(id.into(), op);
        None
    }

    /// ESC-007: una conversación nueva con tres lecturas seguidas vacías (chat sin mensajes y compositor vacío),
    /// cada 300 ms y con un techo de 60 s: un editor puede restaurar un borrador propio después de navegar.
    async fn abrir_chat_nuevo(&self, r: &Rc<Ronda>, id: &str) -> Option<String> {
        let Some(p) = r.paneles.borrow().get(id).cloned() else {
            return Some("el panel no está abierto".into());
        };
        let spec = self.spec_de(id);
        let i = r.ids().iter().position(|x| x == id).unwrap_or(0);
        if let Err(e) = p.navigate(&self.url_de(id, i)).await.en_texto() {
            return Some(format!("no se pudo abrir una conversación nueva: {e}"));
        }
        abrir_con_boton(&spec, &p).await;
        let limite = Instant::now() + ESPERA_CHAT_NUEVO;
        let mut vacias = 0;
        loop {
            let compositor = p.leer_compositor(&spec).await;
            let vacio = p.chat_vacio(&spec).await;
            vacias = match (compositor, vacio) {
                (Ok(Some(t)), Ok(Some(true))) if t.to_string_lossy().trim().is_empty() => {
                    vacias + 1
                }
                // La página todavía está cargando, o tiene algo: se vuelve a contar.
                _ => 0,
            };
            if vacias >= 3 {
                return None;
            }
            if Instant::now() > limite {
                return Some(NO_QUEDO_VACIA.into());
            }
            if chatcog::sleep(Duration::from_millis(300)).await.is_err() {
                return Some(NO_QUEDO_VACIA.into());
            }
        }
    }

    /// ESC-009 y ESC-012: el texto en el compositor, verificado contra lo armado (la revisión de pares con sus diez
    /// cadenas; los roles, por igualdad); con cuerpo, el archivo escrito en `ruta` y adjunto después.
    #[allow(clippy::too_many_arguments)]
    async fn escribir_y_adjuntar(
        &self,
        r: &Rc<Ronda>,
        id: &str,
        texto_: &Text,
        es_revision_pares: bool,
        cuerpo: Option<&Text>,
        ruta: Option<&Path>,
        otra_via: &str,
        repetir: bool,
        etapa_archivos: Option<&'static str>,
    ) -> Option<String> {
        let Some(p) = r.paneles.borrow().get(id).cloned() else {
            return Some("el panel no está abierto".into());
        };
        let spec = self.spec_de(id);
        // PART-054 (AC4): el aviso de adjuntos del pegado anterior se borra al empezar uno nuevo en este panel.
        r.aviso_adjuntos.borrow_mut().remove(id);
        // PART-053 (AC5, AC6): los archivos de las respuestas que pasan a esta página y el párrafo que los nombra.
        let mut adjuntos = match etapa_archivos {
            None => puerta::Adjuntos::default(),
            Some(etapa_) => {
                let (id_, propio) = (id.to_string(), ruta.is_some());
                match r
                    .nucleo
                    .pedir(move |p| p.adjuntos_para(etapa_, &id_, propio))
                    .await
                    .and_then(|x| x.map_err(|e| e.to_string()))
                {
                    Ok(a) => a,
                    Err(e) => {
                        return Some(format!("no se armaron los archivos de las respuestas: {e}"));
                    }
                }
            }
        };
        let con_parrafo = nucleo::revision_pares::con_parrafo_de_archivos(
            texto_,
            &adjuntos.nombres(),
            cuerpo.is_some(),
        );
        let texto_ = &con_parrafo;
        let etapa = if es_revision_pares {
            "La revisión de pares"
        } else {
            "El prompt"
        };
        let t0 = Instant::now();
        let n = match p
            .escribir_detallado(&spec, texto_, ESPERA_ESCRIBIR_REVISION_PARES)
            .await
        {
            Ok(n) => n,
            Err(f) => {
                return Some(
                    self.explicar_fallo(&p, &spec, id, etapa, texto_, f, cuerpo.is_some())
                        .await,
                );
            }
        };
        let ms_texto = t0.elapsed().as_millis();
        // PART-060 (AC4): el evento sale después de los adjuntos, con sus ms; si algo corta antes, sale sin ellos.
        let diagnosticar =
            |ms_adjuntos| diagnosticar_pegado_ok(id, etapa, &n.pegado, ms_texto, ms_adjuntos);
        let leido = match p.leer_compositor(&spec).await {
            Ok(t) => t.unwrap_or_default(),
            Err(e) => {
                diagnosticar(None);
                return Some(del_motor::error(&e));
            }
        };
        let error = if es_revision_pares {
            nucleo::revision_pares::verificar_escritura(texto_, &leido)
        } else {
            nucleo::revision_pares::verificar_igualdad(texto_, &leido)
        };
        if error.is_some() {
            diagnosticar(None);
            return error;
        }
        r.anotar_pegado(id, &n.para_enviar);
        let t_adjuntos = Instant::now();
        let propio = cuerpo.zip(ruta);
        let mut rutas = Vec::new();
        if let Some((cuerpo, ruta)) = propio {
            let escrito = ruta
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(ruta, cuerpo.to_string_lossy().as_bytes()))
                .map_err(|e| e.to_string());
            if escrito.is_ok() && crate::diagnostico::activo() {
                self.diagnosticar_adjunto(id, ruta, cuerpo);
            }
            if let Err(e) = escrito {
                diagnosticar(None);
                return Some(format!(
                    "el texto quedó pegado pero el archivo no se adjuntó ({e}). Está en {}: adjúntalo a mano{otra_via}",
                    ruta.display()
                ));
            }
            rutas.push(ruta.to_path_buf());
        }
        // Un solo arrastre con el archivo propio y los de las respuestas, ya cortados al tope de la página.
        rutas.extend(adjuntos.rutas());
        let arrastre = if rutas.is_empty() {
            Ok(())
        } else {
            p.adjuntar(&spec, &rutas).await
        };
        if arrastre.is_err() {
            adjuntos.no_recibidos();
        }
        // PART-054 (AC7): los binarios desconocidos, en un arrastre aparte y después: si la página los rechaza, el
        // resto ya llegó.
        let aparte = adjuntos.rutas_aparte();
        if !aparte.is_empty() && p.adjuntar(&spec, &aparte).await.is_err() {
            adjuntos.no_recibidos_aparte();
        }
        let hubo_adjuntos = !rutas.is_empty() || !aparte.is_empty();
        diagnosticar(hubo_adjuntos.then(|| t_adjuntos.elapsed().as_millis()));
        match adjuntos.aviso(id) {
            Some(a) => r.aviso_adjuntos.borrow_mut().insert(id.to_string(), a),
            None => r.aviso_adjuntos.borrow_mut().remove(id),
        };
        if let Err(e) = arrastre.en_texto() {
            return Some(match propio {
                Some((_, ruta)) => format!(
                    "el texto quedó pegado pero el archivo no se adjuntó ({e}). Está en {}: adjúntalo a mano{otra_via}",
                    ruta.display()
                ),
                None => format!(
                    "el texto quedó pegado pero los archivos de las respuestas no se adjuntaron ({e})"
                ),
            });
        }
        self.anotar_pegado_en_el_registro(
            r,
            id,
            texto_,
            propio.map(|(c, _)| c),
            repetir,
            adjuntos.para_registro(),
            adjuntos.no_pasaron_para_registro(),
        )
        .await
    }

    /// PART-053 (AC5): los avisos de los archivos que no pasaron a los paneles de `ids`, unidos con un espacio.
    fn avisos_de_adjuntos(&self, r: &Ronda, ids: &[String]) -> Option<String> {
        let avisos = r.aviso_adjuntos.borrow();
        let v: Vec<&str> = ids
            .iter()
            .filter_map(|id| avisos.get(id).map(String::as_str))
            .collect();
        (!v.is_empty()).then(|| v.join(" "))
    }

    /// PART-040: con el diagnóstico activo, el archivo adjunto de cada pegado con archivo se escribe también en
    /// `<datos>\adjuntos`, para poder abrirlo si la página no lo adjunta.
    fn diagnosticar_adjunto(&self, id: &str, ruta: &Path, cuerpo: &Text) {
        let nombre = ruta
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let escrito =
            crate::diagnostico::escribir_adjunto(&self.datos, &nombre, &cuerpo.to_string_lossy());
        crate::diagnostico::evento("adjunto", || {
            let (ruta, error) = match &escrito {
                Ok(r) => (J::t(r.display().to_string()), J::Nulo),
                Err(e) => (J::Nulo, J::t(e.to_string())),
            };
            vec![
                ("panel", J::t(id)),
                ("nombre", J::t(nombre.clone())),
                ("bytes", J::N(cuerpo.to_string_lossy().len() as i64)),
                ("ruta", ruta),
                ("error", error),
            ]
        });
    }

    /// PART-040 (E): escribe el archivo adjunto de la revisión de pares vigente de ese panel en `<datos>\adjuntos` y
    /// abre la carpeta con él seleccionado. No pega, no envía, no captura y no anota ningún hecho: nada se pegó.
    /// Sin revisión vigente la arma como «Volver a pegar» y la deja como la que espera la captura de ese panel.
    async fn abrir_carpeta_del_adjunto(&self, r: &Rc<Ronda>, id: &str) {
        let vigente = r
            .revisiones_pares
            .borrow()
            .get(id)
            .cloned()
            .filter(|o| o.cuerpo_archivo.is_some() && o.nombre_archivo.is_some());
        let op = match vigente {
            Some(op) => op,
            None => {
                let inv = id.to_string();
                let armada = r
                    .nucleo
                    .pedir(move |p| p.armar_revision_pares(&inv, true))
                    .await
                    .and_then(|x| x.map_err(|e| e.to_string()));
                let op = match armada {
                    Ok(op) => op,
                    Err(e) => {
                        return self
                            .resultado(&format!("No se pudo armar el archivo adjunto: {e}"), true);
                    }
                };
                let pegada = op.clone();
                if let Err(e) = r
                    .nucleo
                    .pedir(move |p| p.revision_pares_pegada(&pegada))
                    .await
                {
                    return self
                        .resultado(&format!("No se pudo armar el archivo adjunto: {e}"), true);
                }
                r.revisiones_pares
                    .borrow_mut()
                    .insert(id.into(), op.clone());
                op
            }
        };
        let (Some(nombre), Some(cuerpo)) =
            (op.nombre_archivo.as_deref(), op.cuerpo_archivo.as_ref())
        else {
            return;
        };
        let nombre_panel = provider_name(id);
        match crate::diagnostico::escribir_adjunto(&self.datos, nombre, &cuerpo.to_string_lossy()) {
            Ok(ruta) => {
                crate::diagnostico::evento("adjunto", || {
                    vec![
                        ("panel", J::t(id)),
                        ("nombre", J::t(nombre)),
                        ("bytes", J::N(cuerpo.to_string_lossy().len() as i64)),
                        ("ruta", J::t(ruta.display().to_string())),
                    ]
                });
                if self.prueba_ronda {
                    *self.carpeta_abierta.borrow_mut() = Some(ruta.clone());
                } else if let Err(e) = abrir_seleccionando(&ruta) {
                    return self.resultado(&e, true);
                }
                self.resultado(
                    &format!(
                        "Archivo adjunto de {nombre_panel}: {}. Arrástralo a la página del panel.",
                        ruta.display()
                    ),
                    false,
                );
            }
            Err(e) => self.resultado(
                &format!("No se pudo escribir el archivo adjunto: {e}"),
                true,
            ),
        }
    }

    /// PART-032: el hecho «pegado» de lo que ya quedó en el panel. El error, o None si quedó anotado.
    #[allow(clippy::too_many_arguments)]
    async fn anotar_pegado_en_el_registro(
        &self,
        r: &Ronda,
        id: &str,
        texto_: &Text,
        archivo: Option<&Text>,
        repetir: bool,
        adjuntos: Vec<(String, String)>,
        no_pasaron: Vec<(String, String)>,
    ) -> Option<String> {
        let (etapa, id, t, a) = (
            r.etapa.get(),
            id.to_string(),
            texto_.clone(),
            archivo.cloned(),
        );
        r.nucleo
            .pedir(move |p| {
                p.registrar_pegado_con_adjuntos(
                    etapa,
                    &id,
                    &t,
                    a.as_ref(),
                    repetir,
                    &adjuntos,
                    &no_pasaron,
                )
            })
            .await
            .and_then(|x| x.map_err(|e| e.to_string()))
            .err()
            .map(|e| format!("el texto quedó pegado pero no se pudo registrar: {e}"))
    }

    /// OPE-016: el investigador que lee exactamente lo mismo reutiliza su revisión de pares anterior.
    async fn usar_revision_pares_anterior(&self, r: &Rc<Ronda>, id: String) {
        let res = r
            .nucleo
            .pedir(move |p| p.reutilizar_revision_pares(&id))
            .await
            .and_then(|x| x.map_err(|e| e.to_string()));
        match res {
            Ok((ok, mensaje)) => self.resultado(&mensaje, !ok),
            Err(e) => self.resultado(&e, true),
        }
    }

    /// Volver a una fase ya cerrada: el registro no se reescribe, se copia a una ronda nueva y ahí se corrige.
    fn dialogo_ronda_copiada(&self, titulo: &str, texto_: &str) {
        self.abrir_dialogo(
            titulo,
            texto_,
            false,
            None,
            "Abrir la ronda nueva",
            Box::new(|x, _, _| {
                x.en_accion(|x, r| async move {
                    let res = r
                        .nucleo
                        .pedir(|p| p.ronda_nueva_con_respuestas_copiadas())
                        .await
                        .and_then(|v| v.map_err(|e| e.to_string()));
                    match res {
                        Ok(m) => x.resultado(&m, !m.starts_with("Ronda nueva abierta")),
                        Err(e) => x.resultado(&e, true),
                    }
                });
            }),
        );
    }

    // ---------------------------------------------------------------- roles e informe (INT-004, VER-002)

    /// Abre la página del rol si todavía no está (los roles no tienen página hasta que se los necesita) y lo
    /// pone en el recorrido. true si la página está abierta.
    async fn mostrar_rol(&self, r: &Rc<Ronda>, id: &str, seleccionar: bool) -> bool {
        if !r.paneles.borrow().contains_key(id) {
            match self.crear_panel_de(r, id).await {
                Ok(()) => {
                    r.falla_al_abrir.borrow_mut().remove(id);
                }
                Err(e) => {
                    r.falla_al_abrir.borrow_mut().insert(id.into(), e);
                }
            }
        }
        if !r.roles_mostrados.borrow().iter().any(|x| x == id) {
            r.roles_mostrados.borrow_mut().push(id.into());
        }
        if seleccionar {
            self.seleccionar(id);
        } else {
            self.ubicar_ronda();
            self.refrescar();
        }
        r.paneles.borrow().contains_key(id)
    }

    /// Una página nueva para ese panel, con su URL cargada.
    pub(crate) async fn crear_panel_de(&self, r: &Rc<Ronda>, id: &str) -> Result<(), String> {
        let nav = self.navegador()?;
        self.paginas_de_rol_creadas
            .set(self.paginas_de_rol_creadas.get() + 1);
        let i = r.ids().iter().position(|x| x == id).unwrap_or(0);
        let url = self.url_de(id, i);
        let p =
            crate::crear_panel(&nav, self.ui.window(), "proveedores", self.area_ronda()).await?;
        let carga = p.navigate(&url);
        r.paneles.borrow_mut().insert(id.into(), Rc::new(p));
        self.ui.invoke_area_cambio();
        carga.await.en_texto()
    }

    fn mostrar_roles(&self, r: &Rc<Ronda>, al_frente: bool) {
        let Some(x) = self.yo().upgrade() else { return };
        let r = r.clone();
        let _ = slint::spawn_local(async move {
            // Desde el botón del menú el primero queda al frente: sin eso parece no hacer nada (D49.3). Al entrar en
            // la segunda parte no se cambia lo que ya estaba a la vista.
            for (n, id) in r.roles_de_la_ronda().iter().enumerate() {
                x.mostrar_rol(&r, id, al_frente && n == 0).await;
            }
        });
    }

    fn sacar_roles(&self, r: &Ronda) {
        r.roles_mostrados.borrow_mut().clear();
        let mut visible = r.visible.borrow_mut();
        if visible
            .as_ref()
            .is_some_and(|v| !r.investigadores.contains(v))
        {
            *visible = if r.investigadores_cerrados.get() {
                None
            } else {
                r.investigadores.first().cloned()
            };
        }
        drop(visible);
        self.ubicar_ronda();
    }

    /// A la segunda parte se cierran las páginas de los investigadores y se abren los roles; a la primera, al revés.
    fn cambiar_de_parte(&self, r: &Rc<Ronda>, a_roles: bool) {
        r.investigadores_cerrados.set(a_roles);
        if a_roles {
            r.paneles
                .borrow_mut()
                .retain(|id, _| !r.investigadores.contains(id));
            let mut visible = r.visible.borrow_mut();
            if visible
                .as_ref()
                .is_some_and(|v| r.investigadores.contains(v))
            {
                *visible = None;
            }
            drop(visible);
            self.mostrar_roles(r, false);
        } else {
            let roles = r.roles_de_la_ronda();
            r.paneles.borrow_mut().retain(|id, _| !roles.contains(id));
            r.roles_mostrados.borrow_mut().clear();
            *r.visible.borrow_mut() = r.investigadores.first().cloned();
            self.abrir_paneles(false);
        }
        self.ubicar_ronda();
    }

    /// INT-004, VER-002 y el redactor: el prompt del rol de la etapa, en una conversación nueva comprobada
    /// vacía, verificado por igualdad; el del redactor, con su archivo adjunto. Nunca un prompt vacío: si no se
    /// puede armar, se dice por qué antes de tocar el panel (INV-INT-002).
    async fn pegar_rol(&self, r: &Rc<Ronda>, etapa: &'static str) {
        self.pegar_rol_de(r, etapa, None, false).await;
    }

    /// El pegado del rol en `ids` (por omisión, los de la etapa). Falso si no llegó a pegar: la ventana del
    /// archivo grande quedó abierta o el prompt no se armó, y ya lo dijeron.
    async fn pegar_rol_de(
        &self,
        r: &Rc<Ronda>,
        etapa: &'static str,
        ids: Option<Vec<String>>,
        repetir: bool,
    ) -> bool {
        let ids: Vec<String> = ids.unwrap_or_else(|| {
            r.roles
                .de_la_etapa(etapa)
                .into_iter()
                .map(String::from)
                .collect()
        });
        if ids.is_empty() {
            return false;
        }
        let armado = r
            .nucleo
            .pedir(
                move |p| -> std::io::Result<(Text, Option<puerta::ArchivoRedactor>)> {
                    Ok(match etapa {
                        "verificacion" => (p.armar_prompt_verificador()?, None),
                        "integracion" => {
                            let a = p.armar_integrador()?;
                            (a.prompt.clone(), Some(a))
                        }
                        _ => {
                            let a = p.armar_redactor()?;
                            (a.prompt.clone(), Some(a))
                        }
                    })
                },
            )
            .await
            .and_then(|x| x.map_err(|e| e.to_string()));
        let (prompt, archivo) = match armado {
            Ok(a) => a,
            Err(e) => {
                self.resultado(&format!("No se armó el prompt: {e}."), true);
                return false;
            }
        };
        // PART-022, R17: un archivo más grande de lo que el proveedor lee se avisa antes de pegarlo.
        let excedido = archivo.as_ref().and_then(|a| {
            ids.iter().find_map(|id| {
                let lim = chatcog::specs::max_file_bytes(&self.specs, id)?;
                let peso = a.peso_del_archivo();
                (peso > lim).then(|| (provider_name(id), peso, lim))
            })
        });
        let Some((nombre, peso, lim)) = excedido else {
            self.pegar_rol_armado(r, etapa, ids, prompt, archivo, repetir)
                .await;
            return true;
        };
        let (kb, lim_kb) = (peso.div_ceil(1000), lim / 1000);
        let (r, ids_, prompt_, archivo_) =
            (r.clone(), ids.clone(), prompt.clone(), archivo.clone());
        self.abrir_dialogo(
            &format!("El archivo no cabe en {nombre}"),
            &format!(
                "El archivo pesa {kb} KB y {nombre} lee hasta unos {lim_kb} KB por archivo: leería solo una parte. Asigna este rol a otro proveedor, o pega igual si quieres probar."
            ),
            false,
            None,
            "Pegar igual",
            Box::new(move |x, _, _| {
                let (ids, prompt, archivo) = (ids_.clone(), prompt_.clone(), archivo_.clone());
                let _ = r.clone();
                x.en_accion(move |x, r| async move {
                    x.pegar_rol_armado(&r, etapa, ids, prompt, archivo, repetir)
                        .await
                })
            }),
        );
        self.ui.set_dialogo_cancelar_texto("No pegar".into());
        self.ui.set_dialogo_foco_en_cancelar(true);
        false
    }

    /// El pegado del rol ya armado, en los paneles de `ids` (D62: en la verificación el mismo prompt va a los dos).
    async fn pegar_rol_armado(
        &self,
        r: &Rc<Ronda>,
        etapa: &'static str,
        ids: Vec<String>,
        prompt: Text,
        archivo: Option<puerta::ArchivoRedactor>,
        repetir: bool,
    ) {
        let mut fallo = false;
        for id in &ids {
            let nombre = provider_name(id);
            self.resultado(&format!("Pegando el prompt en {nombre}…"), false);
            self.refrescar();
            let mut error = if self.mostrar_rol(r, id, true).await {
                self.abrir_chat_nuevo(r, id).await
            } else {
                Some("la página no se pudo abrir".into())
            };
            if error.is_none() {
                let ruta = archivo
                    .as_ref()
                    .map(|a| self.datos.join("redactor").join(&a.nombre_archivo));
                error = self
                    .escribir_y_adjuntar(
                        r,
                        id,
                        &prompt,
                        false,
                        archivo.as_ref().map(|a| &a.cuerpo_archivo),
                        ruta.as_deref(),
                        "",
                        repetir,
                        Some(etapa),
                    )
                    .await;
            }
            match error {
                None => {
                    r.falla_rol.borrow_mut().remove(id);
                }
                Some(e) => {
                    self.resultado(&no_se_pego_en(&nombre, &e), true);
                    r.falla_rol.borrow_mut().insert(id.clone(), e);
                    // Al volver a pegar, un panel que falla no detiene a los demás.
                    if !repetir {
                        return;
                    }
                    fallo = true;
                }
            }
        }
        if fallo && ids.iter().all(|id| r.falla_rol.borrow().contains_key(id)) {
            return;
        }
        let aviso = archivo.as_ref().and_then(|a| a.aviso.clone());
        let con_archivo = archivo.is_some();
        let pegado = prompt.clone();
        let anotado = r
            .nucleo
            .pedir(move |p| match (etapa, archivo) {
                ("integracion", Some(a)) => p.integrador_pegado_con_archivo(&a),
                ("integracion", None) => p.integrador_pegado(pegado),
                ("verificacion", _) => p.verificador_pegado(pegado),
                (_, Some(a)) => p.redactor_pegado(&a),
                _ => {}
            })
            .await;
        // Revisión PART-016: pegado en el panel pero sin anotar en el núcleo; se dice, no se reintenta.
        if let Err(e) = anotado {
            return self.resultado(
                &format!("El prompt quedó pegado, pero no se pudo registrar: {e}"),
                true,
            );
        }
        let nombres: Vec<String> = ids
            .iter()
            .filter(|id| !r.falla_rol.borrow().contains_key(*id))
            .map(|id| provider_name(id))
            .collect();
        let mut t = format!("Prompt pegado en {}.", enumerar(&nombres));
        let fallaron = ids.len() - nombres.len();
        if fallaron > 0 {
            t.push_str(if ids.len() == 2 {
                " En el otro panel no se pegó: dice por qué en su cabecera."
            } else if fallaron == 1 {
                " En uno no se pegó: dice por qué en su cabecera."
            } else {
                " En los demás no se pegó: cada uno dice por qué en su cabecera."
            });
        }
        t.push_str(if con_archivo {
            " Comprueba que el archivo quedó adjunto, revísalo y envíalo."
        } else {
            " Revísalo y envíalo."
        });
        if let Some(a) = aviso {
            t.push(' ');
            t.push_str(&a);
        }
        if let Some(a) = self.avisos_de_adjuntos(r, &ids) {
            t.push(' ');
            t.push_str(&a);
        }
        self.resultado(&t, fallaron > 0);
    }

    /// INT-005 y VER-005: recapturar el integrador o los verificadores en cualquier etapa; gana el último.
    async fn recapturar(&self, r: &Rc<Ronda>, rol: &'static str) {
        let ids: Vec<String> = if rol == "integrador" {
            vec![r.roles.integrador.clone()]
        } else {
            r.roles
                .verificadores()
                .iter()
                .map(|s| s.to_string())
                .collect()
        };
        self.resultado(&format!("Recapturando el {rol}…"), false);
        self.refrescar();
        let mut resultados = Vec::new();
        for id in &ids {
            self.mostrar_rol(r, id, true).await;
            let panel = r.paneles.borrow().get(id).cloned();
            let lectura = match panel {
                Some(p) => del_motor::lectura(id, p.leer(id, &self.spec_de(id)).await),
                None => sin_panel(id),
            };
            resultados.push(
                r.nucleo
                    .pedir(move |p| p.recapturar(rol, &lectura))
                    .await
                    .and_then(|x| x.map_err(|e| e.to_string()))
                    .unwrap_or_else(|e| (false, e)),
            );
        }
        let t: Vec<&str> = resultados.iter().map(|(_, m)| m.as_str()).collect();
        self.resultado(&t.join(" "), resultados.iter().any(|(ok, _)| !ok));
    }

    /// VER-008: el prompt del verificador otra vez en ese panel, en una conversación nueva, aunque la ronda ya
    /// esté en la redacción. La respuesta se toma con «Recapturar la verificación».
    async fn repetir_verificacion(&self, r: &Rc<Ronda>, id: String) {
        let nombre = provider_name(&id);
        let prompt = match r
            .nucleo
            .pedir(|p| p.armar_prompt_verificador())
            .await
            .and_then(|x| x.map_err(|e| e.to_string()))
        {
            Ok(t) => t,
            Err(e) => return self.resultado(&format!("No se armó el prompt: {e}."), true),
        };
        self.refrescar();
        let mut error = if self.mostrar_rol(r, &id, true).await {
            self.abrir_chat_nuevo(r, &id).await
        } else {
            Some("la página no se pudo abrir".into())
        };
        if error.is_none() {
            error = self
                .escribir_y_adjuntar(
                    r,
                    &id,
                    &prompt,
                    false,
                    None,
                    None,
                    "",
                    false,
                    Some("verificacion"),
                )
                .await;
        }
        match error {
            None => {
                if let Err(e) = r.nucleo.pedir(move |p| p.verificador_pegado(prompt)).await {
                    return self.resultado(
                        &format!(
                            "El prompt quedó pegado en {nombre}, pero no se pudo registrar: {e}"
                        ),
                        true,
                    );
                }
                self.resultado(&format!("Prompt del verificador pegado en {nombre}: actívale solo la búsqueda web y el razonamiento, envíalo y, cuando termine, usa «Ronda… → Recapturar la verificación»."), false);
            }
            Some(e) => self.resultado(&no_se_pego_en(&nombre, &e), true),
        }
    }

    /// INF-013 y D41: comprueba las URLs de los verificadores y arma la carpeta del informe en el hilo del
    /// núcleo, fuera del de la interfaz; al terminar abre la carpeta. Tras un error no se reintenta solo
    /// (ADR-0010 p.6): se vuelve a pedir el estado.
    pub(crate) async fn armar_informe(self: &Rc<Self>, r: &Rc<Ronda>) {
        // PART-037 (C2): sin elección de partes, primero se pregunta; «Guardar» sigue con el informe.
        if let Ok(Ok(None)) = r.nucleo.pedir(|p| p.partes_informe()).await {
            return self.dialogo_partes(r, true).await;
        }
        self.resultado("Comprobando las URLs y armando el informe…", false);
        self.refrescar();
        let res = r
            .nucleo
            .pedir(|p| {
                let http = verificacion::HttpSinCookies::nuevo();
                let armado = p.armar_informe(&http, &informe_pdf::PdfTypst);
                // Ya comprobadas para esta verificación: no vuelve a salir a la red, solo da la cuenta.
                let urls = if armado.ok {
                    p.comprobar_urls(&http).ok()
                } else {
                    None
                };
                (armado, urls)
            })
            .await;
        let (armado, urls) = match res {
            Ok(x) => x,
            Err(e) => return self.resultado(&e, true),
        };
        let cuenta = match urls.map(|u| u.urls).filter(|u| !u.is_empty()) {
            None => String::new(),
            Some(u) => format!(
                " URLs de los verificadores: responden {} de {}.",
                u.iter()
                    .filter(|h| h.entero("codigo").is_some_and(|c| (200..=299).contains(&c)))
                    .count(),
                u.len()
            ),
        };
        // Sin PDF el motor devuelve el .md: la carpeta es la suya.
        let carpeta = armado.ruta.as_ref().filter(|_| armado.ok).map(|ruta| {
            if ruta.is_dir() {
                ruta.clone()
            } else {
                ruta.parent().map(Path::to_path_buf).unwrap_or_default()
            }
        });
        self.resultado(&format!("{}{cuenta}", armado.mensaje), !armado.completo);
        if let Some(c) = carpeta {
            self.abrir_carpeta(&c);
        }
    }

    /// D41: la carpeta en el explorador. En -pruebaronda solo se anota (ninguna otra app se abre).
    fn abrir_carpeta(&self, carpeta: &Path) {
        if self.prueba_ronda {
            *self.carpeta_abierta.borrow_mut() = Some(carpeta.to_path_buf());
            return;
        }
        if let Err(e) = abrir_en_el_sistema(&carpeta.display().to_string()) {
            self.resultado(&e, true);
        }
    }

    // ---------------------------------------------------------------- mantenimiento del panel (DIA-001)

    async fn recargar(&self, r: &Rc<Ronda>, id: String) {
        let nombre = provider_name(&id);
        let panel = r.paneles.borrow().get(&id).cloned();
        let res = match panel {
            // La página existe pero su primera carga falló: si ahora carga bien, el aviso viejo se borra.
            Some(p) => p.reload().await.en_texto().map(|()| {
                r.falla_al_abrir.borrow_mut().remove(&id);
            }),
            // La primera carga no respondió a tiempo: se vuelve a abrir sin reiniciar la app.
            None => self.crear_panel_de(r, &id).await.map(|()| {
                r.falla_al_abrir.borrow_mut().remove(&id);
                self.ubicar_ronda();
            }),
        };
        match res {
            Ok(()) => self.resultado(&format!("Se recargó la página de {nombre}."), false),
            Err(e) => self.resultado(&format!("No se pudo recargar {nombre}: {e}"), true),
        }
    }

    /// DIA-001: lo que el script de página encontró, de solo lectura, en un archivo de la carpeta de datos; se
    /// abre su carpeta para mandarlo (D18).
    async fn diagnosticar(&self, r: &Rc<Ronda>, id: String) {
        let nombre = provider_name(&id);
        let panel = r.paneles.borrow().get(&id).cloned();
        let res = match panel {
            None => Err("el panel no está abierto".to_string()),
            Some(p) => p.diagnostico(&self.spec_de(&id)).await.en_texto(),
        }
        .and_then(|d| {
            let dir = self.datos.join("diagnosticos");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let ruta = dir.join(format!(
                "{id}-{}.json",
                crate::ahora_local().replace(' ', "-").replace(':', "")
            ));
            let v = chatcog::json::Value::Object(vec![
                (
                    "proveedor".into(),
                    chatcog::json::Value::Text(id.as_str().into()),
                ),
                (
                    "app".into(),
                    chatcog::json::Value::Text(env!("CARGO_PKG_VERSION").into()),
                ),
                ("diagnostico".into(), d),
            ]);
            let mut bytes = Vec::new();
            chatcog::json::write(&v, &mut bytes);
            // El motor da un código donde el archivo siempre dijo esto.
            let texto = String::from_utf8_lossy(&bytes)
                .replace("\"unreadable-src\"", "\"(src no legible)\"");
            std::fs::write(&ruta, texto).map_err(|e| e.to_string())?;
            Ok((dir, ruta))
        });
        match res {
            Ok((dir, ruta)) => {
                self.resultado(&format!("Diagnóstico de {nombre} guardado en {}. Mándalo junto con lo que pasó para que se corrijan los selectores.", ruta.display()), false);
                self.abrir_carpeta(&dir);
            }
            Err(e) => self.resultado(
                &format!("No se pudo hacer el diagnóstico de {nombre}: {e}"),
                true,
            ),
        }
    }

    fn dialogo_cerrar_sesion(&self, id: String) {
        let nombre = provider_name(&id);
        self.abrir_dialogo(
            &format!("Cerrar la sesión de {nombre}"),
            &format!("Se borra todo lo que el sitio de {nombre} guardó (la sesión, las cookies y sus datos) y su página vuelve a abrirse sin cuenta. Tu sesión de Google, la de los demás proveedores, las rondas y los informes no se tocan. Después puedes entrar con otra cuenta."),
            false,
            None,
            "Cerrar la sesión",
            Box::new(move |x, _, _| {
                x.en_accion(move |x, r| async move {
                    let nombre = provider_name(&id);
                    let panel = r.paneles.borrow().get(&id).cloned();
                    let i = r.ids().iter().position(|v| *v == id).unwrap_or(0);
                    let url = x.url_de(&id, i);
                    let res = match panel {
                        None => Err("el panel no está abierto".to_string()),
                        Some(p) => match p.borrar_sitio(&url).await {
                            Ok(_) => p.navigate(&url).await,
                            Err(e) => Err(e),
                        }
                        .en_texto(),
                    };
                    match res {
                        Ok(()) => x.resultado(&format!("Sesión de {nombre} cerrada. Entra con la cuenta que quieras en su página."), false),
                        Err(e) => x.resultado(&format!("No se pudo cerrar la sesión de {nombre}: {e}"), true),
                    }
                });
            }),
        );
    }

    /// D60: el perfil es uno para todos; las cuentas de Google que se agregan quedan para el «Continuar con
    /// Google» de cada proveedor.
    async fn agregar_cuenta_google(&self, r: &Rc<Ronda>, id: String) {
        let nombre = provider_name(&id);
        let panel = r.paneles.borrow().get(&id).cloned();
        let res = match panel {
            None => Err("el panel no está abierto".to_string()),
            Some(p) => p
                .navigate("https://accounts.google.com/AddSession")
                .await
                .en_texto(),
        };
        match res {
            Ok(()) => self.resultado(&format!("Entra con la otra cuenta de Google en este panel. Después usa «Cerrar la sesión de este panel…» para volver a {nombre} y, en «Continuar con Google», elige la cuenta."), false),
            Err(e) => self.resultado(&format!("No se pudo abrir el acceso de Google: {e}"), true),
        }
    }

    // ---------------------------------------------------------------- menús (D6, D7)

    /// Abre el menú que pidió un botón: «Más…» del panel, «Ronda…», «Más…» de la clase angosta o «Ver todos».
    pub fn abrir_menu(&self, cual: &str) {
        let Some(r) = self.ronda.borrow().clone() else {
            return;
        };
        let renglones = match cual {
            "panel" => [
                self.renglones_del_panel(&r),
                self.renglones_de_repegado(&r),
                self.renglones_de_mantenimiento(&r),
                self.renglones_de_correccion(&r),
            ]
            .concat(),
            "ronda" => self.renglones_de_la_ronda(&r),
            "angosta" => [
                self.renglones_del_panel(&r),
                self.renglones_de_repegado(&r),
                self.renglones_de_mantenimiento(&r),
                self.renglones_de_la_ronda(&r),
            ]
            .concat(),
            _ => self.renglones_de_paneles(&r),
        };
        let mut anterior: Option<String> = None;
        let mut filas = Vec::new();
        let mut acciones = Vec::new();
        for (grupo, texto_, motivo, accion) in renglones {
            let nuevo = anterior.as_deref() != Some(grupo.as_str());
            filas.push(Renglon {
                grupo: texto(if nuevo { &grupo } else { "" }),
                texto: texto(&texto_),
                motivo: texto(motivo.as_deref().unwrap_or("")),
            });
            acciones.push(motivo.is_none().then_some(accion));
            anterior = Some(grupo);
        }
        self.menu.set_vec(filas);
        *self.acciones_menu.borrow_mut() = acciones;
        self.ui.set_menu_abierto(true);
        self.ubicar_ronda();
    }

    /// Un renglón elegido: el menú ya se cerró en la ventana.
    pub fn menu_item(&self, i: i32) {
        self.ubicar_ronda();
        let accion = usize::try_from(i)
            .ok()
            .and_then(|i| self.acciones_menu.borrow().get(i).cloned().flatten());
        if let (Some(a), Some(x)) = (accion, self.yo().upgrade()) {
            a(&x);
        }
    }

    fn con_fase(&self, r: &Ronda) -> String {
        format!(
            "{} ({})",
            puerta::CAPTURAR_ESTE,
            ronda::nombre_de_etapa(r.vista.borrow().fase)
        )
    }

    fn renglones_del_panel(&self, r: &Rc<Ronda>) -> Vec<RenglonMenu> {
        let etapa = r.etapa.get();
        let visible = r.visible.borrow().clone();
        let vista = r.vista.borrow();
        let accion = vista.accion_visible;
        let grupo = match &visible {
            Some(v) => format!("Este panel: {}", provider_name(v)),
            None => "Este panel".into(),
        };
        let Some(v) = visible else {
            return Vec::new();
        };
        let sin_pagina = (!r.paneles.borrow().contains_key(&v))
            .then(|| "El panel no tiene su página abierta.".to_string());
        let id = v.clone();
        let capturar: AccionMenu = Rc::new(move |x: &Rc<Interfaz>| {
            let id = id.clone();
            x.en_accion(move |x, _| async move { x.capturar(vec![id]).await });
        });
        if !r.investigadores.contains(&v) {
            let su_etapa = r.roles.de_la_etapa(etapa).contains(&v.as_str());
            return vec![
                (
                    grupo.clone(),
                    PEGAR_PROMPT_AQUI.into(),
                    (accion != Some(PEGAR_PROMPT_AQUI)).then(|| {
                        "Solo en su etapa, cuando el panel está por pegar o el pegado falló."
                            .to_string()
                    }),
                    Rc::new(|x: &Rc<Interfaz>| {
                        x.en_accion(|x, r| async move { x.pegar_rol(&r, r.etapa.get()).await })
                    }),
                ),
                (
                    grupo,
                    self.con_fase(r),
                    (!su_etapa).then(|| {
                        "Solo en su etapa: fuera de ella, usa «Recapturar» del menú Ronda."
                            .to_string()
                    }),
                    capturar,
                ),
            ];
        }
        if etapa == "revision-pares" {
            let pegable = (accion != Some(PEGAR_REVISION_PARES_AQUI))
                .then(|| "Solo cuando el panel está por pegar o el pegado falló.".to_string());
            let pegar = |por_texto: bool, id: String| -> AccionMenu {
                Rc::new(move |x: &Rc<Interfaz>| {
                    let id = id.clone();
                    x.en_accion(move |x, r| async move {
                        x.clone()
                            .con_aviso_de_revision_pares(&r, vec![id], Some(por_texto))
                            .await
                    });
                })
            };
            let id = v.clone();
            return vec![
                (
                    grupo.clone(),
                    PEGAR_REVISION_PARES_AQUI.into(),
                    pegable.clone(),
                    pegar(false, v.clone()),
                ),
                (
                    grupo.clone(),
                    PEGAR_REVISION_PARES_TEXTO.into(),
                    pegable.clone(),
                    pegar(true, v.clone()),
                ),
                (
                    grupo.clone(),
                    USAR_ANTERIOR.into(),
                    pegable.map(|_| "Solo cuando el panel todavía no operó en esta ronda.".into()),
                    Rc::new(move |x: &Rc<Interfaz>| {
                        let id = id.clone();
                        x.en_accion(move |x, r| async move {
                            x.usar_revision_pares_anterior(&r, id).await
                        });
                    }),
                ),
                (grupo, self.con_fase(r), sin_pagina, capturar),
            ];
        }
        // También «pegado»: duplicar no se puede, escribir se niega si el compositor tiene texto.
        let estado = vista.estados.get(&v).copied().unwrap_or("por-pegar");
        let id = v.clone();
        vec![
            (
                grupo.clone(),
                puerta::PEGAR_AQUI.into(),
                (accion != Some(puerta::PEGAR_AQUI) && estado != "pegado").then(|| {
                    "Solo cuando el panel está por pegar, pegado sin enviar o el pegado falló."
                        .to_string()
                }),
                Rc::new(move |x: &Rc<Interfaz>| {
                    let id = id.clone();
                    x.en_accion(move |x, _| async move { x.pegar_en_este(id).await });
                }),
            ),
            (grupo, self.con_fase(r), sin_pagina, capturar),
        ]
    }

    // ---------------------------------------------------------------- volver a pegar (PART-032)

    /// Los paneles que la etapa actual pega.
    fn paneles_de_la_etapa(r: &Ronda) -> Vec<String> {
        match r.etapa.get() {
            "investigacion" | "revision-pares" => r.investigadores.clone(),
            e @ ("integracion" | "verificacion" | "redaccion") => r
                .roles
                .de_la_etapa(e)
                .into_iter()
                .map(String::from)
                .collect(),
            _ => Vec::new(),
        }
    }

    /// El grupo «Volver a pegar» de los menús «Más…».
    fn renglones_de_repegado(&self, r: &Rc<Ronda>) -> Vec<RenglonMenu> {
        let grupo = "Volver a pegar".to_string();
        let de_etapa = Self::paneles_de_la_etapa(r);
        let visible = r.visible.borrow().clone().filter(|v| de_etapa.contains(v));
        let id = visible.clone();
        let mut renglones: Vec<RenglonMenu> = vec![
            (
                grupo.clone(),
                "Volver a pegar en este panel…".into(),
                visible.is_none().then(|| {
                    "Solo en un panel de la etapa actual. Para una etapa ya cerrada, usa «Corregir…»."
                        .to_string()
                }),
                Rc::new(move |x: &Rc<Interfaz>| {
                    if let Some(id) = &id {
                        x.dialogo_repegar(vec![id.clone()], true);
                    }
                }),
            ),
            (
                grupo.clone(),
                "Volver a pegar toda la etapa…".into(),
                de_etapa
                    .is_empty()
                    .then(|| "Solo en una etapa que tiene algo que pegar.".to_string()),
                Rc::new(move |x: &Rc<Interfaz>| x.dialogo_repegar(de_etapa.clone(), false)),
            ),
        ];
        // PART-040 (E): solo en la revisión de pares y solo si va con archivo.
        if r.etapa.get() == "revision-pares" && !r.revision_pares_por_texto.get() {
            let id = visible.clone();
            renglones.push((
                grupo,
                "Abrir la carpeta del archivo adjunto".into(),
                visible
                    .is_none()
                    .then(|| "Solo en un panel de la revisión de pares.".to_string()),
                Rc::new(move |x: &Rc<Interfaz>| {
                    if let Some(id) = id.clone() {
                        x.en_accion(move |x, r| async move {
                            x.abrir_carpeta_del_adjunto(&r, &id).await
                        });
                    }
                }),
            ));
        }
        renglones
    }

    /// La ventana de «Volver a pegar»: lo que se va a hacer y lo que pasa con las respuestas ya enviadas.
    fn dialogo_repegar(&self, ids: Vec<String>, un_panel: bool) {
        let Some(r) = self.ronda.borrow().clone() else {
            return;
        };
        let etapa = ronda::nombre_de_etapa(r.etapa.get());
        let estados = r.vista.borrow().estados.clone();
        let estado = |id: &String| estados.get(id).copied().unwrap_or("por-pegar");
        let pegados: Vec<String> = ids
            .iter()
            .filter(|i| estado(i) == "pegado")
            .map(|i| provider_name(i))
            .collect();
        let capturada = ids.iter().any(|i| estado(i) == "capturado");
        let nombres: Vec<String> = ids.iter().map(|i| provider_name(i)).collect();
        let n = nombres.first().cloned().unwrap_or_default();
        let (titulo, mut cuerpo) = if un_panel {
            (
                format!("Volver a pegar en {n}"),
                format!(
                    "Se abre una conversación nueva en {n} y se pega lo mismo que pide la etapa {etapa}. No se envía nada: después pulsas «Enviar a todos», como siempre."
                ),
            )
        } else {
            (
                format!("Volver a pegar la etapa {etapa}"),
                format!(
                    "Se abre una conversación nueva en {} y se pega lo mismo que pide la etapa. No se envía nada: después pulsas «Enviar a todos», como siempre.",
                    ronda::lista_con_y(&nombres)
                ),
            )
        };
        // PART-059 (T6): la app no sabe si se envió; avisa por lo pegado.
        if !pegados.is_empty() {
            cuerpo.push_str("\n\n");
            cuerpo.push_str(&if un_panel {
                format!("{n} ya tenía pegada esta etapa. Si la enviaste y respondió, esa respuesta queda en el historial de {n}, pero no entra en la ronda.")
            } else {
                format!("Ya tenían pegada esta etapa: {}. Si la enviaste y respondieron, esas respuestas quedan en el historial de cada proveedor, pero no entran en la ronda.", ronda::lista_con_y(&pegados))
            });
        }
        if capturada {
            cuerpo.push_str("\n\n");
            cuerpo.push_str(if un_panel {
                "La respuesta que ya capturaste queda en el registro. Si envías y vuelves a capturar, el informe usa la última."
            } else {
                "Las respuestas ya capturadas quedan en el registro. Si envías y vuelves a capturar, el informe usa la última."
            });
        }
        self.abrir_dialogo(
            &titulo,
            &cuerpo,
            false,
            None,
            "Volver a pegar",
            Box::new(move |x, _, _| {
                let ids = ids.clone();
                x.en_accion(move |x, r| async move { x.volver_a_pegar(&r, ids).await });
            }),
        );
        self.ui.set_dialogo_foco_en_cancelar(!pegados.is_empty());
    }

    /// Olvida lo que se recordaba del pegado anterior de esos paneles, abre una conversación nueva en cada uno
    /// y pega lo que la etapa pega. Nunca envía; un panel que falla no detiene a los demás.
    async fn volver_a_pegar(&self, r: &Rc<Ronda>, ids: Vec<String>) {
        let etapa = r.etapa.get();
        for id in &ids {
            r.pegados.borrow_mut().remove(id);
            r.pulsados.borrow_mut().remove(id);
            r.falla_envio.borrow_mut().remove(id);
            r.falla_revision_pares.borrow_mut().remove(id);
            r.falla_rol.borrow_mut().remove(id);
        }
        let olvidar = ids.clone();
        if let Err(e) = r
            .nucleo
            .pedir(move |p| {
                for id in &olvidar {
                    p.olvidar_pegado(etapa, Some(id));
                }
            })
            .await
        {
            return self.resultado(&format!("No se pudo preparar el nuevo pegado: {e}"), true);
        }
        let mut fallos: Vec<(String, String)> = Vec::new();
        if etapa == "investigacion" || etapa == "revision-pares" {
            let pregunta = if etapa == "investigacion" {
                match r
                    .nucleo
                    .pedir(|p| p.pregunta_de_la_ronda())
                    .await
                    .and_then(|x| x.map_err(|e| e.to_string()))
                {
                    Ok(Some(t)) => Some(t),
                    Ok(None) => {
                        return self.resultado("Esta ronda no tiene una pregunta que pegar.", true);
                    }
                    Err(e) => return self.resultado(&e, true),
                }
            } else {
                None
            };
            for id in &ids {
                self.resultado(
                    &format!("Pegando otra vez en {}…", provider_name(id)),
                    false,
                );
                self.seleccionar(id);
                self.refrescar();
                let error = match self.abrir_chat_nuevo(r, id).await {
                    Some(e) => Some(e),
                    None => match &pregunta {
                        Some(t) => match self.escribir_en(r, id, t).await {
                            Err(e) => Some(e),
                            Ok(()) => {
                                self.anotar_pegado_en_el_registro(
                                    r,
                                    id,
                                    t,
                                    None,
                                    true,
                                    Vec::new(),
                                    Vec::new(),
                                )
                                .await
                            }
                        },
                        None => {
                            let e = self
                                .pegar_revision_pares(r, id, r.revision_pares_por_texto.get(), true)
                                .await;
                            if let Some(e) = &e {
                                r.falla_revision_pares
                                    .borrow_mut()
                                    .insert(id.clone(), e.clone());
                            }
                            e
                        }
                    },
                };
                if let Some(e) = error {
                    fallos.push((id.clone(), e));
                }
            }
        } else {
            // Falso: la ventana del archivo grande quedó abierta o el prompt no se armó, y ya lo dijeron.
            if !self.pegar_rol_de(r, etapa, Some(ids.clone()), true).await {
                return;
            }
            for id in &ids {
                if let Some(e) = r.falla_rol.borrow().get(id) {
                    fallos.push((id.clone(), e.clone()));
                }
            }
        }
        let ok: Vec<String> = ids
            .iter()
            .filter(|i| !fallos.iter().any(|(f, _)| f == *i))
            .map(|i| provider_name(i))
            .collect();
        let mut t: Vec<String> = fallos
            .iter()
            .map(|(id, e)| no_se_pego_en(&provider_name(id), e))
            .collect();
        if !ok.is_empty() {
            t.push(format!(
                "Pegado otra vez en {}. Revísalo y envíalo.",
                ronda::lista_con_y(&ok)
            ));
        }
        self.resultado(&t.join(" "), !fallos.is_empty());
    }

    /// Recargar, el diagnóstico y cerrar la sesión: de emergencia, en cualquier etapa (D6).
    fn renglones_de_mantenimiento(&self, r: &Rc<Ronda>) -> Vec<RenglonMenu> {
        let Some(v) = r.visible.borrow().clone() else {
            return Vec::new();
        };
        let grupo = format!("Este panel: {}", provider_name(&v));
        let sin_pagina = (!r.paneles.borrow().contains_key(&v))
            .then(|| "El panel no tiene su página abierta.".to_string());
        let con = |f: fn(Rc<Interfaz>, Rc<Ronda>, String) -> AccionFutura| -> AccionMenu {
            let id = v.clone();
            Rc::new(move |x: &Rc<Interfaz>| {
                let id = id.clone();
                x.en_accion(move |x, r| f(x, r, id));
            })
        };
        let id = v.clone();
        vec![
            (
                grupo.clone(),
                "Recargar la página".into(),
                None,
                con(|x, r, id| Box::pin(async move { x.recargar(&r, id).await })),
            ),
            (
                grupo.clone(),
                "Diagnóstico de selectores".into(),
                sin_pagina.clone(),
                con(|x, r, id| Box::pin(async move { x.diagnosticar(&r, id).await })),
            ),
            (
                grupo.clone(),
                "Cerrar la sesión de este panel…".into(),
                sin_pagina.clone(),
                Rc::new(move |x: &Rc<Interfaz>| x.dialogo_cerrar_sesion(id.clone())),
            ),
            (
                grupo,
                "Agregar una cuenta de Google".into(),
                sin_pagina,
                con(|x, r, id| Box::pin(async move { x.agregar_cuenta_google(&r, id).await })),
            ),
        ]
    }

    /// Volver a una fase ya cerrada: el registro no se reescribe, se copia a una ronda nueva y ahí se corrige.
    fn renglones_de_correccion(&self, r: &Rc<Ronda>) -> Vec<RenglonMenu> {
        let etapa = r.etapa.get();
        let tras_investigacion = etapa != "pregunta" && etapa != "investigacion";
        let tras_revision_pares = tras_investigacion && etapa != "revision-pares";
        let visible = r.visible.borrow().clone();
        let grupo = "Corregir".to_string();
        let repetir = match &visible {
            Some(v) if r.roles.verificadores().contains(&v.as_str()) => (etapa != "verificacion"
                && etapa != "redaccion")
                .then(|| "Solo en la verificación o la redacción.".to_string()),
            _ => Some("Solo en el panel de un verificador.".to_string()),
        };
        let id = visible.unwrap_or_default();
        vec![
            (
                grupo.clone(),
                "Corregir la investigación…".into(),
                (!tras_investigacion)
                    .then(|| "Solo cuando la investigación ya se cerró.".to_string()),
                Rc::new(|x: &Rc<Interfaz>| {
                    x.dialogo_ronda_copiada("Corregir la investigación", "Se abre una ronda nueva con la misma pregunta y las respuestas copiadas; la ronda actual queda intacta. Antes de pegar la revisión de pares, usa «Capturar este panel (Investigación)» en los paneles que quieras corregir: gana la última captura.")
                }),
            ),
            (
                grupo.clone(),
                "Repetir la verificación de este panel".into(),
                repetir,
                Rc::new(move |x: &Rc<Interfaz>| {
                    let id = id.clone();
                    x.en_accion(move |x, r| async move { x.repetir_verificacion(&r, id).await });
                }),
            ),
            (
                grupo,
                "Corregir la revisión de pares…".into(),
                (!tras_revision_pares)
                    .then(|| "Solo cuando la revisión de pares ya se cerró.".to_string()),
                Rc::new(|x: &Rc<Interfaz>| {
                    x.dialogo_ronda_copiada("Corregir la revisión de pares", "Se abre una ronda nueva con la misma pregunta y las respuestas copiadas; la ronda actual queda intacta. Pega la revisión de pares solo en los paneles que quieras corregir; en los demás, «Usar su revisión de pares anterior».")
                }),
            ),
        ]
    }

    fn renglones_de_la_ronda(&self, r: &Rc<Ronda>) -> Vec<RenglonMenu> {
        let vista = r.vista.borrow();
        let grupo = "Ronda".to_string();
        let sin_ronda = vista.sin_ronda;
        let ocultar = !r.roles_mostrados.borrow().is_empty() && !r.investigadores_cerrados.get();
        let recapturar = |rol: &'static str| -> AccionMenu {
            Rc::new(move |x: &Rc<Interfaz>| {
                x.en_accion(move |x, r| async move { x.recapturar(&r, rol).await })
            })
        };
        vec![
            (
                grupo.clone(),
                "Recapturar el informe del integrador".into(),
                vista.sin_informe.then(|| {
                    "Solo cuando la ronda ya tiene un informe del integrador.".to_string()
                }),
                recapturar("integrador"),
            ),
            (
                grupo.clone(),
                "Recapturar la verificación".into(),
                vista
                    .sin_verificacion
                    .then(|| "Solo cuando la ronda ya tiene una verificación.".to_string()),
                recapturar("verificador"),
            ),
            if ocultar {
                (
                    grupo.clone(),
                    "Ocultar los paneles de los operadores".into(),
                    None,
                    Rc::new(|x: &Rc<Interfaz>| {
                        if let Some(r) = x.ronda.borrow().clone() {
                            x.sacar_roles(&r);
                            x.refrescar();
                        }
                    }),
                )
            } else {
                (
                    grupo.clone(),
                    "Mostrar los paneles de los operadores".into(),
                    None,
                    Rc::new(|x: &Rc<Interfaz>| {
                        if let Some(r) = x.ronda.borrow().clone() {
                            x.mostrar_roles(&r, true);
                        }
                    }),
                )
            },
            (
                grupo.clone(),
                "Capturar lo que ya está en los paneles".into(),
                (!sin_ronda).then(|| "Ya hay una ronda abierta: usa «Capturar todos».".to_string()),
                Rc::new(|x: &Rc<Interfaz>| {
                    x.en_accion(|x, r| async move { x.capturar(r.investigadores.clone()).await })
                }),
            ),
            (
                grupo.clone(),
                "Declarar la pregunta de esta ronda".into(),
                (vista.accion_paso != "declarar-pregunta").then(|| {
                    "Solo cuando se capturó sin pegar la pregunta con la app.".to_string()
                }),
                Rc::new(|x: &Rc<Interfaz>| x.dialogo_declarar()),
            ),
            (
                grupo.clone(),
                "Ronda nueva con las respuestas copiadas".into(),
                sin_ronda.then(|| "No hay una ronda abierta.".to_string()),
                Rc::new(|x: &Rc<Interfaz>| {
                    x.dialogo_ronda_copiada("Ronda nueva con las respuestas copiadas", "Se abre una ronda nueva con la misma pregunta y la última respuesta de cada investigador, copiadas. La ronda actual queda intacta. Después puedes recapturar lo que quieras corregir, y los investigadores que leen exactamente lo mismo pueden usar su revisión de pares anterior.")
                }),
            ),
            (
                grupo.clone(),
                "Partes del informe…".into(),
                if sin_ronda {
                    Some("No hay una ronda abierta.".to_string())
                } else if vista.accion_paso == "abrir-carpeta" {
                    Some("El informe de esta ronda ya se armó.".to_string())
                } else {
                    None
                },
                Rc::new(|x: &Rc<Interfaz>| {
                    let x = x.clone();
                    let _ = slint::spawn_local(async move {
                        let r = x.ronda.borrow().clone();
                        if let Some(r) = r {
                            x.dialogo_partes(&r, false).await;
                        }
                    });
                }),
            ),
            (
                grupo,
                "Abandonar la ronda".into(),
                sin_ronda.then(|| "No hay una ronda abierta.".to_string()),
                Rc::new(|x: &Rc<Interfaz>| x.dialogo_abandonar()),
            ),
        ]
    }

    fn renglones_de_paneles(&self, r: &Rc<Ronda>) -> Vec<RenglonMenu> {
        let vista = r.vista.borrow();
        r.en_la_vista()
            .into_iter()
            .map(|id| {
                let estado = vista.estados.get(&id).copied().unwrap_or("por-pegar");
                let palabra = ronda::icono_y_palabra(estado).1;
                let t = format!("{} · {palabra}", provider_name(&id));
                let accion: AccionMenu = Rc::new(move |x: &Rc<Interfaz>| x.seleccionar(&id));
                ("Paneles".to_string(), t, None, accion)
            })
            .collect()
    }

    // ---------------------------------------------------------------- diálogo (IFZ-024)

    /// Un aviso o una pregunta antes de un paso: la página se aparta mientras está abierto.
    fn abrir_dialogo(
        &self,
        titulo: &str,
        texto_: &str,
        con_campo: bool,
        casilla: Option<&str>,
        aceptar: &str,
        accion: Accion,
    ) {
        let ui = &self.ui;
        ui.set_dialogo_titulo(texto(titulo));
        ui.set_dialogo_texto(texto(texto_));
        ui.set_dialogo_con_campo(con_campo);
        ui.set_dialogo_campo(SharedString::new());
        ui.set_dialogo_casilla_texto(texto(casilla.unwrap_or("")));
        ui.set_dialogo_casilla(false);
        self.casillas.set_vec(Vec::new());
        ui.set_dialogo_casillas(modelo(&self.casillas));
        ui.set_dialogo_guarda_al_cerrar(false);
        ui.set_dialogo_aceptar_texto(texto(aceptar));
        ui.set_dialogo_cancelar_texto("Cancelar".into());
        ui.set_dialogo_foco_en_cancelar(false);
        ui.set_capa_cual(SharedString::new());
        *self.al_aceptar.borrow_mut() = Some(accion);
        ui.set_capa_abierta(true);
        self.ubicar_ronda();
    }

    /// PART-027 (D44): la ventana de una versión nueva hallada con «Buscar actualizaciones». El foco inicial y
    /// Esc van a «Más tarde»: actualizar cierra la app, y eso solo pasa si la persona lo pide.
    pub fn dialogo_version_nueva(&self, nueva: &str) {
        if self.ui.get_capa_abierta() {
            return actualizador::ofrecer(&self.ui, nueva);
        }
        let nueva = nueva.to_string();
        self.abrir_dialogo(
            act::TITULO_VERSION_NUEVA,
            &act::cuerpo_version_nueva(&nueva, env!("CARGO_PKG_VERSION")),
            false,
            None,
            act::BOTON_ACTUALIZAR_AHORA,
            Box::new(move |x, _, _| actualizador::actualizar_ahora(&x.ui, &nueva)),
        );
        self.ui
            .set_dialogo_cancelar_texto(act::BOTON_MAS_TARDE.into());
        self.ui.set_dialogo_foco_en_cancelar(true);
    }

    /// PART-037 (C2): el diálogo de las partes del informe. Cerrarlo, con Esc o tocando el fondo, también guarda lo
    /// marcado; si no se cambia nada, queda solo el informe final. `armar`: seguir armando el informe al guardar.
    async fn dialogo_partes(self: &Rc<Self>, r: &Rc<Ronda>, armar: bool) {
        if self.ui.get_capa_abierta() {
            return;
        }
        let previas = match r.nucleo.pedir(|p| p.partes_informe()).await {
            Ok(Ok(v)) => v.unwrap_or_default(),
            Ok(Err(e)) => return self.resultado(&e.to_string(), true),
            Err(e) => return self.resultado(&e, true),
        };
        let marcada = |k: &str| previas.iter().any(|p| p == k);
        self.abrir_dialogo(
            "¿Qué partes deseas conservar en tu informe final?",
            "El registro guarda todo; esto solo decide qué va en la carpeta del informe. Puedes cambiarlo en «Ronda…» → «Partes del informe…» hasta armar el informe. Si cierras esta ventana, queda solo el informe final.",
            false,
            None,
            "Guardar",
            Box::new(move |x, _, _| {
                let claves: Vec<&'static str> = (0..PARTES_DEL_INFORME.len())
                    .filter(|i| x.casillas.row_data(*i).is_some_and(|c| c.marcada))
                    .map(|i| PARTES_DEL_INFORME[i].0)
                    .collect();
                x.en_accion(move |x, r| async move {
                    let guardado = r
                        .nucleo
                        .pedir(move |p| p.registrar_partes_informe(&claves))
                        .await
                        .and_then(|v| v.map_err(|e| e.to_string()));
                    match guardado {
                        Err(e) => x.resultado(&format!("No se pudieron guardar las partes del informe: {e}"), true),
                        Ok(()) if armar => x.armar_informe(&r).await,
                        Ok(()) => {}
                    }
                });
            }),
        );
        let mut filas: Vec<CasillaDialogo> = PARTES_DEL_INFORME
            .iter()
            .map(|(k, t)| CasillaDialogo {
                texto: texto(t),
                marcada: marcada(k),
                fija: false,
            })
            .collect();
        filas.push(CasillaDialogo {
            texto: "Informe final (siempre va)".into(),
            marcada: true,
            fija: true,
        });
        self.casillas.set_vec(filas);
        self.ui.set_dialogo_guarda_al_cerrar(true);
    }

    pub fn casilla_cambio(&self, i: i32, v: bool) {
        if let Some(mut c) = self.casillas.row_data(i as usize) {
            c.marcada = v;
            self.casillas.set_row_data(i as usize, c);
        }
    }

    /// «Cancelar», el fondo o el cierre tras aceptar: un diálogo cerrado no deja su acción para el siguiente.
    pub fn cerrar_capa(&self) {
        *self.al_aceptar.borrow_mut() = None;
        self.ui.set_capa_abierta(false);
        self.ubicar_ronda();
    }

    pub fn aceptar_dialogo(&self) {
        let accion = self.al_aceptar.borrow_mut().take();
        let campo = self.ui.get_dialogo_campo().to_string();
        let casilla = self.ui.get_dialogo_casilla();
        self.cerrar_capa();
        if let (Some(a), Some(x)) = (accion, self.yo().upgrade()) {
            a(&x, campo, casilla);
        }
    }
}

/// PART-037 (C2): las casillas del diálogo de las partes, con su clave en el hecho «partes-informe».
const PARTES_DEL_INFORME: [(&str, &str); 4] = [
    (
        "investigacion",
        "Investigación inicial (las respuestas de los investigadores)",
    ),
    (
        "revision-pares",
        "Revisión de pares (la revisión de cada investigador)",
    ),
    ("integracion", "Integración y tabla de hallazgos"),
    ("verificaciones", "Verificaciones"),
];

/// CAP-014: una vuelta cada 1500 ms mientras la Ronda está a la vista (PantallaRonda.Sondear). El estado solo
/// avisa: nunca captura (INV-CAP-002).
async fn sondear(yo: Weak<Interfaz>, r: Rc<Ronda>) {
    let mut estados = HashMap::new();
    loop {
        let Some(x) = yo.upgrade() else { return };
        // Una ronda armada de nuevo trae su propio sondeo.
        if !x.ronda.borrow().as_ref().is_some_and(|v| Rc::ptr_eq(v, &r)) {
            return;
        }
        if x.ui.get_seccion() == "ronda" {
            let vivos: Vec<(String, Rc<Panel>, String)> = r
                .paneles
                .borrow()
                .iter()
                .map(|(id, p)| (id.clone(), p.clone(), x.spec_de(id)))
                .collect();
            drop(x);
            let lista: Vec<(&str, &Panel, &str)> = vivos
                .iter()
                .map(|(id, p, s)| (id.as_str(), &**p, s.as_str()))
                .collect();
            chatcog::sondear(&lista, &mut estados).await;
            *r.pagina.borrow_mut() = estados.clone();
            let cayo = vivos.iter().any(|(_, p, _)| p.browser_gone());
            let Some(x) = yo.upgrade() else { return };
            // Revisión PART-016: con una acción en curso se espera a que termine; la marca de caída sigue.
            if cayo && !r.ocupado.get() {
                x.reabrir_paneles(&r);
                estados.clear();
            }
            x.refrescar();
        } else {
            drop(x);
        }
        if chatcog::sleep(chatcog::POLL_EVERY).await.is_err() {
            eprintln!("El reloj de los paneles se detuvo: el sondeo de estado se corta.");
            return;
        }
    }
}

/// La lectura de un panel que no está abierto (PantallaRonda.Leer).
fn sin_panel(id: &str) -> Lectura {
    Lectura {
        id: id.into(),
        generating: Some(false),
        error: Some("el panel no está abierto".into()),
        ..Default::default()
    }
}

/// «1.234»: el separador de miles de la Unity (InvariantCulture con «.»).
fn con_miles(n: usize) -> String {
    let d = n.to_string();
    let mut s = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i).is_multiple_of(3) {
            s.push('.');
        }
        s.push(c);
    }
    s
}

/// El resultado de una captura: cuánto trajo cada uno, los que fallaron y el aviso de la Puerta. Es problema
/// si alguno falló o si el aviso empieza con la señal de advertencia (U+26A0).
fn texto_de_captura(filas: &[(String, usize, bool)], aviso: &str) -> (String, bool) {
    let fallidas: Vec<&str> = filas.iter().filter(|f| f.2).map(|f| f.0.as_str()).collect();
    let largos: Vec<String> = filas
        .iter()
        .filter(|f| !fallidas.contains(&f.0.as_str()))
        .map(|f| format!("{} {}", f.0, con_miles(f.1)))
        .collect();
    let mut t = format!(
        "Capturados {} de {}",
        filas.len() - fallidas.len(),
        filas.len()
    );
    if largos.is_empty() {
        t.push('.');
    } else {
        t.push_str(&format!(" ({} caracteres).", largos.join(" · ")));
    }
    if !fallidas.is_empty() {
        t.push_str(&format!(" Con problema: {}.", fallidas.join(", ")));
    }
    if !aviso.is_empty() {
        t.push(' ');
        t.push_str(aviso);
    }
    (t, !fallidas.is_empty() || aviso.starts_with('\u{26A0}'))
}

/// PART-059 (AC4): la captura de la página a 1/6 de su ancho y de su alto; None si el PNG no se puede leer.
fn reducir_captura(png: &[u8]) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let completa = slint::Image::load_from_data(png, Some("png"))
        .ok()?
        .to_rgba8()?;
    let (ancho, alto) = (completa.width() as usize, completa.height() as usize);
    Some(un_sexto(completa.as_slice(), ancho, alto))
}

/// Cada punto es el promedio de su bloque de 6×6 (el último bloque, si sobra, con lo que haya).
fn un_sexto(px: &[Rgba8Pixel], ancho: usize, alto: usize) -> SharedPixelBuffer<Rgba8Pixel> {
    const F: usize = 6;
    let (w, h) = ((ancho / F).max(1), (alto / F).max(1));
    let mut out = SharedPixelBuffer::<Rgba8Pixel>::new(w as u32, h as u32);
    for (i, d) in out.make_mut_slice().iter_mut().enumerate() {
        let (x0, y0) = ((i % w) * F, (i / w) * F);
        let (mut s, mut n) = ([0u32; 3], 0u32);
        for y in y0..(y0 + F).min(alto) {
            for p in &px[y * ancho + x0.min(ancho)..y * ancho + (x0 + F).min(ancho)] {
                s[0] += u32::from(p.r);
                s[1] += u32::from(p.g);
                s[2] += u32::from(p.b);
                n += 1;
            }
        }
        let m = |c: u32| (c / n.max(1)) as u8;
        *d = Rgba8Pixel::new(m(s[0]), m(s[1]), m(s[2]), 255);
    }
    out
}

/// Aparta una página fuera de la ventana con su tamaño (Configuracion.Ocultar).
fn apartar(p: &Panel) -> Result<(), String> {
    let (x, _, ancho, alto) = p.real_rect();
    if x < 0 {
        return Ok(());
    }
    let (ancho, alto) = (
        if ancho > 0 { f64::from(ancho) } else { 1000.0 },
        if alto > 0 { f64::from(alto) } else { 700.0 },
    );
    p.move_out(ancho, alto).en_texto()
}

/// PantallaRonda.Refrescar: la etapa, el paso, los contadores y las filas, todo de la Puerta.
/// ESC-015: el título y la indicación de la ventana de cada etapa que envía; None en las que no envían.
pub(crate) fn confirmacion_de_envio(etapa: &str) -> Option<(&'static str, &'static str)> {
    Some(match etapa {
        "investigacion" => (
            "Antes de enviar la pregunta",
            "En cada panel debe estar activada la búsqueda web o la investigación profunda del proveedor.",
        ),
        "revision-pares" => (
            "Antes de enviar la revisión de pares",
            "En cada panel deben estar activados la búsqueda web y el razonamiento si el proveedor lo tiene, no la investigación profunda. Si va con archivo, debe verse adjunto.",
        ),
        "integracion" => (
            "Antes de enviar al integrador",
            "En el panel del integrador debe estar activado el razonamiento si el proveedor lo tiene, sin búsqueda web.",
        ),
        "verificacion" => (
            "Antes de enviar a los verificadores",
            "En el panel de cada verificador deben estar activados la búsqueda web y el razonamiento, no la investigación profunda.",
        ),
        "redaccion" => (
            "Antes de enviar al redactor",
            "En el panel del redactor debe estar activado el razonamiento si el proveedor lo tiene, sin búsqueda web. Si va con archivo, debe verse adjunto.",
        ),
        _ => return None,
    })
}

/// ESC-016 y ESC-017: lo que dice la cabecera de un panel que «Enviar a todos» no envió.
pub(crate) fn texto_de_envio(estado: &str) -> Option<&'static str> {
    Some(match estado {
        "compositor-distinto" => {
            "el texto del compositor cambió desde que se pegó: no se envía. Envíalo a mano o vuelve a pegar."
        }
        "compositor-vacio" => "el compositor está vacío: no hay nada que enviar.",
        "ya-enviado" => {
            "este panel ya tiene un mensaje enviado en esta etapa: no se vuelve a enviar."
        }
        "sin-boton" => "no se encontró el botón de enviar de este proveedor: envíalo a mano.",
        "boton-desactivado" => {
            "el botón de enviar está desactivado: revisa el panel y envíalo a mano."
        }
        "sin-comprobar" => {
            "se pulsó enviar, pero no se pudo comprobar que salió: míralo en el panel antes de volver a enviar."
        }
        _ => return None,
    })
}

fn mostrar_ronda(
    ui: &Ventana,
    filas: &VecModel<Fila>,
    r: &Ronda,
    ids: &[String],
    paso: &Paso,
    estados: &[&'static str],
    situacion: &Situacion,
) {
    let estado_de = |id: &str| {
        ids.iter()
            .position(|x| x == id)
            .map_or("por-pegar", |i| estados[i])
    };
    let actual = ronda::ETAPAS
        .iter()
        .position(|e| *e == paso.etapa)
        .unwrap_or(0);
    ui.set_etapa_actual(actual as i32);
    ui.set_etapa_pregunta(paso.etapa == "pregunta");
    ui.set_enviar_visible(confirmacion_de_envio(paso.etapa).is_some());
    ui.set_barra_titulo(texto(&ronda::titulo_de_etapa(paso.etapa)));
    let de_investigadores: Vec<&str> = r.investigadores.iter().map(|id| estado_de(id)).collect();
    // PART-059 (T2 y T3): solo lo que la app sabe; {p} cuenta pegados y capturados.
    let pegados = de_investigadores.iter().filter(|e| **e == "pegado").count();
    let capturados = de_investigadores
        .iter()
        .filter(|e| **e == "capturado")
        .count();
    let del_paso = r.roles.de_la_etapa(paso.etapa);
    let paneles = r.paneles.borrow();
    // PART-059 (AC2): con un verificador ya capturado, el paso captura a los demás pegados.
    let rol_listo = !del_paso.is_empty()
        && del_paso.iter().all(|id| {
            paneles.contains_key(*id)
                && matches!(estado_de(id), "pegado" | "con-problema" | "capturado")
        })
        && del_paso.iter().any(|id| estado_de(id) != "capturado");
    let (texto_paso, habilitado) = puerta::texto_del_paso(paso, pegados, rol_listo);
    ui.set_paso_texto(texto(&texto_paso));
    ui.set_paso_habilitado(habilitado);
    ui.set_ocupado(r.ocupado.get());
    ui.set_frase(texto(paso.recordatorio));
    let n = r.investigadores.len();
    let investigacion = paso.etapa == "investigacion";
    ui.set_contadores(texto(&if investigacion {
        format!(
            "Pegados {} de {n} · Capturados {capturados} de {n}",
            pegados + capturados
        )
    } else {
        String::new()
    }));
    ui.set_contadores_angosta(texto(&if investigacion {
        format!(
            "{} de {n} pegados · {capturados} capturados",
            pegados + capturados
        )
    } else {
        String::new()
    }));
    let visible = r.visible.borrow().clone();
    for i in 0..filas.row_count() {
        let Some(mut f) = filas.row_data(i) else {
            continue;
        };
        let (icono, palabra) = ronda::icono_y_palabra(estado_de(&f.id));
        if f.rol {
            // Los roles en la lista solo mientras están en el recorrido (D42), con su función y su estado.
            f.visible = r
                .roles_mostrados
                .borrow()
                .iter()
                .any(|x| *x == f.id.as_str());
            let funcion = r.funciones.iter().find(|(id, _)| *id == f.id.as_str());
            // Fuera del recorrido, solo la función: el estado es de su etapa (PruebaInterfaz.cs:202).
            f.estado = texto(&match funcion {
                Some((_, func)) if f.visible => format!("{func} · {palabra}"),
                Some((_, func)) => func.to_string(),
                None => palabra.to_string(),
            });
        } else {
            // PAN-004: en la segunda parte las páginas de los investigadores se cierran y su lista también.
            f.visible = !r.investigadores_cerrados.get();
            f.estado = texto(palabra);
        }
        // PART-039 (E, D61): el zoom, solo si no es el 100 %, va en el estado de la fila del panel al frente.
        if visible.as_deref() == Some(f.id.as_str()) {
            let z = r.pagina.borrow().get(f.id.as_str()).and_then(|e| e.zoom);
            f.estado = texto(&format!("{}{}", f.estado, sufijo_zoom(z)));
        }
        f.icono = texto(icono);
        f.actual = visible.as_deref() == Some(f.id.as_str());
        filas.set_row_data(i, f);
    }
    ui.set_investigadores_visibles(!r.investigadores_cerrados.get());
    ui.set_roles_visibles(!r.roles_mostrados.borrow().is_empty());
    let Some(v) = visible else {
        // Entre una parte y la otra no hay panel al frente: la cabecera no habla de ninguno.
        for set in [
            Ventana::set_cabecera_titulo,
            Ventana::set_cabecera_problema,
            Ventana::set_selector_problema,
            Ventana::set_accion_texto,
            Ventana::set_icono_visible,
        ] {
            set(ui, SharedString::new());
        }
        return;
    };
    {
        let (icono, palabra) = ronda::icono_y_palabra(estado_de(&v));
        let nombre = provider_name(&v);
        ui.set_icono_visible(texto(icono));
        let zoom = sufijo_zoom(r.pagina.borrow().get(&v).and_then(|e| e.zoom));
        ui.set_cabecera_titulo(texto(&format!("{nombre} · {palabra}{zoom}")));
        let en_la_vista = r.en_la_vista();
        let i = en_la_vista
            .iter()
            .position(|x| *x == v)
            .map_or(0, |i| i + 1);
        ui.set_selector_texto(texto(&format!(
            "{nombre} · {palabra} · {i} de {}",
            en_la_vista.len()
        )));
        let cayo = paneles
            .get(&v)
            .is_some_and(|p| p.crashes() > r.caidas_vistas.borrow().get(&v).copied().unwrap_or(0));
        let problema = match situacion.problema.as_deref() {
            Some(t) => t.to_string(),
            None if cayo => format!("La página de {nombre} se cerró sola y se volvió a abrir."),
            None => String::new(),
        };
        ui.set_cabecera_problema(texto(&problema));
        ui.set_selector_problema(texto(situacion.corto.unwrap_or("")));
        // «Capturar este panel (Investigación)»: la captura dice en qué fase se registra (ConFase).
        let accion = match situacion.accion {
            Some(puerta::CAPTURAR_ESTE) => format!(
                "{} ({})",
                puerta::CAPTURAR_ESTE,
                ronda::nombre_de_etapa(r.vista.borrow().fase)
            ),
            Some(a) => a.to_string(),
            None => String::new(),
        };
        ui.set_accion_texto(texto(&accion));
    }
}

/// PART-056: «A», «A y B», «A, B y C».
fn enumerar(nombres: &[String]) -> String {
    match nombres {
        [] => String::new(),
        [uno] => uno.clone(),
        [antes @ .., ultimo] => format!("{} y {ultimo}", antes.join(", ")),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_captura_del_velo_queda_a_un_sexto_con_el_promedio_de_cada_bloque() {
        // PART-059 (AC4): 13×7 da 2×1; la columna y la fila que no llenan un bloque quedan fuera.
        let blanco = Rgba8Pixel::new(255, 255, 255, 255);
        let negro = Rgba8Pixel::new(0, 0, 0, 255);
        let px: Vec<_> = (0..7)
            .flat_map(|_| (0..13).map(|x| if x < 6 { blanco } else { negro }))
            .collect();
        let r = un_sexto(&px, 13, 7);
        assert_eq!((r.width(), r.height()), (2, 1));
        assert_eq!(r.as_slice(), [blanco, negro]);
        // Más chica que un bloque: un punto, opaco, con el promedio de lo que hay.
        let poco = [
            Rgba8Pixel::new(10, 20, 30, 0),
            Rgba8Pixel::new(30, 40, 50, 0),
        ];
        assert_eq!(
            un_sexto(&poco, 2, 1).as_slice(),
            [Rgba8Pixel::new(20, 30, 40, 255)]
        );
    }

    #[test]
    fn con_el_campo_vacio_y_algo_copiado_solo_pegar_aplica() {
        // IFZ-011, el resultado observable de la spec.
        assert_eq!(
            items_de_edicion(true, false, true, false),
            [false, false, false, true, false, false]
        );
        // Con texto seleccionado y un cambio previo, todo menos Pegar si no hay nada copiado.
        assert_eq!(
            items_de_edicion(false, true, false, true),
            [true, true, true, false, true, true]
        );
    }

    #[test]
    fn el_resumen_de_la_captura_dice_largos_problemas_y_avisos() {
        assert_eq!(con_miles(0), "0");
        assert_eq!(con_miles(999), "999");
        assert_eq!(con_miles(1234), "1.234");
        assert_eq!(con_miles(1234567), "1.234.567");
        let filas = [
            ("ChatGPT".to_string(), 1234, false),
            ("Kimi".to_string(), 60, false),
            ("Grok".to_string(), 0, true),
        ];
        assert_eq!(
            texto_de_captura(&filas, "Prompt de usuario: coincide."),
            (
                "Capturados 2 de 3 (ChatGPT 1.234 · Kimi 60 caracteres). Con problema: Grok. Prompt de usuario: coincide.".to_string(),
                true
            )
        );
        assert_eq!(
            texto_de_captura(&filas[..1], "\u{26A0} difiere"),
            (
                "Capturados 1 de 1 (ChatGPT 1.234 caracteres). \u{26A0} difiere".to_string(),
                true
            )
        );
        assert_eq!(
            texto_de_captura(&filas[2..], ""),
            ("Capturados 0 de 1. Con problema: Grok.".to_string(), true)
        );
        assert!(!texto_de_captura(&filas[..1], "").1);
    }

    #[test]
    fn la_marca_abriendo_se_suelta_aunque_la_tarea_termine_antes_de_tiempo() {
        let claves = Rc::new(RefCell::new(HashSet::new()));
        let marca = Abriendo::tomar(&claves, "rol:x").unwrap();
        assert!(
            Abriendo::tomar(&claves, "rol:x").is_none(),
            "una sola a la vez"
        );
        // La tarea tiene la guarda y se descarta sin llegar a su final.
        let tarea = async move {
            let _marca = marca;
            std::future::pending::<()>().await;
        };
        drop(tarea);
        assert!(claves.borrow().is_empty(), "la clave quedó libre");
        assert!(Abriendo::tomar(&claves, "rol:x").is_some());
    }

    #[test]
    fn la_version_avisa_las_specs_de_la_carpeta_de_datos() {
        // ARR-004 e IFZ-016
        let v = env!("CARGO_PKG_VERSION");
        assert_eq!(
            texto_de_version(false),
            format!("ChatCouncil, versión {v}.")
        );
        assert_eq!(
            texto_de_version(true),
            format!(
                "ChatCouncil, versión {v}. Usa el specs.json de la carpeta de datos (pruebas)."
            )
        );
    }

    #[test]
    fn las_licencias_traen_las_fuentes_y_los_crates_enlazados() {
        let t = texto_de_licencias();
        // D26: la introducción y la línea de las fuentes, literales.
        assert!(t.starts_with(
            "ChatCouncil usa estas bibliotecas y fuentes de terceros. Cada una conserva su licencia, que se reproduce abajo.

Fuentes del informe en PDF: Libertinus Serif (SIL Open Font License 1.1) y DejaVu Sans Mono (licencia Bitstream Vera).
"
        ));
        assert!(t.lines().any(|l| l.starts_with("slint v")));
        assert!(t.lines().any(|l| l.starts_with("wry v")));
    }

    #[test]
    fn enumerar_une_con_comas_y_la_y_final() {
        let n = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(enumerar(&n(&[])), "");
        assert_eq!(enumerar(&n(&["GLM"])), "GLM");
        assert_eq!(enumerar(&n(&["GLM", "Qwen"])), "GLM y Qwen");
        assert_eq!(
            enumerar(&n(&["GLM", "Qwen", "Perplexity"])),
            "GLM, Qwen y Perplexity"
        );
    }
}

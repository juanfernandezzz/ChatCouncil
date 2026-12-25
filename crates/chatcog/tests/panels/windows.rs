//! Las páginas de verdad: WebView2 dentro de una ventana Win32, con su bucle de mensajes y Tasks::tick, sin
//! ninguna interfaz. Todo sobre las páginas de prueba y en una carpeta temporal nueva.

use std::cell::RefCell;
use std::num::NonZeroIsize;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use chatcog::json::{self, Value};
use chatcog::raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use chatcog::{
    BROWSER_SWITCHES, Browser, BrowserOptions, Chat, Error, Finish, Gateway, NotSent, PageState,
    Panel, PasteError, Pasted, Reading, SCRIPT_TIMEOUT, SendOutcome, TEST_HOSTS, Tasks, Text, join,
    sleep, specs,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG,
    PM_REMOVE, PeekMessageW, RegisterClassW, TranslateMessage, WINDOW_EX_STYLE, WNDCLASSW,
    WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::w;

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

const ORIGEN: &str = "https://chatcog.test/";
/// El proceso de la prueba no declara PPP: Windows le da siempre 96, y un píxel lógico es un píxel.
const RECT: (f64, f64, f64, f64) = (0.0, 0.0, 800.0, 600.0);
const ESPERA_PEGAR: Duration = Duration::from_secs(30);
/// Ningún grupo puede dejar colgada la corrida entera.
const TECHO: Duration = Duration::from_secs(600);

/// La descripción mínima que el script de página necesita para un textarea.
const SPEC_TEXTAREA: &str = r##"{"composer":{"selector":"#compositor","kind":"textarea"},"escritura":"insertText","assistantMessage":{"selector":".respuesta","pick":"last"},"completion":{"kind":"quiescence","quiescenceMs":10000},"version":1}"##;
/// La de turnos.html, con su botón de enviar.
const SPEC_ENVIO: &str = r##"{"composer":{"selector":"#compositor","kind":"textarea"},"escritura":"insertText","submit":{"kind":"click","selector":"#enviar"},"assistantMessage":{"selector":".respuesta","pick":"last"},"userMessage":{"selector":".usuario"},"completion":{"kind":"quiescence","quiescenceMs":1500},"version":1}"##;

const PAGINAS: [(&str, &str); 13] = [
    ("adjuntar.html", include_str!("../pages/adjuntar.html")),
    ("chatgpt.html", include_str!("../pages/chatgpt.html")),
    ("cierre.html", include_str!("../pages/cierre.html")),
    ("emergente.html", include_str!("../pages/emergente.html")),
    ("informe.html", include_str!("../pages/informe.html")),
    ("kimi.html", include_str!("../pages/kimi.html")),
    (
        "kimink/embed.html",
        include_str!("../pages/kimink/embed.html"),
    ),
    ("mistral.html", include_str!("../pages/mistral.html")),
    ("popup.html", include_str!("../pages/popup.html")),
    ("recorte.html", include_str!("../pages/recorte.html")),
    ("turnos.html", include_str!("../pages/turnos.html")),
    ("textarea.html", include_str!("../pages/textarea.html")),
    ("varios.html", include_str!("../pages/varios.html")),
];

/// La descripción mínima de varios.html, con el pick que se prueba.
fn spec_varios(pick: &str) -> String {
    format!(
        r##"{{"composer":{{"selector":"#compositor","kind":"textarea"}},"escritura":"insertText","assistantMessage":{{"selector":".respuesta","pick":"{pick}"}},"userMessage":{{"selector":".usuario","pick":"last"}},"completion":{{"kind":"quiescence","quiescenceMs":10000}},"version":1}}"##
    )
}

// ------------------------------------------------------------------ la ventana y su bucle

struct Ventana(HWND);

unsafe extern "system" fn procesar(h: HWND, mensaje: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: son los mismos argumentos con que Windows llamó a esta función.
    unsafe { DefWindowProcW(h, mensaje, w, l) }
}

impl Ventana {
    fn nueva() -> Res<Ventana> {
        // SAFETY: la clase y la ventana son de este proceso y de este hilo, y las cadenas son estáticas.
        unsafe {
            let modulo = GetModuleHandleW(None)?;
            let clase = WNDCLASSW {
                lpfnWndProc: Some(procesar),
                hInstance: modulo.into(),
                lpszClassName: w!("chatcog-panels"),
                ..Default::default()
            };
            if RegisterClassW(&clase) == 0 {
                return Err(windows::core::Error::from_thread().into());
            }
            Ok(Ventana(CreateWindowExW(
                WINDOW_EX_STYLE(0),
                clase.lpszClassName,
                w!("chatcog panels"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                1000,
                800,
                None,
                None,
                Some(modulo.into()),
                None,
            )?))
        }
    }
}

impl Drop for Ventana {
    fn drop(&mut self) {
        // SAFETY: la creó este hilo y nadie más la destruye.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

impl HasWindowHandle for Ventana {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let h = NonZeroIsize::new(self.0.0 as isize).ok_or(HandleError::Unavailable)?;
        // SAFETY: la ventana vive tanto como el préstamo de self.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(h))) })
    }
}

fn atender_mensajes() {
    let mut m = MSG::default();
    // SAFETY: MSG es propio; se atienden los mensajes de este hilo.
    unsafe {
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

pub fn correr() -> i32 {
    let ventana = match Ventana::nueva() {
        Ok(v) => Rc::new(v),
        Err(e) => {
            println!("FALLA ventana: {e}");
            return 1;
        }
    };
    let salida = Rc::new(RefCell::new(None));
    let (tareas, aqui, v) = (Tasks::default(), salida.clone(), ventana.clone());
    tareas.spawn(async move {
        let a = todo(v).await;
        *aqui.borrow_mut() = Some(a);
    });
    let limite = Instant::now() + TECHO;
    while tareas.tick() > 0 {
        atender_mensajes();
        if Instant::now() > limite {
            Anotador::default().anotar(false, "techo", &format!("no terminó en {TECHO:?}"));
            return 1;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    chatcog::shutdown();
    let Some(a) = salida.take() else {
        println!("FALLA panels: terminó sin resultado");
        return 1;
    };
    println!("Resultado: {}/{}", a.pasadas, a.total);
    i32::from(a.pasadas != a.total)
}

// ------------------------------------------------------------------ las anotaciones

/// Escribe cada línea al anotarla: si algo se cuelga, lo anterior ya se ve.
#[derive(Default)]
struct Anotador {
    pasadas: u32,
    total: u32,
}

impl Anotador {
    fn anotar(&mut self, ok: bool, nombre: &str, detalle: &str) {
        self.total += 1;
        self.pasadas += u32::from(ok);
        println!("{} {nombre}: {detalle}", if ok { "OK" } else { "FALLA" });
        if !ok && std::env::var_os("GITHUB_ACTIONS").is_some() {
            println!(
                "::error::{nombre}: {}",
                detalle.replace('%', "%25").replace(['\r', '\n'], " ")
            );
        }
    }

    /// Una medición se escribe y no cuenta.
    fn medido(&self, texto: &str) {
        println!("MEDIDO {texto}");
    }

    /// Un grupo que se corta queda como FALLA y los demás siguen.
    fn grupo(&mut self, nombre: &str, resultado: Res) {
        if let Err(e) = resultado {
            self.anotar(false, nombre, &format!("se cortó con una excepción: {e}"));
        }
    }
}

// ------------------------------------------------------------------ los participantes

/// El Gateway sobre un navegador con las páginas de prueba. El id de cada participante es su perfil.
struct Banco {
    web: Gateway,
    navegador: Browser,
    ventana: Rc<Ventana>,
    datos: PathBuf,
    fallos: Rc<RefCell<Vec<String>>>,
}

fn navegador(datos: &Path, paginas: Option<PathBuf>) -> Browser {
    Browser::new(BrowserOptions {
        data: datos.join("navegador"),
        popup_title: "chatcog".into(),
        app_keys: Vec::new(),
        test_pages: paginas,
    })
}

impl Banco {
    fn nuevo(datos: &Path, ventana: Rc<Ventana>) -> Res<Banco> {
        let carpeta = datos.join("paginas");
        for (nombre, texto) in PAGINAS {
            let ruta = carpeta.join(nombre);
            std::fs::create_dir_all(ruta.parent().ok_or("una página sin carpeta")?)?;
            std::fs::write(ruta, texto)?;
        }
        let navegador = navegador(datos, Some(carpeta));
        let fallos = Rc::new(RefCell::new(Vec::new()));
        let f = fallos.clone();
        navegador.on_failure(move |tipo| f.borrow_mut().push(tipo.into()));
        Ok(Banco {
            web: Gateway::new(specs::SPECS),
            navegador,
            ventana,
            datos: datos.into(),
            fallos,
        })
    }

    fn describir(&self, id: &str, pagina: &str, spec: &str) -> Res {
        let direccion = Value::Text(format!("{ORIGEN}{pagina}").as_str().into());
        self.web
            .set_spec(id, &con_campo(spec, &["newConversationUrl"], direccion)?);
        Ok(())
    }

    /// Un panel nuevo con su página cargada.
    async fn abrir(&self, id: &str, pagina: &str, spec: &str) -> Res<Rc<Panel>> {
        self.describir(id, pagina, spec)?;
        self.web
            .open(&self.navegador, &*self.ventana, id, id, RECT)?
            .await?;
        self.web.panel(id).ok_or_else(|| "sin panel".into())
    }

    /// Otra página, con su descripción, en un panel que ya está.
    async fn llevar(&self, id: &str, pagina: &str, spec: &str) -> Res {
        self.describir(id, pagina, spec)?;
        let p = self.web.panel(id).ok_or("sin panel")?;
        Ok(p.navigate(&format!("{ORIGEN}{pagina}")).await?)
    }

    async fn pegar(&self, id: &str, texto: &Text, espera: Duration) -> Result<Pasted, PasteError> {
        let textos = [(id.to_string(), texto.clone())];
        self.web.paste(&textos, espera).await.remove(0).1
    }

    async fn leer(&self, id: &str) -> Reading {
        self.web.read(&[id.to_string()]).await.remove(0).1
    }

    async fn estado(&self, id: &str) -> Option<PageState> {
        self.web.poll().await;
        self.web.state(id)
    }

    async fn enviar(&self, id: &str) -> Vec<SendOutcome> {
        let pendiente = self.web.prepare_send(&[id.to_string()], Chat::New).await;
        let r = pendiente.confirmed_by_person().await;
        r.into_iter().map(|(_, r)| r).collect()
    }
}

fn spec(proveedor: &str) -> Res<String> {
    specs::page(specs::SPECS, proveedor)
        .ok_or_else(|| format!("specs.json no trae {proveedor}").into())
}

/// La descripción con un campo cambiado; el último de la ruta se agrega si falta.
fn con_campo(spec: &str, ruta: &[&str], valor: Value) -> Res<String> {
    let mut v = json::parse(spec).ok_or("la descripción no es JSON")?;
    let (ultimo, antes) = ruta.split_last().ok_or("una ruta vacía")?;
    let mut c = &mut v;
    for k in antes {
        let Value::Object(o) = c else {
            return Err(format!("no hay un objeto antes de {k}").into());
        };
        let campo = o.iter_mut().find(|(n, _)| n.as_str() == Some(k));
        c = &mut campo.ok_or_else(|| format!("falta {k}"))?.1;
    }
    let Value::Object(o) = c else {
        return Err(format!("no hay un objeto antes de {ultimo}").into());
    };
    o.retain(|(n, _)| n.as_str() != Some(ultimo));
    o.push(((*ultimo).into(), valor));
    Ok(a_json(&v))
}

fn a_json(v: &Value) -> String {
    let mut b = Vec::new();
    json::write(v, &mut b);
    String::from_utf8_lossy(&b).into_owned()
}

fn en<'a>(v: &'a Value, ruta: &[&str]) -> Option<&'a Value> {
    ruta.iter().try_fold(v, |v, k| match v {
        Value::Object(o) => o
            .iter()
            .find(|(n, _)| n.as_str() == Some(k))
            .map(|(_, v)| v),
        _ => None,
    })
}

fn txt(t: Option<&Text>) -> String {
    t.map(|t| t.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// El texto de un resultado de run_script; None si es null o no es texto.
fn cadena(resultado: &str) -> Option<String> {
    match json::parse(resultado) {
        Some(Value::Text(t)) => Some(t.to_string_lossy().into_owned()),
        _ => None,
    }
}

/// run_script con un techo más corto que el suyo.
async fn script_hasta(p: &Panel, js: &str, wait: Duration) -> Result<String, Error> {
    p.run_script(js)
        .with_timeout(wait, Error::ScriptTimeout { wait })
        .await
}

// ------------------------------------------------------------------ los grupos

async fn todo(ventana: Rc<Ventana>) -> Anotador {
    let mut a = Anotador::default();
    let datos = std::env::temp_dir().join(format!("chatcog-panels-{}", std::process::id()));
    if let Err(e) = grupos(&mut a, ventana, &datos).await {
        a.anotar(false, "panels", &format!("se cortó con una excepción: {e}"));
    }
    // Los paneles ya se soltaron; el proceso del navegador tarda un poco en soltar sus archivos.
    let mut borrada = Ok(());
    for _ in 0..100 {
        borrada = std::fs::remove_dir_all(&datos);
        if !datos.exists() {
            break;
        }
        let _ = sleep(Duration::from_millis(100)).await;
    }
    a.anotar(
        !datos.exists(),
        "carpeta temporal borrada",
        &format!("{}: {borrada:?}", datos.display()),
    );
    a
}

async fn grupos(a: &mut Anotador, ventana: Rc<Ventana>, datos: &Path) -> Res {
    let b = Banco::nuevo(datos, ventana)?;
    let p = b.abrir("prueba-a", "textarea.html", SPEC_TEXTAREA).await?;
    println!("WebView2 {}", p.browser_version()?);
    let r = panel_basico(a, &b, &p).await;
    a.grupo("panel", r);
    let r = escritura(a, &b).await;
    a.grupo("escritura", r);
    let r = lectura(a, &b).await;
    a.grupo("lectura", r);
    let r = iframe_de_otro_origen(a, &b).await;
    a.grupo("iframe de otro origen", r);
    let r = adjuntar(a, &b, &p).await;
    a.grupo("adjuntar", r);
    let r = compositor_recortado(a, &b).await;
    a.grupo("compositor recortado", r);
    let r = perfiles(a, &b, &p).await;
    a.grupo("perfiles", r);
    let r = turnos(a, &b).await;
    a.grupo("turnos", r);
    let r = techo_externo(a, &b, &p).await;
    a.grupo("techo externo", r);
    let r = surrogate_suelto(a, &b, &p).await;
    a.grupo("surrogate suelto", r);
    let r = sondeo(a, &b).await;
    a.grupo("sondeo", r);
    let r = caida_del_renderer(a, &b, &p).await;
    a.grupo("caída del renderer", r);
    Ok(())
}

async fn panel_basico(a: &mut Anotador, b: &Banco, p: &Panel) -> Res {
    // El perfil lo informa WebView2, no se repite el que se pidió.
    let perfil = p.profile()?;
    a.anotar(
        perfil == "prueba-a",
        "perfil",
        &format!("el navegador dice \"{perfil}\""),
    );

    // Los tres switches, leídos por el sistema operativo en el proceso del navegador.
    let linea = p.browser_command_line()?;
    let faltan: Vec<&str> = BROWSER_SWITCHES
        .into_iter()
        .filter(|s| !linea.contains(s))
        .collect();
    a.anotar(
        faltan.is_empty(),
        "argumentos de no limitación",
        &format!("faltan {faltan:?} en la línea de comandos del navegador"),
    );

    // El user agent es el de Edge de este navegador. Chromium lo reduce: va como «Edg/<mayor>.0.0.0».
    let ua = cadena(&p.run_script("navigator.userAgent").await?).unwrap_or_default();
    let version = p.browser_version()?;
    let mayor = version.split('.').next().unwrap_or_default();
    a.anotar(
        ua.ends_with(&format!("Edg/{mayor}.0.0.0")),
        "user agent sin tocar",
        &ua,
    );

    // La carga que termina es la de esta navegación, no la de una anterior.
    let anterior = p.navigate("https://chatcog.test/cierre.html");
    let propia = p.navigate("https://chatcog.test/textarea.html").await;
    drop(anterior);
    let donde = p
        .run_script("location.pathname + '|' + document.readyState")
        .await?;
    a.anotar(
        propia.is_ok() && donde == "\"/textarea.html|complete\"",
        "una navegación espera su propia carga",
        &format!("{propia:?}, al volver: {donde}"),
    );

    // Escribir y leer con saltos de línea, sin navegar.
    let nav_antes = p.navigations();
    let texto =
        Text::from("Primera línea con ñ y acentos: áéíóú\nSegunda línea\n\nCuarta, tras una vacía");
    let escrito = b.pegar("prueba-a", &texto, ESPERA_PEGAR).await;
    a.anotar(escrito.is_ok(), "escribir", &format!("{escrito:?}"));
    let leido = b.web.composer("prueba-a").await?;
    a.anotar(
        leido.as_ref() == Some(&texto),
        "leer el compositor",
        &format!("leyó {leido:?}"),
    );
    let vacio = b.web.chat_is_empty("prueba-a").await?;
    a.anotar(vacio == Some(true), "chat vacío", &format!("{vacio:?}"));
    a.anotar(
        p.navigations() == nav_antes,
        "escribir no navega",
        &format!(
            "navegaciones antes {nav_antes}, después {}",
            p.navigations()
        ),
    );

    // El zoom que informa el estado de la página, sin tocar: 100.
    let zoom = b.estado("prueba-a").await.and_then(|e| e.zoom);
    a.anotar(
        zoom == Some(100),
        "zoom informado",
        &format!("el estado dice {zoom:?}"),
    );
    let zoom_teclas = p.zoom_keys_enabled();
    a.anotar(
        zoom_teclas == Ok(true),
        "Ctrl + rueda cambia el zoom",
        &format!("IsZoomControlEnabled {zoom_teclas:?}"),
    );

    // Una navegación de verdad suma una.
    p.navigate(&format!("{ORIGEN}cierre.html")).await?;
    a.anotar(
        p.navigations() == nav_antes + 1,
        "contador de navegaciones",
        &format!("antes {nav_antes}, después de navegar {}", p.navigations()),
    );

    // Un cierre de sesión que la página pide sola se cancela y el panel se queda donde estaba.
    for (destino, escapado) in [
        ("/logout", "%2Flogout"),
        ("/auth/sign-out?vuelta=1", "%2Fauth%2Fsign-out%3Fvuelta%3D1"),
    ] {
        let (nav, bloqueadas) = (p.navigations(), p.blocked());
        // El intento de la página se bloquea mientras carga y navigate lo informa.
        let _ = p
            .navigate(&format!("{ORIGEN}cierre.html?ir={escapado}"))
            .await;
        sleep(Duration::from_millis(1500)).await?;
        let url = cadena(&p.run_script("location.pathname").await?).unwrap_or_default();
        a.anotar(
            p.blocked() == bloqueadas + 1 && p.navigations() == nav + 1 && url == "/cierre.html",
            &format!("bloqueo de {destino}"),
            &format!(
                "bloqueadas {bloqueadas}→{}, navegaciones {nav}→{}, página {url}, última bloqueada {}",
                p.blocked(),
                p.navigations(),
                p.last_blocked()
            ),
        );
    }
    // Navegar desde el programa a un cierre de sesión no puede pasar por éxito.
    let aviso = p.navigate(&format!("{ORIGEN}signout")).await;
    a.anotar(
        matches!(aviso, Err(Error::SignOutBlocked { .. })),
        "navegar a un cierre de sesión avisa",
        &format!("{aviso:?}"),
    );

    // Dos paneles en el mismo rectángulo, medido con el orden real de las ventanas.
    let otro = b.abrir("prueba-b", "textarea.html", SPEC_TEXTAREA).await?;
    otro.bring_to_front();
    a.anotar(
        otro.is_front() && !p.is_front(),
        "frente",
        &format!(
            "b al frente: {}, a al frente: {}",
            otro.is_front(),
            p.is_front()
        ),
    );
    otro.send_to_back();
    a.anotar(
        p.is_front() && !otro.is_front(),
        "detrás",
        &format!("después de mandar b atrás, a al frente: {}", p.is_front()),
    );
    let r = p.real_rect();
    a.anotar(
        r == (0, 0, 800, 600),
        "rectángulo",
        &format!("la ventana del panel mide {r:?}"),
    );

    // Un panel oculto se va fuera de la ventana con su tamaño, nunca a 0x0, y sigue respondiendo.
    otro.set_rect(-900.0, 0.0, 800.0, 600.0)?;
    let fuera = otro.real_rect();
    let responde = otro.run_script("'sigue'").await?;
    a.anotar(
        fuera.0 < 0 && (fuera.2, fuera.3) == (800, 600) && responde == "\"sigue\"",
        "panel oculto fuera de la ventana",
        &format!("mide {fuera:?} y responde {responde}"),
    );
    b.web.close("prueba-b");
    Ok(())
}

/// Escribir y leer de vuelta en cada tipo de compositor.
async fn escritura(a: &mut Anotador, b: &Banco) -> Res {
    let base = "Línea uno, con ñ: áéíóú ü\nLínea dos\n\nLínea cuatro, tras una vacía\n  sangría de dos espacios";
    let texto = Text::from(base);
    // chatgpt y mistral: ProseMirror, un párrafo por línea.
    for (id, proveedor, nombre) in [
        (
            "prueba-e1",
            "chatgpt",
            "escritura por párrafos en contenteditable (spec chatgpt)",
        ),
        (
            "prueba-e2",
            "mistral",
            "escritura por párrafos (spec mistral)",
        ),
    ] {
        b.abrir(id, &format!("{proveedor}.html"), &spec(proveedor)?)
            .await?;
        let e = b.pegar(id, &texto, ESPERA_PEGAR).await;
        let leido = b.web.composer(id).await?;
        a.anotar(
            e.is_ok() && leido.as_ref() == Some(&texto),
            nombre,
            &format!("{e:?}, leyó {leido:?}"),
        );
        b.web.close(id);
    }
    // Saltos de Windows (\r\n), como un texto pegado del portapapeles: cada \r no puede volverse otro salto.
    let con_lf = format!("{base}\n\nFinal tras una línea vacía");
    let con_crlf = Text::from(con_lf.replace('\n', "\r\n"));
    for proveedor in ["chatgpt", "mistral"] {
        let id = format!("prueba-crlf-{proveedor}");
        b.abrir(&id, &format!("{proveedor}.html"), &spec(proveedor)?)
            .await?;
        let e = b.pegar(&id, &con_crlf, ESPERA_PEGAR).await;
        let leido = b.web.composer(&id).await?;
        a.anotar(
            e.is_ok() && txt(leido.as_ref()) == con_lf,
            &format!("saltos \\r\\n sin líneas de más (spec {proveedor})"),
            &format!("{e:?}, leyó {leido:?}"),
        );
        b.web.close(&id);
    }
    // Una skill elegida en el sitio es una píldora no editable en el compositor: no es un borrador y se conserva.
    let s = spec("mistral")?;
    let p = b.abrir("prueba-e2b", "mistral.html", &s).await?;
    let selector = json::parse(&s)
        .and_then(|v| en(&v, &["composer", "selector"]).map(a_json))
        .ok_or("la descripción de mistral no tiene composer.selector")?;
    p.run_script(&format!(
        "document.querySelector({selector}).innerHTML = '<p><span contenteditable=\"false\">deep-research</span> </p>'; 'ok'"
    ))
    .await?;
    let e = b.pegar("prueba-e2b", &texto, ESPERA_PEGAR).await;
    let leido = txt(b.web.composer("prueba-e2b").await?.as_ref());
    let pildora = p
        .run_script("!!document.querySelector('[contenteditable=\"false\"]')")
        .await?
        == "true";
    a.anotar(
        e.is_ok() && leido.trim() == base && pildora,
        "escritura junto a una skill elegida (píldora no editable)",
        &format!("{e:?}, píldora conservada {pildora}, leyó: {leido}"),
    );
    b.web.close("prueba-e2b");
    // kimi: editor que procesa el pegado él mismo. 180.000 caracteres con una marca cada mil.
    b.abrir("prueba-e3", "kimi.html", &spec("kimi")?).await?;
    let (mut cuerpo, mut unidades, mut marcas) = (String::new(), 0, Vec::new());
    for i in 0.. {
        if unidades >= 180_000 {
            break;
        }
        let linea = format!(
            "Línea {i:05}: el cuerpo de prueba lleva ñ, acentos (áéíóú) y comillas \"dobles\".{}",
            if i % 17 == 16 { "\n\n" } else { "\n" }
        );
        unidades += linea.encode_utf16().count();
        cuerpo.push_str(&linea);
        if unidades >= (marcas.len() + 1) * 1000 {
            let marca = format!("[[MARCA-{:04}]]", marcas.len());
            cuerpo.push_str(&format!("{marca}\n"));
            marcas.push(marca);
        }
    }
    let con_marcas = Text::from(cuerpo);
    let reloj = Instant::now();
    let e = b
        .pegar("prueba-e3", &con_marcas, Duration::from_secs(120))
        .await;
    let leido = b.web.composer("prueba-e3").await?.unwrap_or_default();
    let presentes = {
        let l = leido.to_string_lossy();
        marcas.iter().filter(|m| l.contains(*m)).count()
    };
    a.anotar(
        e.is_ok() && leido == con_marcas && presentes == marcas.len(),
        "pegado de 180.000 caracteres con marcas (spec kimi)",
        &format!(
            "pegó {}, {} caracteres, {presentes} de {} marcas, leídos {}, {} ms",
            e.is_ok(),
            con_marcas.len_utf16(),
            marcas.len(),
            leido.len_utf16(),
            reloj.elapsed().as_millis()
        ),
    );
    b.web.close("prueba-e3");
    // Con un borrador en el compositor, escribir avisa y no lo toca.
    let p = b.abrir("prueba-e4", "textarea.html", SPEC_TEXTAREA).await?;
    p.run_script("document.getElementById('compositor').value = 'Borrador de Juan'; 'ok'")
        .await?;
    let e = b.pegar("prueba-e4", &texto, ESPERA_PEGAR).await;
    let queda = b.web.composer("prueba-e4").await?;
    let borrador = Text::from("Borrador de Juan");
    a.anotar(
        matches!(&e, Err(PasteError::Draft { found }) if *found == borrador)
            && queda == Some(borrador),
        "escribir no pisa un borrador",
        &format!("{e:?}, el compositor quedó con {queda:?}"),
    );
    b.web.close("prueba-e4");
    Ok(())
}

async fn lectura(a: &mut Anotador, b: &Banco) -> Res {
    // chatgpt: mensaje de la persona, enlaces de fuente, informe en iframe, generando (está el botón de detener).
    let s = spec("chatgpt")?;
    let c = b.abrir("prueba-l1", "chatgpt.html", &s).await?;
    let vacio = b.web.chat_is_empty("prueba-l1").await?;
    a.anotar(
        vacio == Some(false),
        "chat con mensajes no está vacío",
        &format!("{vacio:?}"),
    );
    // El informe está en un iframe que no es el de la descripción: la lectura lo dice, y así se ve que lo buscó.
    let l = b.leer("prueba-l1").await;
    a.anotar(
        txt(l.user_text.as_ref()) == "Pregunta de prueba"
            && l.source_links == Some(2)
            && matches!(l.problem, Some(Error::ReportUnreadable { .. }))
            && l.generating == Some(true),
        "lectura tipo chatgpt",
        &format!(
            "user_text {:?}, source_links {:?}, problem {:?}, generating {:?}",
            l.user_text, l.source_links, l.problem, l.generating
        ),
    );
    // pick «todosDesdeUsuario»: solo los mensajes del asistente posteriores al último de la persona.
    let v = b
        .abrir(
            "prueba-l-varios",
            "varios.html",
            &spec_varios("todosDesdeUsuario"),
        )
        .await?;
    let todos = b.leer("prueba-l-varios").await;
    b.describir("prueba-l-varios", "varios.html", &spec_varios("last"))?;
    let ultimo = b.leer("prueba-l-varios").await;
    v.run_script("document.querySelectorAll('.respuesta')[1].remove(); document.querySelectorAll('.respuesta')[1].remove(); 'ok'")
        .await?;
    b.describir(
        "prueba-l-varios",
        "varios.html",
        &spec_varios("todosDesdeUsuario"),
    )?;
    let sin_respuesta = b.leer("prueba-l-varios").await;
    let t = |l: &Reading| txt(Some(&l.text));
    a.anotar(
        todos.problem.is_none()
            && t(&todos).contains("Primero")
            && t(&todos).contains("Segundo")
            && !t(&todos).contains("vieja")
            && txt(todos.user_text.as_ref()) == "Pregunta nueva"
            && t(&ultimo) == "Segundo"
            && t(&sin_respuesta).is_empty(),
        "lectura de varios mensajes del asistente (pick todosDesdeUsuario)",
        &format!(
            "todos «{}»; last «{}»; sin respuesta nueva «{}»; error {:?}",
            t(&todos),
            t(&ultimo),
            t(&sin_respuesta),
            todos.problem
        ),
    );
    b.web.close("prueba-l-varios");
    // Con el botón de detener, generando; sin él y con texto, fin observado.
    let antes = b.estado("prueba-l1").await;
    c.run_script("document.querySelector('[data-testid=\"stop-button\"]').remove(); 'ok'")
        .await?;
    let despues = b.estado("prueba-l1").await;
    a.anotar(
        antes
            .as_ref()
            .is_some_and(|e| e.generating == Some(true) && e.finished.is_none())
            && despues
                .as_ref()
                .is_some_and(|e| e.finished == Some(Finish::Seen) && e.answers > 0),
        "estado de generación",
        &format!("antes {antes:?}, después {despues:?}"),
    );
    // Diagnóstico de selectores, de solo lectura.
    let d = b.web.diagnose("prueba-l1").await?;
    let uno = |k| en(&d, &["selectores", k]) == Some(&Value::Integer(1));
    let informe = Value::Text("https://chatcog-other.test/informe.html".into());
    let iframe = matches!(en(&d, &["iframes"]), Some(Value::List(l))
        if l.iter().any(|f| en(f, &["origen"]) == Some(&informe)));
    a.anotar(
        uno("composer.selector")
            && uno("assistantMessage.selector")
            && uno("userMessage.selector")
            && iframe,
        "diagnóstico de selectores",
        &a_json(&d),
    );
    let malo = Value::Text("[[no es un selector".into());
    b.describir(
        "prueba-l1",
        "chatgpt.html",
        &con_campo(&s, &["composer", "selector"], malo)?,
    )?;
    let d = b.web.diagnose("prueba-l1").await?;
    let invalido = en(&d, &["selectores", "composer.selector"]).cloned();
    a.anotar(
        invalido == Some(Value::Text("invalido".into())),
        "diagnóstico con un selector inválido",
        &format!("composer.selector = {invalido:?}"),
    );
    b.web.close("prueba-l1");
    // kimi: exclude sobre una copia, html crudo sin recortes, y los dos archivos leídos de su iframe.
    b.abrir("prueba-l2", "kimi.html", &spec("kimi")?).await?;
    // Una sola lectura: en la segunda, el iframe abierto todavía muestra el archivo 2 al pedir el 1.
    let l = b.leer("prueba-l2").await;
    let (texto, html) = (t(&l), txt(l.html.as_ref()));
    a.anotar(
        !texto.contains("Copiar y compartir")
            && html.contains("Copiar y compartir")
            && texto.contains("Respuesta de Kimi"),
        "lectura con exclude y html crudo (spec kimi)",
        &format!(
            "el texto excluye el bloque: {}, el html lo conserva: {}",
            !texto.contains("Copiar y compartir"),
            html.contains("Copiar y compartir")
        ),
    );
    let archivo = |i: usize| txt(l.files.get(i).and_then(|(_, t)| t.as_ref()));
    a.anotar(
        l.files.len() == 2
            && archivo(0).contains("CONTENIDO DEL ARCHIVO 1")
            && archivo(1).contains("CONTENIDO DEL ARCHIVO 2")
            && l.files[1].0 == "dos.md",
        "archivos de kimi",
        &format!("{:?}", l.files),
    );
    b.web.close("prueba-l2");
    // mistral: el mensaje y después el canvas; el html guarda los dos, el canvas queda cerrado, y el modelo.
    let m = b
        .abrir("prueba-l3", "mistral.html", &spec("mistral")?)
        .await?;
    let l = b.leer("prueba-l3").await;
    let cerrado = cadena(
        &m.run_script("document.getElementById('chat-side-panel').innerHTML")
            .await?,
    );
    let (texto, html) = (t(&l), txt(l.html.as_ref()));
    a.anotar(
        texto.starts_with("Aviso: la respuesta")
            && texto.find("TEXTO DEL CANVAS").is_some_and(|i| i > 0)
            && html.contains("Aviso: la respuesta")
            && html.contains("TEXTO DEL CANVAS")
            && cerrado.as_deref() == Some("")
            && txt(l.model_label.as_ref()) == "Rápido",
        "canvas de mistral",
        &format!(
            "texto \"{texto}\", canvas después {cerrado:?}, modelo {:?}",
            l.model_label
        ),
    );
    b.web.close("prueba-l3");
    Ok(())
}

async fn iframe_de_otro_origen(a: &mut Anotador, b: &Banco) -> Res {
    let real = spec("chatgpt")?;
    // En la real, el iframe es del dominio del proveedor.
    let s = con_campo(
        &real,
        &["informeEnIframe", "frameUrl"],
        Value::Text(TEST_HOSTS[1].into()),
    )?;
    b.abrir("prueba-i", "chatgpt.html", &s).await?;
    // El iframe carga después que la página.
    sleep(Duration::from_millis(500)).await?;
    let l = b.leer("prueba-i").await;
    let (texto, html) = (txt(Some(&l.text)), txt(l.html.as_ref()));
    a.anotar(
        texto.contains("\n\nINFORME DE PRUEBA") && html.contains("_reportPage_"),
        "script en un iframe de otro origen",
        &format!("texto \"{texto}\""),
    );
    a.anotar(
        l.problem.is_none()
            && !texto.starts_with("INFORME DE PRUEBA")
            && !texto.trim_start().starts_with("INFORME DE PRUEBA"),
        "la lectura junta la respuesta y el informe del iframe",
        &format!("error {:?}, texto \"{texto}\"", l.problem),
    );
    // Sin ese iframe, la burbuja sola no pasa por respuesta.
    b.describir("prueba-i", "chatgpt.html", &real)?;
    let l = b.leer("prueba-i").await;
    a.anotar(
        matches!(&l.problem, Some(Error::ReportUnreadable { id, frame }) if id == "prueba-i" && !frame.is_empty()),
        "un informe en un iframe que no se pudo leer queda como error",
        &format!("{:?}", l.problem),
    );
    b.web.close("prueba-i");
    Ok(())
}

/// El archivo se suelta sobre el compositor con un arrastre simulado. La página informa nombre y tamaño de lo que
/// recibió; adjuntar.html no tiene input, como Gemini.
async fn adjuntar(a: &mut Anotador, b: &Banco, p: &Panel) -> Res {
    let archivo = b.datos.join("adjunto.txt");
    let contenido = "Archivo de prueba, con ñ.\n";
    std::fs::write(&archivo, contenido)?;
    let esperado = format!("adjunto.txt|{}", contenido.len());
    for (pagina, s, marca, nombre) in [
        (
            "chatgpt.html",
            spec("chatgpt")?,
            "archivo",
            "adjunto soltado sobre el compositor (DevTools)",
        ),
        (
            "adjuntar.html",
            SPEC_TEXTAREA.into(),
            "adjunto",
            "adjunto soltado en una página sin input de archivo",
        ),
    ] {
        b.llevar("prueba-a", pagina, &s).await?;
        let r = b
            .web
            .attach("prueba-a", std::slice::from_ref(&archivo))
            .await;
        let visto = cadena(
            &p.run_script(&format!("document.getElementById('{marca}').textContent"))
                .await?,
        )
        .unwrap_or_default();
        a.anotar(
            r.is_ok() && visto == esperado,
            nombre,
            &format!("{r:?}, la página recibió \"{visto}\", se esperaba \"{esperado}\""),
        );
    }
    // Un archivo que no existe no se adjunta en silencio.
    let falta = b.datos.join("no-existe.txt");
    let r = b.web.attach("prueba-a", std::slice::from_ref(&falta)).await;
    a.anotar(
        r == Err(Error::FileMissing { path: falta }),
        "adjuntar un archivo que no existe avisa",
        &format!("{r:?}"),
    );
    let sin = Value::Text("#no-esta".into());
    b.describir(
        "prueba-a",
        "adjuntar.html",
        &con_campo(SPEC_TEXTAREA, &["composer", "selector"], sin)?,
    )?;
    let r = b.web.attach("prueba-a", &[archivo]).await;
    a.anotar(
        r == Err(Error::NoComposer),
        "adjuntar sin compositor avisa",
        &format!("{r:?}"),
    );
    Ok(())
}

/// El estado da scroll al contenedor que recorta el compositor e informa el zoom.
async fn compositor_recortado(a: &mut Anotador, b: &Banco) -> Res {
    let c = b
        .abrir("prueba-r", "recorte.html", &spec("chatgpt")?)
        .await?;
    let mut estado = None;
    // Uno por vuelta: la tercera ya no cambia nada.
    for _ in 0..3 {
        estado = b.estado("prueba-r").await;
    }
    let overflow = cadena(&c.run_script("JSON.stringify([getComputedStyle(document.getElementById('contenedor')).overflowY, getComputedStyle(document.getElementById('afuera')).overflowY])").await?).unwrap_or_default();
    let alcanzable = c.run_script("(() => { const c = document.getElementById('contenedor'); c.scrollTop = c.scrollHeight; const b = document.getElementById('enviar').getBoundingClientRect(); return b.bottom <= c.getBoundingClientRect().bottom; })()").await? == "true";
    a.anotar(
        overflow == "[\"auto\",\"hidden\"]" && alcanzable,
        "el contenedor que recorta el compositor gana scroll; el que no recorta, no",
        &format!("overflow-y (contenedor, afuera) {overflow}, botón alcanzable {alcanzable}"),
    );
    let zoom = estado.and_then(|e| e.zoom);
    a.anotar(
        zoom == Some(100),
        "el estado informa el zoom del panel",
        &format!("zoom {zoom:?}"),
    );
    b.web.close("prueba-r");
    Ok(())
}

/// Marca sintética en el almacenamiento del origen de prueba, en perfiles temporales.
const LEER_MARCA: &str = "localStorage.getItem('marca')";
const MARCA_Y_GALLETA: &str = "(localStorage.getItem('marca') || '') + '|' + document.cookie";

/// La última emergente del panel, distinta de la anterior, en hasta 15 s. Débil: solo el panel decide cuánto vive.
async fn esperar_emergente(p: &Panel, anterior: Option<&Weak<Panel>>) -> Res<Weak<Panel>> {
    let reloj = Instant::now();
    while reloj.elapsed() < Duration::from_secs(15) {
        if let Some(e) = p.popup()
            && anterior.is_none_or(|w| !std::ptr::eq(w.as_ptr(), Rc::as_ptr(&e)))
        {
            e.wait_loaded().await;
            return Ok(Rc::downgrade(&e));
        }
        sleep(Duration::from_millis(100)).await?;
    }
    Err("la ventana emergente no apareció en 15 s".into())
}

async fn perfiles(a: &mut Anotador, b: &Banco, p: &Panel) -> Res {
    b.llevar("prueba-a", "emergente.html", SPEC_TEXTAREA)
        .await?;
    p.run_script("localStorage.setItem('marca', 'perfil-a'); 'ok'")
        .await?;

    // La emergente, en el mismo perfil, con window.opener, y se cierra con window.close().
    const ABRIR: &str = "document.getElementById('abrir').click(); 'ok'";
    p.run_script(ABRIR).await?;
    let e = esperar_emergente(p, None)
        .await?
        .upgrade()
        .ok_or("la emergente ya no está")?;
    let opener = cadena(
        &e.run_script("window.opener ? window.opener.location.origin : null")
            .await?,
    );
    let marca = cadena(&e.run_script(LEER_MARCA).await?);
    let perfil = e.profile()?;
    a.anotar(
        opener.as_deref() == Some("https://chatcog.test")
            && marca.as_deref() == Some("perfil-a")
            && perfil == "prueba-a",
        "ventana emergente con opener en el mismo perfil",
        &format!("opener {opener:?}, perfil {perfil}, marca del perfil {marca:?}"),
    );
    e.run_script("document.getElementById('cerrar').click(); 'ok'")
        .await?;
    let reloj = Instant::now();
    while e.is_open() && reloj.elapsed() < Duration::from_secs(5) {
        sleep(Duration::from_millis(100)).await?;
    }
    a.anotar(
        !e.is_open(),
        "la emergente se cierra con window.close()",
        &format!("abierta después: {}", e.is_open()),
    );
    drop(e);
    a.anotar(
        p.popup().is_none(),
        "la emergente cerrada se libera",
        &format!("el panel todavía la tiene: {}", p.popup().is_some()),
    );
    // Dos window.open seguidas: la segunda no cierra la primera.
    p.run_script(ABRIR).await?;
    let primera = esperar_emergente(p, None).await?;
    p.run_script(ABRIR).await?;
    let segunda = esperar_emergente(p, Some(&primera)).await?;
    let abierta = |w: &Weak<Panel>| w.upgrade().is_some_and(|x| x.is_open());
    a.anotar(
        abierta(&primera) && abierta(&segunda),
        "una segunda emergente no cierra la primera",
        &format!(
            "primera abierta: {}, segunda abierta: {}",
            abierta(&primera),
            abierta(&segunda)
        ),
    );
    for w in [primera, segunda] {
        if let Some(x) = w.upgrade() {
            x.run_script("window.close(); 'ok'").await?;
        }
    }

    // Otro perfil, mismo origen, no ve la marca.
    let otro = b.abrir("prueba-b", "textarea.html", SPEC_TEXTAREA).await?;
    let otra = cadena(&otro.run_script(LEER_MARCA).await?);
    a.anotar(
        otra.is_none(),
        "aislamiento entre dos perfiles",
        &format!("prueba-b ve la marca de prueba-a: {otra:?}"),
    );
    drop(otro);
    b.web.close("prueba-b");

    // En el perfil compartido se borra solo el sitio del participante; otro host del perfil sigue.
    b.describir("prueba-a", "textarea.html", SPEC_TEXTAREA)?;
    p.run_script("document.cookie = 'galleta=a; max-age=3600; path=/'; 'ok'")
        .await?;
    let ajena = format!("https://{}/textarea.html", TEST_HOSTS[1]);
    p.navigate(&ajena).await?;
    p.run_script("localStorage.setItem('marca', 'otro'); document.cookie = 'galleta=b; max-age=3600; path=/'; 'ok'")
        .await?;
    b.web.sign_out("prueba-a").await?;
    let del_propio = cadena(&p.run_script(MARCA_Y_GALLETA).await?).unwrap_or_default();
    p.navigate(&ajena).await?;
    let del_otro = cadena(&p.run_script(MARCA_Y_GALLETA).await?).unwrap_or_default();
    a.anotar(
        del_propio == "|" && del_otro == "otro|galleta=b",
        "borrado de un solo sitio",
        &format!("propio \"{del_propio}\", el otro \"{del_otro}\""),
    );

    // Sin las páginas de prueba, un panel no deja borrar el perfil, correr un script ni usar DevTools.
    let c = navegador(&b.datos, None).create_panel(&*b.ventana, "prueba-c", RECT)?;
    let negado = c.forget_everything().await;
    a.anotar(
        negado == Err(Error::TestPagesOnly),
        "borrar el perfil entero se niega sin las páginas de prueba",
        &format!("{negado:?}"),
    );
    let (script, devtools) = (
        c.run_script("1 + 1").await,
        c.devtools("Runtime.evaluate", "{\"expression\":\"1 + 1\"}")
            .await,
    );
    a.anotar(
        script == Err(Error::TestPagesOnly) && devtools == Err(Error::TestPagesOnly),
        "correr un script y usar DevTools se niegan sin las páginas de prueba",
        &format!("{script:?}, {devtools:?}"),
    );
    let mut abiertas = Vec::new();
    for url in [
        "http://chatcog.test/textarea.html",
        "file:///C:/Windows/win.ini",
        "javascript:void 0",
        "data:text/html,x",
    ] {
        let r = c.navigate(url).await;
        if r != Err(Error::AddressNotAllowed { url: url.into() }) {
            abiertas.push((url, r));
        }
    }
    a.anotar(
        abiertas.is_empty() && c.navigations() == 0,
        "navegar acepta solo https y about:blank",
        &format!("sin negar {abiertas:?}, navegaciones {}", c.navigations()),
    );
    drop(c);

    // La página agrega un espacio después de «(»: el pegado se acepta y, como al enviar se compara con lo que quedó
    // en el compositor, el envío sale.
    b.llevar("prueba-a", "turnos.html?chip=1", SPEC_ENVIO)
        .await?;
    let texto = Text::from("Ver el comunicado oficial (https://example.org/c) y seguir.");
    let pegado = b.pegar("prueba-a", &texto, ESPERA_PEGAR).await;
    let quedo = txt(b.web.composer("prueba-a").await?.as_ref());
    let envio = b.enviar("prueba-a").await;
    a.anotar(
        pegado.is_ok() && quedo.contains("( https") && envio == [SendOutcome::Sent { seen: true }],
        "un espacio que agrega la página deja pegar y enviar",
        &format!("{pegado:?}; {envio:?}"),
    );

    // En las pruebas solo se envía en las páginas de prueba; en otro host se niega antes de tocar la página.
    b.llevar("prueba-a", "turnos.html", SPEC_ENVIO).await?;
    let pegado = b.pegar("prueba-a", &"x".into(), ESPERA_PEGAR).await;
    p.navigate("about:blank").await?;
    let envio = b.enviar("prueba-a").await;
    a.anotar(
        pegado.is_ok()
            && matches!(
                envio[..],
                [SendOutcome::NotSent(NotSent::Failed(
                    Error::SendOnTestPagesOnly { .. }
                ))]
            ),
        "enviar se niega fuera de las páginas de prueba, antes del pedido",
        &format!("{pegado:?}; {envio:?}"),
    );

    p.navigate(&format!("{ORIGEN}textarea.html")).await?;
    p.run_script("localStorage.setItem('marca', 'perfil-a'); 'ok'")
        .await?;
    p.navigate("about:blank").await?;
    p.forget_everything().await?;
    p.navigate(&format!("{ORIGEN}textarea.html")).await?;
    let despues = cadena(&p.run_script(LEER_MARCA).await?);
    a.anotar(
        despues.is_none(),
        "borrado de los datos del perfil",
        &format!("marca después de borrar: {despues:?}"),
    );
    Ok(())
}

const TURNOS: [&str; 3] = ["turno-1", "turno-2", "turno-3"];

/// Lo que cada página de turnos.html tiene como mensajes de la persona, separados por «|».
async fn mensajes(b: &Banco) -> Res<Vec<String>> {
    let mut v = Vec::new();
    for id in TURNOS {
        let p = b.web.panel(id).ok_or("sin panel")?;
        v.push(cadena(&p.run_script("mensajes()").await?).unwrap_or_default());
    }
    Ok(v)
}

/// Pega un texto en cada participante, todos a la vez, y dice cuántos quedaron pegados.
async fn pegar_a_todos(b: &Banco, textos: [&str; 3]) -> usize {
    let textos: Vec<(String, Text)> = TURNOS
        .into_iter()
        .zip(textos)
        .map(|(id, t)| (id.into(), t.into()))
        .collect();
    let r = b.web.paste(&textos, ESPERA_PEGAR).await;
    r.iter().filter(|(_, r)| r.is_ok()).count()
}

/// Sondea hasta que todos terminaron una respuesta posterior a lo último que se pegó.
async fn respondieron(b: &Banco) -> Res<bool> {
    let limite = Instant::now() + Duration::from_secs(20);
    loop {
        b.web.poll().await;
        if TURNOS.into_iter().all(|id| b.web.answered(id)) {
            return Ok(true);
        }
        if Instant::now() > limite {
            return Ok(false);
        }
        sleep(Duration::from_millis(200)).await?;
    }
}

/// Un chat por participante, varios turnos en el mismo chat: cada uno recibe su texto, solo con el «Sí» y una vez.
async fn turnos(a: &mut Anotador, b: &Banco) -> Res {
    const CADA_UNO: [SendOutcome; 3] = [const { SendOutcome::Sent { seen: true } }; 3];
    let ids: Vec<String> = TURNOS.map(String::from).into();
    let mut paneles = Vec::new();
    for id in TURNOS {
        paneles.push(b.abrir(id, "turnos.html", SPEC_ENVIO).await?);
    }
    let resultados = |r: Vec<(String, SendOutcome)>| -> Vec<SendOutcome> {
        r.into_iter().map(|(_, r)| r).collect()
    };

    // Primer turno.
    let primeros = ["uno para el 1", "uno para el 2", "uno para el 3"];
    let pegados = pegar_a_todos(b, primeros).await;
    let mut quedo = Vec::new();
    for id in TURNOS {
        quedo.push(txt(b.web.composer(id).await?.as_ref()));
    }
    a.anotar(
        pegados == 3 && quedo == primeros,
        "tres textos distintos se pegan a la vez",
        &format!("{pegados} pegados: {quedo:?}"),
    );
    let pendiente = b.web.prepare_send(&ids, Chat::New).await;
    let destinos = pendiente.destinations().to_vec();
    let sin_si = mensajes(b).await?;
    a.anotar(
        destinos == ids && sin_si == ["", "", ""],
        "sin confirmar, ninguna página tiene mensajes",
        &format!("destinos {destinos:?}, mensajes {sin_si:?}"),
    );
    drop(pendiente);
    // Un envío perdido tardaría menos que esto en verse.
    sleep(Duration::from_secs(1)).await?;
    let soltado = mensajes(b).await?;
    a.anotar(
        soltado == ["", "", ""],
        "soltar el envío preparado no envía nada",
        &format!("mensajes {soltado:?}"),
    );
    let pendiente = b.web.prepare_send(&ids, Chat::New).await;
    let repetido = b.web.prepare_send(&ids, Chat::New).await;
    let envio = resultados(pendiente.confirmed_by_person().await);
    let recibido = mensajes(b).await?;
    a.anotar(
        envio == CADA_UNO && recibido == primeros,
        "con el sí de la persona, cada página recibe el suyo una sola vez",
        &format!("{envio:?}, mensajes {recibido:?}"),
    );
    let otra_vez = resultados(repetido.confirmed_by_person().await);
    let otro = b.web.prepare_send(&ids, Chat::Ongoing).await;
    let quedan = otro.destinations().to_vec();
    drop(otro);
    let recibido = mensajes(b).await?;
    a.anotar(
        otra_vez == [const { SendOutcome::NotSent(NotSent::AlreadySent) }; 3]
            && quedan.is_empty()
            && recibido == primeros,
        "lo mismo no se envía dos veces sin pegar de nuevo",
        &format!("{otra_vez:?}, destinos {quedan:?}, mensajes {recibido:?}"),
    );

    // La respuesta.
    b.web.poll().await;
    let antes = TURNOS.map(|id| b.web.answered(id));
    for (i, p) in paneles.iter().enumerate() {
        p.run_script(&format!("responder('respuesta 1 del {}')", i + 1))
            .await?;
    }
    let despues = respondieron(b).await?;
    a.anotar(
        antes == [false; 3] && despues,
        "answered espera la respuesta nueva",
        &format!("antes {antes:?}, después {despues}"),
    );

    // Segundo turno, en el mismo chat.
    let segundos = ["dos para el 1", "dos para el 2", "dos para el 3"];
    let pegados = pegar_a_todos(b, segundos).await;
    let nuevo = b.web.prepare_send(&ids, Chat::New).await;
    let nuevo = resultados(nuevo.confirmed_by_person().await);
    let en_curso = b.web.prepare_send(&ids, Chat::Ongoing).await;
    let en_curso = resultados(en_curso.confirmed_by_person().await);
    let recibido = mensajes(b).await?;
    let esperado: Vec<String> = (0..3)
        .map(|i| format!("{}|{}", primeros[i], segundos[i]))
        .collect();
    a.anotar(
        pegados == 3
            && nuevo == [const { SendOutcome::NotSent(NotSent::AlreadySent) }; 3]
            && en_curso == CADA_UNO
            && recibido == esperado,
        "el segundo turno sale en el chat en curso y no como chat nuevo",
        &format!("New {nuevo:?}; Ongoing {en_curso:?}; mensajes {recibido:?}"),
    );
    // La respuesta del turno anterior sigue quieta en la página: no cuenta como la de este.
    sleep(Duration::from_secs(2)).await?;
    b.web.poll().await;
    let antes = TURNOS.map(|id| b.web.answered(id));
    for (i, p) in paneles.iter().enumerate() {
        p.run_script(&format!("responder('respuesta 2 del {}')", i + 1))
            .await?;
    }
    let despues = respondieron(b).await?;
    a.anotar(
        antes == [false; 3] && despues,
        "la respuesta del turno anterior no cuenta como nueva",
        &format!("antes {antes:?}, después {despues}"),
    );
    let pedidos = ["turno-3", "turno-1", "turno-2"].map(String::from);
    let leidas = b.web.read(&pedidos).await;
    let textos: Vec<(&str, &Text)> = leidas
        .iter()
        .map(|(id, r)| (id.as_str(), &r.text))
        .collect();
    let juntas = join(&textos).to_string_lossy().into_owned();
    let esperadas = "=== turno-3 ===\nrespuesta 2 del 3\n\n=== turno-1 ===\nrespuesta 2 del 1\n\n=== turno-2 ===\nrespuesta 2 del 2";
    a.anotar(
        juntas == esperadas,
        "leer trae la respuesta nueva y join las une en el orden pedido",
        &format!("{juntas:?}"),
    );

    // Tercer turno: algo cambia entre el pegado y el sí. En el 2 la persona envió a mano; en el 3, además, volvió a
    // escribir lo mismo.
    let terceros = ["tres para el 1", "tres para el 2", "tres para el 3"];
    let pegados = pegar_a_todos(b, terceros).await;
    let pendiente = b.web.prepare_send(&ids, Chat::Ongoing).await;
    paneles[0]
        .run_script("compositor.value = 'otra cosa'; 'ok'")
        .await?;
    paneles[1]
        .run_script("document.getElementById('enviar').click(); 'ok'")
        .await?;
    paneles[2]
        .run_script(
            "document.getElementById('enviar').click(); compositor.value = 'tres para el 3'; 'ok'",
        )
        .await?;
    let envio = resultados(pendiente.confirmed_by_person().await);
    let recibido = mensajes(b).await?;
    a.anotar(
        pegados == 3
            && envio
                == [
                    SendOutcome::NotSent(NotSent::TextChanged),
                    SendOutcome::NotSent(NotSent::EmptyComposer),
                    SendOutcome::NotSent(NotSent::AlreadySent),
                ]
            && recibido[0] == esperado[0]
            && recibido[1] == format!("{}|{}", esperado[1], terceros[1])
            && recibido[2] == format!("{}|{}", esperado[2], terceros[2]),
        "un texto cambiado o un envío a mano entre el pegado y el sí no envían nada",
        &format!("{envio:?}, mensajes {recibido:?}"),
    );

    // Un panel cerrado entre el pegado y el sí no detiene a los demás.
    paneles[0]
        .run_script("compositor.value = 'tres para el 1'; 'ok'")
        .await?;
    let pendiente = b.web.prepare_send(&ids[..2], Chat::Ongoing).await;
    let solo_el_1 = pendiente.destinations().to_vec();
    drop(pendiente);
    let dos = [
        ("turno-1".to_string(), Text::from("cuatro")),
        ("turno-2".to_string(), Text::from("cuatro")),
    ];
    paneles[0].run_script("compositor.value = ''; 'ok'").await?;
    let repegados = b.web.paste(&dos, ESPERA_PEGAR).await;
    let pendiente = b.web.prepare_send(&ids[..2], Chat::Ongoing).await;
    b.web.close("turno-1");
    let envio = resultados(pendiente.confirmed_by_person().await);
    a.anotar(
        solo_el_1 == ["turno-1"]
            && repegados.iter().all(|(_, r)| r.is_ok())
            && envio
                == [
                    SendOutcome::NotSent(NotSent::PanelClosed),
                    SendOutcome::Sent { seen: true },
                ],
        "un panel cerrado da PanelClosed y los demás se envían",
        &format!("con el compositor vacío fuera: {solo_el_1:?}; {envio:?}"),
    );
    for id in TURNOS {
        b.web.close(id);
    }
    Ok(())
}

/// Una página colgada a propósito (15 s de bucle) en otro perfil: el techo la corta sin bloquear a los demás.
async fn techo_externo(a: &mut Anotador, b: &Banco, p: &Panel) -> Res {
    let c = b.abrir("prueba-c", "textarea.html", SPEC_TEXTAREA).await?;
    let reloj = Instant::now();
    let wait = Duration::from_secs(3);
    let colgada = c
        .run_script("const hasta = Date.now() + 15000; while (Date.now() < hasta) {} 'fin'")
        .with_timeout(wait, Error::ScriptTimeout { wait });
    sleep(Duration::from_millis(300)).await?;
    let otro = Instant::now();
    let respuesta = p.run_script("'responde'").await?;
    let ms_otro = otro.elapsed().as_millis();
    let corte = colgada.await;
    let ms_techo = reloj.elapsed().as_millis();
    a.anotar(
        corte.is_err() && (2_900..6_000).contains(&ms_techo),
        "techo externo sobre una página colgada",
        &format!("cortó a los {ms_techo} ms: {corte:?}"),
    );
    a.anotar(
        respuesta == "\"responde\"" && ms_otro < 1_500,
        "un panel colgado no bloquea a los demás",
        &format!("el otro panel respondió en {ms_otro} ms"),
    );

    // El techo de una operación (5 s la del chat vacío) se cumple aunque el script de adentro no vuelva.
    let antes = Instant::now();
    let r = b.web.chat_is_empty("prueba-c").await;
    let ms = antes.elapsed().as_millis();
    a.anotar(
        r.is_err() && (4_900..8_000).contains(&ms),
        "techo de una operación sobre una página colgada",
        &format!("cortó a los {ms} ms: {r:?}"),
    );

    // Medido, no exigido: cuánto tarda en volver una página recargada con el bucle en curso.
    let recarga = Instant::now();
    let vuelta = match c.reload().await {
        Ok(()) => script_hasta(&c, "'vuelve'", wait).await,
        Err(e) => Err(e),
    };
    a.medido(&format!(
        "recargar una página trabada: {vuelta:?} a los {} ms del bucle de 15 s (recarga {} ms)",
        reloj.elapsed().as_millis(),
        recarga.elapsed().as_millis()
    ));
    b.web.close("prueba-c");
    Ok(())
}

/// Un surrogate suelto de la página llega intacto por el puente.
async fn surrogate_suelto(a: &mut Anotador, b: &Banco, p: &Panel) -> Res {
    b.llevar("prueba-a", "textarea.html", SPEC_TEXTAREA).await?;
    // Se arma en la página con fromCharCode y aquí por unidades UTF-16: ningún literal lo lleva.
    const EN_PAGINA: &str =
        "'a' + String.fromCharCode(0xD800) + 'b' + String.fromCharCode(0xDC00) + 'c'";
    let esperado = Text::from_utf16(&[0x61, 0xD800, 0x62, 0xDC00, 0x63]);
    let codigos = |t: Option<&Text>| {
        t.map_or("null".into(), |t| {
            let u: Vec<String> = t.to_utf16().iter().map(|c| format!("{c:04X}")).collect();
            u.join(" ")
        })
    };
    // 1. El camino de producción: pagina.js responde con JSON.stringify, que escapa el surrogate en ASCII.
    p.run_script(&format!(
        "document.getElementById('compositor').value = {EN_PAGINA}; 'ok'"
    ))
    .await?;
    let por_script = b.web.composer("prueba-a").await?;
    a.anotar(
        por_script.as_ref() == Some(&esperado),
        "surrogate suelto llega intacto por pagina.js",
        &format!("llegó {}", codigos(por_script.as_ref())),
    );
    // 2. Un script que pasa su resultado por JSON.stringify en la página, como el lector del iframe.
    let crudo = script_hasta(
        p,
        &format!("JSON.stringify({EN_PAGINA})"),
        Duration::from_secs(10),
    )
    .await?;
    let envuelto = match json::parse(&crudo) {
        Some(Value::Text(t)) => match t.as_str().and_then(json::parse) {
            Some(Value::Text(t)) => Some(t),
            _ => None,
        },
        _ => None,
    };
    a.anotar(
        envuelto.as_ref() == Some(&esperado),
        "surrogate suelto llega intacto con JSON.stringify en la página",
        &format!("llegó {}", codigos(envuelto.as_ref())),
    );
    // 3. Un emoji, que es un par de surrogates, de ida y vuelta. Escribir no pisa un compositor con texto.
    let con_emoji = Text::from("antes \u{1F600} después");
    p.run_script("document.getElementById('compositor').value = ''; 'ok'")
        .await?;
    let escrito = b.pegar("prueba-a", &con_emoji, ESPERA_PEGAR).await;
    let emoji = b.web.composer("prueba-a").await?;
    a.anotar(
        escrito.is_ok() && emoji.as_ref() == Some(&con_emoji),
        "texto fuera del plano básico llega intacto",
        &format!("{escrito:?}, llegó {}", codigos(emoji.as_ref())),
    );
    // 4. Medido, no exigido: el mismo texto devuelto crudo por ExecuteScript. Va último por si deja algo colgado.
    let crudo = script_hasta(p, EN_PAGINA, Duration::from_secs(5)).await;
    a.medido(&format!(
        "resultado crudo con un surrogate suelto: {}",
        match crudo.as_deref().map(json::parse) {
            Ok(Some(Value::Text(t))) => format!("llegó {}", codigos(Some(&t))),
            otro => format!("ExecuteScript no devuelve el texto ({otro:?})"),
        }
    ));
    Ok(())
}

/// El sondeo descarta el dato de una página que no responde y lo recupera cuando vuelve.
async fn sondeo(a: &mut Anotador, b: &Banco) -> Res {
    let c = b
        .abrir("prueba-s", "chatgpt.html", &spec("chatgpt")?)
        .await?;
    let antes = b.estado("prueba-s").await;
    // La página se cuelga 8 s a propósito: el estado no responde en su techo de 5 s.
    let reloj = Instant::now();
    let wait = Duration::from_secs(1);
    let colgada = c
        .run_script("const hasta = Date.now() + 8000; while (Date.now() < hasta) {} 'fin'")
        .with_timeout(wait, Error::ScriptTimeout { wait });
    sleep(Duration::from_millis(300)).await?;
    let vuelta = Instant::now();
    let colgado = b.estado("prueba-s").await;
    let ms = vuelta.elapsed().as_millis();
    let _ = colgada.await;
    a.anotar(
        antes.is_some() && colgado.is_none(),
        "el sondeo descarta el dato de una página que no responde",
        &format!("antes {antes:?}, colgada {colgado:?}, la vuelta tardó {ms} ms"),
    );
    sleep(Duration::from_millis(8500).saturating_sub(reloj.elapsed())).await?;
    let vuelve = b.estado("prueba-s").await;
    a.anotar(
        vuelve.is_some(),
        "el sondeo recupera el dato cuando la página vuelve",
        &format!("después {vuelve:?}"),
    );
    b.web.close("prueba-s");
    Ok(())
}

/// Se tumba el proceso de la página con DevTools: el programa recibe el tipo de la caída y el panel vuelve solo.
async fn caida_del_renderer(a: &mut Anotador, b: &Banco, p: &Panel) -> Res {
    let (caidas, nav, antes) = (p.crashes(), p.navigations(), b.fallos.borrow().len());
    // El renderer cae sin responder: la respuesta de DevTools no se espera.
    let tumbado = Instant::now();
    drop(p.devtools("Page.crash", "{}"));
    // WebView2 escribe el volcado de la página caída y recién después avisa: más de 30 s en el CI.
    let limite = tumbado + SCRIPT_TIMEOUT;
    while Instant::now() < limite && !(p.crashes() > caidas && p.navigations() > nav) {
        sleep(Duration::from_millis(100)).await?;
    }
    a.medido(&format!(
        "de Page.crash al aviso de la caída: {} ms",
        tumbado.elapsed().as_millis()
    ));
    let mut responde = String::new();
    let limite = Instant::now() + Duration::from_secs(30);
    while Instant::now() < limite && responde != "2" {
        responde = script_hasta(p, "1 + 1", Duration::from_secs(2))
            .await
            .unwrap_or_default();
        sleep(Duration::from_millis(200)).await?;
    }
    // La fecha y el archivo los pone cada programa, con el tipo que recibe aquí.
    let nuevos: Vec<String> = b.fallos.borrow()[antes..].to_vec();
    a.anotar(
        nuevos == ["ProcessFailed RENDER_PROCESS_EXITED"],
        "la caída queda en fallos.log con fecha y tipo",
        &format!("avisos: {nuevos:?}"),
    );
    a.anotar(
        p.crashes() == caidas + 1 && p.navigations() > nav && responde == "2",
        "el panel vuelve solo tras la caída",
        &format!(
            "caídas {caidas} → {}; navegaciones {nav} → {}; 1 + 1 = {responde}",
            p.crashes(),
            p.navigations()
        ),
    );
    Ok(())
}

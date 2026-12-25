//! What the panels need from WebView2 and Win32.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::num::NonZeroIsize;
use std::path::Path;
use std::rc::Rc;

use ::windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
use ::windows::Win32::Foundation::{
    CloseHandle, ERROR_CLASS_DOES_NOT_EXIST, HMODULE, HWND, LPARAM, LRESULT, POINT, RECT,
    UNICODE_STRING, WPARAM,
};
use ::windows::Win32::Graphics::Gdi::MapWindowPoints;
use ::windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleHandleExW,
};
use ::windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    SendInput, SetFocus, VIRTUAL_KEY,
};
// IStream llega con Win32_System_Com, que webview2-com-sys ya activa en windows (su CapturePreview lo pide).
use ::windows::Win32::System::Com::{IStream, STREAM_SEEK_END, STREAM_SEEK_SET};
use ::windows::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SHCreateMemStream, SetWindowSubclass,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, GW_HWNDFIRST, GW_HWNDNEXT,
    GetClassNameW, GetParent, GetWindow, GetWindowRect, HWND_BOTTOM, HWND_TOP, IDC_ARROW, IsChild,
    IsWindow, LoadCursorW, PostMessageW, RegisterClassW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SetWindowPos, UnregisterClassW, WINDOW_EX_STYLE, WM_CLOSE, WM_LBUTTONDOWN,
    WM_MBUTTONDOWN, WM_POINTERDOWN, WM_RBUTTONDOWN, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use ::windows::core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, w};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, COREWEBVIEW2_DOWNLOAD_STATE,
    COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS,
    COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW, COREWEBVIEW2_KEY_EVENT_KIND,
    COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_PERMISSION_KIND,
    COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS, COREWEBVIEW2_PERMISSION_STATE_ALLOW,
    COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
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

use crate::error::Error;
use crate::panel::Navegaciones;
use crate::reply::{Reply, channel};

/// Los contadores de panel.cpp, con el id de cada navegación para que `navegar` espere la suya.
pub(crate) fn seguir_navegaciones(
    webview: &WebView,
    nav: &Rc<RefCell<Navegaciones>>,
) -> Result<(), Error> {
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
        if crate::panel::es_cierre_de_sesion(&uri) && !(persona.as_bool() && !redirigida.as_bool())
        {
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
            e.send(());
        }
        Ok(())
    }));
    // SAFETY: la vista vive tanto como el webview, que es dueño de los manejadores.
    unsafe {
        vista
            .add_NavigationStarting(&empieza, &mut token)
            .and_then(|()| vista.add_NavigationCompleted(&termina, &mut token))
    }
    .map_err(Error::system)
}

/// D27, A2: cada ProcessFailed se avisa con su tipo. Si cayó el proceso de la página, se recarga como
/// «Recargar la página» si terminó el proceso de la página (UNRESPONSIVE solo se anota); si cayó el
/// del navegador, el panel queda marcado para crearlo de nuevo.
pub(crate) fn al_fallar(
    webview: &WebView,
    aviso: Option<crate::panel::AlFallar>,
    caidas: Rc<crate::panel::Caidas>,
) -> Result<(), Error> {
    let manejador = ProcessFailedEventHandler::create(Box::new(move |vista, args| {
        let Some(args) = args else { return Ok(()) };
        let mut tipo = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        // SAFETY: args es válido mientras dura el evento y el puntero es una variable local.
        unsafe { args.ProcessFailedKind(&mut tipo)? };
        if let Some(f) = &aviso {
            f(&format!(
                "ProcessFailed {}",
                crate::panel::tipo_de_caida(tipo.0)
            ));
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
    unsafe { webview.webview().add_ProcessFailed(&manejador, &mut token) }.map_err(Error::system)
}

/// PART-051 (CAP-017, AC8): durante una captura, cada descarga va a la carpeta .parcial y se sigue hasta que
/// termina. Fuera de una captura no se toca: WebView2 la muestra y la guarda como el navegador.
pub(crate) fn seguir_descargas(
    webview: &WebView,
    descargas: Rc<RefCell<crate::panel::Descargas>>,
) -> Result<(), Error> {
    let vista: ICoreWebView2_4 = webview.webview().cast().map_err(Error::system)?;
    let manejador = DownloadStartingEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut sugerida = PWSTR::null();
        // SAFETY: args es válido mientras dura el evento; WebView2 escribe en sugerida una cadena propia,
        // que take_pwstr libera.
        let sugerida = unsafe {
            args.ResultFilePath(&mut sugerida)?;
            webview2_com::take_pwstr(sugerida)
        };
        let nueva = match crate::panel::al_empezar_descarga(
            &mut descargas.borrow_mut(),
            Path::new(&sugerida),
        ) {
            crate::panel::AlEmpezar::DelNavegador => return Ok(()),
            // SAFETY: args es válido mientras dura el evento.
            crate::panel::AlEmpezar::Cancelar => return unsafe { args.SetCancel(true) },
            crate::panel::AlEmpezar::Guardar(n) => n,
        };
        let (d, ruta) = (descargas.clone(), nueva.clone());
        let cambia = StateChangedEventHandler::create(Box::new(move |op, _| {
            let Some(op) = op else { return Ok(()) };
            let mut estado = COREWEBVIEW2_DOWNLOAD_STATE::default();
            // SAFETY: la operación que manda el evento es válida mientras dura el evento.
            unsafe { op.State(&mut estado)? };
            if estado != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                crate::panel::al_terminar_descarga(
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
    unsafe { vista.add_DownloadStarting(&manejador, &mut token) }.map_err(Error::system)
}

/// PART-051 (CAP-017): durante una captura de binarios la página puede descargar varios archivos seguidos; el
/// permiso no se guarda en el perfil y fuera de una captura sigue como en el navegador.
pub(crate) fn permitir_descargas(
    webview: &WebView,
    descargas: Rc<RefCell<crate::panel::Descargas>>,
) -> Result<(), Error> {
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
    .map_err(Error::system)
}

pub(crate) fn servir_carpeta(webview: &WebView, carpeta: &Path) -> Result<(), Error> {
    let wv: ICoreWebView2_3 = webview.webview().cast().map_err(Error::system)?;
    for host in crate::panel::TEST_HOSTS {
        // SAFETY: los HSTRING viven durante la llamada; la vista es válida mientras viva el webview.
        unsafe {
            wv.SetVirtualHostNameToFolderMapping(
                &HSTRING::from(host),
                &HSTRING::from(carpeta.as_os_str()),
                COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW,
            )
        }
        .map_err(Error::system)?;
    }
    Ok(())
}

pub(crate) fn version(webview: &WebView) -> Result<String, Error> {
    let mut v = PWSTR::null();
    // SAFETY: WebView2 escribe una cadena propia en v, que take_pwstr libera.
    unsafe { webview.environment().BrowserVersionString(&mut v) }.map_err(Error::system)?;
    Ok(webview2_com::take_pwstr(v))
}

/// Como LineaDeComandos de panel.cpp: NtQueryInformationProcess con ProcessCommandLineInformation.
pub(crate) fn linea_de_comandos(webview: &WebView) -> Result<String, Error> {
    let mut pid = 0u32;
    // SAFETY: el puntero es una variable local.
    unsafe { webview.webview().BrowserProcessId(&mut pid) }.map_err(Error::system)?;
    // SAFETY: OpenProcess no toma punteros; el handle se cierra abajo.
    let proceso = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(Error::system)?;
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
        Err(Error::CommandLine { status: estado.0 })
    };
    // SAFETY: el handle es el que abrió OpenProcess y no se usa después.
    unsafe {
        let _ = CloseHandle(proceso);
    }
    linea
}

pub(crate) fn perfil(webview: &WebView) -> Result<String, Error> {
    let mut nombre = PWSTR::null();
    // SAFETY: la vista es válida mientras viva el webview; WebView2 escribe una cadena propia en nombre.
    unsafe {
        let vista: ICoreWebView2_13 = webview.webview().cast().map_err(Error::system)?;
        vista
            .Profile()
            .and_then(|p| p.ProfileName(&mut nombre))
            .map_err(Error::system)?;
    }
    Ok(webview2_com::take_pwstr(nombre))
}

pub(crate) fn zoom_con_teclas(webview: &WebView) -> Result<bool, Error> {
    let mut si = BOOL::default();
    // SAFETY: la vista es válida mientras viva el webview; WebView2 escribe en si; se llama en el hilo que creó la vista.
    unsafe {
        webview
            .webview()
            .Settings()
            .and_then(|c| c.IsZoomControlEnabled(&mut si))
            .map_err(Error::system)?;
    }
    Ok(si.as_bool())
}

pub(crate) fn contenedor(webview: &WebView) -> Result<isize, Error> {
    let mut hwnd = HWND::default();
    // SAFETY: el puntero es una variable local.
    unsafe { webview.controller().ParentWindow(&mut hwnd) }.map_err(Error::system)?;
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

/// PAN-012, como panel.cpp: el Tab que sale de la página devuelve el foco a la app, y las teclas de la app
/// (`BrowserOptions::app_keys`) se le entregan como teclas de verdad. Alt+F4 llega como tecla de sistema y sigue su camino.
pub(crate) fn teclado(
    webview: &WebView,
    padre: isize,
    a_la_vista: Rc<Cell<bool>>,
    teclas: Vec<u16>,
) -> Result<(), Error> {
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
            && teclas.iter().any(|t| u32::from(*t) == vk)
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
                    eprintln!("Key {vk} could not be passed on to the program.");
                }
                args.SetHandled(true)?;
            }
        }
        Ok(())
    }));
    let mut token = 0i64;
    // SAFETY: el controlador vive tanto como el webview, que es dueño de los manejadores.
    unsafe {
        controlador
            .add_MoveFocusRequested(&sale, &mut token)
            .and_then(|()| controlador.add_GotFocus(&toma, &mut token))
            .and_then(|()| controlador.add_AcceleratorKeyPressed(&tecla, &mut token))
    }
    .map_err(Error::system)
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

thread_local! {
    /// La ventana de la app de cada gancho vivo, una vez por panel.
    static GANCHOS: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

/// `clic_devuelve_el_foco` en la ventana de la app mientras quede un panel suyo: el último lo quita, porque la
/// función deja de existir si el motor está en una DLL que se descarga.
pub(crate) struct Gancho(isize);

impl Gancho {
    pub(crate) fn nuevo(padre: isize) -> Gancho {
        // SAFETY: padre es la ventana viva de la app, de este hilo; con el mismo id, la segunda vez no
        // agrega otro gancho.
        if !unsafe { SetWindowSubclass(hwnd(padre), Some(clic_devuelve_el_foco), 1, 0) }.as_bool() {
            eprintln!("The click that gives the keyboard back to the program could not be hooked.");
        }
        GANCHOS.with_borrow_mut(|v| v.push(padre));
        Gancho(padre)
    }
}

impl Drop for Gancho {
    fn drop(&mut self) {
        // try_with: al terminar el hilo, una emergente puede soltarse después de esta lista.
        let _ = GANCHOS.try_with(|v| {
            let mut v = v.borrow_mut();
            if let Some(i) = v.iter().position(|p| *p == self.0) {
                v.swap_remove(i);
            }
            if !v.contains(&self.0) {
                // SAFETY: es la misma función y el mismo id con que se puso, en el mismo hilo; si la ventana ya no
                // existe, solo falla.
                unsafe {
                    let _ = RemoveWindowSubclass(hwnd(self.0), Some(clic_devuelve_el_foco), 1);
                }
            }
        });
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
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(h))) })
    }
}

thread_local! {
    /// Las emergentes abiertas, como el mapa de panel.cpp: cada una vive hasta que se cierra su ventana.
    static EMERGENTES: RefCell<Vec<Rc<crate::panel::Panel>>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn registrar(panel: Rc<crate::panel::Panel>) {
    EMERGENTES.with_borrow_mut(|v| v.push(panel));
}

const CLASE_EMERGENTE: PCWSTR = w!("ChatCogPopup");

/// El módulo que contiene este código: el ejecutable, o la DLL donde esté el motor. La clase va a su nombre.
fn modulo() -> Result<HMODULE, Error> {
    let mut m = HMODULE::default();
    // SAFETY: con FROM_ADDRESS el nombre es una dirección de este módulo; UNCHANGED_REFCOUNT no lo retiene.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(proc_emergente as *const () as *const u16),
            &mut m,
        )
    }
    .map_err(Error::system)?;
    Ok(m)
}

/// Lo que hace falta antes de descargar el motor: las emergentes que sigan abiertas y su clase.
pub(crate) fn soltar_emergentes() {
    // Fuera del préstamo: cerrar una ventana puede llamar a proc_emergente.
    drop(EMERGENTES.take());
    if GANCHOS.with_borrow(|v| !v.is_empty()) {
        eprintln!("The engine was shut down with panels still open: unloading it now is not safe.");
    }
    if let Ok(m) = modulo() {
        // SAFETY: el nombre es estático; si la clase no se registró, solo falla.
        let quitada = unsafe { UnregisterClassW(CLASE_EMERGENTE, Some(m.into())) };
        if let Err(e) = quitada
            && e.code() != ERROR_CLASS_DOES_NOT_EXIST.to_hresult()
        {
            eprintln!("The class of the popup windows is still in use: {e}");
        }
    }
}

unsafe extern "system" fn proc_emergente(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_CLOSE {
        // Como Liberar(id) de panel.cpp: soltar el panel cierra el webview y destruye la ventana.
        let es =
            |p: &Rc<crate::panel::Panel>| p._ventana.as_ref().is_some_and(|v| v.0 == h.0 as isize);
        let panel = EMERGENTES.with_borrow_mut(|v| v.iter().position(es).map(|i| v.swap_remove(i)));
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
    comun: &Rc<crate::panel::Comun>,
    pedido: NewWindowFeatures,
) -> Result<crate::panel::Panel, Error> {
    let instancia = modulo()?;
    let wc = WNDCLASSW {
        lpfnWndProc: Some(proc_emergente),
        hInstance: instancia.into(),
        // SAFETY: un cursor del sistema.
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
        lpszClassName: CLASE_EMERGENTE,
        ..Default::default()
    };
    // Desde la segunda emergente la clase ya está y Windows la deja como estaba.
    // SAFETY: wc vive durante la llamada y su nombre es estático.
    unsafe { RegisterClassW(&wc) };
    let (ancho, alto) = match pedido.size {
        Some(t) => ((t.width as i32).max(400), (t.height as i32).max(500)),
        None => (520, 680),
    };
    // SAFETY: la clase está registrada; los textos viven durante la llamada; el dueño es la ventana de la app.
    let ventana = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASE_EMERGENTE,
            &HSTRING::from(comun.titulo.as_str()),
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
    .map_err(Error::system)?;
    let ventana = VentanaPropia(ventana.0 as isize);
    let emergente = Rc::default();
    let constructor = WebViewBuilder::new().with_environment(pedido.opener.environment);
    // Sin with_bounds: wry llena la ventana propia y la sigue al cambiar de tamaño.
    let webview = crate::panel::preparar(constructor, comun, &emergente)
        .build(&ventana)
        .map_err(Error::system)?;
    crate::panel::enganchar(webview, comun, emergente, Some(ventana))
}

/// window.close() en una emergente cierra su ventana propia, como panel.cpp (wry solo cierra la hija).
pub(crate) fn cerrar_con_la_pagina(
    webview: &WebView,
    ventana: &VentanaPropia,
) -> Result<(), Error> {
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
    .map_err(Error::system)
}

/// Un iframe del marco principal con la última URL a la que navegó (struct Marco de panel.cpp).
pub(crate) struct Marco {
    marco: ICoreWebView2Frame2,
    url: RefCell<String>,
    vivo: Cell<bool>,
}

pub(crate) type Marcos = Rc<RefCell<Vec<Rc<Marco>>>>;

/// FrameCreated de panel.cpp: cada iframe nuevo del marco principal, con su URL y si sigue vivo.
pub(crate) fn seguir_marcos(webview: &WebView) -> Result<Marcos, Error> {
    let vista: ICoreWebView2_4 = webview.webview().cast().map_err(Error::system)?;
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
    unsafe { vista.add_FrameCreated(&creado, &mut token) }.map_err(Error::system)?;
    Ok(marcos)
}

/// CC_EjecutarEnIframe: ejecuta en el último iframe vivo cuya URL contiene `url_contiene`; None si no hay.
pub(crate) fn ejecutar_en_iframe(
    marcos: &Marcos,
    url_contiene: &str,
    js: &str,
) -> Result<Option<Reply<String>>, Error> {
    // Los iframes destruidos sueltan aquí su referencia COM, no solo al crearse otro.
    marcos.borrow_mut().retain(|m| m.vivo.get());
    let marco = marcos
        .borrow()
        .iter()
        .rev()
        .find(|m| crate::panel::marco_sirve(m.vivo.get(), &m.url.borrow(), url_contiene))
        .cloned();
    let Some(m) = marco else { return Ok(None) };
    let (enviar, respuesta) = channel();
    let listo = ExecuteScriptCompletedHandler::create(Box::new(move |r, json| {
        match r {
            Ok(()) => enviar.send(json),
            Err(e) => enviar.fail(Error::FrameScript {
                message: e.to_string(),
            }),
        }
        Ok(())
    }));
    // SAFETY: el HSTRING vive durante la llamada; el iframe vive mientras lo tenga su Marco.
    unsafe { m.marco.ExecuteScript(&HSTRING::from(js), &listo) }.map_err(|e| {
        Error::FrameScript {
            message: e.to_string(),
        }
    })?;
    Ok(Some(respuesta))
}

pub(crate) fn devtools(
    webview: &WebView,
    metodo: &str,
    parametros: &str,
) -> Result<Reply<String>, Error> {
    let (enviar, respuesta) = channel();
    let listo = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |r, json| {
        match r {
            Ok(()) => enviar.send(json),
            Err(e) => enviar.fail(Error::DevTools {
                message: e.to_string(),
            }),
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
    .map_err(|e| Error::DevToolsCall {
        message: e.to_string(),
    })?;
    Ok(respuesta)
}

pub(crate) fn capturar_vista(webview: &WebView) -> Result<Reply<Vec<u8>>, Error> {
    // SAFETY: sin datos iniciales; el flujo es nuestro y vive en el manejador hasta leerlo.
    let flujo = unsafe { SHCreateMemStream(None) }.ok_or(Error::PreviewStream)?;
    let (enviar, respuesta) = channel();
    let leer = flujo.clone();
    let listo = CapturePreviewCompletedHandler::create(Box::new(move |r| {
        match r.and_then(|()| bytes_del_flujo(&leer)) {
            Ok(png) => enviar.send(png),
            Err(e) => enviar.fail(Error::Preview {
                message: e.to_string(),
            }),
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
    .map_err(|e| Error::Preview {
        message: e.to_string(),
    })?;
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

pub(crate) fn borrar_datos(webview: &WebView) -> Result<Reply<()>, Error> {
    let (enviar, respuesta) = channel();
    let listo = ClearBrowsingDataCompletedHandler::create(Box::new(move |r| {
        match r {
            Ok(()) => enviar.send(()),
            Err(e) => enviar.fail(Error::Forget {
                message: e.to_string(),
            }),
        }
        Ok(())
    }));
    // SAFETY: la vista es válida mientras viva el webview; el manejador vive hasta que WebView2 lo suelta.
    unsafe {
        let vista: ICoreWebView2_13 = webview.webview().cast().map_err(Error::system)?;
        let perfil: ICoreWebView2Profile2 = vista
            .Profile()
            .and_then(|p| p.cast())
            .map_err(Error::system)?;
        perfil.ClearBrowsingDataAll(&listo)
    }
    .map_err(|e| Error::Forget {
        message: e.to_string(),
    })?;
    Ok(respuesta)
}

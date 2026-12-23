//! El programa que carga la DLL: su ventana Win32, su bucle y una llamada a tick por cuadro.

use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, FreeLibrary, HMODULE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetThreadDescription, OpenThread, THREAD_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW,
    GetClassInfoW, MSG, PM_REMOVE, PeekMessageW, PostMessageW, RegisterClassW, SendMessageW,
    TranslateMessage, WINDOW_EX_STYLE, WM_CLOSE, WM_LBUTTONDOWN, WNDCLASSW, WS_CHILD,
    WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{HSTRING, PCSTR, PCWSTR, s, w};

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Un cuadro a 60 por segundo.
const CUADRO: Duration = Duration::from_millis(16);
const TECHO: Duration = Duration::from_secs(60);
const EMERGENTE: PCWSTR = w!("ChatCogPopup");

// Lo que devuelve tick, como lo documenta la DLL.
const CARGADA: i32 = 1;
const PEGADO: i32 = 2;
const ENVIADO: i32 = 3;

/// Como la devuelve GetProcAddress, sin su firma.
type Suelta = unsafe extern "system" fn() -> isize;
type Start = extern "C" fn(isize) -> i32;
type Tick = extern "C" fn() -> i32;
type Orden = extern "C" fn();

struct Dll {
    modulo: HMODULE,
    start: Start,
    tick: Tick,
    yes: Orden,
    stop: Orden,
}

impl Dll {
    fn cargar(ruta: &HSTRING) -> Res<Dll> {
        // SAFETY: la DLL es la del ejemplo library.rs, y cada función tiene ahí la firma que se le da aquí.
        unsafe {
            let modulo = LoadLibraryW(ruta)?;
            let busca = |nombre: PCSTR| {
                GetProcAddress(modulo, nombre).ok_or_else(windows::core::Error::from_thread)
            };
            Ok(Dll {
                modulo,
                start: std::mem::transmute::<Suelta, Start>(busca(s!("start"))?),
                tick: std::mem::transmute::<Suelta, Tick>(busca(s!("tick"))?),
                yes: std::mem::transmute::<Suelta, Orden>(busca(s!("yes"))?),
                stop: std::mem::transmute::<Suelta, Orden>(busca(s!("stop"))?),
            })
        }
    }
}

unsafe extern "system" fn procesar(h: HWND, mensaje: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: son los mismos argumentos con que Windows llamó a esta función.
    unsafe { DefWindowProcW(h, mensaje, w, l) }
}

/// La ventana del programa y un control suyo, que tiene el teclado.
fn ventana() -> Res<(HWND, HWND)> {
    // SAFETY: la clase y las ventanas son de este proceso y de este hilo, y las cadenas son estáticas.
    unsafe {
        let modulo = GetModuleHandleW(None)?;
        let clase = WNDCLASSW {
            lpfnWndProc: Some(procesar),
            hInstance: modulo.into(),
            lpszClassName: w!("chatcog-library"),
            ..Default::default()
        };
        if RegisterClassW(&clase) == 0 {
            return Err(windows::core::Error::from_thread().into());
        }
        let v = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            clase.lpszClassName,
            w!("chatcog library"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            800,
            600,
            None,
            None,
            Some(modulo.into()),
            None,
        )?;
        let control = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("BUTTON"),
            w!("control"),
            WS_CHILD | WS_VISIBLE,
            620,
            10,
            120,
            30,
            Some(v),
            None,
            Some(modulo.into()),
            None,
        )?;
        Ok((v, control))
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

/// Un clic en el fondo de la ventana, con el teclado en su control: true si el gancho del motor lo llevó a la ventana.
fn el_clic_mueve_el_foco(v: HWND, control: HWND) -> bool {
    // SAFETY: las dos ventanas son de este hilo y siguen vivas.
    unsafe {
        let _ = SetFocus(Some(control));
        SendMessageW(v, WM_LBUTTONDOWN, Some(WPARAM(1)), Some(LPARAM(0)));
        GetFocus() == v
    }
}

/// Los hilos de este proceso que se llaman así.
fn hilos(nombre: &str) -> Res<usize> {
    let mut n = 0;
    // SAFETY: la foto y cada hilo se abren y se cierran aquí; THREADENTRY32 lleva su tamaño.
    unsafe {
        let foto = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)?;
        let mut t = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut hay = Thread32First(foto, &mut t);
        while hay.is_ok() {
            if t.th32OwnerProcessID == GetCurrentProcessId()
                && let Ok(h) = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, t.th32ThreadID)
            {
                // La cadena que devuelve Windows no se libera: es una prueba corta.
                n += usize::from(
                    GetThreadDescription(h).is_ok_and(|d| d.to_string().is_ok_and(|d| d == nombre)),
                );
                let _ = CloseHandle(h);
            }
            hay = Thread32Next(foto, &mut t);
        }
        let _ = CloseHandle(foto);
    }
    Ok(n)
}

/// Si la clase de las emergentes sigue registrada, a nombre del programa o de la DLL.
fn clase_registrada(dll: HMODULE) -> Res<bool> {
    let mut c = WNDCLASSW::default();
    // SAFETY: c es propia y los dos módulos están cargados.
    Ok(unsafe {
        GetClassInfoW(Some(GetModuleHandleW(None)?.into()), EMERGENTE, &mut c).is_ok()
            || GetClassInfoW(Some(dll.into()), EMERGENTE, &mut c).is_ok()
    })
}

fn hay_emergente() -> bool {
    // SAFETY: solo busca por el nombre de la clase, que es estático.
    unsafe { FindWindowW(EMERGENTE, None) }.is_ok()
}

#[derive(Default)]
struct Anotador {
    pasadas: u32,
    total: u32,
}

impl Anotador {
    /// Cada línea sale antes de seguir: si el proceso cae al descargar la DLL, lo anterior ya se ve.
    fn anotar(&mut self, ok: bool, nombre: &str, detalle: &str) {
        self.total += 1;
        self.pasadas += u32::from(ok);
        println!("{} {nombre}: {detalle}", if ok { "OK" } else { "FALLA" });
        if !ok && std::env::var_os("GITHUB_ACTIONS").is_some() {
            println!("::error::{nombre}: {detalle}");
        }
        let _ = std::io::stdout().flush();
    }
}

/// Llama a tick una vez por cuadro hasta el estado pedido; devuelve el último estado y el peor tick con la página
/// cargada.
fn hasta(dll: &Dll, estado: i32, seguir: impl Fn() -> bool) -> (i32, Duration) {
    let limite = Instant::now() + TECHO;
    let (mut antes, mut peor) = (0, Duration::ZERO);
    loop {
        atender_mensajes();
        let reloj = Instant::now();
        let ahora = (dll.tick)();
        if antes >= CARGADA {
            peor = peor.max(reloj.elapsed());
        }
        antes = ahora;
        if ahora < 0 || (ahora >= estado && !seguir()) || Instant::now() > limite {
            return (ahora, peor);
        }
        std::thread::sleep(CUADRO);
    }
}

fn vuelta(a: &mut Anotador, n: u32, ruta: &HSTRING, v: HWND, control: HWND) -> Res {
    let dll = Dll::cargar(ruta)?;
    let antes = el_clic_mueve_el_foco(v, control);
    let empezo = (dll.start)(v.0 as isize);
    let (estado, mut peor) = hasta(&dll, PEGADO, || !hay_emergente());
    a.anotar(
        empezo == 0 && estado == PEGADO && hay_emergente(),
        &format!("vuelta {n}: la página cargó y el texto quedó pegado"),
        &format!(
            "start {empezo}, tick {estado}, emergente {}",
            hay_emergente()
        ),
    );
    let durante = el_clic_mueve_el_foco(v, control);
    a.anotar(
        !antes && durante,
        &format!("vuelta {n}: con un panel abierto, el clic devuelve el teclado a la ventana"),
        &format!("antes de abrir {antes}, abierto {durante}"),
    );
    if n == 2 {
        (dll.yes)();
        let (estado, otro) = hasta(&dll, ENVIADO, || false);
        peor = peor.max(otro);
        a.anotar(
            estado == ENVIADO,
            "vuelta 2: con yes, lo pegado se envía",
            &format!("tick {estado}"),
        );
        // SAFETY: la emergente es de este hilo; WM_CLOSE la cierra como su botón.
        unsafe {
            PostMessageW(
                Some(FindWindowW(EMERGENTE, None)?),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            )
        }?;
        hasta(&dll, ENVIADO, hay_emergente);
        let sigue = el_clic_mueve_el_foco(v, control);
        a.anotar(
            !hay_emergente() && sigue,
            "vuelta 2: cerrada la emergente, el clic sigue devolviendo el teclado",
            &format!("emergente {}, gancho {sigue}", hay_emergente()),
        );
    }
    println!(
        "MEDIDO vuelta {n}: peor tick con la página cargada {:.2} ms",
        peor.as_secs_f64() * 1000.0
    );
    (dll.stop)();

    let quedan = hilos("temporizador")?;
    a.anotar(
        quedan == 0,
        &format!("vuelta {n}: tras stop no queda el hilo de las esperas"),
        &format!("{quedan} hilos"),
    );
    let (clase, abierta) = (clase_registrada(dll.modulo)?, hay_emergente());
    a.anotar(
        !clase && !abierta,
        &format!("vuelta {n}: tras stop no queda la ventana emergente ni su clase"),
        &format!("clase registrada {clase}, ventana abierta {abierta}"),
    );
    let gancho = el_clic_mueve_el_foco(v, control);
    a.anotar(
        !gancho,
        &format!("vuelta {n}: tras stop no queda el gancho en la ventana"),
        &format!("el clic todavía mueve el foco: {gancho}"),
    );

    // SAFETY: es el módulo que cargó esta vuelta, y desde aquí no se usa ninguna de sus funciones.
    unsafe { FreeLibrary(dll.modulo) }?;
    // SAFETY: solo pregunta por la ruta.
    let cargada = unsafe { GetModuleHandleW(ruta) }.is_ok();
    let reloj = Instant::now();
    let mut clics = 0;
    while reloj.elapsed() < Duration::from_secs(2) {
        atender_mensajes();
        el_clic_mueve_el_foco(v, control);
        clics += 1;
        std::thread::sleep(CUADRO);
    }
    a.anotar(
        !cargada,
        &format!("vuelta {n}: descargada la DLL, la ventana sigue atendiendo clics"),
        &format!("{clics} clics en 2 s, DLL cargada {cargada}"),
    );
    Ok(())
}

/// `cargo test` deja la DLL del ejemplo en target/<perfil>/examples; cuántas carpetas más abajo queda esta prueba
/// cambia con la versión de cargo.
fn ruta_de_la_dll() -> Res<PathBuf> {
    let prueba = std::env::current_exe()?;
    prueba
        .ancestors()
        .map(|carpeta| carpeta.join("examples").join("library.dll"))
        .find(|dll| dll.exists())
        .ok_or_else(|| {
            format!(
                "falta examples/library.dll sobre {}: cargo build -p chatcog --examples",
                prueba.display()
            )
            .into()
        })
}

pub fn correr() -> i32 {
    let mut a = Anotador::default();
    let mut todo = || -> Res {
        let ruta = HSTRING::from(ruta_de_la_dll()?.as_path());
        let (v, control) = ventana()?;
        for n in 1..=2 {
            vuelta(&mut a, n, &ruta, v, control)?;
        }
        // SAFETY: la creó este hilo y nadie más la destruye.
        unsafe { DestroyWindow(v) }?;
        Ok(())
    };
    if let Err(e) = todo() {
        a.anotar(
            false,
            "library",
            &format!("se cortó con una excepción: {e}"),
        );
    }
    // El proceso del navegador tarda un poco en soltar sus archivos.
    let datos = std::env::temp_dir().join(format!("chatcog-library-{}", std::process::id()));
    for _ in 0..100 {
        let _ = std::fs::remove_dir_all(&datos);
        if !datos.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    a.anotar(
        !datos.exists(),
        "carpeta temporal borrada",
        &datos.display().to_string(),
    );
    println!("Resultado: {}/{}", a.pasadas, a.total);
    i32::from(a.pasadas != a.total)
}

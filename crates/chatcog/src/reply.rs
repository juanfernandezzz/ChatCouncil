//! Waits without an executor: a one-value channel to await on the window's thread, with timeouts and pauses.

use std::collections::BinaryHeap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Condvar, Mutex};
use std::task::{Context, Poll, Waker};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::error::Error;

struct Estado<T> {
    valor: Option<Result<T, Error>>,
    waker: Option<Waker>,
    /// Ya se entregó el valor: lo que llegue después (un techo vencido) se descarta.
    entregada: bool,
}

fn completar<T>(estado: &Mutex<Estado<T>>, valor: Result<T, Error>) {
    let mut e = estado.lock().unwrap_or_else(|p| p.into_inner());
    if e.valor.is_none() && !e.entregada {
        e.valor = Some(valor);
        if let Some(w) = e.waker.take() {
            w.wake();
        }
    }
}

/// The answering side. Dropping it without answering ends the wait with an error.
pub struct ReplySender<T>(Arc<Mutex<Estado<T>>>);

/// A wait for a single value; await it on the thread that owns the window.
pub struct Reply<T>(Arc<Mutex<Estado<T>>>);

/// Makes the two sides of a one-value wait.
pub fn channel<T>() -> (ReplySender<T>, Reply<T>) {
    let estado = Arc::new(Mutex::new(Estado {
        valor: None,
        waker: None,
        entregada: false,
    }));
    (ReplySender(estado.clone()), Reply(estado))
}

impl<T> ReplySender<T> {
    /// Answers with a value.
    pub fn send(self, valor: T) {
        completar(&self.0, Ok(valor));
    }

    /// Answers with an error.
    pub fn fail(self, error: Error) {
        completar(&self.0, Err(error));
    }
}

impl<T> Drop for ReplySender<T> {
    fn drop(&mut self) {
        completar(&self.0, Err(Error::Dropped));
    }
}

impl<T> Future for Reply<T> {
    type Output = Result<T, Error>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut e = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if e.entregada {
            // Revisión PART-011, hallazgo 7: sondear de nuevo no deja la espera colgada.
            return Poll::Ready(Err(Error::AlreadyTaken));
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

impl<T: Send + 'static> Reply<T> {
    /// Ends in `error` if nothing arrives in time.
    pub fn with_timeout(self, techo: Duration, error: Error) -> Reply<T> {
        let estado = self.0.clone();
        programar(techo, move || completar(&estado, Err(error)));
        self
    }
}

/// A pause that does not block the calling thread.
pub fn sleep(d: Duration) -> Reply<()> {
    let (enviar, respuesta) = channel();
    programar(d, move || enviar.send(()));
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

struct Reloj {
    alarmas: BinaryHeap<Alarma>,
    orden: u64,
    hilo: Option<JoinHandle<()>>,
    /// Sube en cada `shutdown`: el hilo de una vuelta anterior termina aunque ya haya otro.
    vuelta: u64,
}

static RELOJ: Mutex<Reloj> = Mutex::new(Reloj {
    alarmas: BinaryHeap::new(),
    orden: 0,
    hilo: None,
    vuelta: 0,
});
static AVISO: Condvar = Condvar::new();

fn programar(en: Duration, accion: impl FnOnce() + Send + 'static) {
    let mut g = RELOJ.lock().unwrap_or_else(|p| p.into_inner());
    if g.hilo.is_none() {
        let vuelta = g.vuelta;
        // Sin el hilo ninguna espera vencería: es un fallo del sistema, no algo que la app pueda seguir sin él.
        g.hilo = Some(
            std::thread::Builder::new()
                .name("temporizador".into())
                .spawn(move || sonar(vuelta))
                .expect("the timer thread could not start"),
        );
    }
    let orden = g.orden;
    g.orden += 1;
    g.alarmas.push(Alarma {
        cuando: Instant::now() + en,
        orden,
        accion: Box::new(accion),
    });
    AVISO.notify_all();
}

fn sonar(vuelta: u64) {
    let mut g = RELOJ.lock().unwrap_or_else(|p| p.into_inner());
    while g.vuelta == vuelta {
        let ahora = Instant::now();
        match g.alarmas.peek().map(|a| a.cuando) {
            None => g = AVISO.wait(g).unwrap_or_else(|p| p.into_inner()),
            Some(cuando) if cuando > ahora => {
                g = AVISO
                    .wait_timeout(g, cuando - ahora)
                    .unwrap_or_else(|p| p.into_inner())
                    .0;
            }
            Some(_) => {
                let alarma = g.alarmas.pop();
                drop(g);
                if let Some(a) = alarma {
                    (a.accion)();
                }
                g = RELOJ.lock().unwrap_or_else(|p| p.into_inner());
            }
        }
    }
}

/// Closes the windows the pages left open, stops the thread behind the waits and drops the pending ones. A library
/// calls it before it is unloaded, once its panels are closed and from the thread that owns the window.
pub fn shutdown() {
    #[cfg(windows)]
    crate::windows::soltar_emergentes();
    let (hilo, alarmas) = {
        let mut g = RELOJ.lock().unwrap_or_else(|p| p.into_inner());
        g.vuelta += 1;
        (g.hilo.take(), std::mem::take(&mut g.alarmas))
    };
    AVISO.notify_all();
    if let Some(h) = hilo {
        let _ = h.join();
    }
    // Fuera del candado: soltar una alarma despierta a quien la esperaba.
    drop(alarmas);
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::task::Wake;

    struct Despertador(std::thread::Thread);
    impl Wake for Despertador {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    /// Espera una Respuesta en el hilo de la prueba, como lo haría el bucle de la interfaz.
    fn esperar_en_el_hilo<T>(mut r: Reply<T>) -> Result<T, Error> {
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
        let (enviar, respuesta) = channel::<u32>();
        std::thread::spawn(move || enviar.send(7));
        assert_eq!(esperar_en_el_hilo(respuesta), Ok(7));
    }

    #[test]
    fn una_respuesta_sin_enviador_es_un_error() {
        let (enviar, respuesta) = channel::<u32>();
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
        let pausas: Vec<_> = (0..300).map(|_| sleep(Duration::from_secs(5))).collect();
        let techos: Vec<_> = (0..300)
            .map(|_| {
                channel::<()>()
                    .1
                    .with_timeout(Duration::from_secs(5), Error::NoHost)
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
        let _larga = channel::<()>()
            .1
            .with_timeout(Duration::from_secs(20), Error::NoHost);
        let inicio = Instant::now();
        assert_eq!(esperar_en_el_hilo(sleep(Duration::from_millis(50))), Ok(()));
        let ms = inicio.elapsed().as_millis();
        assert!((40..1000).contains(&ms), "la pausa de 50 ms tardó {ms} ms");
    }

    #[test]
    fn una_respuesta_ya_entregada_no_queda_pendiente_para_siempre() {
        // Revisión PART-011, hallazgo 7.
        let (enviar, mut respuesta) = channel::<u32>();
        enviar.send(7);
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
        let (enviar, respuesta) = channel::<u32>();
        let inicio = Instant::now();
        let r =
            esperar_en_el_hilo(respuesta.with_timeout(Duration::from_millis(100), Error::NoHost));
        assert_eq!(r, Err(Error::NoHost));
        assert!(inicio.elapsed() < Duration::from_secs(2));
        drop(enviar);
    }
}

//! Several pages at once: opens them, pastes in them, asks how they are doing and reads them. Sending needs a person's yes.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::rc::Rc;
use std::task::Poll;
use std::time::{Duration, Instant};

use wry::raw_window_handle::HasWindowHandle;

use crate::error::Error;
use crate::json::Value;
use crate::panel::{
    AnswerFile, Browser, ErrorEnvio, PageState, Panel, PasteError, Pasted, Reading, Spec,
};
use crate::reply::sleep;
use crate::{Text, specs};

/// Tres lecturas vacías seguidas: un editor puede restaurar un borrador propio después de navegar.
const LECTURAS_VACIAS: u32 = 3;
const ENTRE_LECTURAS: Duration = Duration::from_millis(300);
const ESPERA_CHAT_NUEVO: Duration = Duration::from_secs(60);
/// Lo que se espera a que aparezca el botón que abre un chat nuevo: 50 veces cada 200 ms.
const INTENTOS_BOTON: u32 = 50;
const ENTRE_INTENTOS: Duration = Duration::from_millis(200);
const ENTRE_COMPOSITORES: Duration = Duration::from_millis(500);

/// What the chat must look like for a message to be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chat {
    /// The chat has no messages.
    New,
    /// The chat has the same messages it had when the text was pasted.
    Ongoing,
}

/// What happened with one message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendOutcome {
    /// The page was told to send; `seen` says whether the message was then seen leaving.
    Sent { seen: bool },
    /// Nothing was sent.
    NotSent(NotSent),
    /// It failed after the page was told to send, so it may have been sent. It counts as sent.
    Unknown(Error),
}

/// Why a message was not sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotSent {
    /// There is no open panel with that id.
    PanelClosed,
    /// Nothing says which text was pasted.
    UnknownText,
    /// The composer is empty.
    EmptyComposer,
    /// The composer no longer has the text that was pasted.
    TextChanged,
    /// It was already sent, or the chat has messages that were not there.
    AlreadySent,
    /// The page has no send button.
    NoButton,
    /// The send button stayed disabled.
    ButtonDisabled,
    /// It failed before the page was told to send.
    Failed(Error),
}

/// Lo que se pegó y con qué se compara al enviarlo.
#[derive(Clone)]
struct Pegado {
    texto: Text,
    /// Los mensajes de la persona y las respuestas que había en el chat, sumados.
    mensajes: i64,
    respuestas: i64,
}

#[derive(Default)]
struct Participante {
    spec: Rc<Spec>,
    panel: Option<Rc<Panel>>,
    pegado: Option<Pegado>,
    enviado: bool,
    estado: Option<PageState>,
    /// Sube con cada pegado: un estado pedido antes de pegar no dice que la respuesta nueva terminó.
    vuelta: u64,
    vuelta_del_estado: u64,
}

impl Participante {
    fn respondio(&self) -> bool {
        match (&self.estado, &self.pegado) {
            (Some(e), Some(p)) => {
                self.vuelta_del_estado == self.vuelta
                    && e.finished.is_some()
                    && e.answers > p.respuestas
            }
            _ => false,
        }
    }

    fn pegar(&mut self, pegado: Pegado) {
        self.pegado = Some(pegado);
        self.enviado = false;
        self.vuelta += 1;
    }
}

#[derive(Default)]
struct Interior {
    participantes: RefCell<HashMap<String, Participante>>,
    /// Hay una lectura de archivos en curso.
    archivos: Cell<bool>,
}

/// The pages of several participants, each one under its own id. A clone is the same gateway.
#[derive(Clone)]
pub struct Gateway(Rc<Interior>);

/// Espera a que terminen todos, avanzando juntos dentro de la misma tarea; responde en el orden de entrada.
async fn todos<F: Future>(futuros: impl IntoIterator<Item = F>) -> Vec<F::Output> {
    enum Uno<F: Future> {
        Corre(Pin<Box<F>>),
        Listo(Option<F::Output>),
    }
    let mut lista: Vec<Uno<F>> = futuros
        .into_iter()
        .map(|f| Uno::Corre(Box::pin(f)))
        .collect();
    std::future::poll_fn(|cx| {
        let mut faltan = false;
        for u in &mut lista {
            if let Uno::Corre(f) = u {
                match f.as_mut().poll(cx) {
                    Poll::Ready(v) => *u = Uno::Listo(Some(v)),
                    Poll::Pending => faltan = true,
                }
            }
        }
        if faltan {
            return Poll::Pending;
        }
        Poll::Ready(
            lista
                .iter_mut()
                .filter_map(|u| match u {
                    Uno::Listo(v) => v.take(),
                    Uno::Corre(_) => None,
                })
                .collect(),
        )
    })
    .await
}

/// Lo que respondió enviar.js, o por qué no respondió. Un estado que no se conoce pudo ser un clic.
fn resultado(r: Result<(String, bool), ErrorEnvio>) -> SendOutcome {
    let (estado, seen) = match r {
        Ok(r) => r,
        Err(e) if e.tras_el_pedido => return SendOutcome::Unknown(e.error),
        Err(e) => return SendOutcome::NotSent(NotSent::Failed(e.error)),
    };
    SendOutcome::NotSent(match estado.as_str() {
        "enviado-pulsado" => return SendOutcome::Sent { seen },
        "compositor-vacio" => NotSent::EmptyComposer,
        "compositor-distinto" => NotSent::TextChanged,
        "ya-enviado" => NotSent::AlreadySent,
        "sin-boton" => NotSent::NoButton,
        "boton-desactivado" => NotSent::ButtonDisabled,
        _ => return SendOutcome::Unknown(Error::SendUnconfirmed { answer: estado }),
    })
}

fn vacio(t: &Text) -> bool {
    t.to_string_lossy().trim().is_empty()
}

impl Gateway {
    /// Starts with the descriptions of a `specs.json` text, read once.
    pub fn new(specs: &str) -> Gateway {
        let g = Gateway(Rc::default());
        for (id, spec) in specs::all(specs) {
            let id = id.to_string_lossy();
            g.con(&id, |p| p.spec = Rc::new(Spec::from(spec)));
        }
        g
    }

    /// Gives an id its page description, new or changed; two ids may use the same provider.
    pub fn set_spec(&self, id: &str, spec: &str) {
        self.con(id, |p| p.spec = Rc::new(Spec::new(spec)));
    }

    // Un préstamo corto: nadie llama a esto con un await adentro.
    fn con<T>(&self, id: &str, f: impl FnOnce(&mut Participante) -> T) -> T {
        let mut todos = self.0.participantes.borrow_mut();
        if !todos.contains_key(id) {
            todos.insert(id.into(), Participante::default());
        }
        f(todos.get_mut(id).expect("just inserted"))
    }

    fn abierto(&self, id: &str) -> Result<(Rc<Panel>, Rc<Spec>), Error> {
        self.con(id, |p| Some((p.panel.clone()?, p.spec.clone())))
            .ok_or(Error::PanelClosed)
    }

    /// Creates the panel of an id and starts loading its page; the future ends when it has loaded.
    /// Opening an id again replaces its panel and keeps what was pasted and whether it was sent.
    pub fn open<W: HasWindowHandle>(
        &self,
        browser: &Browser,
        window: &W,
        profile: &str,
        id: &str,
        rect: (f64, f64, f64, f64),
    ) -> Result<impl Future<Output = Result<(), Error>> + 'static + use<W>, Error> {
        let panel = Rc::new(browser.create_panel(window, profile, rect)?);
        let (url, anterior) = self.con(id, |p| {
            p.estado = None;
            (p.spec.url(), p.panel.replace(panel.clone()))
        });
        // Fuera del préstamo: cerrar una página puede avisar a la app.
        drop(anterior);
        Ok(panel.navigate(&url))
    }

    /// Closes the panel of an id; what was pasted and whether it was sent stay.
    pub fn close(&self, id: &str) {
        let panel = self.con(id, |p| {
            p.estado = None;
            p.panel.take()
        });
        drop(panel);
    }

    /// The open panel of an id, to place it, focus it or look at it.
    pub fn panel(&self, id: &str) -> Option<Rc<Panel>> {
        self.0.participantes.borrow().get(id)?.panel.clone()
    }

    /// Presses the button that opens a new chat, on the pages whose description has one.
    pub async fn press_new_chat(&self, id: &str) {
        let Ok((panel, spec)) = self.abierto(id) else {
            return;
        };
        for _ in 0..INTENTOS_BOTON {
            if panel.pulsar_chat_nuevo(&spec).await || sleep(ENTRE_INTENTOS).await.is_err() {
                return;
            }
        }
    }

    /// Opens a new chat and waits until it stays empty.
    pub async fn new_chat(&self, id: &str) -> Result<(), Error> {
        let (panel, spec) = self.abierto(id)?;
        panel.navigate(&spec.url()).await?;
        self.press_new_chat(id).await;
        let limite = Instant::now() + ESPERA_CHAT_NUEVO;
        let mut vacias = 0;
        loop {
            let compositor = panel.leer_compositor(&spec).await;
            let chat = panel.chat_vacio(&spec).await;
            vacias = match (compositor, chat) {
                (Ok(Some(t)), Ok(Some(true))) if vacio(&t) => vacias + 1,
                // La página todavía está cargando, o tiene algo: se vuelve a contar.
                _ => 0,
            };
            if vacias >= LECTURAS_VACIAS {
                return Ok(());
            }
            if Instant::now() > limite || sleep(ENTRE_LECTURAS).await.is_err() {
                return Err(Error::ChatNotEmpty);
            }
        }
    }

    /// Whether the chat has no messages; None if the page cannot tell.
    pub async fn chat_is_empty(&self, id: &str) -> Result<Option<bool>, Error> {
        let (panel, spec) = self.abierto(id)?;
        panel.chat_vacio(&spec).await
    }

    /// Whether the page shows its composer, giving it up to `wait` to appear.
    pub async fn signed_in(&self, id: &str, wait: Duration) -> Result<bool, Error> {
        let (panel, spec) = self.abierto(id)?;
        let limite = Instant::now() + wait;
        loop {
            if panel.leer_compositor(&spec).await?.is_some() {
                return Ok(true);
            }
            if Instant::now() > limite {
                return Ok(false);
            }
            sleep(ENTRE_COMPOSITORES).await?;
        }
    }

    /// Erases what the site of this page stored, session included, and opens the page again.
    pub async fn sign_out(&self, id: &str) -> Result<(), Error> {
        let (panel, spec) = self.abierto(id)?;
        let url = spec.url();
        panel.borrar_sitio(&url).await?;
        panel.navigate(&url).await
    }

    /// The text in the composer; None if the page does not show one.
    pub async fn composer(&self, id: &str) -> Result<Option<Text>, Error> {
        let (panel, spec) = self.abierto(id)?;
        panel.leer_compositor(&spec).await
    }

    /// Writes each text in its page, all at once and without sending, waiting up to `wait` for each.
    pub async fn paste(
        &self,
        texts: &[(String, Text)],
        wait: Duration,
    ) -> Vec<(String, Result<Pasted, PasteError>)> {
        todos(
            texts.iter().map(|(id, texto)| async move {
                (id.clone(), self.pegar_uno(id, texto, wait).await)
            }),
        )
        .await
    }

    async fn pegar_uno(
        &self,
        id: &str,
        texto: &Text,
        espera: Duration,
    ) -> Result<Pasted, PasteError> {
        let (panel, spec) = self.abierto(id).map_err(PasteError::Failed)?;
        let e = panel.escribir(&spec, texto, espera).await?;
        self.con(id, |p| {
            p.pegar(Pegado {
                texto: e.para_enviar,
                mensajes: e.mensajes + e.respuestas,
                respuestas: e.respuestas,
            })
        });
        Ok(e.pegado)
    }

    /// Says what had been pasted before the program was opened again; a known paste is not replaced.
    pub fn remember_pasted(&self, id: &str, text: &Text) {
        self.con(id, |p| {
            p.pegado.get_or_insert_with(|| Pegado {
                texto: text.clone(),
                mensajes: 0,
                respuestas: 0,
            });
        });
    }

    /// Forgets what was pasted in an id and whether it was sent.
    pub fn forget(&self, id: &str) {
        self.con(id, |p| {
            p.pegado = None;
            p.enviado = false;
        });
    }

    /// Whether the last text pasted in an id was sent.
    pub fn is_sent(&self, id: &str) -> bool {
        self.con(id, |p| p.enviado)
    }

    /// Drops the files on the composer, in a single drag.
    pub async fn attach(&self, id: &str, files: &[PathBuf]) -> Result<(), Error> {
        let (panel, spec) = self.abierto(id)?;
        panel.adjuntar(&spec, files).await
    }

    /// Prepares sending what was pasted in these ids. It sends nothing: that takes a person's yes on the result.
    /// Leaves out what was already sent and the pages whose composer is empty.
    pub async fn prepare_send(&self, ids: &[String], chat: Chat) -> PendingSend {
        let entran = todos(ids.iter().map(|id| async move {
            !self.is_sent(id) && !matches!(self.composer(id).await, Ok(Some(t)) if vacio(&t))
        }))
        .await;
        let destinos: Vec<String> = ids
            .iter()
            .zip(entran)
            .filter(|(_, entra)| *entra)
            .map(|(id, _)| id.clone())
            .collect();
        let textos = destinos
            .iter()
            .map(|id| {
                self.con(id, |p| p.pegado.clone()).map(|p| {
                    let previos = match chat {
                        Chat::New => 0,
                        Chat::Ongoing => p.mensajes,
                    };
                    (p.texto, previos)
                })
            })
            .collect();
        PendingSend {
            gateway: self.clone(),
            destinos,
            textos,
        }
    }

    /// Asks every open page how it is doing, all at once; the one that does not answer in 5 s loses its state.
    pub async fn poll(&self) {
        let abiertos: Vec<_> = self
            .0
            .participantes
            .borrow()
            .iter()
            .filter_map(|(id, p)| Some((id.clone(), p.panel.clone()?, p.spec.clone(), p.vuelta)))
            .collect();
        todos(
            abiertos
                .into_iter()
                .map(|(id, panel, spec, vuelta)| async move {
                    let estado = panel.estado(&spec).await.ok();
                    self.con(&id, |p| {
                        // El panel pudo cambiar mientras respondía.
                        if p.panel.as_ref().is_some_and(|q| Rc::ptr_eq(q, &panel)) {
                            p.estado = estado;
                            p.vuelta_del_estado = vuelta;
                        }
                    });
                }),
        )
        .await;
    }

    /// What the page of an id said in the last poll.
    pub fn state(&self, id: &str) -> Option<PageState> {
        self.0.participantes.borrow().get(id)?.estado.clone()
    }

    /// Whether the page finished an answer to the last text pasted.
    pub fn answered(&self, id: &str) -> bool {
        self.0
            .participantes
            .borrow()
            .get(id)
            .is_some_and(Participante::respondio)
    }

    /// Reads the answers of these ids, all at once; what went wrong with one is in its reading.
    pub async fn read(&self, ids: &[String]) -> Vec<(String, Reading)> {
        todos(ids.iter().map(|id| async move {
            let lectura = match self.abierto(id) {
                Ok((panel, spec)) => {
                    let mut l = panel.leer(id, &spec).await;
                    if l.problem.is_none() {
                        (l.user_messages, l.download_link) = panel.sondear_chat(&spec).await;
                    }
                    l
                }
                Err(e) => Reading {
                    generating: Some(false),
                    problem: Some(e),
                    ..Default::default()
                },
            };
            (id.clone(), lectura)
        }))
        .await
    }

    /// Saves the images and files of the last answer of an id in `folder`, one page at a time.
    pub async fn files(&self, id: &str, folder: &Path) -> Result<Vec<AnswerFile>, Error> {
        struct Turno<'a>(&'a Cell<bool>);
        impl Drop for Turno<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let (panel, spec) = self.abierto(id)?;
        // Las descargas de todos los paneles pasan por el mismo manejador del navegador.
        while self.0.archivos.replace(true) {
            sleep(Duration::from_millis(100)).await?;
        }
        let _turno = Turno(&self.0.archivos);
        panel.capturar_binarios(&spec, folder).await
    }

    /// What the page description finds in the page, to see why something fails. It only reads.
    pub async fn diagnose(&self, id: &str) -> Result<Value, Error> {
        let (panel, spec) = self.abierto(id)?;
        panel.diagnostico(&spec).await
    }
}

/// Messages ready to be sent, waiting for a person's yes. Dropping it sends nothing.
#[must_use = "nothing is sent until confirmed_by_person"]
pub struct PendingSend {
    gateway: Gateway,
    destinos: Vec<String>,
    /// Con cada destino, el texto que se pegó y los mensajes que debe tener el chat.
    textos: Vec<Option<(Text, i64)>>,
}

impl PendingSend {
    /// The ids it would send in, to show them to the person.
    pub fn destinations(&self) -> &[String] {
        &self.destinos
    }

    /// Sends once in every destination, all at once. Call it only after a person said yes to these destinations.
    pub async fn confirmed_by_person(self) -> Vec<(String, SendOutcome)> {
        let gateway = &self.gateway;
        todos(
            self.destinos
                .iter()
                .zip(self.textos)
                .map(|(id, texto)| async move {
                    let enviar = async {
                        let Ok((panel, spec)) = gateway.abierto(id) else {
                            return SendOutcome::NotSent(NotSent::PanelClosed);
                        };
                        let Some((texto, previos)) = texto else {
                            return SendOutcome::NotSent(NotSent::UnknownText);
                        };
                        // Se marca antes de pedirlo: un segundo «Sí» no puede enviar lo mismo dos veces.
                        if gateway.con(id, |p| std::mem::replace(&mut p.enviado, true)) {
                            return SendOutcome::NotSent(NotSent::AlreadySent);
                        }
                        let r = resultado(panel.pulsar_enviar(&spec, &texto, previos).await);
                        if matches!(r, SendOutcome::NotSent(_)) {
                            gateway.con(id, |p| p.enviado = false);
                        }
                        r
                    };
                    (id.clone(), enviar.await)
                }),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::Finish;
    use crate::{Tasks, channel};

    /// Corre un futuro que no toca una página.
    fn correr<T: 'static>(f: impl Future<Output = T> + 'static) -> T {
        let salida = Rc::new(RefCell::new(None));
        let (tareas, aqui) = (Tasks::default(), salida.clone());
        tareas.spawn(async move {
            let v = f.await;
            *aqui.borrow_mut() = Some(v);
        });
        while tareas.tick() > 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        salida.take().expect("terminó")
    }

    fn estado(finished: Option<Finish>, answers: i64) -> PageState {
        PageState {
            generating: None,
            finished,
            zoom: None,
            messages: 1,
            answers,
        }
    }

    #[test]
    fn todos_avanza_junto_y_responde_en_orden() {
        let (enviar_a, a) = channel::<u8>();
        let (enviar_b, b) = channel::<u8>();
        let orden = Rc::new(RefCell::new(Vec::new()));
        let visto = orden.clone();
        let r = correr(async move {
            // El primero solo termina si el segundo avanzó.
            let primero: Pin<Box<dyn Future<Output = u8>>> = Box::pin(async move {
                let v = a.await.unwrap();
                enviar_b.send(2);
                v
            });
            let segundo: Pin<Box<dyn Future<Output = u8>>> = Box::pin(async move {
                enviar_a.send(1);
                let v = b.await.unwrap();
                visto.borrow_mut().push(v);
                v
            });
            todos([primero, segundo]).await
        });
        assert_eq!(r, [1, 2]);
        assert_eq!(*orden.borrow(), [2]);
        assert!(correr(todos(Vec::<std::future::Ready<()>>::new())).is_empty());
    }

    #[test]
    fn an_id_without_an_open_panel_says_so_everywhere() {
        let g = Gateway::new(r#"{"specs":{"x":{"a":1}}}"#);
        let ids = vec!["x".to_string(), "otro".to_string()];
        g.remember_pasted("x", &"hola".into());
        let (h, i) = (g.clone(), ids.clone());
        correr(async move {
            assert_eq!(h.composer("x").await, Err(Error::PanelClosed));
            assert_eq!(h.new_chat("x").await, Err(Error::PanelClosed));
            assert_eq!(h.attach("x", &[]).await, Err(Error::PanelClosed));
            let r = h.paste(&[("x".into(), "a".into())], Duration::ZERO).await;
            assert_eq!(r[0].1, Err(PasteError::Failed(Error::PanelClosed)));
            let l = h.read(&i).await;
            assert_eq!(l.len(), 2);
            assert_eq!(l[1].0, "otro");
            assert_eq!(l[1].1.problem, Some(Error::PanelClosed));
            // Sin panel sí entra: su resultado dice por qué no se envió, y después se puede enviar.
            let p = h.prepare_send(&i, Chat::New).await;
            assert_eq!(p.destinations(), i);
            let r = p.confirmed_by_person().await;
            for (_, o) in r {
                assert_eq!(o, SendOutcome::NotSent(NotSent::PanelClosed));
            }
        });
        assert!(!g.is_sent("x"));
        assert!(g.panel("x").is_none());
    }

    #[test]
    fn a_sent_id_is_left_out_until_something_is_pasted_or_forgotten() {
        let g = Gateway::new("{}");
        g.con("x", |p| p.enviado = true);
        let destinos = |g: &Gateway| {
            let g = g.clone();
            correr(async move {
                g.prepare_send(&["x".into()], Chat::Ongoing)
                    .await
                    .destinations()
                    .to_vec()
            })
        };
        assert!(destinos(&g).is_empty());
        g.remember_pasted("x", &"a".into());
        assert!(destinos(&g).is_empty(), "recordar no vuelve a habilitar");
        g.con("x", |p| {
            p.pegar(Pegado {
                texto: "b".into(),
                mensajes: 2,
                respuestas: 1,
            })
        });
        assert_eq!(destinos(&g), ["x"]);
        g.con("x", |p| p.enviado = true);
        g.forget("x");
        assert_eq!(destinos(&g), ["x"]);
    }

    #[test]
    fn remembering_does_not_replace_what_is_known() {
        let g = Gateway::new("{}");
        let texto = |g: &Gateway| g.con("x", |p| p.pegado.clone().map(|p| (p.texto, p.mensajes)));
        g.remember_pasted("x", &"antes".into());
        assert_eq!(texto(&g), Some(("antes".into(), 0)));
        g.remember_pasted("x", &"otro".into());
        assert_eq!(texto(&g), Some(("antes".into(), 0)));
    }

    #[test]
    fn answered_needs_a_finished_answer_after_the_last_paste() {
        let mut p = Participante {
            estado: Some(estado(Some(Finish::Seen), 1)),
            ..Default::default()
        };
        assert!(!p.respondio(), "no se pegó nada");
        p.pegar(Pegado {
            texto: "a".into(),
            mensajes: 2,
            respuestas: 1,
        });
        p.estado = Some(estado(Some(Finish::Seen), 2));
        assert!(!p.respondio(), "ese estado se pidió antes de pegar");
        p.vuelta_del_estado = p.vuelta;
        assert!(p.respondio());
        p.estado = Some(estado(Some(Finish::Deduced), 1));
        assert!(!p.respondio(), "es la respuesta de antes");
        p.estado = Some(estado(None, 2));
        assert!(!p.respondio(), "todavía escribe");
    }

    #[test]
    fn only_what_surely_was_not_sent_says_not_sent() {
        let de = |e: &str| resultado(Ok((e.into(), false)));
        assert_eq!(
            resultado(Ok(("enviado-pulsado".into(), true))),
            SendOutcome::Sent { seen: true }
        );
        for (estado, motivo) in [
            ("compositor-vacio", NotSent::EmptyComposer),
            ("compositor-distinto", NotSent::TextChanged),
            ("ya-enviado", NotSent::AlreadySent),
            ("sin-boton", NotSent::NoButton),
            ("boton-desactivado", NotSent::ButtonDisabled),
        ] {
            assert_eq!(de(estado), SendOutcome::NotSent(motivo));
            // La lista es la de enviar.js.
            assert!(include_str!("../page/enviar.js").contains(&format!("\"{estado}\"")));
        }
        assert!(matches!(de("otro"), SendOutcome::Unknown(_)));
        let fallo = |tras_el_pedido| {
            resultado(Err(ErrorEnvio {
                error: Error::Dropped,
                tras_el_pedido,
            }))
        };
        assert_eq!(fallo(true), SendOutcome::Unknown(Error::Dropped));
        assert_eq!(
            fallo(false),
            SendOutcome::NotSent(NotSent::Failed(Error::Dropped))
        );
    }

    #[test]
    fn a_description_is_read_once_and_can_be_replaced() {
        let g = Gateway::new(r#"{"specs":{"x":{"newConversationUrl":"https://x.test/"}}}"#);
        let url = |id: &str| g.con(id, |p| p.spec.url());
        assert_eq!(url("x"), "https://x.test/");
        assert_eq!(url("y"), "about:blank");
        g.set_spec("y", r#"{"newConversationUrl":"https://y.test/"}"#);
        assert_eq!(url("y"), "https://y.test/");
    }
}

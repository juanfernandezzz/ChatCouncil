//! Lo que da el motor, con los textos y los tipos de la app.

use std::time::Duration;

use chatcog::specs::provider_name;
use chatcog::{AnswerFile, Error, FileProblem, Origin, PasteError, Reading, Text, json};
use nucleo::archivos::{self, Entrega};
use nucleo::puerta::Lectura;

/// El texto de la app para cada error del motor.
pub fn error(e: &Error) -> String {
    let s = |d: &Duration| segundos(*d);
    match e {
        Error::System { message } | Error::Page { message } => message.clone(),
        Error::Dropped => "se cortó sin respuesta".into(),
        Error::AlreadyTaken => "la respuesta ya se entregó".into(),
        Error::NavigateTimeout { url, wait } => {
            format!("No se pudo navegar a {url}: sin respuesta en {} s.", s(wait))
        }
        Error::ReloadTimeout { wait } => {
            format!("No se pudo recargar: sin respuesta en {} s.", s(wait))
        }
        Error::SignOutBlocked { url } => {
            format!("La navegación a {url} se bloqueó: es un cierre de sesión.")
        }
        Error::ScriptTimeout { wait } => format!(
            "No se pudo ejecutar un script: sin respuesta en {} s.",
            s(wait)
        ),
        Error::OperationTimeout { operation, wait } => format!(
            "pagina.js, {operation}: sin resultado en {} s.",
            wait.as_secs()
        ),
        Error::UnknownOperation { operation } => {
            format!("{operation} no es una operación permitida del script de página.")
        }
        Error::PageScriptNotLoaded { answer } => {
            format!("el script de página no cargó: {answer}")
        }
        Error::ScriptNotLoaded { script, answer } => {
            // Los nombres que el aviso decía antes de que los scripts pasaran al motor.
            let script = match script.as_str() {
                "__chatcogSend" => "__ccEnviar",
                "__chatcogAll" => "__ccTodos",
                "__chatcogFiles" => "__ccBinarios",
                otro => otro,
            };
            format!("{script} no cargó: {answer}")
        }
        Error::RequestRejected { answer } => {
            format!("el script de página no tomó el pedido: {answer}")
        }
        Error::RequestNotJson { message } => {
            no_tomado(&format!("error: el pedido no es JSON ({message})"))
        }
        Error::RequestUnknown { operation } => {
            no_tomado(&format!("error: operación desconocida: {operation}"))
        }
        Error::RequestLost { id } => format!("pedido desconocido: {id}"),
        Error::AnswerNotJson { answer } => {
            format!("consultar respondió algo que no es JSON: {answer}")
        }
        Error::SendWithoutPageScript => "pagina.js no está cargado: no se envía".into(),
        Error::ReadWithoutPageScript => "pagina.js no está cargado: no se lee".into(),
        Error::WriteUnconfirmed { answer } => format!("escribir no dijo ok: {answer}"),
        Error::SendUnconfirmed { answer } => format!("enviar.js respondió «{answer}»."),
        Error::PageFailure { shown } => format!(
            "la página mostró «{shown}» en lugar de la respuesta: recárgala y vuelve a capturar"
        ),
        Error::UserMessageNotFound => {
            "no se encontró el mensaje del usuario: no se sabe desde dónde leer".into()
        }
        Error::ReportUnreadable { id, frame } => format!(
            "el informe de {} está en un iframe ({frame}) que no se pudo leer: la burbuja sola no es la respuesta",
            provider_name(id)
        ),
        Error::FrameTimeout { wait } => {
            format!("No se pudo leer el iframe: sin respuesta en {} s.", s(wait))
        }
        Error::FrameScript { message } => format!("ExecuteScript en el iframe falló: {message}"),
        Error::FrameNotJson { answer } => {
            format!("el iframe respondió algo que no es JSON: {answer}")
        }
        Error::DevToolsTimeout { method, wait } => format!(
            "No se pudo llamar a DevTools {method}: sin respuesta en {} s.",
            s(wait)
        ),
        Error::DevToolsCall { message } => format!("CallDevToolsProtocolMethod falló: {message}"),
        Error::DevTools { message } => format!("DevTools falló: {message}"),
        Error::PreviewTimeout { wait } => format!(
            "No se pudo capturar la página: sin respuesta en {} s.",
            s(wait)
        ),
        Error::PreviewStream => "SHCreateMemStream no dio un flujo".into(),
        Error::Preview { message } => format!("CapturePreview falló: {message}"),
        Error::ForgetTimeout { wait } => format!(
            "No se pudo borrar los datos del perfil: sin respuesta en {} s.",
            s(wait)
        ),
        Error::Forget { message } => format!("ClearBrowsingDataAll falló: {message}"),
        Error::TestPagesOnly => "Borrar todos los datos del perfil solo se permite en las pruebas: en el perfil real cerraría todas las sesiones.".into(),
        Error::NoHost => "sin host".into(),
        Error::SendOnTestPagesOnly { host } => {
            format!("en las pruebas solo se envía en las páginas de prueba, no en {host}")
        }
        Error::AddressNotAllowed { url } => {
            format!("La dirección {url} no se abre en un panel: solo las que empiezan por https.")
        }
        Error::PanelClosed => "el panel no está abierto".into(),
        Error::ChatNotEmpty => crate::interfaz::NO_QUEDO_VACIA.into(),
        Error::BadAddress { url } => {
            format!("La URL {url} no tiene esquema y host: no se puede borrar su sitio.")
        }
        Error::FileMissing { path } => format!(
            "No existe el archivo {}: no se puede adjuntar.",
            path.display()
        ),
        Error::NoComposer => "No está el compositor: no hay dónde soltar el archivo.".into(),
        Error::Folder { path, message } => {
            format!("no se pudo crear {}: {message}", path.display())
        }
        Error::CommandLine { status } => {
            format!("NtQueryInformationProcess devolvió {status:#x}")
        }
    }
}

/// El aviso decía la respuesta del script tal como llegaba, en JSON.
fn no_tomado(respuesta: &str) -> String {
    let mut j = Vec::new();
    json::escape(&respuesta.into(), &mut j);
    format!(
        "el script de página no tomó el pedido: {}",
        String::from_utf8_lossy(&j)
    )
}

/// Los segundos como `{ms / 1000.0:0.#}` de C#: «3», «0.5», «90».
fn segundos(d: Duration) -> String {
    let s = format!("{:.1}", d.as_secs_f64());
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// El texto de la app para un pegado que no asentó.
pub fn al_pegar(e: &PasteError) -> String {
    match e {
        PasteError::NoComposer => "compositor no encontrado: no se escribió nada".into(),
        PasteError::Draft { .. } => {
            "el compositor ya tenía texto: no se escribe encima de un borrador".into()
        }
        PasteError::Changed {
            written, present, ..
        } => format!(
            "el texto no quedó en el compositor ({present} de {written} caracteres): revisa el panel y vuelve a pegar"
        ),
        PasteError::Failed(e) => error(e),
    }
}

/// Un resultado del motor con el error ya en el texto de la app.
pub trait EnTexto<T> {
    fn en_texto(self) -> Result<T, String>;
}

impl<T> EnTexto<T> for Result<T, Error> {
    fn en_texto(self) -> Result<T, String> {
        self.map_err(|e| error(&e))
    }
}

impl<T> EnTexto<T> for Result<T, PasteError> {
    fn en_texto(self) -> Result<T, String> {
        self.map_err(|e| al_pegar(&e))
    }
}

/// Los archivos de la respuesta van después de su texto, cada uno con su título; al final, las fuentes que la página
/// muestra aparte (PART-051, CAP-018), en cualquier etapa.
pub fn lectura(id: &str, r: Reading) -> Lectura {
    // Por unidades UTF-16: un surrogate suelto se conserva.
    let mut u = r.text.to_utf16();
    for (titulo, contenido) in &r.files {
        let titulo = if titulo.is_empty() {
            "(archivo sin nombre)"
        } else {
            titulo
        };
        u.extend(format!("\n\n=== ARCHIVO: {titulo} ===\n").encode_utf16());
        match contenido {
            Some(t) => u.extend(t.to_utf16()),
            None => {
                u.extend("(no se pudo leer el contenido de este archivo en 15 s)".encode_utf16())
            }
        }
    }
    if !r.sources.is_empty() {
        let mut bloque = String::from("\n\nFuentes que la página muestra aparte:");
        for (texto, url) in &r.sources {
            bloque.push_str(&format!("\n- {texto} — {url}"));
        }
        u.extend(bloque.encode_utf16());
    }
    Lectura {
        id: id.into(),
        text: Text::from_utf16(&u),
        generating: r.generating,
        completion_kind: r.completion_kind,
        quiescence_ms: r.quiescence_ms,
        model_label: r.model_label,
        user_text: r.user_text,
        fuentes_href: r.source_links,
        html: r.html,
        error: r.problem.map(|e| error(&e).into()),
    }
}

pub fn entrega(a: AnswerFile) -> Entrega {
    Entrega {
        origen: match a.origin {
            Origin::Image => "imagen",
            Origin::Download => "descarga",
        },
        nombre: a.name,
        archivo: a.file.map_err(|p| match p {
            FileProblem::TooMany => archivos::MOTIVO_TOPE,
            FileProblem::OutOfTime => archivos::MOTIVO_TIEMPO_RESPUESTA,
            FileProblem::NotDelivered => archivos::MOTIVO_NO_ENTREGO,
            FileProblem::TooBig => archivos::MOTIVO_GRANDE,
            FileProblem::NotStarted => archivos::MOTIVO_NO_EMPEZO,
            FileProblem::NotFinished => archivos::MOTIVO_NO_TERMINO,
        }),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn las_fuentes_aparte_van_al_final_del_texto() {
        let r = Reading {
            // Un surrogate suelto llega igual.
            text: Text::from_utf16(&[0x61, 0xD800]),
            sources: vec![
                ("Una".into(), "https://x.test/1".into()),
                ("Otra".into(), "https://x.test/2".into()),
            ],
            ..Default::default()
        };
        let mut esperado = vec![0x61, 0xD800];
        esperado.extend("\n\nFuentes que la página muestra aparte:\n- Una — https://x.test/1\n- Otra — https://x.test/2".encode_utf16());
        assert_eq!(lectura("grok", r).text.to_utf16(), esperado);
        assert!(
            lectura("grok", Reading::default())
                .text
                .to_utf16()
                .is_empty()
        );
    }

    #[test]
    fn cada_archivo_que_no_se_guardo_dice_su_motivo() {
        let de = |p| {
            entrega(AnswerFile {
                origin: Origin::Image,
                name: "x".into(),
                file: Err(p),
            })
        };
        for (p, texto) in [
            (
                FileProblem::TooMany,
                "pasó el tope de 12 archivos por respuesta",
            ),
            (
                FileProblem::OutOfTime,
                "se acabó el tiempo de captura de esta respuesta (90 s)",
            ),
            (FileProblem::NotDelivered, "la página no entregó el archivo"),
            (FileProblem::TooBig, "pesa más de 25 MB"),
            (
                FileProblem::NotStarted,
                "la página no empezó la descarga en 10 s",
            ),
            (FileProblem::NotFinished, "la descarga no terminó en 30 s"),
        ] {
            let e = de(p);
            assert_eq!((e.origen, e.archivo), ("imagen", Err(texto)));
        }
        let e = entrega(AnswerFile {
            origin: Origin::Download,
            name: "a.pdf".into(),
            file: Ok("a".into()),
        });
        assert_eq!(
            (e.origen, e.nombre.as_str(), e.archivo),
            ("descarga", "a.pdf", Ok("a".into()))
        );
        assert_eq!(chatcog::MAX_FILES, archivos::TOPE_ARCHIVOS);
    }

    #[test]
    fn cada_error_del_motor_dice_el_texto_de_siempre() {
        let s = Duration::from_secs;
        let t = |x: &str| x.to_string();
        let casos: [(Error, &str); 46] = [
            (
                Error::System {
                    message: t("Acceso denegado. (0x80070005)"),
                },
                "Acceso denegado. (0x80070005)",
            ),
            (Error::Dropped, "se cortó sin respuesta"),
            (Error::AlreadyTaken, "la respuesta ya se entregó"),
            (
                Error::NavigateTimeout {
                    url: t("https://x.test/a"),
                    wait: s(30),
                },
                "No se pudo navegar a https://x.test/a: sin respuesta en 30 s.",
            ),
            (
                Error::ReloadTimeout { wait: s(30) },
                "No se pudo recargar: sin respuesta en 30 s.",
            ),
            (
                Error::SignOutBlocked {
                    url: t("https://x.test/logout"),
                },
                "La navegación a https://x.test/logout se bloqueó: es un cierre de sesión.",
            ),
            (
                Error::ScriptTimeout {
                    wait: Duration::from_millis(500),
                },
                "No se pudo ejecutar un script: sin respuesta en 0.5 s.",
            ),
            (
                Error::OperationTimeout {
                    operation: t("leer"),
                    wait: s(60),
                },
                "pagina.js, leer: sin resultado en 60 s.",
            ),
            (
                Error::UnknownOperation {
                    operation: t("clic"),
                },
                "clic no es una operación permitida del script de página.",
            ),
            (
                Error::PageScriptNotLoaded { answer: t("null") },
                "el script de página no cargó: null",
            ),
            (
                Error::ScriptNotLoaded {
                    script: t("__chatcogSend"),
                    answer: t("null"),
                },
                "__ccEnviar no cargó: null",
            ),
            (
                Error::RequestRejected { answer: t("null") },
                "el script de página no tomó el pedido: null",
            ),
            (
                Error::RequestNotJson {
                    message: t("Unexpected \"x\""),
                },
                "el script de página no tomó el pedido: \"error: el pedido no es JSON (Unexpected \\\"x\\\")\"",
            ),
            (
                Error::RequestUnknown {
                    operation: t("clic"),
                },
                "el script de página no tomó el pedido: \"error: operación desconocida: clic\"",
            ),
            (
                Error::RequestLost { id: t("pedido-3") },
                "pedido desconocido: pedido-3",
            ),
            (
                Error::AnswerNotJson { answer: t("null") },
                "consultar respondió algo que no es JSON: null",
            ),
            (
                Error::Page {
                    message: t("Illegal invocation"),
                },
                "Illegal invocation",
            ),
            (
                Error::SendWithoutPageScript,
                "pagina.js no está cargado: no se envía",
            ),
            (
                Error::ReadWithoutPageScript,
                "pagina.js no está cargado: no se lee",
            ),
            (
                Error::WriteUnconfirmed { answer: t("Null") },
                "escribir no dijo ok: Null",
            ),
            (
                Error::SendUnconfirmed { answer: t("x") },
                "enviar.js respondió «x».",
            ),
            (Error::PanelClosed, "el panel no está abierto"),
            (
                Error::ChatNotEmpty,
                "la conversación nueva no quedó vacía: no se pega, porque el modelo leería su propia respuesta. Abre una conversación nueva a mano y vuelve a pegar",
            ),
            (
                Error::AddressNotAllowed {
                    url: t("http://x.test/"),
                },
                "La dirección http://x.test/ no se abre en un panel: solo las que empiezan por https.",
            ),
            (
                Error::PageFailure {
                    shown: t("Algo salió mal"),
                },
                "la página mostró «Algo salió mal» en lugar de la respuesta: recárgala y vuelve a capturar",
            ),
            (
                Error::UserMessageNotFound,
                "no se encontró el mensaje del usuario: no se sabe desde dónde leer",
            ),
            (
                Error::ReportUnreadable {
                    id: t("chatgpt"),
                    frame: t("web-sandbox"),
                },
                "el informe de ChatGPT está en un iframe (web-sandbox) que no se pudo leer: la burbuja sola no es la respuesta",
            ),
            (
                Error::FrameTimeout { wait: s(90) },
                "No se pudo leer el iframe: sin respuesta en 90 s.",
            ),
            (
                Error::FrameScript { message: t("x") },
                "ExecuteScript en el iframe falló: x",
            ),
            (
                Error::FrameNotJson { answer: t("null") },
                "el iframe respondió algo que no es JSON: null",
            ),
            (
                Error::DevToolsTimeout {
                    method: t("Page.enable"),
                    wait: s(90),
                },
                "No se pudo llamar a DevTools Page.enable: sin respuesta en 90 s.",
            ),
            (
                Error::DevToolsCall { message: t("x") },
                "CallDevToolsProtocolMethod falló: x",
            ),
            (Error::DevTools { message: t("x") }, "DevTools falló: x"),
            (
                Error::PreviewTimeout { wait: s(90) },
                "No se pudo capturar la página: sin respuesta en 90 s.",
            ),
            (Error::PreviewStream, "SHCreateMemStream no dio un flujo"),
            (
                Error::Preview { message: t("x") },
                "CapturePreview falló: x",
            ),
            (
                Error::ForgetTimeout { wait: s(90) },
                "No se pudo borrar los datos del perfil: sin respuesta en 90 s.",
            ),
            (
                Error::Forget { message: t("x") },
                "ClearBrowsingDataAll falló: x",
            ),
            (
                Error::TestPagesOnly,
                "Borrar todos los datos del perfil solo se permite en las pruebas: en el perfil real cerraría todas las sesiones.",
            ),
            (Error::NoHost, "sin host"),
            (
                Error::SendOnTestPagesOnly {
                    host: t("\"x.test\""),
                },
                "en las pruebas solo se envía en las páginas de prueba, no en \"x.test\"",
            ),
            (
                Error::BadAddress { url: t("x.test/p") },
                "La URL x.test/p no tiene esquema y host: no se puede borrar su sitio.",
            ),
            (
                Error::FileMissing {
                    path: "a.txt".into(),
                },
                "No existe el archivo a.txt: no se puede adjuntar.",
            ),
            (
                Error::NoComposer,
                "No está el compositor: no hay dónde soltar el archivo.",
            ),
            (
                Error::Folder {
                    path: "a".into(),
                    message: t("x"),
                },
                "no se pudo crear a: x",
            ),
            (
                Error::CommandLine {
                    status: -1073741820,
                },
                "NtQueryInformationProcess devolvió 0xc0000004",
            ),
        ];
        for (e, texto) in casos {
            assert_eq!(error(&e), texto, "{e:?}");
        }
        let found = Text::default();
        for (e, texto) in [
            (
                PasteError::NoComposer,
                "compositor no encontrado: no se escribió nada",
            ),
            (
                PasteError::Draft {
                    found: found.clone(),
                },
                "el compositor ya tenía texto: no se escribe encima de un borrador",
            ),
            (
                PasteError::Changed {
                    written: 12,
                    present: 9,
                    found,
                },
                "el texto no quedó en el compositor (9 de 12 caracteres): revisa el panel y vuelve a pegar",
            ),
            (PasteError::Failed(Error::Dropped), "se cortó sin respuesta"),
        ] {
            assert_eq!(al_pegar(&e), texto);
        }
    }

    #[test]
    fn los_archivos_de_la_respuesta_van_con_su_titulo() {
        let r = Reading {
            text: "Respuesta".into(),
            files: vec![("uno.md".into(), Some("A".into())), (String::new(), None)],
            ..Default::default()
        };
        assert_eq!(
            lectura("kimi", r).text.to_string_lossy(),
            "Respuesta\n\n=== ARCHIVO: uno.md ===\nA\n\n=== ARCHIVO: (archivo sin nombre) ===\n(no se pudo leer el contenido de este archivo en 15 s)"
        );
    }

    #[test]
    fn los_segundos_se_escriben_sin_ceros_de_mas() {
        assert_eq!(segundos(Duration::from_secs(3)), "3");
        assert_eq!(segundos(Duration::from_millis(500)), "0.5");
        assert_eq!(segundos(Duration::from_secs(90)), "90");
    }
}

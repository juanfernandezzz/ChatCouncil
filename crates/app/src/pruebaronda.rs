//! PRU-012, PRU-013 y PRU-016: `-pruebaronda RUTA`, el port de PruebaRonda.cs. El recorrido de las etapas
//! Pregunta e Investigación con los controles reales, sobre una carpeta de prueba (-datos), nunca la real, y
//! una página local por investigador (ronda.html) en lugar de los proveedores. Lo que hace la persona en cada
//! página (enviar) y lo que hace el proveedor (responder) lo simula un script en la página; la app nunca
//! envía. Llega hasta «fin de la investigación» y sigue con el diálogo cancelado, abandonar la ronda,
//! capturar sin pegar y declarar la pregunta. PART-016 agrega la revisión de pares, los roles y el informe.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use chatcog::json::{self, Value};
use chatcog::{NotSent, SendOutcome};
use nucleo::puerta;
use nucleo::registro::{self, Hecho};
use slint::{ComponentHandle, Model};

use crate::autoprueba::Anotador;
use crate::del_motor::EnTexto;
use crate::interfaz::Interfaz;
use crate::lector;

/// Lo que la prueba lleva hecho, para el vigía de `correr`.
static MARCAS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static INICIO: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
/// El paso del CI corta a los 600 s y la prueba en debug tarda unos 290: a los 540 el vigía escribe hasta dónde llegó.
const VIGIA_S: u64 = 540;
/// La prueba terminó: el vigía ya no escribe ni sale. Se pone y se lee con MARCAS tomado.
static TERMINO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn marca(texto: impl Into<String>) {
    let t = INICIO.get_or_init(Instant::now).elapsed().as_secs_f64();
    if let Ok(mut m) = MARCAS.lock() {
        m.push(format!("{t:>7.1} s · {}", texto.into()));
    }
}

const LA_PREGUNTA: &str =
    "Primera línea de la pregunta\nSegunda línea, con ñ y acentos: áéíóú\n\nCuarta, tras una vacía";
// D62 y PART-055: qwen verifica; Muse y MiniMax investigan (clase investigador).
const POOL: [&str; 7] = [
    "chatgpt", "gemini", "claude", "grok", "mistral", "muse", "minimax",
];
const A_MANO: &str = "Pregunta escrita a mano en cada página";
// PART-038 (E8): el estado que cada investigador del POOL escribe en su hallazgo.
const ESTADOS_DE_PRUEBA: [&str; 7] = [
    "VERIFICADO",
    "REFUTADO",
    "NO_VERIFICABLE",
    "NO_REVISADO",
    "VERIFICADO",
    "REFUTADO",
    "NO_VERIFICABLE",
];

/// PART-037 (C2): las casillas del diálogo de las partes, como las ve la persona: (texto, marcada, fija).
fn casillas_del_dialogo(ui: &crate::ventana::Ventana) -> Vec<(String, bool, bool)> {
    let m = ui.get_dialogo_casillas();
    (0..m.row_count())
        .filter_map(|n| m.row_data(n))
        .map(|c| (c.texto.to_string(), c.marcada, c.fija))
        .collect()
}

const TITULO_PARTES: &str = "¿Qué partes deseas conservar en tu informe final?";

/// PART-037 (C2): espera la ventana de las partes del informe; dice si abrió.
async fn espera_las_partes(ui: &crate::ventana::Ventana, segundos: u64) -> bool {
    hasta(segundos, || {
        ui.get_capa_abierta() && ui.get_dialogo_titulo() == TITULO_PARTES
    })
    .await
}

async fn esperar(ms: u64) {
    let _ = chatcog::sleep(Duration::from_millis(ms)).await;
}

/// Espera hasta que la condición se cumpla o pase el límite; dice si se cumplió.
async fn hasta(segundos: u64, mut condicion: impl FnMut() -> bool) -> bool {
    let limite = Instant::now() + Duration::from_secs(segundos);
    while Instant::now() < limite {
        if condicion() {
            return true;
        }
        esperar(200).await;
    }
    condicion()
}

fn respuesta_de(id: &str) -> String {
    format!(
        "Respuesta de {id}: {}",
        "un párrafo largo de prueba, con ñ y acentos. ".repeat(10)
    )
}

/// Una cadena JS con comillas, como JsonConvert.ToString.
fn cadena_js(s: &str) -> String {
    let mut b = Vec::new();
    json::write(&Value::Text(s.into()), &mut b);
    String::from_utf8(b).unwrap_or_default()
}

async fn en(i: &Interfaz, id: &str, js: &str) -> Result<String, String> {
    let p = i
        .panel_de(id)
        .ok_or_else(|| format!("no está el panel de {id}"))?;
    p.run_script(js).await.en_texto()
}

async fn compositor(i: &Interfaz, id: &str) -> String {
    match en(i, id, "document.getElementById('compositor').value")
        .await
        .ok()
        .and_then(|r| json::parse(&r))
    {
        Some(Value::Text(t)) => t.to_string_lossy().into_owned(),
        _ => String::new(),
    }
}

/// Lo que hace la persona: enviar. El texto pasa al chat y aparece el botón de detener.
async fn enviar(i: &Interfaz, id: &str) -> Result<String, String> {
    en(i, id, "(() => { const c = document.getElementById('compositor'); const u = document.createElement('div'); u.className = 'usuario'; u.textContent = c.value; document.getElementById('chat').append(u); c.value = ''; const d = document.createElement('button'); d.id = 'detener'; document.body.append(d); return 'ok'; })()").await
}

/// ESC-014: cuántas veces la página recibió enviar y por qué vía (botón, div o Enter).
async fn envios(i: &Interfaz, id: &str) -> (u32, String) {
    let r = en(
        i,
        id,
        "(document.body.dataset.clics || '0') + '|' + (document.body.dataset.via || '')",
    )
    .await
    .ok()
    .and_then(|r| json::parse(&r));
    let t = match r {
        Some(Value::Text(t)) => t.to_string_lossy().into_owned(),
        _ => String::new(),
    };
    let (n, via) = t.split_once('|').unwrap_or(("0", ""));
    (n.parse().unwrap_or(0), via.to_string())
}

/// ESC-014/015: pulsa «Enviar a todos» y comprueba la ventana de confirmación de la etapa; «Sí» o «No».
async fn con_el_boton(i: &Interfaz, etapa: &str, si: bool) -> (bool, String) {
    let ui = &i.ui;
    ui.invoke_enviar_a_todos();
    hasta(10, || ui.get_capa_abierta()).await;
    let (titulo, indicacion) = crate::interfaz::confirmacion_de_envio(etapa).unwrap_or_default();
    let texto = ui.get_dialogo_texto().to_string();
    let bien = ui.get_dialogo_titulo() == titulo
        && texto.starts_with(&format!("{indicacion}\n\nSe envía en: "))
        && texto.contains(". La app pulsa enviar solo donde el texto sigue tal como lo pegó.\n\n")
        && texto.ends_with("¿Está activado lo necesario en cada panel?")
        && ui.get_dialogo_aceptar_texto() == "Sí, enviar"
        && ui.get_dialogo_cancelar_texto() == "No, todavía no";
    let visto = format!("«{}» «{texto}»", ui.get_dialogo_titulo());
    if si {
        ui.invoke_dialogo_aceptar();
    } else {
        ui.invoke_dialogo_cancelar();
    }
    (bien, visto)
}

/// Lo que hace el proveedor: responder y terminar.
async fn responder(i: &Interfaz, id: &str, texto: &str) -> Result<String, String> {
    let js = format!(
        "(() => {{ const r = document.createElement('div'); r.className = 'respuesta'; r.textContent = {}; document.getElementById('chat').append(r); document.getElementById('detener')?.remove(); return 'ok'; }})()",
        cadena_js(texto)
    );
    en(i, id, &js).await
}

/// PART-051 (CAP-017, CAP-018, AC 3): lo que dejó la captura de Grok: la imagen grande y el PDF por su sha256, el
/// ícono no, dos hechos «archivo», el aviso de éxito literal y las fuentes al final del texto.
async fn archivos_de_grok(i: &Interfaz, a: &mut Anotador) {
    let ui = &i.ui;
    let exito = "De Grok se guardaron 1 imagen y 1 PDF de la respuesta. Quedan en el registro y van al informe.";
    hasta(30, || ui.get_resultado().contains(exito)).await;
    let resultado = ui.get_resultado().to_string();
    let h = hechos(i).await;
    let archivos: Vec<&Hecho> = de_tipo(&h, "archivo")
        .into_iter()
        .filter(|x| texto_de(x, "proveedorId").as_deref() == Some("grok"))
        .collect();
    let ronda = ronda_actual(i).await.unwrap_or_default();
    let dir = i.datos.join("archivos").join(&ronda);
    let bien_guardado = |x: &&Hecho| {
        let (sha, tipo) = (
            texto_de(x, "sha256").unwrap_or_default(),
            texto_de(x, "tipoArchivo").unwrap_or_default(),
        );
        std::fs::read(dir.join(format!("{sha}.{tipo}")))
            .is_ok_and(|b| nucleo::archivos::sha256_hex(&b) == sha)
    };
    let tipos: Vec<String> = archivos
        .iter()
        .filter_map(|x| texto_de(x, "tipoArchivo"))
        .collect();
    let en_disco =
        std::fs::read_dir(&dir).map_or(0, |d| d.flatten().filter(|e| e.path().is_file()).count());
    // PART-059 (AC1): MiniMax ya dejó los suyos (se recaptura antes de Grok): en disco, uno por archivo registrado.
    let registrados: std::collections::HashSet<String> = de_la_ronda(&h, "archivo", &ronda)
        .into_iter()
        .filter_map(|x| {
            Some(format!(
                "{}.{}",
                texto_de(x, "sha256")?,
                texto_de(x, "tipoArchivo")?
            ))
        })
        .collect();
    a.anotar(
        tipos == ["png", "pdf"]
            && archivos.iter().all(bien_guardado)
            && en_disco == registrados.len()
            && !dir.join(".parcial").exists()
            && resultado.contains(exito)
            && !ui.get_resultado_problema(),
        "archivos de Grok guardados",
        &format!("tipos {tipos:?}; en disco {en_disco}; «{resultado}»"),
    );
    let texto = de_tipo(&h, "respuesta")
        .into_iter()
        .rev()
        .find(|x| texto_de(x, "proveedorId").as_deref() == Some("grok"))
        .and_then(|x| texto_de(x, "textoOriginal"))
        .unwrap_or_default();
    a.anotar(
        texto.ends_with("\n\nFuentes que la página muestra aparte:\n- Fuente A — https://ejemplo.org/a\n- Fuente B — https://ejemplo.org/b"),
        "fuentes de Grok al final del texto",
        &format!("…{}", texto.chars().rev().take(120).collect::<Vec<_>>().into_iter().rev().collect::<String>()),
    );
}

/// PART-053: los nombres P{n}-{k} que la página recibió en su último arrastre; el archivo propio de la etapa no.
async fn adjuntos_en(i: &Interfaz, id: &str) -> Vec<String> {
    let es_p_k = |n: &str| {
        let num = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
        n.strip_prefix('P')
            .and_then(|r| r.split_once('-'))
            .is_some_and(|(p, r)| num(p) && r.split_once('.').is_some_and(|(k, _)| num(k)))
    };
    texto_en(i, id, "document.getElementById('archivos').textContent")
        .await
        .split(',')
        .filter_map(|x| x.split('|').next())
        .filter(|n| es_p_k(n))
        .map(str::to_string)
        .collect()
}

/// PART-053 (AC6): lo que debe quedar en el compositor: el prompt y, si llegaron archivos, su párrafo.
async fn con_archivos(i: &Interfaz, id: &str, prompt: &str, con_marcas: bool) -> String {
    let nombres = adjuntos_en(i, id).await;
    nucleo::revision_pares::con_parrafo_de_archivos(&prompt.into(), &nombres, con_marcas)
        .to_string_lossy()
        .into_owned()
}

/// PART-053 (AC5, AC7, AC9): la página de {id} recibió en {que} los archivos de Grok con su nombre P#-k y el hecho
/// «pegado» los registra con ese nombre y el sha256 de la copia.
async fn archivos_en_la_etapa(
    a: &mut Anotador,
    i: &Interfaz,
    que: &str,
    id: &str,
    esperados: &[String],
) {
    let vistos = adjuntos_en(i, id).await;
    let h = hechos(i).await;
    let registrados: Vec<(String, usize)> = de_tipo(&h, "pegado")
        .into_iter()
        .rev()
        .find(|x| texto_de(x, "proveedorId").as_deref() == Some(id))
        .map(|x| match x.valor("adjuntos") {
            Value::List(l) => l
                .iter()
                .map(|o| {
                    let campo = |k: &str| match o {
                        Value::Object(c) => c
                            .iter()
                            .find(|(n, _)| n.as_str() == Some(k))
                            .and_then(|(_, v)| match v {
                                Value::Text(t) => Some(t.to_string_lossy().into_owned()),
                                _ => None,
                            })
                            .unwrap_or_default(),
                        _ => String::new(),
                    };
                    (campo("nombre"), campo("sha256").len())
                })
                .collect(),
            _ => Vec::new(),
        })
        .unwrap_or_default();
    let nombres: Vec<&String> = registrados.iter().map(|(n, _)| n).collect();
    a.anotar(
        vistos == esperados
            && nombres == esperados.iter().collect::<Vec<_>>()
            && registrados.iter().all(|(_, s)| *s == 64),
        &format!("archivos de las respuestas en {que} ({id})"),
        &format!(
            "la página recibió {vistos:?}; el registro {registrados:?}; se esperaba {esperados:?}"
        ),
    );
}

/// PART-058 (AC5): el P de cada investigador en la ronda actual, del sello (la app los baraja por ronda).
async fn codigos(i: &Interfaz) -> HashMap<String, String> {
    let ronda = ronda_actual(i).await.unwrap_or_default();
    let h = hechos(i).await;
    de_la_ronda(&h, "sello", &ronda)
        .into_iter()
        .filter_map(|s| Some((texto_de(s, "panelSourceId")?, texto_de(s, "codigoEstable")?)))
        .collect()
}

fn codigo<'a>(codigos: &'a HashMap<String, String>, id: &str) -> &'a str {
    codigos.get(id).map_or("P?", String::as_str)
}

/// PART-053: los nombres que las etapas dan a los archivos de esas respuestas, con su P# del sello.
fn nombres_de(codigos: &HashMap<String, String>, ids: &[&str]) -> Vec<String> {
    let mut v = Vec::new();
    for id in POOL.iter().filter(|p| ids.contains(p)) {
        let c = codigo(codigos, id);
        // Lo que guardan las páginas falsas: Grok, una png y un PDF; MiniMax, una png, un .md, un .zip y una .svg.
        let otro = if *id == "grok" { "pdf" } else { "md" };
        v.extend([format!("{c}-1.png"), format!("{c}-2.{otro}")]);
        // PART-054 (AC3): la .svg de MiniMax llega como texto (la .zip no pasa).
        if *id != "grok" {
            v.push(format!("{c}-4.svg.txt"));
        }
    }
    v
}

/// PART-053 (AC2): la pregunta como la pega la app, con la línea de formatos al final.
fn pregunta_pegada() -> String {
    nucleo::archivos::con_linea_de_formatos(LA_PREGUNTA)
}

async fn hechos(i: &Interfaz) -> Vec<Hecho> {
    let Some(r) = i.ronda.borrow().clone() else {
        return Vec::new();
    };
    r.nucleo
        .pedir(|p| p.leer_registro().map(|l| l.hechos.clone()))
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default()
}

async fn ronda_actual(i: &Interfaz) -> Option<String> {
    let r = i.ronda.borrow().clone()?;
    r.nucleo
        .pedir(|p| p.ronda_actual().map(String::from))
        .await
        .ok()
        .flatten()
}

async fn lineas_del_registro(i: &Interfaz) -> usize {
    let Some(r) = i.ronda.borrow().clone() else {
        return 0;
    };
    let Some(c) = r
        .nucleo
        .pedir(|p| p.conversacion_actual().map(String::from))
        .await
        .ok()
        .flatten()
    else {
        return 0;
    };
    std::fs::read_to_string(registro::ruta_archivo(&i.datos, &c))
        .map(|t| t.lines().count())
        .unwrap_or(0)
}

fn de_tipo<'a>(h: &'a [Hecho], tipo: &str) -> Vec<&'a Hecho> {
    h.iter().filter(|x| x.tipo() == tipo).collect()
}

fn texto_de(h: &Hecho, campo: &str) -> Option<String> {
    h.texto(campo).map(|t| t.to_string_lossy().into_owned())
}

fn continuidad(h: &Hecho) -> Option<String> {
    match h.valor("procedencia") {
        Value::Object(v) => v.iter().find_map(|(k, x)| match x {
            Value::Text(t) if k.as_str() == Some("continuidad") => {
                Some(t.to_string_lossy().into_owned())
            }
            _ => None,
        }),
        _ => None,
    }
}

fn estado_en_la_lista(i: &Interfaz, id: &str) -> String {
    i.filas
        .iter()
        .find(|f| f.id == id)
        .map(|f| f.estado.to_string())
        .unwrap_or_default()
}

fn estados_en_la_lista(i: &Interfaz) -> String {
    POOL.iter()
        .map(|id| format!("{id} {}", estado_en_la_lista(i, id)))
        .collect::<Vec<_>>()
        .join(", ")
}

pub async fn correr(i: Rc<Interfaz>, salida: &Path) -> i32 {
    let mut a = Anotador::default();
    a.linea(format!(
        "Prueba de la Ronda (T20), {}, {}, {}",
        crate::ahora_local(),
        std::env::consts::OS,
        env!("CARGO_PKG_VERSION")
    ));
    INICIO.get_or_init(Instant::now);
    // Si la prueba se cuelga, el CI la corta sin salida: el vigía escribe lo último que hizo y termina en falla.
    let destino = salida.to_path_buf();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(VIGIA_S));
        // Con MARCAS tomado hasta salir: correr no puede dar por terminada la prueba a mitad de esto.
        let guarda = MARCAS.lock();
        if TERMINO.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let marcas = guarda.as_ref().map(|m| m.join("\n")).unwrap_or_default();
        let _ = std::fs::write(
            &destino,
            format!(
                "FALLA vigía: la prueba no terminó en {VIGIA_S} s. Lo último que hizo:\n{marcas}\n"
            ),
        );
        std::process::exit(1);
    });
    esperar(300).await;
    marca("recorrido");
    if listo_para(&mut a, &i, "prueba").await {
        let r = recorrido(&mut a, &i, salida).await;
        a.grupo("prueba", r);
    }
    marca("teclado y lector");
    if listo_para(&mut a, &i, "secciones, accesibilidad y teclado").await {
        let r = teclado_y_lector(&mut a, &i).await;
        a.grupo("secciones, accesibilidad y teclado", r);
    }
    marca("caídas");
    if listo_para(&mut a, &i, "caídas").await {
        let r = caidas(&mut a, &i).await;
        a.grupo("caídas", r);
    }
    marca("ronda sin tercero");
    if listo_para(&mut a, &i, "ronda con «Ninguno» de verificador 3").await {
        let r = ronda_sin_tercero(&mut a, &i).await;
        a.grupo("ronda con «Ninguno» de verificador 3", r);
    }
    let (texto, mut codigo) = a.cerrar();
    if let Ok(_g) = MARCAS.lock() {
        TERMINO.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    if let Err(e) = std::fs::write(salida, texto) {
        eprintln!("No se pudo escribir {}: {e}", salida.display());
        codigo = 1;
    }
    codigo
}

async fn recorrido(a: &mut Anotador, i: &Rc<Interfaz>, salida: &Path) -> Result<(), String> {
    let ui = &i.ui;
    let paso = || ui.get_paso_texto().to_string();
    let resultado = || ui.get_resultado().to_string();

    // El primer arranque, con los investigadores de POOL. Los roles se fijan como los de esta prueba (deepseek integra y
    // redacta; glm y qwen verifican): el defecto de la app pasó a glm (D38.1) y esta prueba no depende del defecto.
    let idx = |id: &str| {
        i.ids_op
            .iter()
            .position(|c| c == id)
            .map_or(-1, |p| p as i32)
    };
    i.poner_investigadores(&POOL);
    ui.set_idx_integrador(idx("deepseek"));
    ui.set_idx_verificador1(idx("glm"));
    ui.set_idx_verificador2(idx("qwen"));
    // PART-056 (AC1): esta ronda va con tres verificadores.
    ui.set_idx_verificador3(idx("perplexity") + 1);
    ui.set_idx_redactor(idx("deepseek"));
    ui.invoke_guardar();
    ui.invoke_empezar();
    let abiertos = hasta(60, || POOL.iter().all(|id| i.panel_de(id).is_some())).await;
    let investigadores = i
        .ronda
        .borrow()
        .as_ref()
        .map(|r| r.investigadores.clone())
        .unwrap_or_default();
    a.anotar(
        abiertos
            && investigadores == POOL
            && ["deepseek", "glm", "qwen"]
                .iter()
                .all(|id| i.panel_de(id).is_none()),
        "paneles del pool",
        &format!(
            "investigadores [{}]; sin página el integrador y los verificadores (historia 26)",
            investigadores.join(",")
        ),
    );
    hasta(10, || paso() == "Pegar la pregunta en los paneles").await;
    let t_etapa = Instant::now();
    a.anotar(
        paso() == "Pegar la pregunta en los paneles"
            && ui.get_barra_titulo() == "Pregunta · 1 de 7"
            && ui.get_etapa_pregunta()
            && ui.get_ancha(),
        "etapa Pregunta",
        &format!("\"{}\", campo de la pregunta a la vista", paso()),
    );
    menu_de_edicion_con_teclado(a, i, t_etapa).await?;
    e2_provocado(a, i).await?;
    panel_oculto_no_toma_el_teclado(a, i).await?;
    la_cuenta_abierta_recibe_el_teclado(a, i).await?;

    ui.invoke_paso();
    hasta(5, || !resultado().is_empty()).await;
    a.anotar(
        resultado() == "Escribe la pregunta antes de pegarla." && ronda_actual(i).await.is_none(),
        "pregunta vacía",
        &format!("\"{}\", sin ronda", resultado()),
    );

    // PART-043 (B1): Muse con solo la invocación de una skill en el compositor: se pega a continuación, tras un espacio.
    en(
        i,
        "muse",
        "document.getElementById('compositor').value = '/research-protocol'; 'ok'",
    )
    .await?;
    // Un borrador en Grok: no se escribe encima (historia 30).
    en(
        i,
        "grok",
        "document.getElementById('compositor').value = 'borrador mío'; 'ok'",
    )
    .await?;
    ui.set_pregunta(LA_PREGUNTA.into());
    ui.invoke_paso();
    hasta(5, || ui.get_capa_abierta()).await;
    let capa = ui.get_capa_abierta() && ui.get_dialogo_titulo() == "Antes de pegar la pregunta";
    let apartada = i.panel_visible().is_some_and(|p| p.real_rect().0 < 0);
    a.anotar(
        capa && apartada,
        "aviso de capacidades",
        &format!("diálogo abierto: {capa}; la página se aparta: {apartada}"),
    );
    ui.set_dialogo_casilla(true);
    ui.invoke_dialogo_aceptar();
    hasta(60, || resultado().starts_with("Pegada")).await;

    let h = hechos(i).await;
    let rondas = de_tipo(&h, "ronda");
    let condicion = de_tipo(&h, "condicion-proveedores-cargados");
    let intentos = de_tipo(&h, "intento");
    let prompt = rondas.first().and_then(|r| texto_de(r, "prompt"));
    let cargados = condicion
        .first()
        .map_or(0, |c| match c.valor("proveedores") {
            Value::List(v) => v.len(),
            _ => 0,
        });
    let integrador = condicion.first().and_then(|c| texto_de(c, "integrador"));
    a.anotar(
        rondas.len() == 1
            && prompt.as_deref() == Some(pregunta_pegada().as_str())
            // Los siete investigadores y los cuatro operadores (PART-056: con el tercer verificador).
            && cargados == 11
            && integrador.as_deref() == Some("deepseek"),
        "ronda abierta",
        &format!(
            "prompt idéntico: {}; condición: {cargados} cargados, integra {}",
            prompt.as_deref() == Some(pregunta_pegada().as_str()),
            integrador.unwrap_or_default()
        ),
    );
    let ok = |x: &Hecho| x.valor("ok") == &Value::Bool(true);
    let grok = intentos
        .iter()
        .find(|x| texto_de(x, "proveedorId").as_deref() == Some("grok"));
    let error_grok = grok.and_then(|g| texto_de(g, "error")).unwrap_or_default();
    a.anotar(
        intentos.len() == 7
            && intentos.iter().filter(|x| ok(x)).count() == 6
            && grok.is_some_and(|g| !ok(g))
            && error_grok.contains("borrador"),
        "un intento por proveedor",
        &format!(
            "{} intentos, {} bien; Grok: \"{error_grok}\"",
            intentos.len(),
            intentos.iter().filter(|x| ok(x)).count()
        ),
    );
    let mut pegadas = 0;
    let con_invocacion = format!("/research-protocol {}", pregunta_pegada());
    let mut muse_con_invocacion = false;
    for id in POOL.iter().filter(|id| **id != "grok") {
        let texto = compositor(i, id).await;
        if *id == "muse" {
            muse_con_invocacion = texto == con_invocacion;
            pegadas += usize::from(muse_con_invocacion);
        } else if texto == pregunta_pegada() {
            pegadas += 1;
        }
    }
    let borrador = compositor(i, "grok").await == "borrador mío";
    a.anotar(
        pegadas == 6 && borrador && muse_con_invocacion,
        "saltos de línea, borrador e invocación de skill",
        &format!(
            "pregunta idéntica en {pegadas} de 6; el borrador de Grok sigue intacto: {borrador}; Muse conserva «/research-protocol» y pega a continuación: {muse_con_invocacion}"
        ),
    );
    a.anotar(
        resultado() == "Pegada en 6 de 7. Los que fallaron dicen qué hacer en su cabecera.",
        "resultado del pegado",
        &resultado(),
    );
    // IFZ-001, IFZ-002 e IFZ-006: la barra pasa a Investigación y los seis quedan «Pegado». PART-059 (AC1): la app
    // no sabe si ya enviaste: «Capturar todos (6)» queda habilitado desde el pegado.
    let esperan = hasta(10, || {
        POOL.iter()
            .filter(|id| **id != "grok")
            .all(|id| estado_en_la_lista(i, id) == "Pegado")
    })
    .await;
    a.anotar(
        esperan
            && ui.get_barra_titulo() == "Investigación · 2 de 7"
            && paso() == "Capturar todos (6)"
            && ui.get_paso_habilitado(),
        "investigación sin enviar",
        &format!(
            "\"{}\", \"{}\" habilitado {}; {}",
            ui.get_barra_titulo(),
            paso(),
            ui.get_paso_habilitado(),
            estados_en_la_lista(i)
        ),
    );
    // PART-054 (AC5, E-7): una página que ya trae una respuesta de antes (el hilo único de Muse) sigue «Pegado»
    // mientras el prompt está sin enviar en el compositor, aunque la página parezca quieta.
    let previa = "(() => { const r = document.createElement('div'); r.className = 'respuesta'; r.id = 'previa'; r.textContent = 'Respuesta de antes.'; document.getElementById('chat').append(r); return 'ok'; })()";
    let inyectada = en(i, "claude", previa).await;
    esperar(2000).await;
    let con_previa = estado_en_la_lista(i, "claude");
    // Un sondeo de todos los paneles, con la respuesta de antes y el compositor lleno: mediana de 10.
    let mut ms = Vec::new();
    let web = i.ronda.borrow().as_ref().map(|r| r.web.clone());
    if let Some(web) = web {
        for _ in 0..10 {
            let t = Instant::now();
            web.poll().await;
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
        }
    }
    ms.sort_by(f64::total_cmp);
    a.medido(&format!(
        "sondeo de todos los paneles (mediana de 10): {:.2} ms {ms:.2?}",
        ms.get(5).copied().unwrap_or(f64::NAN)
    ));
    let _ = en(i, "claude", "document.getElementById('previa')?.remove()").await;
    a.anotar(
        inyectada.is_ok() && con_previa == "Pegado",
        "E-7: con una respuesta de antes y el prompt sin enviar, sigue «Pegado»",
        &format!("{inyectada:?}; «{con_previa}»"),
    );
    hasta(10, || estado_en_la_lista(i, "claude") == "Pegado").await;
    // PART-032 (A5): «Volver a pegar en este panel…» en ChatGPT, con el pegado hecho y sin enviar nada.
    i.seleccionar("chatgpt");
    let en_panel = renglon(i, "panel", "Volver a pegar en este panel…", false);
    let en_etapa = renglon(i, "panel", "Volver a pegar toda la etapa…", false);
    let en_angosta = renglon(i, "angosta", "Volver a pegar en este panel…", false);
    // PART-040 (E): fuera de la revisión de pares no hay «Abrir la carpeta del archivo adjunto».
    let adjunto_en_investigacion =
        renglon(i, "panel", "Abrir la carpeta del archivo adjunto", false);
    a.anotar(
        adjunto_en_investigacion.is_none(),
        "«Abrir la carpeta del archivo adjunto» no aparece fuera de la revisión de pares",
        &format!("{adjunto_en_investigacion:?}"),
    );
    let envios_antes = envios(i, "chatgpt").await.0;
    renglon(i, "panel", "Volver a pegar en este panel…", true);
    hasta(5, || ui.get_capa_abierta()).await;
    let (titulo, cuerpo, boton, foco) = (
        ui.get_dialogo_titulo().to_string(),
        ui.get_dialogo_texto().to_string(),
        ui.get_dialogo_aceptar_texto().to_string(),
        ui.get_dialogo_foco_en_cancelar(),
    );
    ui.invoke_dialogo_aceptar();
    hasta(60, || resultado().starts_with("Pegado otra vez")).await;
    let h = hechos(i).await;
    let de_chatgpt: Vec<bool> = de_tipo(&h, "pegado")
        .into_iter()
        .filter(|x| texto_de(x, "proveedorId").as_deref() == Some("chatgpt"))
        .map(|x| x.valor("repetido") == &Value::Bool(true))
        .collect();
    a.anotar(
        en_panel == Some(true)
            && en_etapa == Some(true)
            && en_angosta == Some(true)
            && titulo == "Volver a pegar en ChatGPT"
            && cuerpo == "Se abre una conversación nueva en ChatGPT y se pega lo mismo que pide la etapa Investigación. No se envía nada: después pulsas «Enviar a todos», como siempre.\n\nChatGPT ya tenía pegada esta etapa. Si la enviaste y respondió, esa respuesta queda en el historial de ChatGPT, pero no entra en la ronda."
            && boton == "Volver a pegar"
            && foco
            && resultado() == "Pegado otra vez en ChatGPT. Revísalo y envíalo."
            && de_chatgpt == [false, true]
            && compositor(i, "chatgpt").await == nucleo::archivos::con_linea_de_formatos(LA_PREGUNTA)
            && envios(i, "chatgpt").await.0 == envios_antes
            && estado_en_la_lista(i, "chatgpt") == "Pegado",
        "volver a pegar en un panel",
        &format!(
            "renglones {en_panel:?}/{en_etapa:?}/{en_angosta:?}; \"{titulo}\"; foco en Cancelar {foco}; \"{}\"; pegados de ChatGPT (repetido) {de_chatgpt:?}; envíos {} → {}",
            resultado(),
            envios_antes,
            envios(i, "chatgpt").await.0
        ),
    );
    // INV-IFZ-006: cada fila trae el símbolo y la palabra, y el símbolo es el de su estado.
    let sin_par: Vec<String> = i
        .filas
        .iter()
        .filter(|f| {
            f.icono.is_empty()
                || f.estado.is_empty()
                || !["por-pegar", "pegado", "capturado", "problema"].contains(&f.icono.as_str())
        })
        .map(|f| f.id.to_string())
        .collect();
    a.anotar(
        sin_par.is_empty() && i.filas.row_count() == cargados,
        "símbolo y palabra",
        &format!(
            "{} filas; sin el par: [{}]",
            i.filas.row_count(),
            sin_par.join(",")
        ),
    );

    // Grok: qué pasó y qué hacer, y pegar solo ahí (historia 29), sin ronda ni intento nuevos.
    i.seleccionar("grok");
    hasta(30, || ui.get_accion_texto() == "Pegar la pregunta aquí").await;
    let problema = ui.get_cabecera_problema().to_string();
    let corto = ui.get_selector_problema().to_string();
    // IFZ-005: la cabecera y el selector dicen el proveedor, la palabra y la posición.
    a.anotar(
        ui.get_cabecera_titulo() == "Grok · Con problema"
            && ui.get_selector_texto() == "Grok · Con problema · 4 de 7"
            && ui.get_icono_visible() == "problema",
        "cabecera y selector",
        &format!(
            "\"{}\"; \"{}\"; símbolo {}",
            ui.get_cabecera_titulo(),
            ui.get_selector_texto(),
            ui.get_icono_visible()
        ),
    );
    a.anotar(
        // PART-040 (D): el aviso es el literal del compositor ocupado, sin el envoltorio «La pregunta no se pegó».
        problema.starts_with(
            "No se pegó: el compositor ya tenía texto («borrador mío»). Si es un pegado anterior",
        ) && corto == "No se pegó: pégala otra vez desde «Más…».",
        "problema en la cabecera y en el selector",
        &format!("cabecera \"{problema}\"; selector \"{corto}\""),
    );
    en(
        i,
        "grok",
        "document.getElementById('compositor').value = ''; 'ok'",
    )
    .await?;
    // Revisión PART-015: un doble clic hace una sola acción.
    ui.invoke_accion_panel();
    ui.invoke_accion_panel();
    hasta(30, || resultado().starts_with("Pegada en Grok")).await;
    esperar(1000).await;
    let h = hechos(i).await;
    let (n_intentos, n_rondas) = (de_tipo(&h, "intento").len(), de_tipo(&h, "ronda").len());
    a.anotar(
        compositor(i, "grok").await == nucleo::archivos::con_linea_de_formatos(LA_PREGUNTA)
            && resultado().starts_with("Pegada en Grok")
            && n_intentos == 7
            && n_rondas == 1,
        "pegar en este panel",
        &format!(
            "\"{}\"; intentos {n_intentos}, rondas {n_rondas}",
            resultado()
        ),
    );

    // ESC-014/015: «Enviar a todos» con «No, todavía no» no envía nada.
    let (dialogo_no, visto_no) = con_el_boton(i, "investigacion", false).await;
    esperar(500).await;
    let mut clics_no = 0;
    for id in POOL {
        clics_no += envios(i, id).await.0;
    }
    a.anotar(
        dialogo_no && clics_no == 0 && !ui.get_capa_abierta() && visto_no.contains("Muse"),
        "enviar a todos: «No» no envía",
        &format!("{visto_no}; clics {clics_no}"),
    );
    // ESC-015 y accesibilidad: el lector lee título, cuerpo y botones; el foco empieza en «No, todavía no»; Esc es
    // «No» y el foco vuelve a «Enviar a todos».
    let w = lector::hwnd_de(ui.window()).ok_or("sin el HWND de la ventana")?;
    marca("velo");
    velo_sobre_la_pagina(a, i, w).await;
    marca("velo terminado");
    ui.invoke_enviar_a_todos();
    hasta(10, || ui.get_capa_abierta()).await;
    let t_capa = Instant::now();
    esperar(500).await;
    let leido = uia(w, move |u| {
        let grupo = |v: &[lector::Nodo]| {
            v.iter()
                .any(|n| n.tipo == GRUPO && n.nombre == "Antes de enviar la pregunta")
        };
        let cuerpo = |v: &[lector::Nodo]| {
            v.iter().any(|n| {
                n.nombre.starts_with("En cada panel debe estar activada")
                    && n.nombre
                        .ends_with("¿Está activado lo necesario en cada panel?")
            })
        };
        let botones = |v: &[lector::Nodo]| {
            ["Sí, enviar", "No, todavía no"]
                .iter()
                .all(|b| v.iter().any(|n| n.tipo == lector::BOTON && n.nombre == *b))
        };
        let e = u.esperar_nodos(|v| grupo(v) && cuerpo(v) && botones(v), t_capa)?;
        let v = &e.primeros;
        Ok((
            (grupo(v), cuerpo(v), botones(v), u.enfocado()?.nombre),
            e.medido,
        ))
    })
    .await;
    let error_leido = leido.as_ref().err().cloned();
    let (leido, medido_leido) = leido.unwrap_or_default();
    let esc = pulsar(w, &[ESC]).await;
    let cerro = hasta(5, || !ui.get_capa_abierta()).await;
    esperar(300).await;
    let foco = uia(w, |u| Ok(u.enfocado()?.nombre)).await;
    let error_foco = foco.as_ref().err().cloned();
    let foco = foco.unwrap_or_default();
    let mut clics_esc = 0;
    for id in POOL {
        clics_esc += envios(i, id).await.0;
    }
    a.anotar(
        leido == (true, true, true, "No, todavía no".to_string())
            && esc
            && cerro
            && foco == "Enviar a todos los paneles pegados de esta etapa"
            && clics_esc == 0,
        "enviar a todos: lector, Esc es «No» y el foco vuelve al botón",
        &format!("título, cuerpo, botones, foco: {leido:?}; Esc {esc}; foco después «{foco}»; clics {clics_esc}; error al leer: {error_leido:?} / {error_foco:?}{}", y_medido(&medido_leido)),
    );
    // ESC-016/017: un caso de falla por panel. Gemini con el texto cambiado, Claude con un mensaje ya enviado,
    // Mistral sin botón y MiniMax con una página que se traga el clic; los demás se envían (Muse con Enter).
    en(
        i,
        "gemini",
        "document.getElementById('compositor').value += ' cambio'; 'ok'",
    )
    .await?;
    en(
        i,
        "claude",
        "(() => { const u = document.createElement('div'); u.className = 'usuario'; u.id = 'previo'; u.textContent = 'antes'; document.getElementById('chat').append(u); return 'ok'; })()",
    )
    .await?;
    en(
        i,
        "mistral",
        "document.getElementById('enviar').remove(); 'ok'",
    )
    .await?;
    en(i, "minimax", "document.body.dataset.tragar = '1'; 'ok'").await?;
    // ESC-018: la invocación de una skill delante de lo pegado no es un texto cambiado: ChatGPT se envía igual.
    en(
        i,
        "chatgpt",
        "(() => { const c = document.getElementById('compositor'); c.value = '/research-protocol ' + c.value; return 'ok'; })()",
    )
    .await?;
    let (dialogo_si, visto_si) = con_el_boton(i, "investigacion", true).await;
    // Grok sigue «Con problema» tras volver a pegar (su intento falló): no es elegible y se envía a mano.
    let parcial = "Enviado en 2 de 6. Revisa la cabecera de cada uno de los demás: si dice que no se pudo comprobar, mira el panel antes de volver a enviar; si dice que no se envió, envíalo a mano.";
    let llego = hasta(60, || resultado() == parcial).await;
    let mut clics = Vec::new();
    for id in POOL {
        let (n, via) = envios(i, id).await;
        clics.push(format!("{id} {n} {via}"));
    }
    let clics = clics.join(", ");
    a.anotar(
        dialogo_si
            && llego
            && clics
                == "chatgpt 1 boton, gemini 0 , claude 0 , grok 0 , mistral 0 , muse 1 avatar+enter, minimax 1 boton"
            && !visto_si.contains("Grok"),
        "enviar a todos: «Sí», un clic por panel elegible y Muse con Enter tras su avatar",
        &format!("{visto_si}; «{}»; {clics}", resultado()),
    );
    let chatgpt = envios(i, "chatgpt").await;
    a.anotar(
        chatgpt.0 == 1 && chatgpt.1 == "boton",
        "enviar a todos: la invocación de una skill delante de lo pegado se envía",
        &format!("chatgpt {chatgpt:?}"),
    );
    let mut cabeceras = Vec::new();
    for (id, salio) in [
        ("gemini", SendOutcome::NotSent(NotSent::TextChanged)),
        ("claude", SendOutcome::NotSent(NotSent::AlreadySent)),
        ("mistral", SendOutcome::NotSent(NotSent::NoButton)),
        ("minimax", SendOutcome::Sent { seen: false }),
    ] {
        i.seleccionar(id);
        esperar(400).await;
        let c = ui.get_cabecera_problema().to_string();
        cabeceras.push((
            crate::interfaz::falla_de_envio(&salio) == Some(Ok(c.as_str())),
            format!("{id}: «{c}»"),
        ));
    }
    a.anotar(
        cabeceras.iter().all(|c| c.0),
        "enviar a todos: cada falla dice por qué en su cabecera",
        &cabeceras
            .iter()
            .map(|c| c.1.as_str())
            .collect::<Vec<_>>()
            .join("; "),
    );
    // Revisión PART-021, hallazgo 5: un doble clic en «Enviar a todos» (con un respiro en medio, mientras se
    // sondean los estados) abre una sola ventana: al cancelarla no queda otra detrás ni la acción tomada.
    ui.invoke_enviar_a_todos();
    esperar(0).await;
    // Mientras se sondean los estados la acción sigue tomada (la ventana aún no abrió).
    let tomada = ui.get_capa_abierta() || ui.get_ocupado();
    ui.invoke_enviar_a_todos();
    let abrio = hasta(10, || ui.get_capa_abierta()).await;
    ui.invoke_dialogo_cancelar();
    esperar(600).await;
    a.anotar(
        tomada && abrio && !ui.get_capa_abierta() && !ui.get_ocupado(),
        "enviar a todos: un doble clic abre una sola ventana",
        &format!(
            "abrió {abrio}, capa {}, ocupado {}",
            ui.get_capa_abierta(),
            ui.get_ocupado()
        ),
    );
    // ESC-017: MiniMax se pulsó sin comprobación: un segundo «Enviar a todos» no lo vuelve a pulsar.
    let (_, visto_otra) = con_el_boton(i, "investigacion", true).await;
    let segundo = hasta(60, || resultado().starts_with("Enviado en 0 de 3")).await;
    let (n_minimax, _) = envios(i, "minimax").await;
    a.anotar(
        segundo
            && n_minimax == 1
            && !visto_otra.contains("MiniMax")
            && visto_otra.contains("Mistral"),
        "enviar a todos: sin comprobar no se reintenta",
        &format!("{visto_otra}; «{}»; MiniMax {n_minimax} clic", resultado()),
    );
    // Los que fallaron se envían a mano, como antes del botón.
    let pregunta = format!(
        "document.getElementById('compositor').value = {}; 'ok'",
        cadena_js(&pregunta_pegada())
    );
    en(i, "gemini", &pregunta).await?;
    en(
        i,
        "claude",
        "document.getElementById('previo').remove(); 'ok'",
    )
    .await?;
    en(i, "minimax", "document.body.dataset.tragar = ''; 'ok'").await?;
    for id in ["gemini", "claude", "grok", "mistral", "minimax"] {
        enviar(i, id).await?;
    }
    // PART-059 (AC1): enviado o no, el estado es el mismo: la app no lee si la página responde.
    esperar(2 * chatcog::POLL_EVERY.as_millis() as u64).await;
    let siguen = POOL
        .iter()
        .filter(|id| **id != "grok")
        .all(|id| estado_en_la_lista(i, id) == "Pegado");
    a.anotar(
        siguen,
        "tras enviar siguen «Pegado»",
        &estados_en_la_lista(i),
    );
    // ESC-006: con el mensaje ya enviado, repegar no duplica la pregunta ni deja intento nuevo.
    i.pegar_en_este("grok".into()).await;
    let n_intentos = de_tipo(&hechos(i).await, "intento").len();
    a.anotar(
        resultado()
            == "No se pegó en Grok: el chat ya tiene un mensaje enviado: no se vuelve a pegar para no duplicar la pregunta"
            && compositor(i, "grok").await.is_empty()
            && n_intentos == 7,
        "repegar con el mensaje ya enviado",
        &format!("\"{}\"; intentos {n_intentos}", resultado()),
    );

    // Responden todos; Muse, muy corto.
    for id in POOL {
        let t = if id == "muse" {
            "Respuesta corta de Muse, de menos de trescientos caracteres.".to_string()
        } else {
            respuesta_de(id)
        };
        responder(i, id, &t).await?;
    }
    let terminados = ["chatgpt", "gemini", "claude", "mistral", "muse", "minimax"];
    // PART-059 (AC1): «Capturar todos» cuenta los pegados, también MiniMax, que no terminó.
    let listos = hasta(30, || {
        POOL.iter()
            .filter(|id| **id != "grok")
            .all(|id| estado_en_la_lista(i, id) == "Pegado")
            && paso() == "Capturar todos (6)"
    })
    .await;
    a.anotar(
        listos && ui.get_paso_habilitado() && !ui.get_ocupado(),
        "«Capturar todos» cuenta los pegados",
        &format!("\"{}\"; {}", paso(), estados_en_la_lista(i)),
    );
    a.anotar(
        ui.get_contadores() == "Pegados 6 de 7 · Capturados 0 de 7",
        "contadores",
        &ui.get_contadores(),
    );
    // IFZ-003: la clase angosta los dice en una línea corta.
    a.anotar(
        ui.get_contadores_angosta() == "6 de 7 pegados · 0 capturados",
        "contadores en la clase angosta",
        &ui.get_contadores_angosta(),
    );

    // INV-CAP-002: el estado solo avisa. Con seis «Pegado» y varios sondeos sin tocar nada,
    // el registro no tiene ninguna Respuesta.
    esperar(4 * chatcog::POLL_EVERY.as_millis() as u64).await;
    let solas = de_tipo(&hechos(i).await, "respuesta").len();
    a.anotar(
        solas == 0,
        "sin captura sola",
        &format!("respuestas tras cuatro sondeos sin tocar nada: {solas}"),
    );

    ui.invoke_paso();
    ui.invoke_paso();
    hasta(60, || resultado().starts_with("Capturados")).await;
    esperar(1000).await;
    let h = hechos(i).await;
    let respuestas = de_tipo(&h, "respuesta");
    let mut de: Vec<String> = respuestas
        .iter()
        .filter_map(|r| texto_de(r, "proveedorId"))
        .collect();
    de.sort();
    let mut esperados: Vec<String> = terminados.iter().map(|s| s.to_string()).collect();
    esperados.sort();
    a.anotar(
        de == esperados
            && respuestas.iter().all(|r| {
                // ESC-018: el registro guarda lo leído tal cual: ChatGPT lleva la invocación delante; PART-043 (B1):
                // Muse también, porque la prueba la deja escrita antes de pegar.
                let esperado = if matches!(
                    texto_de(r, "proveedorId").as_deref(),
                    Some("chatgpt" | "muse")
                ) {
                    format!("/research-protocol {}", pregunta_pegada())
                } else {
                    pregunta_pegada()
                };
                r.valor("error") == &Value::Null
                    && texto_de(r, "promptUsuarioLeido").as_deref() == Some(esperado.as_str())
            }),
        "capturar todos",
        &format!("respuestas de [{}]; \"{}\"", de.join(","), resultado()),
    );
    // Que los prompts coincidan es una buena noticia: no va en el color del problema.
    let en_rojo = ui.get_resultado_problema();
    a.anotar(
        !en_rojo,
        "aviso de prompts que coinciden",
        if en_rojo {
            "marcado como problema"
        } else {
            "sin el color del problema"
        },
    );
    let chatgpt = respuestas
        .iter()
        .find(|r| texto_de(r, "proveedorId").as_deref() == Some("chatgpt"));
    let mut continuidades: Vec<String> = respuestas
        .iter()
        .map(|r| continuidad(r).unwrap_or_default())
        .collect();
    continuidades.dedup();
    a.anotar(
        chatgpt.and_then(|r| texto_de(r, "textoOriginal")) == Some(respuesta_de("chatgpt"))
            && continuidades == ["indeterminada"],
        "texto y procedencia",
        &format!("texto idéntico; continuidad {}", continuidades.join(",")),
    );
    let corta = de_tipo(&h, "error-captura")
        .into_iter()
        .find(|e| texto_de(e, "proveedorId").as_deref() == Some("muse"))
        .and_then(|e| texto_de(e, "detalle"));
    a.anotar(
        corta.as_deref()
            == Some("respuesta sospechosamente corta: puede haber quedado fuera de la captura"),
        "respuesta corta marcada",
        corta.as_deref().unwrap_or("sin ErrorCaptura"),
    );
    // PRU-018: para las capturas de la etapa con un panel con problema.
    copiar(&i.datos, &con_sufijo(salida, ".investigacion")).map_err(|e| e.to_string())?;

    // MiniMax vuelve a responder: la segunda captura confirma la continuidad (no navegó).
    responder(i, "minimax", &respuesta_de("minimax")).await?;
    // PART-051 (CAP-017): una imagen y descargas que llegan tarde, enseguida o nunca (PART-052, AC 3 y 4).
    en(i, "minimax", "binariosDePrueba('cuelga')").await?;
    // PART-059 (AC1): ya capturado, se recaptura desde «Más…».
    i.seleccionar("minimax");
    hasta(30, || {
        ui.get_cabecera_titulo().starts_with("MiniMax") && !ui.get_ocupado()
    })
    .await;
    renglon(i, "panel", "Capturar este panel (Investigación)", true);
    let mut tardia = None;
    for _ in 0..300 {
        let h = hechos(i).await;
        let de_minimax: Vec<_> = de_tipo(&h, "respuesta")
            .into_iter()
            .filter(|r| texto_de(r, "proveedorId").as_deref() == Some("minimax"))
            .collect();
        if de_minimax.len() > 1 {
            tardia = de_minimax.last().and_then(|r| continuidad(r));
            break;
        }
        esperar(200).await;
    }
    a.anotar(
        tardia.as_deref() == Some("confirmada"),
        "continuidad confirmada",
        tardia.as_deref().unwrap_or("sin respuesta"),
    );
    // PART-052 (CAP-017, AC 3 y 4): la descarga tardía se cancela y no pasa al candidato siguiente, que recibe su
    // propio archivo; los que quedan al vencer el techo de la respuesta llevan su motivo.
    // PART-053: el ZIP y el SVG con código llegan enseguida y se guardan; las dos lentas no, por el techo de cada
    // descarga o el de la respuesta según cuánto tardaron las demás.
    let guardados = "De MiniMax se guardaron 4 de 7 archivos de la respuesta. No se guardaron: Descargar tarde (la página no empezó la descarga en 10 s); Descargar lento 1 (";
    hasta(30, || ui.get_resultado().contains(guardados)).await;
    let de_minimax: Vec<String> = de_tipo(&hechos(i).await, "archivo")
        .into_iter()
        .filter(|x| texto_de(x, "proveedorId").as_deref() == Some("minimax"))
        .filter_map(|x| texto_de(x, "nombreEnPagina"))
        .collect();
    let r = ui.get_resultado().to_string();
    a.anotar(
        r.contains(guardados)
            && r.contains("; Descargar lento 2 (")
            && r.ends_with(
                "Si los necesitas, pídele que escriba su contenido en el chat y vuelve a capturar.",
            )
            && ui.get_resultado_problema()
            && de_minimax.iter().any(|n| n == "tabla.md")
            && de_minimax.iter().any(|n| n == "paquete.zip")
            && de_minimax.iter().any(|n| n == "grafico.svg")
            && !de_minimax.iter().any(|n| n == "tarde.pdf"),
        "aviso parcial de los archivos de MiniMax",
        &format!("{r}; archivos {de_minimax:?}"),
    );
    // Grok respondió después de pegar aquí: se captura solo ese panel.
    // PART-051 (CAP-017, CAP-018): su respuesta trae una imagen, un ícono, un PDF y fuentes aparte.
    en(i, "grok", "binariosDePrueba('exito')").await?;
    i.seleccionar("grok");
    // PART-059 (AC1): con problema y sin captura, la cabecera ofrece pegar; capturar va por «Más…».
    hasta(30, || {
        ui.get_cabecera_titulo().starts_with("Grok") && !ui.get_ocupado()
    })
    .await;
    renglon(i, "panel", "Capturar este panel (Investigación)", true);
    let mut h = Vec::new();
    for _ in 0..300 {
        h = hechos(i).await;
        if de_tipo(&h, "respuesta")
            .iter()
            .any(|r| texto_de(r, "proveedorId").as_deref() == Some("grok"))
        {
            break;
        }
        esperar(200).await;
    }
    let respuestas = de_tipo(&h, "respuesta");
    let de_grok = respuestas
        .iter()
        .filter(|r| texto_de(r, "proveedorId").as_deref() == Some("grok"))
        .count();
    a.anotar(
        de_grok == 1 && respuestas.len() == 8,
        "capturar este panel",
        &format!("Grok capturado; respuestas {}", respuestas.len()),
    );
    archivos_de_grok(i, a).await;

    // PART-037 (C2): al quedar capturado el último investigador sin error aparece la ventana de las partes del
    // informe; cerrarla con Esc guarda lo marcado.
    let abre = espera_las_partes(ui, 30).await;
    let casillas = casillas_del_dialogo(ui);
    a.anotar(
        abre && ui.get_dialogo_aceptar_texto() == "Guardar"
            && ui.get_dialogo_texto() == "El registro guarda todo; esto solo decide qué va en la carpeta del informe. Puedes cambiarlo en «Ronda…» → «Partes del informe…» hasta armar el informe. Si cierras esta ventana, queda solo el informe final."
            && casillas.len() == 5
            && casillas[..4].iter().all(|c| !c.1 && !c.2)
            && casillas[4] == ("Informe final (siempre va)".to_string(), true, true),
        "ventana de las partes del informe",
        &format!("abrió {abre}; casillas {casillas:?}"),
    );
    ui.invoke_dialogo_casilla_cambio(1, true);
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::KeyPressed {
            text: slint::platform::Key::Escape.into(),
        });
    esperar(500).await;
    let guardadas: Vec<Vec<String>> = de_tipo(&hechos(i).await, "partes-informe")
        .iter()
        .map(|h| match h.valor("partes") {
            Value::List(l) => l
                .iter()
                .filter_map(|v| match v {
                    Value::Text(t) => Some(t.to_string_lossy().into_owned()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        })
        .collect();
    a.anotar(
        !ui.get_capa_abierta() && guardadas == vec![vec!["revision-pares".to_string()]],
        "Esc guarda las partes marcadas",
        &format!("cerrada {}; hechos {guardadas:?}", !ui.get_capa_abierta()),
    );
    let fin = hasta(30, || {
        ui.get_barra_titulo() == "Revisión de pares · 3 de 7"
            && paso() == "Pegar la revisión de pares en los paneles"
            && POOL
                .iter()
                .all(|id| estado_en_la_lista(i, id) == "Por pegar")
    })
    .await;
    a.anotar(
        fin && ui.get_paso_habilitado(),
        "fin de la investigación",
        &format!(
            "\"{}\", \"{}\"; {}",
            ui.get_barra_titulo(),
            paso(),
            estados_en_la_lista(i)
        ),
    );
    // PART-059 (AC3): antes de pegar la revisión de pares, la captura de un investigador es de la investigación.
    i.seleccionar("grok");
    hasta(10, || ui.get_cabecera_titulo().starts_with("Grok")).await;
    let con_su_fase = renglon(i, "panel", "Capturar este panel (Investigación)", false);
    a.anotar(
        con_su_fase == Some(true),
        "el botón de captura dice la fase en que se registra",
        &format!("«Capturar este panel (Investigación)» en «Más…»: {con_su_fase:?}"),
    );
    // PART-052 (E1 B): antes de armar la revisión de pares, recapturar a un investigador vuelve a buscar sus
    // archivos y los ata a su respuesta nueva (la última gana): uno capturado antes de tiempo se corrige.
    let de_grok = |x: &&Hecho| texto_de(x, "proveedorId").as_deref() == Some("grok");
    let avisos_de = |h: &[Hecho]| {
        de_tipo(h, "aviso-captura")
            .into_iter()
            .filter(|x| de_grok(x) && texto_de(x, "archivos").is_some())
            .count()
    };
    let avisos_antes = avisos_de(&hechos(i).await);
    i.capturar(vec!["grok".into()]).await;
    let h = hechos(i).await;
    let ultima = de_tipo(&h, "respuesta")
        .into_iter()
        .rev()
        .find(de_grok)
        .and_then(|x| texto_de(x, "id"));
    let suyos: Vec<String> = de_tipo(&h, "archivo")
        .into_iter()
        .filter(|x| de_grok(x) && ultima.is_some() && texto_de(x, "respuestaId") == ultima)
        .filter_map(|x| texto_de(x, "tipoArchivo"))
        .collect();
    let avisos = avisos_de(&h);
    a.anotar(
        suyos == ["png", "pdf"] && avisos == avisos_antes + 1,
        "recapturar antes de la revisión de pares busca los archivos",
        &format!("de la respuesta nueva {suyos:?}; avisos {avisos_antes} → {avisos}"),
    );
    revision_pares(a, i, salida).await?;

    // PRU-016. Un diálogo cancelado no deja su acción: un «Aceptar» después no abandona nada.
    let antes = ronda_actual(i).await;
    i.dialogo_abandonar();
    ui.invoke_dialogo_cancelar();
    ui.invoke_dialogo_aceptar();
    esperar(500).await;
    let sigue = ronda_actual(i).await == antes && antes.is_some();
    a.anotar(
        sigue,
        "diálogo cancelado",
        &format!("la ronda sigue abierta: {sigue}"),
    );

    // Abandonar la ronda (D13): vuelve a Pregunta sin escribir nada.
    let lineas_antes = lineas_del_registro(i).await;
    i.dialogo_abandonar();
    ui.invoke_dialogo_aceptar();
    hasta(10, || paso() == "Pegar la pregunta en los paneles").await;
    let lineas_despues = lineas_del_registro(i).await;
    a.anotar(
        ronda_actual(i).await.is_none()
            && paso() == "Pegar la pregunta en los paneles"
            && lineas_despues == lineas_antes,
        "abandonar la ronda",
        &format!(
            "\"{}\"; líneas del registro {lineas_antes} → {lineas_despues}",
            paso()
        ),
    );

    // Capturar lo que ya está en pantalla, sin pegar, y declarar la pregunta (historia 40).
    for id in POOL {
        let js = format!(
            "(() => {{ document.getElementById('chat').innerHTML = ''; const u = document.createElement('div'); u.className = 'usuario'; u.textContent = {}; document.getElementById('chat').append(u); return 'ok'; }})()",
            cadena_js(A_MANO)
        );
        en(i, id, &js).await?;
    }
    for id in POOL {
        responder(i, id, &format!("{} (segunda)", respuesta_de(id))).await?;
    }
    i.capturar_todo().await;
    // PART-037 (C2): esa ronda también queda capturada por completo: la ventana de las partes se guarda sin marcar nada.
    if espera_las_partes(ui, 10).await {
        ui.invoke_dialogo_aceptar();
        hasta(10, || !ui.get_ocupado()).await;
    }
    hasta(60, || paso() == "Declarar la pregunta de esta ronda").await;
    let h = hechos(i).await;
    let sin_envio = de_tipo(&h, "ronda").into_iter().last();
    let id_sin_envio = sin_envio.and_then(|r| texto_de(r, "id"));
    let de_esa = de_tipo(&h, "respuesta")
        .iter()
        .filter(|r| id_sin_envio.is_some() && texto_de(r, "rondaId") == id_sin_envio)
        .count();
    let indice = sin_envio.and_then(|r| r.entero("indice"));
    // Índice 2: el recorrido de la revisión de pares abrió antes una ronda copiada.
    a.anotar(
        sin_envio.and_then(|r| texto_de(r, "prompt")).as_deref() == Some(puerta::PROMPT_SIN_RONDA)
            && indice == Some(2)
            && de_esa == 7,
        "capturar sin pegar",
        &format!(
            "ronda {} con el marcador; {de_esa} respuestas; \"{}\"",
            indice.unwrap_or(0),
            paso()
        ),
    );
    ui.invoke_paso();
    hasta(10, || ui.get_capa_abierta() && ui.get_dialogo_con_campo()).await;
    ui.set_dialogo_campo(A_MANO.into());
    ui.invoke_dialogo_aceptar();
    hasta(10, || ui.get_barra_titulo() == "Revisión de pares · 3 de 7").await;
    let h = hechos(i).await;
    let declarada = de_tipo(&h, "pregunta-declarada");
    let texto = declarada.first().and_then(|d| texto_de(d, "texto"));
    let de_la_ronda = declarada.first().and_then(|d| texto_de(d, "rondaId"));
    a.anotar(
        declarada.len() == 1
            && texto.as_deref() == Some(A_MANO)
            && de_la_ronda == id_sin_envio
            && ui.get_barra_titulo() == "Revisión de pares · 3 de 7",
        "declarar la pregunta",
        &format!(
            "\"{}\"; \"{}\"",
            texto.unwrap_or_default(),
            ui.get_barra_titulo()
        ),
    );

    // PART-033 (B2): una conversación con dos mensajes de la persona (ChatGPT) y una respuesta con un enlace de
    // descarga (Gemini) se avisan en el panel y quedan en el registro; sin tocar pagina.js.
    en(
        i,
        "chatgpt",
        "(() => { const u = document.createElement('div'); u.className = 'usuario'; u.textContent = 'otra vez'; document.getElementById('chat').append(u); return 'ok'; })()",
    )
    .await?;
    en(
        i,
        "gemini",
        "(() => { const r = [...document.querySelectorAll('.respuesta')].pop(); const a = document.createElement('a'); a.href = 'blob:https://chatcog.test/informe'; a.setAttribute('download', 'informe.pdf'); a.textContent = 'informe.pdf'; r.append(a); return 'ok'; })()",
    )
    .await?;
    i.capturar(vec!["chatgpt".into(), "gemini".into(), "claude".into()])
        .await;
    // PART-037 (C5): una recaptura no vuelve a abrir la ventana de las partes.
    esperar(500).await;
    a.anotar(
        !ui.get_capa_abierta(),
        "la recaptura no vuelve a preguntar las partes",
        &format!("capa abierta: {}", ui.get_capa_abierta()),
    );
    let h = hechos(i).await;
    // PART-051: los avisos de los archivos tienen su propia aserción.
    let avisos: Vec<(String, Option<i64>, bool)> = de_tipo(&h, "aviso-captura")
        .into_iter()
        .filter(|x| texto_de(x, "archivos").is_none())
        .map(|x| {
            (
                texto_de(x, "proveedorId").unwrap_or_default(),
                x.entero("mensajesDePersona"),
                x.valor("enlaceDescarga") == &Value::Bool(true),
            )
        })
        .collect();
    let dicho = resultado();
    a.anotar(
        dicho.contains("La conversación de ChatGPT tiene 2 mensajes tuyos. El registro guarda el que pegó la app y la última respuesta.")
            && dicho.contains("La respuesta de Gemini trae un archivo o un enlace de descarga. La app solo recoge el texto del mensaje: si lo que pediste está en el archivo, pídele que lo escriba en el chat y vuelve a capturar.")
            && avisos
                == [
                    ("chatgpt".to_string(), Some(2), false),
                    ("gemini".to_string(), Some(1), true),
                ],
        "avisos al capturar",
        &format!("\"{dicho}\"; hechos {avisos:?}"),
    );

    // PART-036 (A2): un panel cuya página no responde a la sonda no traba la captura. La página de muse se queda
    // ocupada 5 s justo cuando la sonda mira el enlace de descarga (lo único que pagina.js nunca pregunta).
    en(
        i,
        "muse",
        "(() => { window.__q = Element.prototype.querySelector; Element.prototype.querySelector = function (s) { if (String(s).startsWith('a[download]')) { const t = Date.now(); while (Date.now() - t < 5000) {} } return window.__q.call(this, s); }; return 'ok'; })()",
    )
    .await?;
    let t0 = Instant::now();
    i.capturar(vec!["chatgpt".into(), "gemini".into(), "claude".into()])
        .await;
    let sin_cuelgue = t0.elapsed();
    let t0 = Instant::now();
    i.capturar(vec![
        "chatgpt".into(),
        "gemini".into(),
        "claude".into(),
        "muse".into(),
    ])
    .await;
    let con_cuelgue = t0.elapsed();
    let dicho = resultado();
    let restaurado = en(
        i,
        "muse",
        "(() => { Element.prototype.querySelector = window.__q; return 'ok'; })()",
    )
    .await;
    a.anotar(
        restaurado.is_ok()
            && con_cuelgue < sin_cuelgue + Duration::from_secs(3)
            && dicho.contains("2 mensajes tuyos")
            && dicho.contains("La respuesta de Gemini trae un archivo"),
        "la sonda no traba la captura",
        &format!(
            "sin el panel colgado {:.2} s; con él {:.2} s; \"{dicho}\"",
            sin_cuelgue.as_secs_f64(),
            con_cuelgue.as_secs_f64()
        ),
    );

    // PART-036 (A3): la sonda cuenta mensajes, no coincidencias del selector.
    let unir = r##"{"userMessage":{"selector":"[data-message-author-role=\"user\"], [data-user-message-bubble=\"true\"]","pick":"last"}}"##;
    let anidar = r##"{"userMessage":{"selector":"[data-message-author-role=\"user\"] [dir=\"auto\"]","pick":"first"}}"##;
    let chatgpt = r##"<div data-message-author-role="user"><div data-user-message-bubble="true">hola</div></div>"##;
    let mistral = r##"<div data-message-author-role="user"><p dir="auto">uno</p><p dir="auto">dos</p></div>"##;
    let cuentas = [
        (unir, chatgpt.to_string(), "1,0", "unión (ChatGPT)"),
        (
            anidar,
            mistral.to_string(),
            "1,0",
            "descendientes (Mistral)",
        ),
        (unir, chatgpt.repeat(2), "2,0", "dos mensajes (ChatGPT)"),
        (anidar, mistral.repeat(2), "2,0", "dos mensajes (Mistral)"),
    ];
    let r = i.ronda.borrow().clone().ok_or("sin ronda")?;
    for (spec, dom, esperado, caso) in cuentas {
        en(
            i,
            "claude",
            &format!(
                "(() => {{ const c = document.createElement('div'); c.id = 'sonda'; c.innerHTML = {}; document.body.append(c); return 'ok'; }})()",
                cadena_js(&dom)
            ),
        )
        .await?;
        // Lo demás que pide leer: ninguna respuesta y un fin que no se mira.
        let resto = r##"{"assistantMessage":{"selector":"#ninguna","pick":"last"},"completion":{"kind":"quiescence","quiescenceMs":1500},"##;
        r.web.set_spec("claude", &spec.replacen('{', resto, 1));
        let leidas = r.web.read(&["claude".to_string()]).await;
        let visto = leidas.first().map_or(String::new(), |(_, l)| {
            format!(
                "{},{}",
                l.user_messages.unwrap_or(-1),
                i32::from(l.download_link)
            )
        });
        en(i, "claude", "document.getElementById('sonda').remove()").await?;
        a.anotar(
            visto == esperado,
            &format!("la sonda cuenta mensajes: {caso}"),
            &format!("{visto}; esperado {esperado}"),
        );
    }
    i.dar_direccion_de_ronda(&r, "claude");
    Ok(())
}

// ---------------------------------------------------------------- la revisión de pares (PRU-014)

/// Abre ese menú y dice si el renglón está habilitado (None si no está); con `pulsar`, lo elige.
fn renglon(i: &Rc<Interfaz>, cual: &str, texto: &str, pulsar: bool) -> Option<bool> {
    i.abrir_menu(cual);
    let fila = i.menu.iter().position(|r| r.texto == texto);
    let habilitado = fila
        .and_then(|f| i.menu.row_data(f))
        .map(|r| r.motivo.is_empty());
    i.ui.set_menu_abierto(false);
    if let (true, Some(f), Some(true)) = (pulsar, fila, habilitado) {
        i.menu_item(f as i32);
    }
    habilitado
}

fn revision_pares_de(i: &Interfaz, id: &str) -> Option<nucleo::puerta::RevisionPares> {
    i.ronda
        .borrow()
        .as_ref()
        .and_then(|r| r.revisiones_pares.borrow().get(id).cloned())
}

async fn texto_en(i: &Interfaz, id: &str, js: &str) -> String {
    match en(i, id, js).await.ok().and_then(|r| json::parse(&r)) {
        Some(Value::Text(t)) => t.to_string_lossy().into_owned(),
        _ => String::new(),
    }
}

async fn chat_vacio(i: &Interfaz, id: &str) -> bool {
    en(
        i,
        id,
        "document.querySelectorAll('#chat .usuario, #chat .respuesta').length === 0",
    )
    .await
    .as_deref()
        == Ok("true")
}

/// Lo que haría Juan: abrir una conversación nueva en ese panel y esperar a que cargue vacía.
async fn abrir_conversacion_nueva(a: &mut Anotador, i: &Interfaz, id: &str) -> Result<(), String> {
    let p = i
        .panel_de(id)
        .ok_or_else(|| format!("no está el panel de {id}"))?;
    p.navigate(&format!("https://chatcog.test/ronda.html?p={id}"))
        .await
        .en_texto()?;
    let limite = Instant::now() + Duration::from_secs(20);
    while !(chat_vacio(i, id).await && compositor(i, id).await.is_empty()) {
        if Instant::now() > limite {
            a.anotar(
                false,
                &format!("conversación nueva de {id}"),
                "no quedó vacía en 20 s",
            );
            break;
        }
        esperar(200).await;
    }
    Ok(())
}

async fn revision_pares(a: &mut Anotador, i: &Rc<Interfaz>, salida: &Path) -> Result<(), String> {
    marca("revisión de pares");
    let ui = &i.ui;
    let paso = || ui.get_paso_texto().to_string();
    let resultado = || ui.get_resultado().to_string();
    let ronda = ronda_actual(i).await.ok_or("sin ronda abierta")?;
    // La página de Mistral carga siempre con un mensaje: la conversación «nueva» no queda vacía.
    i.sucios.borrow_mut().insert("mistral".into());
    let nav_antes: Vec<u64> = POOL
        .iter()
        .map(|id| i.panel_de(id).map_or(0, |p| p.navigations()))
        .collect();

    // Volver atrás: con la investigación cerrada se ofrece corregirla; la revisión de pares todavía no.
    let ci = renglon(i, "panel", "Corregir la investigación…", false);
    let co = renglon(i, "panel", "Corregir la revisión de pares…", false);
    a.anotar(
        ci == Some(true) && co == Some(false),
        "corregir una fase cerrada",
        &format!("investigación: {ci:?}; revisión de pares: {co:?}"),
    );

    // PART-031 (D49.3): «Mostrar los paneles de los operadores» abre las páginas de los roles y pone el primero al frente;
    // un clic en otro rol de la lista lo pone al frente; «Ocultar» lo deja como estaba.
    let roles_ids = i
        .ronda
        .borrow()
        .as_ref()
        .map(|r| r.roles_de_la_ronda())
        .unwrap_or_default();
    // Un clic en un rol que todavía no tiene página la abre y la pone al frente (la rama nueva de `seleccionar`).
    let sin_pagina = roles_ids.get(1).cloned().unwrap_or_default();
    let sin_pagina_antes = i.panel_de(&sin_pagina).is_none();
    // PART-032 (A7): un doble clic rápido abre la página una sola vez.
    let creadas_antes = i.paginas_de_rol_creadas.get();
    i.seleccionar(&sin_pagina);
    i.seleccionar(&sin_pagina);
    let abierto_por_clic = hasta(60, || {
        i.panel_de(&sin_pagina).is_some()
            && i.ronda
                .borrow()
                .as_ref()
                .and_then(|r| r.visible.borrow().clone())
                .as_deref()
                == Some(sin_pagina.as_str())
    })
    .await;
    esperar(1500).await;
    let creadas = i.paginas_de_rol_creadas.get() - creadas_antes;
    a.anotar(
        creadas == 1,
        "un doble clic en un rol sin página la abre una sola vez",
        &format!("páginas creadas {creadas}"),
    );
    a.anotar(
        sin_pagina_antes && abierto_por_clic,
        "un clic en un rol de la lista sin página la abre y la pone al frente",
        &format!("rol {sin_pagina}; sin página antes {sin_pagina_antes}; abierto y al frente {abierto_por_clic}"),
    );
    // Con ese rol a la vista el menú ofrece ocultar: se oculta para probar el botón desde cero.
    let _ = renglon(i, "ronda", "Ocultar los paneles de los operadores", true);
    let mostrar = renglon(i, "ronda", "Mostrar los paneles de los operadores", true);
    let abiertos = hasta(60, || {
        !roles_ids.is_empty() && roles_ids.iter().all(|id| i.panel_de(id).is_some())
    })
    .await;
    let al_frente = |i: &Rc<Interfaz>| {
        i.ronda
            .borrow()
            .as_ref()
            .and_then(|r| r.visible.borrow().clone())
    };
    let primero = al_frente(i);
    let otro = roles_ids
        .iter()
        .find(|id| Some(*id) != primero.as_ref())
        .cloned();
    if let Some(o) = &otro {
        i.seleccionar(o);
    }
    let segundo = al_frente(i);
    let ocultar = renglon(i, "ronda", "Ocultar los paneles de los operadores", true);
    a.anotar(
        mostrar == Some(true)
            && abiertos
            && primero.as_ref() == roles_ids.first()
            && otro.is_some()
            && segundo == otro
            && ocultar == Some(true),
        "mostrar los paneles de los operadores en la etapa Revisión de pares",
        &format!(
            "botón {mostrar:?}; roles abiertos {abiertos} ({}); al frente {primero:?} y luego {segundo:?}; ocultar {ocultar:?}",
            roles_ids.len()
        ),
    );

    // ESC-008: el aviso; pegar en los siete, de a uno y con el panel al frente.
    ui.invoke_paso();
    hasta(5, || ui.get_capa_abierta()).await;
    let aviso = ui.get_capa_abierta()
        && ui.get_dialogo_titulo() == "Antes de pegar la revisión de pares"
        && ui.get_dialogo_casilla_texto() == "Pegarla como texto, sin archivo";
    a.anotar(
        aviso,
        "aviso de la revisión de pares",
        &format!(
            "diálogo «{}», casilla «{}»",
            ui.get_dialogo_titulo(),
            ui.get_dialogo_casilla_texto()
        ),
    );
    ui.invoke_dialogo_aceptar();
    hasta(240, || resultado().starts_with("Revisión de pares pegada")).await;
    // PART-058 (AC5): los P los baraja la ronda; el sello dice el de cada uno.
    let cods = codigos(i).await;
    let zip = format!("{}-3.zip de MiniMax (es un ZIP)", codigo(&cods, "minimax"));
    a.anotar(
        resultado()
            == format!("Revisión de pares pegada en 6 de 7. No se pegó en: Mistral; cada uno dice qué pasó. Comprueba que el archivo quedó adjunto, revísala y envíala. A ChatGPT no pasaron 1 de 6 archivos de las respuestas: {zip}. A Gemini no pasaron 1 de 6 archivos de las respuestas: {zip}. A Claude no pasaron 1 de 6 archivos de las respuestas: {zip}. A Grok no pasaron 1 de 4 archivos de las respuestas: {zip}. A Muse no pasaron 1 de 6 archivos de las respuestas: {zip}."),
        "resultado de la revisión de pares",
        &resultado(),
    );

    // ESC-007, ESC-009 y ESC-012: una navegación, vacía, el texto idéntico al armado y el archivo adjunto.
    let mut bien = Vec::new();
    for (n, id) in POOL.iter().enumerate().filter(|(_, id)| **id != "mistral") {
        let Some(op) = revision_pares_de(i, id) else {
            continue;
        };
        let navs = i.panel_de(id).map_or(0, |p| p.navigations()) - nav_antes[n];
        let vacio = chat_vacio(i, id).await;
        let adjunto = texto_en(i, id, "document.getElementById('archivo').textContent").await;
        let nombre = op.nombre_archivo.clone().unwrap_or_default();
        let en_disco = std::fs::read(i.datos.join("revisiones-pares").join(&nombre)).ok();
        let cuerpo = op
            .cuerpo_archivo
            .as_ref()
            .map(|c| c.to_string_lossy().into_owned());
        let igual = match (&en_disco, &cuerpo) {
            (Some(b), Some(c)) => b.as_slice() == c.as_bytes(),
            _ => false,
        };
        // PART-026 (4.3): las marcas de la revisión de pares quedan en disco, una por línea, junto al archivo.
        let marcas_en_disco =
            nucleo::revision_pares::leer_marcas(&i.datos.join("revisiones-pares").join(&nombre));
        let con_marcas = marcas_en_disco.as_ref() == Some(&op.marcas) && !op.marcas.is_empty();
        if navs == 1
            && vacio
            && con_marcas
            && compositor(i, id).await
                == con_archivos(i, id, &op.texto.to_string_lossy(), true).await
            && igual
            && en_disco.is_some_and(|b| adjunto == format!("{nombre}|{}", b.len()))
        {
            bien.push(*id);
        }
    }
    a.anotar(
        bien.len() == 6,
        "conversación nueva de la app, texto y archivo",
        &format!("{} de 6: [{}]", bien.len(), bien.join(",")),
    );
    // PART-053: cada uno revisa los archivos de los demás (los de Grok y MiniMax). MiniMax no tiene tope en
    // su spec (PART-055: sus adjuntos se miden en vivo; si cambian, cambia lo que recibe aquí).
    for id in POOL.iter().filter(|id| **id != "mistral") {
        let esperados = match *id {
            "grok" => nombres_de(&cods, &["minimax"]),
            "minimax" => nombres_de(&cods, &["grok"]),
            _ => nombres_de(&cods, &["grok", "minimax"]),
        };
        archivos_en_la_etapa(a, i, "la revisión de pares", id, &esperados).await;
    }
    let h = hechos(i).await;
    let sellos = de_la_ronda(&h, "sello", &ronda).len();
    a.anotar(
        sellos == 7,
        "sello de la ronda",
        &format!("{sellos} etiquetas"),
    );

    // PART-040 (E): el archivo de ChatGPT se escribe tal cual el cuerpo, se abre su carpeta y no se anota ningún pegado.
    i.seleccionar("chatgpt");
    let op_antes = revision_pares_de(i, "chatgpt");
    let pegados_antes = de_tipo(&hechos(i).await, "pegado").len();
    let fila_adjunto = renglon(i, "panel", "Abrir la carpeta del archivo adjunto", false);
    *i.carpeta_abierta.borrow_mut() = None;
    renglon(i, "panel", "Abrir la carpeta del archivo adjunto", true);
    hasta(10, || i.carpeta_abierta.borrow().is_some()).await;
    let ruta_adjunto = i.carpeta_abierta.borrow().clone();
    let bytes_adjunto = ruta_adjunto.as_ref().and_then(|r| std::fs::read(r).ok());
    let cuerpo_esperado = op_antes
        .as_ref()
        .and_then(|o| o.cuerpo_archivo.as_ref())
        .map(|c| c.to_string_lossy().into_owned().into_bytes());
    let nombre_esperado = op_antes.as_ref().and_then(|o| o.nombre_archivo.clone());
    let nombre_escrito = ruta_adjunto
        .as_ref()
        .and_then(|r| r.file_name())
        .map(|n| n.to_string_lossy().into_owned());
    let pegados_despues = de_tipo(&hechos(i).await, "pegado").len();
    a.anotar(
        fila_adjunto == Some(true)
            && cuerpo_esperado.is_some()
            && bytes_adjunto == cuerpo_esperado
            && nombre_escrito == nombre_esperado
            && revision_pares_de(i, "chatgpt").and_then(|o| o.nombre_archivo) == nombre_esperado
            && pegados_antes == pegados_despues,
        "«Abrir la carpeta del archivo adjunto»: el archivo es el cuerpo, byte a byte, y no anota ningún pegado",
        &format!(
            "fila {fila_adjunto:?}; ruta {ruta_adjunto:?}; bytes {:?} de {:?}; pegados {pegados_antes} → {pegados_despues}",
            bytes_adjunto.as_ref().map(Vec::len),
            cuerpo_esperado.as_ref().map(Vec::len)
        ),
    );
    *i.carpeta_abierta.borrow_mut() = None;

    let i_mistral = POOL.iter().position(|x| *x == "mistral").unwrap_or(0);
    i.seleccionar("mistral");
    esperar(300).await;
    let problema = ui.get_cabecera_problema().to_string();
    let navs = i.panel_de("mistral").map_or(0, |p| p.navigations()) - nav_antes[i_mistral];
    a.anotar(
        estado_en_la_lista(i, "mistral") == "Con problema"
            && problema.starts_with(
                "La revisión de pares no se pegó: la conversación nueva no quedó vacía",
            )
            && compositor(i, "mistral").await.is_empty()
            && revision_pares_de(i, "mistral").is_none()
            && navs == 1,
        "conversación que no queda vacía: no se pega",
        &format!(
            "«{}»; {problema}; navegaciones {navs}",
            estado_en_la_lista(i, "mistral")
        ),
    );

    // PART-040 (E) tras un pegado fallido: no hay operación vigente; el botón arma una, escribe SU archivo y la deja
    // como la que espera la captura de ese panel (el texto del compositor no lleva ni nombre ni marcas del archivo).
    let pegados_antes = de_tipo(&hechos(i).await, "pegado").len();
    *i.carpeta_abierta.borrow_mut() = None;
    renglon(i, "panel", "Abrir la carpeta del archivo adjunto", true);
    hasta(10, || i.carpeta_abierta.borrow().is_some()).await;
    let ruta_f = i.carpeta_abierta.borrow().clone();
    let op_f = revision_pares_de(i, "mistral");
    let bytes_f = ruta_f.as_ref().and_then(|r| std::fs::read(r).ok());
    let cuerpo_f = op_f
        .as_ref()
        .and_then(|o| o.cuerpo_archivo.as_ref())
        .map(|c| c.to_string_lossy().into_owned().into_bytes());
    let pegados_despues = de_tipo(&hechos(i).await, "pegado").len();
    a.anotar(
        cuerpo_f.is_some()
            && bytes_f == cuerpo_f
            && ruta_f.as_ref().and_then(|r| r.file_name().map(|n| n.to_string_lossy().into_owned()))
                == op_f.as_ref().and_then(|o| o.nombre_archivo.clone())
            && pegados_antes == pegados_despues,
        "«Abrir la carpeta del archivo adjunto» tras un pegado fallido: arma la operación y escribe su archivo",
        &format!("ruta {ruta_f:?}; operación {}; pegados {pegados_antes} → {pegados_despues}", op_f.is_some()),
    );
    *i.carpeta_abierta.borrow_mut() = None;

    // Mistral otra vez, en una conversación nueva y por la vía del texto: el aviso ya se dio en esta ronda.
    i.sucios.borrow_mut().remove("mistral");
    abrir_conversacion_nueva(a, i, "mistral").await?;
    renglon(
        i,
        "panel",
        crate::interfaz::PEGAR_REVISION_PARES_TEXTO,
        true,
    );
    let sin_aviso = !ui.get_capa_abierta();
    hasta(60, || {
        resultado().starts_with("Revisión de pares pegada en 1 de 1")
    })
    .await;
    hasta(15, || estado_en_la_lista(i, "mistral") == "Pegado").await;
    let op = revision_pares_de(i, "mistral");
    let texto_op = op
        .as_ref()
        .map(|o| o.texto.to_string_lossy().into_owned())
        .unwrap_or_default();
    a.anotar(
        sin_aviso
            && op.as_ref().is_some_and(|o| o.cuerpo_archivo.is_none())
            && texto_op.contains("[[CC-MARCA-")
            && compositor(i, "mistral").await == con_archivos(i, "mistral", &texto_op, false).await
            && estado_en_la_lista(i, "mistral") == "Pegado",
        "revisión de pares como texto, con el aviso una vez por ronda",
        &format!(
            "sin aviso: {sin_aviso}; «{}»; «{}»",
            resultado(),
            estado_en_la_lista(i, "mistral")
        ),
    );

    // Los siete envían con «Enviar a todos» (ESC-014) y responden con un hallazgo; la captura los registra como
    // revisión de pares. Medición: de «Sí» al último panel comprobado, con sondeo de 10 ms.
    let (dialogo, visto) = con_el_boton(i, "revision-pares", true).await;
    let t0 = Instant::now();
    let objetivo = "Enviado en los 7 paneles. Captura cuando terminen.";
    while resultado() != objetivo && t0.elapsed() < Duration::from_secs(60) {
        esperar(10).await;
    }
    let ms = t0.elapsed().as_millis();
    let mut vacios = 0;
    for id in POOL {
        vacios += usize::from(compositor(i, id).await.is_empty());
    }
    a.anotar(
        dialogo && resultado() == objetivo && vacios == 7,
        "enviar a todos en la revisión de pares",
        &format!(
            "{visto}; «{}»; compositores vacíos {vacios}; envío de 7 en {ms} ms",
            resultado()
        ),
    );
    // PART-027 (D6): el control de lectura del investigador, en vivo. Tres investigadores devuelven la primera línea
    // ARCHIVO con las marcas correctas, con otras y sin la línea; cada uno se captura solo y su cabecera
    // avisa, o no, que no se pudo confirmar la lectura. La captura de todos de abajo sigue siendo la que cierra la etapa.
    let tres: Vec<&str> = POOL
        .iter()
        .copied()
        .filter(|id| *id != "mistral")
        .take(3)
        .collect();
    let mut lecturas = Vec::new();
    // PART-058 (AC5): citan los P de ChatGPT, Gemini y Grok en esta ronda (antes del barajado, P1, P2 y P4).
    let citados = ["chatgpt", "gemini", "grok"]
        .map(|id| codigo(&cods, id))
        .join(",");
    for (n, id) in POOL.iter().copied().enumerate() {
        // PART-038 (E8): salidas de cinco campos, con un estado distinto según el investigador.
        let hallazgo = format!(
            "CONVERGENCIA|ALCANCE|{citados}|{}|Las respuestas coinciden en el punto central ({id}); fuente https://example.org/{id}.",
            ESTADOS_DE_PRUEBA[n]
        );
        let marcas = revision_pares_de(i, id)
            .map(|o| o.marcas)
            .unwrap_or_default();
        let linea = match tres.iter().position(|x| *x == id) {
            Some(0) => marcas
                .first()
                .zip(marcas.last())
                .map(|(p, u)| format!("ARCHIVO: {p} {u}")),
            Some(1) => Some("ARCHIVO: [[CC-OTRA-1]] [[CC-OTRA-2]]".to_string()),
            _ => None,
        };
        match (tres.contains(&id), linea) {
            (true, Some(l)) => {
                responder_en_parrafos(i, id, &[l.as_str(), hallazgo.as_str()]).await?
            }
            (true, None) => responder_en_parrafos(i, id, &[hallazgo.as_str()]).await?,
            (false, _) => responder(i, id, &hallazgo).await?,
        };
    }
    hasta(30, || paso() == "Capturar todos (7)").await;
    for id in &tres {
        i.seleccionar(id);
        hasta(30, || {
            ui.get_accion_texto().starts_with("Capturar este panel")
        })
        .await;
        ui.invoke_accion_panel();
        hasta(30, || ui.get_resultado().starts_with("Capturado")).await;
        // El sondeo de estado corre cada 1500 ms: se espera a que la cabecera se actualice.
        if *id == tres[0] {
            // Sin aviso que esperar: se deja pasar un ciclo entero del sondeo (1500 ms) para que la cabecera se refresque.
            esperar(3000).await;
        } else {
            hasta(8, || {
                ui.get_cabecera_problema().contains("no confirmó que leyó")
            })
            .await;
        }
        lecturas.push((*id, ui.get_cabecera_problema().to_string()));
    }
    let aviso = |n: usize| {
        lecturas
            .get(n)
            .is_some_and(|(_, c)| c.contains("no confirmó que leyó el archivo entero"))
    };
    a.anotar(
        lecturas.len() == 3
            && !aviso(0)
            && aviso(1)
            && aviso(2)
            && lecturas[1]
                .1
                .contains("las marcas de la primera línea no son las del archivo")
            && lecturas[2].1.contains("se saltó la primera línea ARCHIVO"),
        "control de lectura del investigador en la cabecera",
        &format!("{lecturas:?}"),
    );
    ui.invoke_paso();
    hasta(60, || ui.get_barra_titulo() == "Integración · 4 de 7").await;
    let h = hechos(i).await;
    let salidas = de_la_ronda(&h, "salida-investigador", &ronda);
    let ids_salidas: Vec<String> = salidas.iter().filter_map(|s| texto_de(s, "id")).collect();
    let hallazgos = de_tipo(&h, "hallazgo")
        .iter()
        .filter(|x| texto_de(x, "salidaInvestigadorId").is_some_and(|s| ids_salidas.contains(&s)))
        .count();
    let prompts_iguales = salidas.iter().all(|s| {
        let op = texto_de(s, "investigadorId").and_then(|o| revision_pares_de(i, &o));
        op.is_some_and(|o| {
            texto_de(s, "promptCompleto") == Some(o.prompt_completo.to_string_lossy().into_owned())
        })
    });
    let mut ops: Vec<String> = salidas
        .iter()
        .filter_map(|s| texto_de(s, "investigadorId"))
        .collect();
    ops.sort();
    ops.dedup();
    let distintos = ops.len();
    let con_archivo = salidas
        .iter()
        .find(|s| texto_de(s, "investigadorId").as_deref() == Some("chatgpt"))
        .and_then(|s| texto_de(s, "promptCompleto"))
        .is_some_and(|p| p.contains("=== ARCHIVO ADJUNTO:"));
    a.anotar(
        distintos == 7
            && prompts_iguales
            && hallazgos == salidas.len()
            && con_archivo
            && ui.get_barra_titulo() == "Integración · 4 de 7",
        "capturar la revisión de pares",
        &format!(
            "{} salidas con su prompt ({prompts_iguales}), {hallazgos} hallazgos; «{}»",
            salidas.len(),
            ui.get_barra_titulo()
        ),
    );

    // PART-038 (E8): cada hallazgo quedó con el estado que escribió su investigador.
    let por_investigador: Vec<(String, String)> = salidas
        .iter()
        .filter_map(|s| {
            let id = texto_de(s, "id")?;
            let inv = texto_de(s, "investigadorId")?;
            let h = de_tipo(&h, "hallazgo")
                .into_iter()
                .find(|x| texto_de(x, "salidaInvestigadorId").as_deref() == Some(id.as_str()))?;
            Some((inv, texto_de(h, "estado")?))
        })
        .collect();
    let estados_bien = POOL.iter().enumerate().all(|(n, id)| {
        por_investigador
            .iter()
            .any(|(inv, e)| inv == id && e == ESTADOS_DE_PRUEBA[n])
    });
    a.anotar(
        estados_bien && por_investigador.len() == 7,
        "el estado de cada hallazgo queda en el registro",
        &format!("{por_investigador:?}"),
    );

    roles(a, i, salida, &ronda).await?;

    // Ronda nueva con las respuestas copiadas, y un investigador que reutiliza su revisión de pares.
    renglon(i, "ronda", "Ronda nueva con las respuestas copiadas", true);
    hasta(5, || ui.get_capa_abierta()).await;
    ui.invoke_dialogo_aceptar();
    hasta(30, || resultado().starts_with("Ronda nueva abierta")).await;
    let copiada = ronda_actual(i).await.unwrap_or_default();
    let h = hechos(i).await;
    let copias = de_la_ronda(&h, "respuesta", &copiada);
    let de_la_anterior = copias.iter().all(|r| match r.valor("copiadaDe") {
        Value::Object(v) => v.iter().any(|(k, x)| {
            k.as_str() == Some("rondaId") && *x == Value::Text(ronda.as_str().into())
        }),
        _ => false,
    });
    hasta(10, || ui.get_barra_titulo() == "Revisión de pares · 3 de 7").await;
    a.anotar(
        copiada != ronda
            && resultado().starts_with("Ronda nueva abierta")
            && copias.len() == 7
            && de_la_anterior
            && ui.get_barra_titulo() == "Revisión de pares · 3 de 7",
        "ronda nueva con las respuestas copiadas",
        &format!(
            "«{}»; {} copias; «{}»",
            resultado(),
            copias.len(),
            ui.get_barra_titulo()
        ),
    );
    let reabiertos = hasta(90, || {
        POOL.iter().all(|id| i.panel_de(id).is_some())
            && ["deepseek", "glm", "qwen"]
                .iter()
                .all(|id| i.panel_de(id).is_none())
    })
    .await;
    let (en_la_vista, visible) = i
        .ronda
        .borrow()
        .as_ref()
        .map(|r| (r.en_la_vista(), r.visible.borrow().clone()))
        .unwrap_or_default();
    a.anotar(
        reabiertos && en_la_vista == POOL && visible.as_deref().is_some_and(|v| POOL.contains(&v)),
        "ronda nueva: se cierran los roles y se reabren los investigadores",
        &format!(
            "en la vista [{}], visible {}",
            en_la_vista.join(","),
            visible.unwrap_or_default()
        ),
    );
    // Reutilizar necesita el sello de la ronda nueva: primero se pega en un panel y el aviso vuelve.
    abrir_conversacion_nueva(a, i, "gemini").await?;
    i.seleccionar("gemini");
    hasta(30, || {
        ui.get_accion_texto() == puerta::PEGAR_REVISION_PARES_AQUI
    })
    .await;
    ui.invoke_accion_panel();
    hasta(5, || ui.get_capa_abierta()).await;
    let de_nuevo =
        ui.get_capa_abierta() && ui.get_dialogo_titulo() == "Antes de pegar la revisión de pares";
    a.anotar(
        de_nuevo,
        "el aviso vuelve en la ronda nueva",
        &format!("diálogo abierto: {de_nuevo}"),
    );
    ui.invoke_dialogo_aceptar();
    hasta(60, || {
        resultado().starts_with("Revisión de pares pegada en 1 de 1")
    })
    .await;
    i.seleccionar("chatgpt");
    esperar(300).await;
    renglon(i, "panel", crate::interfaz::USAR_ANTERIOR, true);
    hasta(10, || resultado().starts_with("ChatGPT: se reutilizó")).await;
    hasta(10, || estado_en_la_lista(i, "chatgpt") == "Capturado").await;
    let h = hechos(i).await;
    let reusada = de_la_ronda(&h, "salida-investigador", &copiada)
        .into_iter()
        .any(|x| texto_de(x, "investigadorId").as_deref() == Some("chatgpt"));
    a.anotar(
        resultado().starts_with("ChatGPT: se reutilizó")
            && reusada
            && estado_en_la_lista(i, "chatgpt") == "Capturado",
        "usar la revisión de pares anterior",
        &format!("«{}»; «{}»", resultado(), estado_en_la_lista(i, "chatgpt")),
    );
    // PART-037 (C2, C5): una ronda sin elección de partes (esta, copiada) pregunta al pulsar «Armar el informe»;
    // cerrar la ventana por «Cancelar» de la capa no arma nada.
    let r = i.ronda.borrow().clone().ok_or("sin ronda")?;
    i.armar_informe(&r).await;
    let pide = espera_las_partes(ui, 30).await;
    let sin_elegir = casillas_del_dialogo(ui);
    a.anotar(
        pide && sin_elegir.len() == 5 && sin_elegir[..4].iter().all(|c| !c.1),
        "Armar el informe sin partes elegidas pregunta primero",
        &format!("abrió {pide}; casillas {sin_elegir:?}"),
    );
    i.cerrar_capa();
    Ok(())
}

// ---------------------------------------------------------------- los roles y el informe (PRU-015)

/// Lo que hace el rol: responder en párrafos, como los proveedores que dejan cada línea en un <p>.
async fn responder_en_parrafos(i: &Interfaz, id: &str, lineas: &[&str]) -> Result<String, String> {
    let lista = Value::List(lineas.iter().map(|l| Value::Text((*l).into())).collect());
    let mut b = Vec::new();
    json::write(&lista, &mut b);
    let js = format!(
        "(() => {{ const r = document.createElement('div'); r.className = 'respuesta'; for (const l of {}) {{ const p = document.createElement('p'); p.textContent = l; r.append(p); }} document.getElementById('chat').append(r); document.getElementById('detener')?.remove(); return 'ok'; }})()",
        String::from_utf8_lossy(&b)
    );
    en(i, id, &js).await
}

async fn armado(i: &Interfaz, etapa: &'static str) -> String {
    let Some(r) = i.ronda.borrow().clone() else {
        return String::new();
    };
    r.nucleo
        .pedir(move |p| match etapa {
            "integracion" => p.armar_integrador().map(|a| a.prompt),
            "verificacion" => p.armar_prompt_verificador(),
            _ => p.armar_redactor().map(|a| a.prompt),
        })
        .await
        .ok()
        .and_then(Result::ok)
        .map(|t| t.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn de_la_ronda<'a>(h: &'a [Hecho], tipo: &str, ronda: &str) -> Vec<&'a Hecho> {
    de_tipo(h, tipo)
        .into_iter()
        .filter(|x| texto_de(x, "rondaId").as_deref() == Some(ronda))
        .collect()
}

async fn roles(
    a: &mut Anotador,
    i: &Rc<Interfaz>,
    salida: &Path,
    ronda: &str,
) -> Result<(), String> {
    let ui = &i.ui;
    let paso = || ui.get_paso_texto().to_string();
    let resultado = || ui.get_resultado().to_string();
    let titulo = || ui.get_barra_titulo().to_string();
    let habilitado = || ui.get_paso_habilitado() && !ui.get_ocupado();
    let pegado = || {
        (resultado().starts_with("Prompt pegado") || resultado().starts_with("No se"))
            && !ui.get_ocupado()
    };
    let roles = ["deepseek", "glm", "qwen", "perplexity"];
    let cods = codigos(i).await;
    let en_la_vista = || {
        i.ronda
            .borrow()
            .as_ref()
            .map(|r| r.en_la_vista())
            .unwrap_or_default()
    };
    let visible = || {
        i.ronda
            .borrow()
            .as_ref()
            .and_then(|r| r.visible.borrow().clone())
            .unwrap_or_default()
    };
    let servidor = Servidor::nuevo().map_err(|e| e.to_string())?;

    // Integración: los siete ya dejaron todo en el registro; sus páginas se cierran y se abren los tres roles.
    let cambio = hasta(90, || {
        POOL.iter().all(|id| i.panel_de(id).is_none())
            && roles.iter().all(|id| i.panel_de(id).is_some())
            // La página existe antes de que el rol entre al recorrido.
            && en_la_vista().len() == roles.len()
    })
    .await;
    a.anotar(
        cambio && en_la_vista() == roles && !ui.get_investigadores_visibles() && visible().is_empty(),
        "segunda parte: se cierran los investigadores y se abren los roles (al frente: ver el detalle)",
        &format!(
            "cerrados: {} de 7; en el recorrido [{}]; al frente \"{}\"",
            POOL.iter().filter(|id| i.panel_de(id).is_none()).count(),
            en_la_vista().join(","),
            visible()
        ),
    );
    hasta(10, || {
        estado_en_la_lista(i, "deepseek").starts_with("Integra y redacta")
    })
    .await;
    a.anotar(
        titulo() == "Integración · 4 de 7"
            && paso() == "Pegar el prompt del integrador"
            && habilitado()
            && estado_en_la_lista(i, "deepseek").starts_with("Integra y redacta"),
        "etapa Integración",
        &format!(
            "«{}», «{}»; «{}»",
            titulo(),
            paso(),
            estado_en_la_lista(i, "deepseek")
        ),
    );
    ui.invoke_paso();
    hasta(90, pegado).await;
    let prompt_integrador = armado(i, "integracion").await;
    let deepseek_pegado = "Integra y redacta · Pegado";
    hasta(10, || estado_en_la_lista(i, "deepseek") == deepseek_pegado).await;
    let vacio = chat_vacio(i, "deepseek").await;
    a.anotar(
        resultado()
            == format!("Prompt pegado en DeepSeek. Comprueba que el archivo quedó adjunto, revísalo y envíalo. A DeepSeek no pasaron 1 de 6 archivos de las respuestas: {}-3.zip de MiniMax (es un ZIP).", codigo(&cods, "minimax"))
            && vacio
            && !prompt_integrador.is_empty()
            && compositor(i, "deepseek").await == con_archivos(i, "deepseek", &prompt_integrador, true).await
            && visible() == "deepseek"
            // PART-056: el recorrido suma al tercer verificador (DeepSeek, GLM, Qwen y Perplexity).
            && en_la_vista().len() == 4
            && estado_en_la_lista(i, "deepseek") == deepseek_pegado,
        "pegar el integrador",
        &format!(
            "«{}»; chat nuevo vacío: {vacio}; a la vista {}, {} en el recorrido; «{}»",
            resultado(),
            visible(),
            en_la_vista().len(),
            estado_en_la_lista(i, "deepseek")
        ),
    );

    archivos_en_la_etapa(
        a,
        i,
        "la integración",
        "deepseek",
        &nombres_de(&cods, &["grok", "minimax"]),
    )
    .await;

    // ESC-016: DeepSeek envía con su div de botón.
    let antes = envios(i, "deepseek").await.0;
    let (dialogo, visto) = con_el_boton(i, "integracion", true).await;
    let llego = hasta(30, || {
        resultado() == "Enviado en DeepSeek. Captura cuando termine."
    })
    .await;
    let (n, via) = envios(i, "deepseek").await;
    a.anotar(
        dialogo && llego && n == antes + 1 && via == "div",
        "enviar al integrador con el div de DeepSeek",
        &format!("{visto}; «{}»; {n} envío por {via}", resultado()),
    );
    responder_en_parrafos(
        i,
        "deepseek",
        &[
            "TITULO: Informe de prueba",
            "1. TIPOS DE DIVERGENCIA",
            "No hay divergencias de fondo [H2].",
            "5. QUE CONVIENE RESCATAR",
            "Lo firme está en [H1].",
        ],
    )
    .await?;
    hasta(30, || {
        paso() == "Capturar el informe del integrador" && habilitado()
    })
    .await;
    ui.invoke_paso();
    hasta(60, || titulo() == "Verificación · 5 de 7").await;
    let h = hechos(i).await;
    let informe = de_la_ronda(&h, "informe-integrador", ronda)
        .into_iter()
        .last();
    let capturado = "Integra y redacta · Capturado";
    hasta(10, || estado_en_la_lista(i, "deepseek") == capturado).await;
    let titulo_informe = informe
        .and_then(|x| texto_de(x, "titulo"))
        .unwrap_or_default();
    a.anotar(
        titulo_informe == "Informe de prueba"
            && informe
                .and_then(|x| texto_de(x, "promptCompleto"))
                // El prompt completo lleva además el archivo adjunto, con sus marcas de ese pegado.
                .is_some_and(|t| t.starts_with(prompt_integrador.as_str()))
            && estado_en_la_lista(i, "deepseek") == capturado,
        "capturar el integrador",
        &format!(
            "título «{titulo_informe}»; «{}»",
            estado_en_la_lista(i, "deepseek")
        ),
    );

    // INT-005: recapturar el integrador después de su etapa; gana el último.
    responder_en_parrafos(
        i,
        "deepseek",
        &[
            "TITULO: Informe recapturado",
            "5. QUE CONVIENE RESCATAR",
            "Lo firme está en [H1] y en [H2].",
        ],
    )
    .await?;
    renglon(i, "ronda", "Recapturar el informe del integrador", true);
    hasta(60, || resultado().contains("recaptur") && !ui.get_ocupado()).await;
    let h = hechos(i).await;
    let informes = de_la_ronda(&h, "informe-integrador", ronda);
    a.anotar(
        informes.len() == 2
            && informes
                .last()
                .and_then(|x| texto_de(x, "titulo"))
                .as_deref()
                == Some("Informe recapturado")
            && resultado().starts_with("DeepSeek: integrador recapturado"),
        "recapturar el integrador",
        &format!("«{}»; {} informes", resultado(), informes.len()),
    );

    // VER-002 (D62, PART-056): el mismo prompt, que cita lo que rescata el último informe, en los tres verificadores.
    // Perplexity no recibe archivos (su spec: maximo 0) y el aviso dice por qué.
    a.anotar(
        paso() == "Pegar el prompt del verificador" && habilitado(),
        "etapa Verificación",
        &format!("«{}»", paso()),
    );
    ui.invoke_paso();
    hasta(120, pegado).await;
    let prompt_verificador = armado(i, "verificacion").await;
    a.anotar(
        resultado().starts_with("Prompt pegado en GLM, Qwen y Perplexity. Revísalo y envíalo.")
            && compositor(i, "glm").await
                == con_archivos(i, "glm", &prompt_verificador, false).await
            && compositor(i, "qwen").await
                == con_archivos(i, "qwen", &prompt_verificador, false).await
            && compositor(i, "perplexity").await
                == con_archivos(i, "perplexity", &prompt_verificador, false).await
            && prompt_verificador.contains("[H2]")
            && visible() == "perplexity"
            && en_la_vista().len() == 4,
        "pegar en los tres verificadores",
        &format!(
            "«{}»; a la vista {}, {} en el recorrido",
            resultado(),
            visible(),
            en_la_vista().len()
        ),
    );
    // PART-056 (AC4): Perplexity no recibe los archivos de Grok y el aviso dice el motivo de su spec.
    a.anotar(
        resultado().ends_with(
            &format!(" A Perplexity no pasaron 2 de 2 archivos de las respuestas: {g}-1.png de Grok, {g}-2.pdf de Grok (su plan solo deja subir unos pocos archivos por semana).", g = codigo(&cods, "grok")),
        ),
        "a Perplexity no pasan archivos, con su motivo",
        &resultado(),
    );
    // Los hallazgos citados llevan los P de ChatGPT, Gemini y Grok: solo Grok, de esos tres, entregó archivos.
    let de_grok = nombres_de(&cods, &["grok"]);
    archivos_en_la_etapa(a, i, "la verificación", "glm", &de_grok).await;
    // PART-058 (AC1): con la búsqueda activa, Qwen no recibe imágenes («rechazaConBusqueda» de su spec).
    let sin_imagenes: Vec<String> = de_grok
        .iter()
        .filter(|n| !n.ends_with(".png"))
        .cloned()
        .collect();
    archivos_en_la_etapa(a, i, "la verificación", "qwen", &sin_imagenes).await;
    archivos_en_la_etapa(a, i, "la verificación", "perplexity", &[]).await;
    // VER-008 (PART-018 D1): «Repetir la verificación de este panel» abre una conversación nueva en Perplexity (el
    // panel a la vista) y vuelve a pegar el mismo prompt; GLM y Qwen no se tocan.
    let habilitado_repetir = renglon(i, "panel", "Repetir la verificación de este panel", true);
    hasta(120, || {
        (resultado().starts_with("Prompt del verificador pegado")
            || resultado().starts_with("No se"))
            && !ui.get_ocupado()
    })
    .await;
    a.anotar(
        habilitado_repetir == Some(true)
            && resultado().starts_with("Prompt del verificador pegado en Perplexity: ")
            && compositor(i, "perplexity").await
                == con_archivos(i, "perplexity", &prompt_verificador, false).await
            && compositor(i, "qwen").await
                == con_archivos(i, "qwen", &prompt_verificador, false).await
            && compositor(i, "glm").await
                == con_archivos(i, "glm", &prompt_verificador, false).await,
        "repetir la verificación de un panel",
        &format!("habilitado: {habilitado_repetir:?}; «{}»", resultado()),
    );
    let (dialogo, visto) = con_el_boton(i, "verificacion", true).await;
    let llego = hasta(30, || {
        resultado() == "Enviado en los 3 paneles. Captura cuando terminen."
    })
    .await;
    a.anotar(
        dialogo
            && llego
            && compositor(i, "glm").await.is_empty()
            && compositor(i, "qwen").await.is_empty()
            && compositor(i, "perplexity").await.is_empty(),
        "enviar a los tres verificadores",
        &format!("{visto}; «{}»", resultado()),
    );
    let puerto = servidor.puerto;
    let b = format!("http://127.0.0.1:{puerto}");
    // Las del servidor local no se piden: las formas raras de 127.0.0.1 prueban el analizador de URL.
    let lineas_glm = [
        "Reviso las fuentes.".to_string(),
        format!("CONFIRMA|OFICIAL|H1|{b}/ok|\"cita\""),
        "CONTRADICE|SECUNDARIA|H2|https://x.invalid/p|\"otra\"".to_string(),
        format!("CONFIRMA|PRIMARIA|H1|{b}/404|\"no está\""),
        format!("CONFIRMA|OFICIAL|H2|http://0x7f.0.0.1:{puerto}/hex|\"hex\""),
        format!("CONFIRMA|OFICIAL|H1|http://2130706433:{puerto}/entero|\"entero\""),
    ];
    let refs: Vec<&str> = lineas_glm.iter().map(String::as_str).collect();
    responder_en_parrafos(i, "glm", &refs).await?;
    // PART-059 (AC2): GLM respondió y se captura solo; los demás siguen pegados y la redacción los espera.
    i.seleccionar("glm");
    let boton_listo = hasta(30, || {
        ui.get_accion_texto().starts_with("Capturar este panel")
    })
    .await;
    ui.invoke_accion_panel();
    hasta(30, || resultado().starts_with("Capturados")).await;
    hasta(10, || {
        estado_en_la_lista(i, "glm") == "Verifica · Capturado"
    })
    .await;
    let h = hechos(i).await;
    let solo_glm: Vec<String> = de_la_ronda(&h, "salida-verificador", ronda)
        .iter()
        .filter_map(|v| texto_de(v, "verificadorId"))
        .collect();
    let sin_error = de_la_ronda(&h, "error-captura", ronda)
        .iter()
        .all(|e| texto_de(e, "etapaEsperada").as_deref() != Some("verificacion"));
    let siguen = ["qwen", "perplexity"]
        .iter()
        .all(|id| estado_en_la_lista(i, id) == "Verifica · Pegado");
    let espera_al_otro = paso() == "Capturar la verificación" && habilitado();
    a.anotar(
        boton_listo && solo_glm == ["glm"] && sin_error && siguen && espera_al_otro,
        "capturar un verificador registra solo el suyo",
        &format!(
            "botón: {boton_listo}; «{}»; salidas {solo_glm:?}; sin ErrorCaptura: {sin_error}; «{}», «{}»; «{}»",
            resultado(),
            estado_en_la_lista(i, "qwen"),
            estado_en_la_lista(i, "perplexity"),
            paso()
        ),
    );
    let ok_qwen = format!("CONFIRMA|OFICIAL|H1|{b}/ok|\"la misma\"");
    responder_en_parrafos(i, "qwen", &["Verifico por mi cuenta.", &ok_qwen]).await?;
    let ok_perplexity = format!("CONFIRMA|OFICIAL|H2|{b}/ok|\"la tercera\"");
    responder_en_parrafos(i, "perplexity", &["Verifico aparte.", &ok_perplexity]).await?;
    hasta(30, || paso() == "Capturar la verificación" && habilitado()).await;
    ui.invoke_paso();
    hasta(60, || titulo() == "Redacción · 6 de 7").await;
    let h = hechos(i).await;
    let verificaciones = de_la_ronda(&h, "salida-verificador", ronda);
    let de_quien: Vec<String> = verificaciones
        .iter()
        .filter_map(|v| texto_de(v, "verificadorId"))
        .collect();
    let prompts = verificaciones
        .iter()
        .all(|v| texto_de(v, "promptCompleto").as_deref() == Some(prompt_verificador.as_str()));
    hasta(10, || {
        estado_en_la_lista(i, "perplexity") == "Verifica · Capturado"
    })
    .await;
    a.anotar(
        espera_al_otro
            && de_quien == ["glm", "qwen", "perplexity"]
            && prompts
            && ["glm", "qwen", "perplexity"]
                .iter()
                .all(|id| estado_en_la_lista(i, id) == "Verifica · Capturado"),
        "capturar las tres verificaciones",
        &format!(
            "esperó a los demás: {espera_al_otro}; [{}]; prompts idénticos: {prompts}; «{}», «{}», «{}»",
            de_quien.join(","),
            estado_en_la_lista(i, "glm"),
            estado_en_la_lista(i, "qwen"),
            estado_en_la_lista(i, "perplexity")
        ),
    );

    // Redacción: el prompt y el archivo adjunto.
    a.anotar(
        paso() == "Pegar el prompt y el archivo del redactor" && habilitado(),
        "etapa Redacción",
        &format!("«{}»", paso()),
    );
    ui.invoke_paso();
    hasta(90, pegado).await;
    let archivos: Vec<std::path::PathBuf> = std::fs::read_dir(i.datos.join("redactor"))
        .map(|d| {
            d.flatten()
                .map(|e| e.path())
                // La carpeta también guarda el archivo del integrador (integrador-…).
                .filter(|p| {
                    p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with("redactor-"))
                })
                .collect()
        })
        .unwrap_or_default();
    let adjunto = texto_en(
        i,
        "deepseek",
        "document.getElementById('archivo').textContent",
    )
    .await;
    let esperado = match archivos.as_slice() {
        [uno] => format!(
            "{}|{}",
            uno.file_name().unwrap_or_default().to_string_lossy(),
            std::fs::metadata(uno).map_or(0, |m| m.len())
        ),
        _ => "-".into(),
    };
    let con_marca = archivos
        .first()
        .and_then(|a| std::fs::read_to_string(a).ok())
        .is_some_and(|t| t.contains("[[CC-MARCA-FIN-"));
    // PART-056 (AC1): con tres verificadores, el archivo del redactor trae A, B y C.
    let con_c = archivos
        .first()
        .and_then(|a| std::fs::read_to_string(a).ok())
        .is_some_and(|t| {
            ["A", "B", "C"]
                .iter()
                .all(|l| t.contains(&format!("===== VERIFICACION {l} =====")))
        });
    a.anotar(
        con_c,
        "el archivo del redactor trae las verificaciones A, B y C",
        &format!("{con_c}"),
    );
    a.anotar(
        resultado()
            == format!("Prompt pegado en DeepSeek. Comprueba que el archivo quedó adjunto, revísalo y envíalo. A DeepSeek no pasaron 1 de 6 archivos de las respuestas: {}-3.zip de MiniMax (es un ZIP).", codigo(&cods, "minimax"))
            && compositor(i, "deepseek").await == con_archivos(i, "deepseek", &armado(i, "redaccion").await, true).await
            && adjunto == esperado
            && con_marca,
        "pegar el redactor con el adjunto",
        &format!("«{}»; adjunto «{adjunto}», esperado «{esperado}»", resultado()),
    );
    archivos_en_la_etapa(
        a,
        i,
        "la redacción",
        "deepseek",
        &nombres_de(&cods, &["grok", "minimax"]),
    )
    .await;
    let (dialogo, visto) = con_el_boton(i, "redaccion", true).await;
    let llego = hasta(30, || {
        resultado() == "Enviado en DeepSeek. Captura cuando termine."
    })
    .await;
    a.anotar(
        dialogo && llego && compositor(i, "deepseek").await.is_empty(),
        "enviar al redactor",
        &format!("{visto}; «{}»", resultado()),
    );
    // La imagen apunta al servidor local: el PDF no la pide, la escribe como texto.
    let imagen = format!("![figura]({b}/imagen)");
    responder_en_parrafos(
        i,
        "deepseek",
        &[
            "Respuesta del redactor para la persona.",
            "Lo firme está en [H1].",
            &imagen,
        ],
    )
    .await?;
    // PART-060 (AC2): la respuesta del redactor trae una imagen y un ZIP en las tarjetas de GLM.
    en(i, "deepseek", "binariosDePrueba('glm')").await?;
    hasta(30, || {
        paso() == "Capturar la respuesta del redactor" && habilitado()
    })
    .await;
    ui.invoke_paso();
    hasta(60, || titulo() == "Informe · 7 de 7").await;
    let h = hechos(i).await;
    let redaccion = de_la_ronda(&h, "respuesta-redactor", ronda)
        .into_iter()
        .last();
    let marca = redaccion
        .and_then(|r| texto_de(r, "marcaUltima"))
        .unwrap_or_default();
    hasta(10, || paso() == "Armar el informe" && habilitado()).await;
    a.anotar(
        marca.starts_with("[[CC-MARCA-FIN-") && paso() == "Armar el informe" && habilitado(),
        "capturar el redactor",
        &format!("marca última {marca}; «{}»", paso()),
    );
    // PART-060 (AC2): los archivos del redactor, ligados a su respuesta, con los selectores de GLM. Se registran
    // al terminar sus descargas, después de la respuesta: hasta 30 s para verlos en el registro.
    let id_redaccion = redaccion.and_then(|r| texto_de(r, "id"));
    let mut del_redactor: Vec<String> = Vec::new();
    for _ in 0..60 {
        let hs = hechos(i).await;
        del_redactor = de_tipo(&hs, "archivo")
            .iter()
            .filter(|x| id_redaccion.is_some() && texto_de(x, "respuestaId") == id_redaccion)
            .filter_map(|x| texto_de(x, "tipoArchivo"))
            .collect();
        // Se registran de a uno: hasta que estén los dos.
        if del_redactor.len() >= 2 || id_redaccion.is_none() {
            break;
        }
        esperar(500).await;
    }
    a.anotar(
        del_redactor == ["png", "zip"],
        "capturar los archivos del redactor",
        &format!("{del_redactor:?}"),
    );

    // PART-037 (C3): «Partes del informe…» abre la misma ventana, con la última elección; vale la nueva.
    let habilitado_antes = renglon(i, "ronda", "Partes del informe…", false);
    renglon(i, "ronda", "Partes del informe…", true);
    let abre_menu = espera_las_partes(ui, 30).await;
    let previas = casillas_del_dialogo(ui);
    a.anotar(
        habilitado_antes == Some(true)
            && abre_menu
            && previas.len() == 5
            && previas.iter().map(|c| c.1).collect::<Vec<_>>() == [false, true, false, false, true],
        "«Partes del informe…» abre la ventana con la última elección",
        &format!("menú habilitado {habilitado_antes:?}; abrió {abre_menu}; casillas {previas:?}"),
    );
    for n in [0, 2, 3] {
        ui.invoke_dialogo_casilla_cambio(n, true);
    }
    ui.invoke_dialogo_aceptar();
    hasta(10, || !ui.get_capa_abierta() && !ui.get_ocupado()).await;

    // INF-013: las URLs locales sin pedir, la carpeta con .md y PDF, y la carpeta que se abre.
    *i.carpeta_abierta.borrow_mut() = None;
    ui.invoke_paso();
    hasta(300, || {
        (resultado().starts_with("Carpeta del informe") || resultado().starts_with("No se pudo"))
            && !ui.get_ocupado()
    })
    .await;
    let h = hechos(i).await;
    let comprobadas = de_la_ronda(&h, "url-comprobada", ronda);
    let urls: Vec<String> = comprobadas
        .iter()
        .map(|u| {
            format!(
                "{} {} ({})",
                texto_de(u, "url").unwrap_or_default(),
                u.entero("codigo")
                    .map_or("sin código".into(), |c| c.to_string()),
                texto_de(u, "detalle").unwrap_or_default()
            )
        })
        .collect();
    let locales = comprobadas
        .iter()
        .filter(|u| texto_de(u, "detalle").as_deref() == Some(nucleo::urls::MOTIVO_LOCAL))
        .count();
    let pedidos = servidor.pedidos();
    // Cada verificador comprueba sus URLs (D62): 5 de GLM, la /ok de Qwen y la /ok de Perplexity.
    a.anotar(
        comprobadas.len() == 7
            && comprobadas.iter().all(|u| u.entero("codigo").is_none())
            && locales == 6
            && pedidos.is_empty(),
        "las URLs locales y la imagen del PDF no se piden",
        &format!(
            "{}; pedidos al servidor: {}",
            urls.join("; "),
            pedidos.join("; ")
        ),
    );
    let informes = i.datos.join("informes");
    let carpetas = || -> Vec<std::path::PathBuf> {
        std::fs::read_dir(&informes)
            .map(|d| {
                d.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect()
            })
            .unwrap_or_default()
    };
    let carpeta = carpetas().first().cloned().unwrap_or_default();
    let nombre = carpeta
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let md = std::fs::read_to_string(carpeta.join(format!("{nombre}.md"))).unwrap_or_default();
    let pdf = std::fs::read(carpeta.join(format!("{nombre}.pdf"))).unwrap_or_default();
    let paginas = cajas_de_pagina(&pdf);
    a.anotar(
        carpetas().len() == 1
            && nombre.ends_with("Informe recapturado")
            && md.contains("Respuesta del redactor para la persona.")
            && pdf.starts_with(b"%PDF-")
            && pdf.len() > 1000
            && !paginas.is_empty()
            && paginas.iter().all(|p| p == "[0 0 612 792]"),
        "informe en .md y PDF, en Carta",
        &format!(
            "carpeta «{nombre}»; .md {} caracteres; PDF {} bytes; páginas {paginas:?}",
            md.chars().count(),
            pdf.len()
        ),
    );
    // PART-038 (E8): cada hallazgo del informe trae su línea «Estado:».
    let entradas = md
        .lines()
        .filter(|l| l.starts_with("**H") && l.contains("** — "))
        .count();
    let con_estado = md.lines().filter(|l| l.starts_with("Estado: ")).count();
    a.anotar(
        entradas > 0 && con_estado == entradas,
        "el informe trae «Estado:» en cada hallazgo",
        &format!("{entradas} hallazgos, {con_estado} líneas «Estado:»"),
    );
    // PART-037 (C4): con todo elegido, la subcarpeta de las revisiones de pares trae la salida de cada investigador.
    let revisiones_dir = carpeta.join(nucleo::informe::SUBCARPETA_REVISIONES);
    let con_ext = |ext: &str| {
        std::fs::read_dir(&revisiones_dir).map_or(0, |d| {
            d.flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == ext))
                .count()
        })
    };
    let salidas_vigentes = {
        let mut ids: Vec<String> = de_la_ronda(&h, "salida-investigador", ronda)
            .iter()
            .filter_map(|s| texto_de(s, "investigadorId"))
            .collect();
        ids.sort();
        ids.dedup();
        ids.len()
    };
    a.anotar(
        salidas_vigentes > 0
            && con_ext("md") == salidas_vigentes
            && con_ext("pdf") == salidas_vigentes
            && !md.contains("Este informe no incluye"),
        "subcarpeta de las revisiones de pares",
        &format!(
            "{} .md y {} PDF de {salidas_vigentes} investigadores",
            con_ext("md"),
            con_ext("pdf")
        ),
    );
    let respuestas = carpeta.join(nucleo::informe::SUBCARPETA_RESPUESTAS);
    let de_ext = |ext: &str, minimo: u64| {
        std::fs::read_dir(&respuestas).map_or(0, |d| {
            d.flatten()
                .filter(|e| {
                    e.path().extension().is_some_and(|x| x == ext)
                        && e.metadata().is_ok_and(|m| m.len() > minimo)
                })
                .count()
        })
    };
    let (mds, pdfs) = (de_ext("md", 0), de_ext("pdf", 1000));
    // PART-051 (CAP-017): los archivos de los investigadores, en su subcarpeta con su nombre.
    let mut en_subcarpeta: Vec<String> = std::fs::read_dir(
        carpeta.join(nucleo::informe::SUBCARPETA_ARCHIVOS),
    )
    .map_or(Vec::new(), |d| {
        d.flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    });
    en_subcarpeta.sort();
    a.anotar(
        en_subcarpeta
            == [
                "Grok — 1.png",
                "Grok — 2.pdf",
                "MiniMax — 1.png",
                "MiniMax — 2.md",
                "MiniMax — 3.zip",
                "MiniMax — 4.svg.txt",
            ],
        "archivos de los investigadores en su subcarpeta",
        &en_subcarpeta.join(", "),
    );
    // PART-060 (AC3): los del redactor, en «redactor», en el .md con T8 y la imagen dentro del PDF.
    let mut en_redactor: Vec<String> = std::fs::read_dir(
        carpeta.join(nucleo::informe::SUBCARPETA_REDACTOR),
    )
    .map_or(Vec::new(), |d| {
        d.flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    });
    en_redactor.sort();
    let t8 = md.contains("\n#### Archivos del redactor\n\n- DeepSeek — 1.png: imagen PNG, ")
        && md.contains(
            "\n![DeepSeek — 1.png](<redactor/DeepSeek — 1.png>)\n- DeepSeek — 2.zip: ZIP, ",
        );
    let imagenes_pdf = String::from_utf8_lossy(&pdf).matches("/Image").count();
    a.anotar(
        en_redactor == ["DeepSeek — 1.png", "DeepSeek — 2.zip"] && t8 && imagenes_pdf > 0,
        "archivos del redactor en «redactor», en el .md y en el PDF",
        &format!(
            "{}; T8 {t8}; imágenes en el PDF {imagenes_pdf}",
            en_redactor.join(", ")
        ),
    );
    a.anotar(
        mds == 7 && pdfs == 7,
        "respuestas de los investigadores",
        &format!("{mds} .md y {pdfs} PDF"),
    );
    let g = md.find("## Verificación de fuentes — GLM (");
    let q = md.find("## Verificación de fuentes — Qwen (");
    let p = md.find("## Verificación de fuentes — Perplexity (");
    a.anotar(
        matches!((g, q, p), (Some(g), Some(q), Some(p)) if g < q && q < p),
        "las tres verificaciones en el informe, con su nombre",
        &format!(
            "GLM: {}; Qwen: {}; Perplexity: {}",
            g.is_some(),
            q.is_some(),
            p.is_some()
        ),
    );
    let abierta = i.carpeta_abierta.borrow().clone();
    a.anotar(
        abierta.as_deref() == Some(carpeta.as_path())
            && resultado().ends_with("URLs de los verificadores: responden 0 de 7.")
            && !ui.get_resultado_problema(),
        "la carpeta se abre al terminar",
        &format!("abierta {abierta:?}; «{}»", resultado()),
    );
    *i.carpeta_abierta.borrow_mut() = None;
    hasta(10, || paso() == "Abrir carpeta" && habilitado()).await;
    let abrir_listo = paso() == "Abrir carpeta" && habilitado();
    ui.invoke_paso();
    hasta(10, || i.carpeta_abierta.borrow().is_some()).await;
    let abierta = i.carpeta_abierta.borrow().clone();
    let n_carpetas = carpetas().len();
    a.anotar(
        abrir_listo && abierta.as_deref() == Some(carpeta.as_path()) && n_carpetas == 1,
        "el botón pasa a abrir la carpeta, sin armar otro informe",
        &format!("«{}»; abierta {abierta:?}; carpetas {n_carpetas}", paso()),
    );

    // El adaptador real, directo contra el servidor local: el código de cada método, sin cookies.
    let http = verificacion::HttpSinCookies::nuevo();
    let mut codigos = Vec::new();
    for (ruta, metodo) in [
        ("/ok", "HEAD"),
        ("/sin-head", "HEAD"),
        ("/sin-head", "GET"),
        ("/404", "GET"),
    ] {
        let c = nucleo::urls::Http::pedir(
            &http,
            &format!("{b}{ruta}"),
            metodo,
            Duration::from_secs(10),
        );
        codigos.push(format!(
            "{metodo} {ruta} {}",
            c.map_or_else(|e| e, |c| c.to_string())
        ));
    }
    let mut pedidos = servidor.pedidos();
    pedidos.sort();
    a.anotar(
        codigos
            == [
                "HEAD /ok 200",
                "HEAD /sin-head 405",
                "GET /sin-head 200",
                "GET /404 404",
            ]
            && pedidos == ["GET /404", "GET /sin-head", "HEAD /ok", "HEAD /sin-head"],
        "el adaptador HTTP, sin cookies",
        &format!(
            "{}; el servidor vio {}",
            codigos.join("; "),
            pedidos.join("; ")
        ),
    );
    // PRU-018: para las capturas de la etapa Informe.
    copiar(&informes, &con_sufijo(salida, ".informe")).map_err(|e| e.to_string())?;
    copiar(&i.datos, &con_sufijo(salida, ".roles")).map_err(|e| e.to_string())?;

    // En la segunda parte no hay investigadores detrás de los roles: ocultarlos no se ofrece.
    let ocultar = renglon(i, "ronda", "Ocultar los paneles de los operadores", false);
    a.anotar(
        ocultar.is_none()
            && POOL.iter().all(|id| i.panel_de(id).is_none())
            && estado_en_la_lista(i, "glm") == "Verifica · Capturado"
            && estado_en_la_lista(i, "qwen") == "Verifica · Capturado",
        "los investigadores siguen cerrados y no se ofrece ocultar los roles",
        &format!(
            "sin «Ocultar»: {}; abiertos {} de 7",
            ocultar.is_none(),
            POOL.iter().filter(|id| i.panel_de(id).is_some()).count()
        ),
    );
    Ok(())
}

/// PART-056 (AC1): otra ronda de punta a punta, con «Ninguno» de verificador 3: dos investigadores, dos verificadores
/// y nada de Perplexity, ni en los paneles ni en el informe.
async fn ronda_sin_tercero(a: &mut Anotador, i: &Rc<Interfaz>) -> Result<(), String> {
    let ui = &i.ui;
    let paso = || ui.get_paso_texto().to_string();
    let resultado = || ui.get_resultado().to_string();
    let titulo = || ui.get_barra_titulo().to_string();
    let habilitado = || ui.get_paso_habilitado() && !ui.get_ocupado();
    let pegado = || {
        (resultado().starts_with("Prompt pegado") || resultado().starts_with("No se"))
            && !ui.get_ocupado()
    };
    let en_la_vista = || {
        i.ronda
            .borrow()
            .as_ref()
            .map(|r| r.en_la_vista())
            .unwrap_or_default()
    };
    let idx = |id: &str| {
        i.ids_op
            .iter()
            .position(|c| c == id)
            .map_or(-1, |p| p as i32)
    };
    let dos = ["chatgpt", "gemini"];
    i.poner_investigadores(&dos);
    ui.set_idx_integrador(idx("deepseek"));
    ui.set_idx_verificador1(idx("glm"));
    ui.set_idx_verificador2(idx("qwen"));
    ui.set_idx_verificador3(0);
    ui.set_idx_redactor(idx("deepseek"));
    ui.invoke_guardar();
    let guardado =
        std::fs::read_to_string(i.datos.join(nucleo::ronda::ARCHIVO_SELECCION)).unwrap_or_default();
    ui.invoke_empezar();
    if ronda_actual(i).await.is_some() {
        i.dialogo_abandonar();
        ui.invoke_dialogo_aceptar();
    }
    let abiertos = hasta(60, || {
        dos.iter().all(|id| i.panel_de(id).is_some())
            && paso() == "Pegar la pregunta en los paneles"
    })
    .await;
    let roles = i.ronda.borrow().as_ref().map(|r| r.roles.clone());
    a.anotar(
        guardado.contains("\"verificador3\": \"\"")
            && abiertos
            && roles
                .as_ref()
                .is_some_and(|r| r.verificadores() == ["glm", "qwen"]),
        "con «Ninguno», la ronda nueva tiene dos verificadores",
        &format!(
            "guardado sin tercero: {}; paneles {abiertos}; {roles:?}",
            guardado.contains("\"verificador3\": \"\"")
        ),
    );

    // Investigación.
    ui.set_pregunta(LA_PREGUNTA.into());
    ui.invoke_paso();
    if hasta(5, || ui.get_capa_abierta()).await {
        ui.invoke_dialogo_aceptar();
    }
    hasta(60, || resultado().starts_with("Pegada")).await;
    con_el_boton(i, "investigacion", true).await;
    hasta(30, || resultado().starts_with("Enviado")).await;
    for id in dos {
        responder(i, id, &respuesta_de(id)).await?;
    }
    hasta(30, || paso() == "Capturar todos (2)" && habilitado()).await;
    ui.invoke_paso();
    if espera_las_partes(ui, 10).await {
        ui.invoke_dialogo_aceptar();
    }

    // Revisión de pares.
    hasta(60, || {
        paso() == "Pegar la revisión de pares en los paneles" && habilitado()
    })
    .await;
    ui.invoke_paso();
    if hasta(5, || ui.get_capa_abierta()).await {
        ui.invoke_dialogo_aceptar();
    }
    hasta(120, || {
        resultado().starts_with("Revisión de pares pegada") && !ui.get_ocupado()
    })
    .await;
    con_el_boton(i, "revision-pares", true).await;
    hasta(30, || resultado().starts_with("Enviado")).await;
    for id in dos {
        let hallazgo = format!(
            "CONVERGENCIA|ALCANCE|P1,P2|VERIFICADO|Las dos coinciden ({id}); fuente https://example.org/{id}."
        );
        responder(i, id, &hallazgo).await?;
    }
    hasta(30, || paso() == "Capturar todos (2)" && habilitado()).await;
    ui.invoke_paso();
    if espera_las_partes(ui, 10).await {
        ui.invoke_dialogo_aceptar();
    }

    // Integración.
    hasta(90, || {
        paso() == "Pegar el prompt del integrador" && habilitado()
    })
    .await;
    ui.invoke_paso();
    hasta(90, pegado).await;
    con_el_boton(i, "integracion", true).await;
    hasta(30, || resultado().starts_with("Enviado")).await;
    responder_en_parrafos(
        i,
        "deepseek",
        &[
            "TITULO: Informe sin tercero",
            "5. QUE CONVIENE RESCATAR",
            "Lo firme está en [H1].",
        ],
    )
    .await?;
    hasta(30, || {
        paso() == "Capturar el informe del integrador" && habilitado()
    })
    .await;
    ui.invoke_paso();

    // Verificación: dos paneles, sin Perplexity.
    hasta(60, || {
        paso() == "Pegar el prompt del verificador" && habilitado()
    })
    .await;
    ui.invoke_paso();
    hasta(120, pegado).await;
    a.anotar(
        resultado() == "Prompt pegado en GLM y Qwen. Revísalo y envíalo."
            && i.panel_de("perplexity").is_none()
            && en_la_vista().len() == 3,
        "con «Ninguno», el prompt del verificador va a dos paneles",
        &format!(
            "«{}»; {} en el recorrido: [{}]",
            resultado(),
            en_la_vista().len(),
            en_la_vista().join(",")
        ),
    );
    con_el_boton(i, "verificacion", true).await;
    let enviado = hasta(30, || {
        resultado() == "Enviado en los 2 paneles. Captura cuando terminen."
    })
    .await;
    responder_en_parrafos(
        i,
        "glm",
        &["Reviso.", "CONFIRMA|OFICIAL|H1|https://example.org/a|\"a\""],
    )
    .await?;
    // PART-059 (AC2): GLM se captura solo; Qwen sigue pegado.
    i.seleccionar("glm");
    hasta(30, || {
        ui.get_accion_texto().starts_with("Capturar este panel")
    })
    .await;
    ui.invoke_accion_panel();
    hasta(30, || resultado().starts_with("Capturados")).await;
    let falta = estado_en_la_lista(i, "qwen");
    responder_en_parrafos(
        i,
        "qwen",
        &["Reviso.", "CONFIRMA|OFICIAL|H1|https://example.org/b|\"b\""],
    )
    .await?;
    hasta(30, || paso() == "Capturar la verificación" && habilitado()).await;
    ui.invoke_paso();
    hasta(60, || titulo() == "Redacción · 6 de 7").await;
    let ronda = ronda_actual(i).await.unwrap_or_default();
    let h = hechos(i).await;
    let de_quien: Vec<String> = de_la_ronda(&h, "salida-verificador", &ronda)
        .iter()
        .filter_map(|v| texto_de(v, "verificadorId"))
        .collect();
    a.anotar(
        enviado && falta == "Verifica · Pegado" && de_quien == ["glm", "qwen"],
        "con «Ninguno», se envían y capturan dos verificaciones",
        &format!("enviado: {enviado}; «{falta}»; [{}]", de_quien.join(",")),
    );

    // Redacción e informe.
    hasta(30, || {
        paso() == "Pegar el prompt y el archivo del redactor" && habilitado()
    })
    .await;
    let antes: std::collections::HashSet<std::path::PathBuf> =
        std::fs::read_dir(i.datos.join("redactor"))
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
    ui.invoke_paso();
    hasta(90, pegado).await;
    let archivo = std::fs::read_dir(i.datos.join("redactor"))
        .map(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| !antes.contains(p))
                .filter(|p| {
                    p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with("redactor-"))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
        .first()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    con_el_boton(i, "redaccion", true).await;
    hasta(30, || resultado().starts_with("Enviado")).await;
    responder_en_parrafos(
        i,
        "deepseek",
        &[
            "Respuesta del redactor sin tercero.",
            "Lo firme está en [H1].",
        ],
    )
    .await?;
    hasta(30, || {
        paso() == "Capturar la respuesta del redactor" && habilitado()
    })
    .await;
    ui.invoke_paso();
    hasta(60, || titulo() == "Informe · 7 de 7").await;
    hasta(30, || paso() == "Armar el informe" && habilitado()).await;
    // La ronda anterior dejó partes sin marcar: aquí van todas, también las verificaciones.
    renglon(i, "ronda", "Partes del informe…", true);
    if espera_las_partes(ui, 30).await {
        for (n, c) in casillas_del_dialogo(ui).iter().enumerate() {
            if !c.1 {
                ui.invoke_dialogo_casilla_cambio(n as i32, true);
            }
        }
        ui.invoke_dialogo_aceptar();
        hasta(10, || !ui.get_capa_abierta() && !ui.get_ocupado()).await;
    }
    ui.invoke_paso();
    hasta(300, || {
        (resultado().starts_with("Carpeta del informe") || resultado().starts_with("No se pudo"))
            && !ui.get_ocupado()
    })
    .await;
    let md = std::fs::read_dir(i.datos.join("informes"))
        .map(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && p.to_string_lossy().ends_with("Informe sin tercero"))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
        .first()
        .and_then(|c| {
            let n = c.file_name()?.to_string_lossy().into_owned();
            std::fs::read_to_string(c.join(format!("{n}.md"))).ok()
        })
        .unwrap_or_default();
    a.anotar(
        archivo.contains("===== VERIFICACION A =====")
            && archivo.contains("===== VERIFICACION B =====")
            && !archivo.contains("===== VERIFICACION C =====")
            && md.contains("Respuesta del redactor sin tercero.")
            && md.contains("## Verificación de fuentes — GLM (")
            && md.contains("## Verificación de fuentes — Qwen (")
            && !md.contains("Perplexity"),
        "con «Ninguno», el redactor recibe A y B y el informe trae dos verificaciones",
        &format!(
            "archivo con A {}, B {}, C {}; informe {} caracteres, Perplexity {}; «{}»",
            archivo.contains("===== VERIFICACION A ====="),
            archivo.contains("===== VERIFICACION B ====="),
            archivo.contains("===== VERIFICACION C ====="),
            md.chars().count(),
            md.contains("Perplexity"),
            resultado()
        ),
    );
    Ok(())
}

/// Las /MediaBox del PDF, sin espacios de más: «[0 0 612 792]» es Carta (D40).
fn cajas_de_pagina(pdf: &[u8]) -> Vec<String> {
    let t = String::from_utf8_lossy(pdf);
    t.match_indices("/MediaBox")
        .filter_map(|(n, _)| {
            let resto = &t[n + 9..];
            let (a, b) = (resto.find('[')?, resto.find(']')?);
            let dentro: Vec<&str> = resto[a + 1..b].split_whitespace().collect();
            Some(format!("[{}]", dentro.join(" ")))
        })
        .collect()
}

/// Un servidor HTTP en 127.0.0.1 para la comprobación de URLs con el adaptador real: /404 da 404,
/// /sin-head rechaza HEAD con 405, lo demás 200. Anota método y ruta, y «cookie» si el pedido trae cookies.
// shortcut: el hilo que atiende queda vivo hasta que sale la app; es una prueba de una sola corrida.
struct Servidor {
    puerto: u16,
    pedidos: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl Servidor {
    fn nuevo() -> std::io::Result<Self> {
        let escucha = std::net::TcpListener::bind("127.0.0.1:0")?;
        let puerto = escucha.local_addr()?.port();
        let pedidos = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let anotar = pedidos.clone();
        std::thread::spawn(move || {
            for c in escucha.incoming().flatten() {
                atender(c, &anotar);
            }
        });
        Ok(Self { puerto, pedidos })
    }

    fn pedidos(&self) -> Vec<String> {
        self.pedidos.lock().map(|p| p.clone()).unwrap_or_default()
    }
}

fn atender(c: std::net::TcpStream, pedidos: &std::sync::Mutex<Vec<String>>) {
    use std::io::{BufRead, Write};
    let mut lector = std::io::BufReader::new(&c);
    let mut primera = String::new();
    let _ = lector.read_line(&mut primera);
    let mut cookie = false;
    loop {
        let mut h = String::new();
        if lector.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
            break;
        }
        cookie |= h.to_ascii_lowercase().starts_with("cookie:");
    }
    let partes: Vec<&str> = primera.split_whitespace().collect();
    let [metodo, ruta, ..] = partes.as_slice() else {
        return;
    };
    if let Ok(mut p) = pedidos.lock() {
        p.push(format!(
            "{metodo} {ruta}{}",
            if cookie { " cookie" } else { "" }
        ));
    }
    let codigo = match (*metodo, *ruta) {
        (_, "/404") => 404,
        ("HEAD", "/sin-head") => 405,
        _ => 200,
    };
    let _ = (&c).write_all(
        format!("HTTP/1.1 {codigo} Prueba\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .as_bytes(),
    );
}

fn con_sufijo(salida: &Path, sufijo: &str) -> std::path::PathBuf {
    let mut s = salida.as_os_str().to_owned();
    s.push(sufijo);
    s.into()
}

/// PRU-018 e INV-PRU-002: la copia de evidencia nunca lleva el perfil del navegador.
fn copiar(desde: &Path, hasta: &Path) -> std::io::Result<()> {
    for e in std::fs::read_dir(desde)? {
        let e = e?;
        if e.file_name().to_string_lossy().starts_with("navegador") {
            continue;
        }
        let destino = hasta.join(e.file_name());
        if e.file_type()?.is_dir() {
            copiar(&e.path(), &destino)?;
        } else {
            std::fs::create_dir_all(hasta)?;
            std::fs::copy(e.path(), destino)?;
        }
    }
    Ok(())
}

/// D27, A2: se cae el renderer del panel a la vista y la cabecera lo dice; se cae el navegador entero y los
/// paneles se abren de nuevo, con el resultado que lo dice.
async fn caidas(a: &mut Anotador, i: &Rc<Interfaz>) -> Result<(), String> {
    let ui = &i.ui;
    let id = i
        .ronda
        .borrow()
        .as_ref()
        .and_then(|r| r.visible.borrow().clone())
        .ok_or("sin panel a la vista".to_string())?;
    let p = i
        .panel_de(&id)
        .ok_or("sin el panel a la vista".to_string())?;
    let antes = p.crashes();
    let tumbado = Instant::now();
    drop(p.devtools("Page.crash", "{}"));
    let esperado = format!(
        "La página de {} se cerró sola y se volvió a abrir.",
        chatcog::specs::provider_name(&id)
    );
    // PART-047 (E-1): ProcessFailed llega después de que WebView2 escribe el volcado, que tarda lo que tarde
    // en cada máquina; se espera el aviso con el techo de las operaciones y desde ahí corren los 20 s.
    hasta(chatcog::SCRIPT_TIMEOUT.as_secs(), || p.crashes() > antes).await;
    a.medido(&format!(
        "de Page.crash al aviso de la caída: {} ms",
        tumbado.elapsed().as_millis()
    ));
    let avisa = hasta(20, || ui.get_cabecera_problema() == esperado.as_str()).await;
    a.anotar(
        avisa && p.crashes() == antes + 1,
        "la cabecera avisa la caída del renderer",
        &format!(
            "caídas {antes} → {}; \"{}\"",
            p.crashes(),
            ui.get_cabecera_problema()
        ),
    );

    drop(p.devtools("Browser.close", "{}"));
    let reabiertos = hasta(60, || {
        POOL.iter().all(|x| {
            i.panel_de(x)
                .is_some_and(|n| !Rc::ptr_eq(&n, &p) && !n.browser_gone())
        })
    })
    .await;
    let mut vuelve = String::new();
    for _ in 0..50 {
        vuelve = en(i, &id, "1 + 1").await.unwrap_or_default();
        if vuelve == "2" {
            break;
        }
        esperar(200).await;
    }
    let resultado = ui.get_resultado().to_string();
    a.anotar(
        reabiertos
            && vuelve == "2"
            && resultado == "El navegador de los paneles se cerró solo y se volvió a abrir.",
        "los paneles vuelven tras la caída del navegador",
        &format!("reabiertos {reabiertos}; 1 + 1 = {vuelve}; \"{resultado}\""),
    );
    Ok(())
}

// ---------------------------------------------------------------- secciones, accesibilidad y teclado (PRU-017)

const F1: u16 = 0x70;
const F2: u16 = 0x71;
const F3: u16 = 0x72;
const F4: u16 = 0x73;
const F5: u16 = 0x74;
const TAB: u16 = 0x09;
const ESC: u16 = 0x1B;
const ENTER: u16 = 0x0D;
const CTRL: u16 = 0x11;
const MAYUS: u16 = 0x10;
const ALT: u16 = 0x12;
const F10: u16 = 0x79;
// VK_APPS: la tecla de menú del teclado.
const MENU: u16 = 0x5D;
// Tipos de control de UIA: la lista (accessible-role list) y el grupo (groupbox, el diálogo).
const LISTA: i32 = 50008;
const GRUPO: i32 = 50026;

/// Lo que se lee de un nodo, sin el elemento COM, que no cruza de hilo.
struct Visto {
    nombre: String,
    tipo: i32,
    ancho: i32,
    alto: i32,
}

/// Espera el hilo de UIA sin trabar la interfaz, que es la que le responde.
async fn esperar_hilo<T>(h: std::thread::JoinHandle<Result<T, String>>) -> Result<T, String> {
    if !hasta(60, || h.is_finished()).await {
        return Err("UIA no respondió en 60 s".into());
    }
    h.join().map_err(|_| "el hilo de UIA se cayó".to_string())?
}

async fn uia<T: Send + 'static>(
    ventana: isize,
    f: impl FnOnce(&lector::Uia) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    esperar_hilo(lector::en_hilo(ventana, f)).await
}

async fn vistos(ventana: isize) -> Result<Vec<Visto>, String> {
    uia(ventana, |u| {
        Ok(u.nodos()?
            .into_iter()
            .map(|n| Visto {
                nombre: n.nombre,
                tipo: n.tipo,
                ancho: n.ancho,
                alto: n.alto,
            })
            .collect())
    })
    .await
}

/// Activa por UIA, como Narrador, el primer nodo de ese tipo cuyo nombre cumple la condición.
async fn activar_por_uia(
    ventana: isize,
    tipo: i32,
    cond: impl Fn(&str) -> bool + Send + 'static,
) -> Result<String, String> {
    uia(ventana, move |u| {
        let n = u
            .nodos()?
            .into_iter()
            .find(|n| n.tipo == tipo && cond(&n.nombre))
            .ok_or("sin el nodo")?;
        u.activar(&n.elemento)?;
        Ok(n.nombre)
    })
    .await
}

/// Como `activar_por_uia`, pero el último nodo que cumple: el modal va después del fondo en el documento.
async fn activar_ultimo_por_uia(
    ventana: isize,
    tipo: i32,
    cond: impl Fn(&str) -> bool + Send + 'static,
) -> Result<String, String> {
    uia(ventana, move |u| {
        let n = u
            .nodos()?
            .into_iter()
            .rfind(|n| n.tipo == tipo && cond(&n.nombre))
            .ok_or("sin el nodo")?;
        u.activar(&n.elemento)?;
        Ok(n.nombre)
    })
    .await
}

/// A1: el foco del lector está en el modal. El modal va después del fondo en el documento: está dentro si
/// su nodo va desde el primero del modal (la última lista, el grupo del diálogo o el último «Ronda», del
/// cajón) en adelante.
async fn foco_en_el_modal(ventana: isize, modal: &'static str, titulo: &str) -> bool {
    let titulo = titulo.to_string();
    uia(ventana, move |u| {
        let f = u.enfocado()?;
        let nodos = u.nodos()?;
        let inicio = match modal {
            "menú" => nodos.iter().rposition(|n| n.tipo == LISTA),
            "diálogo" => nodos
                .iter()
                .position(|n| n.tipo == GRUPO && n.nombre == titulo),
            _ => nodos
                .iter()
                .rposition(|n| n.tipo == lector::BOTON && n.nombre == "Ronda"),
        }
        .ok_or("sin el modal en el árbol")?;
        let pos = nodos.iter().position(|n| u.mismo(&n.elemento, &f.elemento));
        Ok(pos.is_some_and(|p| p >= inicio))
    })
    .await
    .unwrap_or(false)
}

/// A2 (IFZ-011): en la etapa Pregunta, Mayús+F10 y la tecla de menú abren el menú de edición sobre «Tu
/// pregunta», como el clic derecho. Teclas de verdad; otro hilo ve el menú de Windows y lo cierra con Escape.
async fn menu_de_edicion_con_teclado(
    a: &mut Anotador,
    i: &Interfaz,
    etapa: Instant,
) -> Result<(), String> {
    let w = lector::hwnd_de(i.ui.window()).ok_or("sin el HWND de la ventana")?;
    let campo = uia(w, move |u| campo_medido(u, etapa)).await;
    let error_campo = campo.as_ref().err().cloned();
    let (campo, medido) = campo.unwrap_or_default();
    let (mut abre, mut vistos) = (campo.is_some(), Vec::new());
    for (cual, vks) in [
        ("Mayús+F10", &[MAYUS, F10][..]),
        ("tecla de menú", &[MENU][..]),
    ] {
        // E-3: si la app no pasa al frente, queda anotado quién lo tenía.
        let frente = lector::al_frente(w);
        let quien = if frente {
            String::new()
        } else {
            format!(" (frente: {})", lector::quien_al_frente())
        };
        let en_campo = campo.is_some_and(|(x, y)| frente && lector::clic(w, x, y));
        esperar(300).await;
        let vigia = std::thread::spawn(move || Ok(lector::cerrar_menu_emergente(w, 5000)));
        let tecla = lector::al_frente(w) && lector::teclas(w, vks);
        let visto = esperar_hilo(vigia).await.unwrap_or(false);
        esperar(300).await;
        abre &= en_campo && tecla && visto;
        vistos.push(format!(
            "{cual}: clic en el campo {en_campo}{quien}, tecla {tecla}, menú {visto}"
        ));
    }
    a.anotar(
        abre,
        "Mayús+F10 y la tecla de menú abren el menú de edición del campo",
        &format!(
            "campo {campo:?} (error {error_campo:?}); {}{}",
            vistos.join("; "),
            y_medido(&medido)
        ),
    );
    Ok(())
}

/// PART-049 (D73): E-2 provocado. El campo «Tu pregunta» se vuelve a crear con el mismo cambio que hace la app
/// al entrar a Pregunta (interfaz.rs, set_etapa_pregunta); en ese instante otro hilo llena la cola de la ventana
/// con WM_NULL durante 300 ms, y UIA busca el campo mientras la cola sigue llena.
async fn e2_provocado(a: &mut Anotador, i: &Interfaz) -> Result<(), String> {
    let ui = &i.ui;
    let w = lector::hwnd_de(ui.window()).ok_or("sin el HWND de la ventana")?;
    let es = |n: &lector::Nodo| n.tipo == lector::CAMPO && n.nombre == "Tu pregunta";
    let (mut todos, mut vistos, mut probadas) = (true, Vec::new(), 0);
    for _ in 0..5 {
        // Sin el campo en UIA antes de volver a crearlo: si no, la consulta vería el de antes. Si la app volvió a
        // poner la etapa (interfaz.rs, mostrar_ronda en cada refresco), se vuelve a quitar: hasta 3 veces.
        let (mut fuera, mut puestas, mut propiedad) = (Ok(false), 0, true);
        while fuera != Ok(true) && propiedad && puestas < 3 {
            ui.set_etapa_pregunta(false);
            puestas += 1;
            fuera = uia(w, move |u| {
                Ok(u.esperar_nodos(|v| !v.iter().any(es), Instant::now())?
                    .encontrado)
            })
            .await;
            propiedad = ui.get_etapa_pregunta();
        }
        let desde = Instant::now();
        ui.set_etapa_pregunta(true);
        let cola = std::thread::spawn(move || {
            let fin = Instant::now() + Duration::from_millis(300);
            let (mut n, mut fallas, mut error) = (0u32, 0u32, None);
            // Por debajo de la cuota de 10000 mensajes de la cola (0x80070718): al llegar a ella se pierden
            // los mensajes de la app y de WebView2, y la sonda de la captura se atrasa (PART-049, ABAB en debug).
            while Instant::now() < fin && n < 8000 && fallas == 0 {
                // SAFETY: PostMessageW solo encola; w es la ventana de la app, viva durante la prueba.
                match unsafe {
                    windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                        Some(windows::Win32::Foundation::HWND(w as *mut _)),
                        windows::Win32::UI::WindowsAndMessaging::WM_NULL,
                        windows::Win32::Foundation::WPARAM(0),
                        windows::Win32::Foundation::LPARAM(0),
                    )
                } {
                    Ok(()) => n += 1,
                    Err(e) => {
                        fallas += 1;
                        error = Some(format!("{:#010x}", e.code().0));
                    }
                }
            }
            Ok((n, fallas, error))
        });
        // PART-049 (D74): la misma lectura, después de que exista el campo (techo 5 s).
        let campo = uia(w, move |u| campo_medido(u, desde)).await;
        let (encolados, fallas, error_cola) = esperar_hilo(cola).await.unwrap_or_default();
        let error_campo = campo.as_ref().err().cloned();
        let (campo, medido) = campo.unwrap_or_default();
        // PART-051 (arrastre de PART-049): falla solo si el campo no aparece; la vuelta prueba el retraso si el
        // campo de antes salió de UIA y la cola se llenó, y eso se anota sin hacerla fallar.
        todos &= campo.is_some();
        if fuera == Ok(true) && encolados > 0 {
            probadas += 1;
        }
        vistos.push(format!(
            "campo {campo:?} (error {error_campo:?}); sin el campo antes {fuera:?} (etapa {propiedad}, {puestas} puestas); {encolados} WM_NULL, {fallas} rechazados {error_cola:?}{}",
            y_medido(&medido)
        ));
    }
    a.anotar(
        todos,
        "E-2 provocado",
        &format!(
            "vueltas que probaron el retraso: {probadas} de 5 | {}",
            vistos.join(" | ")
        ),
    );
    Ok(())
}

/// PART-049 (D74): el centro de «Tu pregunta» cuando ya está en UIA (espera hasta 5 s) y la medición.
fn campo_medido(u: &lector::Uia, desde: Instant) -> Result<(Option<(i32, i32)>, String), String> {
    let es = |n: &lector::Nodo| n.tipo == lector::CAMPO && n.nombre == "Tu pregunta";
    let e = u.esperar_nodos(|v| v.iter().any(es), desde)?;
    Ok((
        e.primeros.iter().find(|n| es(n)).map(|n| n.centro),
        e.medido,
    ))
}

/// La medición de esperar_nodos al final de una anotación.
fn y_medido(medido: &str) -> String {
    if medido.is_empty() {
        String::new()
    } else {
        format!("; {medido}")
    }
}

/// PART-046: crear y cargar la página de un panel que no es el visible no le quita el teclado a la app: lo
/// que se está escribiendo en «Tu pregunta» sigue ahí y no llega a esa página. Clic y teclas de verdad.
async fn panel_oculto_no_toma_el_teclado(a: &mut Anotador, i: &Interfaz) -> Result<(), String> {
    let w = lector::hwnd_de(i.ui.window()).ok_or("sin el HWND de la ventana")?;
    let buscar = |u: &lector::Uia| -> Result<Option<(i32, i32)>, String> {
        Ok(u.nodos()?
            .into_iter()
            .find(|n| n.tipo == lector::CAMPO && n.nombre == "Tu pregunta")
            .map(|n| n.centro))
    };
    let desde = Instant::now();
    let (campo, medido_campo) = uia(w, move |u| campo_medido(u, desde)).await?;
    let al_campo = || campo.is_some_and(|(x, y)| lector::al_frente(w) && lector::clic(w, x, y));
    let r = i.ronda.borrow().clone().ok_or("sin ronda")?;
    let visible = r.visible.borrow().clone().ok_or("sin panel visible")?;
    let oculto = r
        .en_la_vista()
        .into_iter()
        .find(|id| *id != visible)
        .ok_or("un solo panel en la vista")?;

    // Crear y cargar la página de un panel oculto mientras se escribe.
    let clic = al_campo();
    esperar(300).await;
    i.crear_panel_de(&r, &oculto).await?;
    esperar(500).await;
    en(
        i,
        &oculto,
        "window.teclasRecibidas = ''; addEventListener('keydown', (e) => window.teclasRecibidas += e.key, true); 'ok'",
    )
    .await?;
    // Solo se anota: lo que ve un lector justo después, para compararlo con las fallas de publicar.
    let lector_ve = uia(w, move |u| {
        let campo = buscar(u)?;
        let n = u.enfocado()?;
        Ok(format!(
            "campo {campo:?}; foco del lector «{}» tipo {}",
            n.nombre, n.tipo
        ))
    })
    .await;
    let en_la_app = lector::foco() == w;
    // Sin al_frente: traer la ventana al frente le devolvería el teclado y taparía la falla.
    let tecla = lector::teclas(w, &[0x41, 0x42, 0x43]);
    esperar(500).await;
    let escrito = i.ui.get_pregunta().to_string();
    let en_la_pagina = en(i, &oculto, "window.teclasRecibidas").await?;
    let al_crear = clic && tecla && en_la_app && escrito == "abc" && en_la_pagina == "\"\"";

    // Un panel oculto que pide el foco lo devuelve.
    let antes_b = al_campo();
    esperar(300).await;
    let pedido = i.panel_de(&oculto).ok_or("sin el panel oculto")?.focus();
    esperar(700).await;
    let al_pedir = antes_b && pedido.is_ok() && lector::foco() == w;

    // Un panel con el foco que sale del área lo devuelve.
    al_campo();
    esperar(300).await;
    let entro = entrar_a_la_pagina(i, &visible).await && lector::foco() != w;
    i.ui.invoke_ir("historial".into());
    esperar(700).await;
    let al_salir = lector::foco() == w;
    i.ui.invoke_ir("ronda".into());
    esperar(700).await;

    a.anotar(
        al_crear && al_pedir && entro && al_salir,
        "un panel oculto no se queda con el teclado",
        &format!(
            "{oculto}: al crearse {al_crear} (clic {clic}, tecla {tecla}, teclado en la app {en_la_app}; campo «{escrito}»; la página recibió {en_la_pagina}; {lector_ve:?}); al pedir el foco {al_pedir}; {visible} entró {entro} y al salir del área lo devolvió {al_salir}{}",
            y_medido(&medido_campo)
        ),
    );
    // El teclado vuelve a la app aunque la prueba haya fallado: las siguientes no dependen de esta.
    al_campo();
    esperar(300).await;
    i.region.set(None);
    i.ui.set_pregunta(slint::SharedString::new());
    Ok(())
}

/// La página de una cuenta se abre a la vista: recibe el teclado, y «Volver» lo devuelve a la app.
async fn la_cuenta_abierta_recibe_el_teclado(a: &mut Anotador, i: &Interfaz) -> Result<(), String> {
    let w = lector::hwnd_de(i.ui.window()).ok_or("sin el HWND de la ventana")?;
    let r = i.ronda.borrow().clone().ok_or("sin ronda")?;
    let id = r.visible.borrow().clone().ok_or("sin panel visible")?;
    i.ui.invoke_ir("ajustes".into());
    esperar(700).await;
    let en_la_app = lector::al_frente(w) && lector::foco() == w;
    i.ui.invoke_entrar(id.as_str().into());
    esperar(3000).await;
    let foco = lector::foco();
    let entro = foco != 0 && foco != w;
    i.ui.invoke_volver();
    esperar(700).await;
    let volvio = lector::foco() == w;
    i.ui.invoke_ir("ronda".into());
    esperar(700).await;
    a.anotar(
        en_la_app && entro && volvio,
        "la página de una cuenta recibe el teclado al abrirse",
        &format!(
            "{id}: antes en la app {en_la_app}; al abrirse entró {entro}; al volver lo devolvió {volvio}"
        ),
    );
    Ok(())
}

/// Un punto del área de la ventana, en la pantalla (para lector::clic).
fn en_pantalla(w: isize, x: i32, y: i32) -> (i32, i32) {
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    let mut p = POINT { x, y };
    // SAFETY: el HWND es el de nuestra ventana y p es local.
    let _ = unsafe { ClientToScreen(HWND(w as *mut _), &mut p) };
    (p.x, p.y)
}

/// El borde de abajo del área de trabajo del monitor de la ventana (sin la barra de tareas), en la pantalla.
fn abajo_del_area_de_trabajo(w: isize) -> i32 {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    let mut m = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: m es local y cbSize dice su tamaño; el HWND es el de nuestra ventana.
    let ok = unsafe {
        GetMonitorInfoW(
            MonitorFromWindow(HWND(w as *mut _), MONITOR_DEFAULTTONEAREST),
            &mut m,
        )
    }
    .as_bool();
    if ok { m.rcWork.bottom } else { i32::MAX }
}

/// El rectángulo de la ventana en la pantalla (GetWindowRect), para el detalle de un clic.
fn rect_de_la_ventana(w: isize) -> String {
    use windows::Win32::Foundation::{HWND, RECT};
    let mut r = RECT::default();
    // SAFETY: r es local; el HWND es el de nuestra ventana.
    let _ = unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetWindowRect(HWND(w as *mut _), &mut r)
    };
    format!("({}, {})–({}, {})", r.left, r.top, r.right, r.bottom)
}

/// PART-061 (AC6): antes de cada grupo, sin menú, cajón ni diálogo abiertos y con la app al frente (hasta tres
/// intentos). Si no vuelve, una sola FALLA y el grupo no corre: una pérdida del frente no encadena fallas.
async fn listo_para(a: &mut Anotador, i: &Interfaz, grupo: &str) -> bool {
    let ui = &i.ui;
    ui.set_menu_abierto(false);
    ui.set_cajon_abierto(false);
    if ui.get_capa_abierta() {
        ui.invoke_dialogo_cancelar();
    }
    let w = lector::hwnd_de(ui.window()).unwrap_or(0);
    for intento in 0..3 {
        if intento > 0 {
            esperar(200).await;
        }
        if w != 0 && lector::al_frente(w) {
            return true;
        }
    }
    a.anotar(
        false,
        &format!("el grupo «{grupo}» no corrió"),
        &format!(
            "la app no recuperó el frente; al frente: {}",
            lector::quien_al_frente()
        ),
    );
    false
}

/// PART-061 (AC4): lector::clic con un punto 50 px a la derecha del borde de la ventana, con la app al frente.
fn clic_fuera_de_la_ventana(w: isize) -> (bool, String) {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};
    let (mut r, mut antes, mut despues) = (RECT::default(), POINT::default(), POINT::default());
    // SAFETY: r es local; el HWND es el de nuestra ventana.
    let rect = unsafe { GetWindowRect(HWND(w as *mut _), &mut r) }.is_ok();
    let (x, y) = (r.right + 50, (r.top + r.bottom) / 2);
    let frente = lector::al_frente(w);
    // SAFETY: los puntos son locales.
    let _ = unsafe { GetCursorPos(&mut antes) };
    let clic = lector::clic(w, x, y);
    // PART-061 (revisión): si la ventana pasa el borde de la pantalla, ese punto cae fuera de toda pantalla; uno a la
    // izquierda de la ventana, dentro de la pantalla, prueba que la guarda distingue otra ventana (el escritorio).
    let izquierda = (r.left >= 2).then_some((r.left / 2, y));
    let clic_izq = izquierda.is_some_and(|(xi, yi)| lector::clic(w, xi, yi));
    // SAFETY: el punto es local.
    let _ = unsafe { GetCursorPos(&mut despues) };
    let quieto = (antes.x, antes.y) == (despues.x, despues.y);
    // Si el clic se hizo, la app vuelve adelante para lo que sigue.
    lector::al_frente(w);
    (
        rect && frente && !clic && !clic_izq && quieto,
        format!(
            "ventana ({}, {})–({}, {}); punto ({x}, {y}); al frente {frente}; clic {clic}; a la izquierda {izquierda:?}: clic {clic_izq}; cursor ({}, {}) → ({}, {})",
            r.left, r.top, r.right, r.bottom, antes.x, antes.y, despues.x, despues.y
        ),
    )
}

/// PART-059 (AC4): con un panel a la vista, cada menú, cada diálogo (también el de «Enviar a todos») y el cajón
/// quedan sobre el velo con la captura de la página, ningún panel está al frente y un clic de verdad en el velo
/// cierra la capa; al cerrar, la página vuelve y la captura se suelta. Mide del pedido al primer cuadro dibujado
/// con la capa (velo-59.json) y lo que ocupa la captura.
async fn velo_sobre_la_pagina(a: &mut Anotador, i: &Rc<Interfaz>, w: isize) {
    let ui = &i.ui;
    let cuadros: Rc<RefCell<Vec<Instant>>> = Rc::default();
    let c = cuadros.clone();
    let con_cuadros = ui
        .window()
        .set_rendering_notifier(move |estado, _| {
            if matches!(estado, slint::RenderingState::AfterRendering) {
                c.borrow_mut().push(Instant::now());
            }
        })
        .is_ok();
    let abierta = || ui.get_menu_abierto() || ui.get_capa_abierta() || ui.get_cajon_abierto();
    let a_la_vista = || {
        i.panel_visible()
            .is_some_and(|p| p.is_front() && p.real_rect().0 >= 0)
    };
    // PART-061: es_frente es solo el orden z; una página apartada fuera de la ventana sigue primera en z. Al frente
    // es lo mismo que a_la_vista: primera y dentro de la ventana.
    let ninguno_al_frente = || {
        POOL.iter()
            .all(|id| i.nativo_de(id).is_none_or(|(f, (x, ..))| !f || x < 0))
    };
    let capas = [
        "«Más…»",
        "«Ronda…»",
        "el diálogo «Abandonar la ronda»",
        "el diálogo de «Enviar a todos»",
        "el cajón",
    ];
    let (mut a_la_capa, mut a_la_captura, mut memoria) = (Vec::new(), Vec::new(), (0, 0, 0, 0));
    let mut frente_perdido = false;
    for nombre in capas {
        let mut fallas = Vec::new();
        for _ in 0..4 {
            hasta(10, a_la_vista).await;
            let Some((x, y, ancho, alto)) = i.panel_visible().map(|p| p.real_rect()) else {
                fallas.push("sin panel a la vista".to_string());
                break;
            };
            // PART-061 (AC5): al centro del área del panel a lo ancho. La esquina de abajo a la derecha caía fuera de
            // la pantalla cuando la ventana es más grande que ella (la barra de tareas tomaba el clic y el frente); a lo
            // alto, el centro es el del diálogo, que no cierra: el clic va 24 px sobre el borde de abajo que se ve.
            let (cx, abajo) = en_pantalla(w, x + ancho / 2, y + alto);
            let cy = abajo.min(abajo_del_area_de_trabajo(w)) - 24;
            let antes = cuadros.borrow().len();
            // PART-061: la captura de la capa anterior no cuenta como la de esta.
            *i.velo_captura.borrow_mut() = None;
            let t0 = Instant::now();
            match nombre {
                "«Más…»" => i.abrir_menu("panel"),
                "«Ronda…»" => i.abrir_menu("ronda"),
                "el diálogo «Abandonar la ronda»" => i.dialogo_abandonar(),
                "el diálogo de «Enviar a todos»" => ui.invoke_enviar_a_todos(),
                _ => ui.set_cajon_abierto(true),
            }
            // PART-061: el cajón se aparta en su «changed» de Slint, en la vuelta siguiente del bucle; sin esperar el
            // velo, el clic llegaba a la página. Con el renderer de software (el del CI) no hay notificador de cuadros:
            // la medida es hasta el velo puesto.
            hasta(10, || {
                abierta()
                    && ui.get_velo_visible()
                    && (!con_cuadros || cuadros.borrow().len() > antes)
            })
            .await;
            let puesto = t0.elapsed();
            let dibujada = cuadros.borrow().get(antes).copied();
            if let Some(t) = dibujada.filter(|_| con_cuadros) {
                a_la_capa.push(t.duration_since(t0).as_secs_f64() * 1000.0);
            } else if !con_cuadros && ui.get_velo_visible() {
                a_la_capa.push(puesto.as_secs_f64() * 1000.0);
            }
            let llego = hasta(20, || i.velo_captura.borrow().is_some()).await;
            if let Some((t, png, reducida)) = *i.velo_captura.borrow() {
                a_la_captura.push(t.duration_since(t0).as_secs_f64() * 1000.0);
                let s = ui.get_velo_imagen().size();
                memoria = (s.width, s.height, reducida, png);
            }
            let tamano = ui.get_velo_imagen().size();
            let (velo, frente) = (ui.get_velo_visible(), ninguno_al_frente());
            let clic = lector::al_frente(w) && lector::clic(w, cx, cy);
            // PART-061 (AC6): si el clic dejó a la app sin el frente, se anota una vez y vuelve antes del caso siguiente.
            // SAFETY: GetForegroundWindow no toma argumentos.
            let sin_frente =
                unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0
                    as isize
                    != w;
            let perdio = if sin_frente && !frente_perdido {
                frente_perdido = true;
                format!(
                    "; la app perdió el frente tras el clic (al frente: {})",
                    lector::quien_al_frente()
                )
            } else {
                String::new()
            };
            if sin_frente {
                lector::al_frente(w);
            }
            let cerro = hasta(10, || !abierta()).await;
            let vuelve = hasta(10, || a_la_vista() && !ui.get_velo_visible()).await;
            let suelta = ui.get_velo_imagen().size().width == 0;
            let detalle = format!(
                "punto ({cx}, {cy}) con la ventana en {}; captura {llego} ({}×{}); velo {velo}; ninguno al frente {frente}; clic {clic}; cerró {cerro}; la página vuelve {vuelve}; captura suelta {suelta}{perdio}",
                rect_de_la_ventana(w),
                tamano.width,
                tamano.height
            );
            marca(format!("velo {nombre}: {detalle}"));
            if !(llego && velo && tamano.width > 0 && frente && clic && cerro && vuelve && suelta) {
                fallas.push(detalle);
            }
            // Por si el clic no la cerró: que no quede abierta para la siguiente.
            ui.set_menu_abierto(false);
            ui.set_cajon_abierto(false);
            if ui.get_capa_abierta() {
                ui.invoke_dialogo_cancelar();
            }
            esperar(200).await;
            // Una falla basta para la capa: repetirla solo suma esperas (cada vuelta fallida espera hasta 60 s).
            if !fallas.is_empty() {
                break;
            }
        }
        a.anotar(
            fallas.is_empty(),
            &format!("con un panel a la vista, {nombre} va sobre el velo con la captura y un clic en el velo lo cierra"),
            &if fallas.is_empty() { "4 de 4".to_string() } else { fallas.join(" | ") },
        );
    }
    let ms = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        let p95 = v.len().saturating_mul(95).div_ceil(100).saturating_sub(1);
        (v.get(v.len() / 2).copied(), v.get(p95).copied())
    };
    let (mediana, p95) = ms(&mut a_la_capa);
    let (mediana_cap, p95_cap) = ms(&mut a_la_captura);
    // El umbral es del binario que se entrega (release); en debug se anota la medida.
    a.anotar(
        mediana.is_some_and(|m| cfg!(debug_assertions) || m < 100.0),
        "MEDICIÓN velo: del pedido al primer cuadro con la capa, mediana bajo 100 ms",
        &format!(
            "capa n={} mediana {mediana:?} ms p95 {p95:?} ms; captura n={} mediana {mediana_cap:?} ms p95 {p95_cap:?} ms; captura reducida {}×{} = {} bytes (PNG {} bytes); cuadros medidos {con_cuadros}; debug {}",
            a_la_capa.len(),
            a_la_captura.len(),
            memoria.0,
            memoria.1,
            memoria.2,
            memoria.3,
            cfg!(debug_assertions)
        ),
    );
}

/// Teclas de verdad con la ventana al frente; da tiempo a que la interfaz las procese.
async fn pulsar(ventana: isize, vks: &[u16]) -> bool {
    let ok = lector::al_frente(ventana) && lector::teclas(ventana, vks);
    esperar(500).await;
    ok
}

async fn pagina_con_foco(i: &Interfaz, id: &str) -> bool {
    en(i, id, "document.hasFocus()").await.as_deref() == Ok("true")
}

/// El foco dentro de la página del panel visible, como lo deja F4.
async fn entrar_a_la_pagina(i: &Interfaz, id: &str) -> bool {
    entrar_medido(i, id).await.0
}

/// PART-048 (E-6): entrar_a_la_pagina y, si la página no tomó el foco, qué respondió cada paso y quién tenía
/// el teclado de Windows.
async fn entrar_medido(i: &Interfaz, id: &str) -> (bool, String) {
    let t = Instant::now();
    let pedido = i.panel_visible().map(|p| p.focus());
    i.region.set(Some("pagina"));
    let mut ultimo = Err(String::new());
    for _ in 0..25 {
        ultimo = en(i, id, "document.hasFocus()").await;
        if ultimo.as_deref() == Ok("true") {
            break;
        }
        esperar(200).await;
    }
    if matches!(pedido, Some(Ok(()))) && ultimo.as_deref() == Ok("true") {
        return (true, String::new());
    }
    let w = lector::hwnd_de(i.ui.window()).unwrap_or(0);
    let pagina = en(
        i,
        id,
        "document.visibilityState + ' ' + document.readyState + ' ' + (document.activeElement && document.activeElement.tagName)",
    )
    .await;
    (
        false,
        format!(
            "MEDICIÓN {id}: foco() {pedido:?}; hasFocus {ultimo:?} a los {} ms; teclado de Windows en {:#x} (app {w:#x}); frente {}; página {pagina:?}",
            t.elapsed().as_millis(),
            lector::foco(),
            lector::quien_al_frente()
        ),
    )
}

/// Los píxeles del anillo de foco (#3A79E0, con 6 de tolerancia por el suavizado) en la ventana.
fn pixeles_de_foco(ui: &crate::ventana::Ventana) -> Result<usize, String> {
    let foto = ui.window().take_snapshot().map_err(|e| e.to_string())?;
    let cerca = |a: u8, b: u8| a.abs_diff(b) <= 6;
    Ok(foto
        .as_slice()
        .iter()
        .filter(|p| cerca(p.r, 0x3A) && cerca(p.g, 0x79) && cerca(p.b, 0xE0))
        .count())
}

/// En Revisión de pares, el paso es pegar: la primera vez en la ronda abre el aviso (ESC-008). Con el aviso abierto,
/// F2 no mueve el panel (IFZ-008: sin capa abierta). Se cancela sin pegar.
async fn f3_abre_el_aviso(i: &Interfaz, ventana: isize) -> bool {
    let ui = &i.ui;
    let abierto = hasta(5, || {
        ui.get_capa_abierta() && ui.get_dialogo_aceptar_texto() == "Entendido, pegar"
    })
    .await;
    if !abierto {
        return false;
    }
    let visible = || {
        i.ronda
            .borrow()
            .as_ref()
            .and_then(|r| r.visible.borrow().clone())
    };
    let antes = visible();
    pulsar(ventana, &[F2]).await;
    pulsar(ventana, &[CTRL, TAB]).await;
    let quieto = visible() == antes && ui.get_capa_abierta();
    ui.invoke_dialogo_cancelar();
    esperar(300).await;
    quieto && !ui.get_capa_abierta()
}

async fn teclado_y_lector(a: &mut Anotador, i: &Rc<Interfaz>) -> Result<(), String> {
    let ui = &i.ui;
    let w = lector::hwnd_de(ui.window()).ok_or("sin el HWND de la ventana")?;
    let r = i.ronda.borrow().clone().ok_or("sin ronda")?;
    let visible = || r.visible.borrow().clone().unwrap_or_default();
    let resultado = || ui.get_resultado().to_string();
    let nombre = |id: &str| chatcog::specs::provider_name(id);

    // PART-061 (AC4): un clic fuera de la ventana no se hace; si se hiciera, el frente pasaría a otra ventana.
    let (fuera, detalle) = clic_fuera_de_la_ventana(w);
    a.anotar(
        fuera,
        "un clic 50 px a la derecha de la ventana no se hace y el cursor queda donde estaba",
        &detalle,
    );

    // Historial (IFZ-014): las tres rondas de la prueba, la actual (la más nueva) primero, y el informe de la
    // primera, que se abre.
    let actual = ronda_actual(i).await.unwrap_or_default();
    ui.invoke_ir("historial".into());
    hasta(10, || ui.get_anteriores().row_count() > 0).await;
    let anteriores: Vec<_> = ui.get_anteriores().iter().collect();
    let carpeta = anteriores
        .iter()
        .map(|f| f.carpeta.to_string())
        .find(|c| !c.is_empty())
        .unwrap_or_default();
    *i.carpeta_abierta.borrow_mut() = None;
    ui.invoke_abrir_informe(carpeta.as_str().into());
    hasta(5, || i.carpeta_abierta.borrow().is_some()).await;
    let abierta = i.carpeta_abierta.borrow().clone();
    let primera = anteriores
        .first()
        .map(|f| f.id.to_string())
        .unwrap_or_default();
    a.anotar(
        anteriores.len() == 3
            && !actual.is_empty()
            && primera == actual
            && !carpeta.is_empty()
            && abierta.as_deref() == Some(Path::new(&carpeta)),
        "el historial, la más nueva primero, con el informe que se abre",
        &format!(
            "{} rondas; la primera {primera}, la actual {actual}; abierta {abierta:?}",
            anteriores.len()
        ),
    );

    // La Ayuda se abre desde el riel (por UIA, como Narrador) y no con F1.
    let f1 = pulsar(w, &[F1]).await;
    let tras_f1 = ui.get_seccion().to_string();
    let riel = activar_por_uia(w, lector::BOTON, |n| n == "Ayuda").await;
    hasta(5, || ui.get_seccion() == "ayuda").await;
    let version = ui.get_version().to_string();
    a.anotar(
        f1 && tras_f1 == "historial"
            && riel.is_ok()
            && ui.get_seccion() == "ayuda"
            && version.starts_with(&format!(
                "ChatCouncil, versión {}.",
                env!("CARGO_PKG_VERSION")
            )),
        "la Ayuda se abre desde el riel y no con F1",
        &format!("tras F1 «{tras_f1}»; riel {riel:?}; «{version}»"),
    );

    // A1 (D28): con el menú, un diálogo o el cajón abiertos, el fondo queda inerte para el lector (invocar
    // Ayuda en el riel no la abre) y su foco queda dentro del modal, también con Tab y Mayús+Tab.
    for modal in ["menú", "diálogo", "cajón"] {
        ui.invoke_ir("historial".into());
        esperar(300).await;
        match modal {
            "menú" => i.abrir_menu("panel"),
            "diálogo" => i.dialogo_abandonar(),
            _ => ui.set_cajon_abierto(true),
        }
        esperar(700).await;
        let abierto = ui.get_menu_abierto() || ui.get_capa_abierta() || ui.get_cajon_abierto();
        let titulo = ui.get_dialogo_titulo().to_string();
        let al_abrir = foco_en_el_modal(w, modal, &titulo).await;
        let (mut con_tab, mut tabs) = (true, 0);
        for _ in 0..16 {
            if !(lector::al_frente(w) && lector::teclas(w, &[TAB])) {
                con_tab = false;
                break;
            }
            esperar(150).await;
            tabs += 1;
            con_tab &= foco_en_el_modal(w, modal, &titulo).await;
        }
        let con_mayus = pulsar(w, &[MAYUS, TAB]).await && foco_en_el_modal(w, modal, &titulo).await;
        // D29 (3): con el cajón, el «Ayuda» que se invoca es el del cajón (el último del árbol): ese sí
        // navega y cierra el cajón; con el menú y el diálogo, el del riel, inerte, no hace nada.
        let ayuda = if modal == "cajón" {
            activar_ultimo_por_uia(w, lector::BOTON, |n| n == "Ayuda").await
        } else {
            activar_por_uia(w, lector::BOTON, |n| n == "Ayuda").await
        };
        esperar(500).await;
        let seccion = ui.get_seccion().to_string();
        let sigue = ui.get_menu_abierto() || ui.get_capa_abierta() || ui.get_cajon_abierto();
        ui.set_menu_abierto(false);
        ui.invoke_dialogo_cancelar();
        ui.set_cajon_abierto(false);
        esperar(300).await;
        let efecto = if modal == "cajón" {
            seccion == "ayuda" && !sigue
        } else {
            seccion == "historial" && sigue
        };
        a.anotar(
            abierto && al_abrir && con_tab && con_mayus && efecto,
            &format!("con el {modal} abierto, el fondo queda inerte y el foco del lector adentro"),
            &format!(
                "abierto {abierto}; foco adentro al abrir {al_abrir}, tras {tabs} Tab {con_tab}, tras \
                 Mayús+Tab {con_mayus}; Ayuda por UIA {ayuda:?} → «{seccion}»; sigue abierto {sigue}"
            ),
        );
    }

    // A3 (D28): el menú cerrado con Escape o con una elección devuelve el foco al botón que lo abrió.
    ui.invoke_ir("ronda".into());
    esperar(500).await;
    let foco_en_mas = || async {
        uia(w, |u| {
            let f = u.enfocado()?;
            Ok(f.tipo == lector::BOTON && f.nombre.starts_with("Más acciones del panel "))
        })
        .await
        .unwrap_or(false)
    };
    let mut vuelve = Vec::new();
    for cierre in ["Escape", "Recargar la página"] {
        let abre = activar_por_uia(w, lector::BOTON, |n| {
            n.starts_with("Más acciones del panel ")
        })
        .await
        .is_ok()
            && hasta(5, || ui.get_menu_abierto()).await;
        let cerro = if cierre == "Escape" {
            pulsar(w, &[0x1B]).await
        } else {
            activar_por_uia(w, lector::BOTON, move |n| n == cierre)
                .await
                .is_ok()
        };
        hasta(5, || !ui.get_menu_abierto()).await;
        esperar(500).await;
        let en_mas = foco_en_mas().await;
        vuelve.push((cierre, abre && cerro && !ui.get_menu_abierto() && en_mas));
    }
    a.anotar(
        vuelve.iter().all(|(_, ok)| *ok),
        "al cerrarse el menú, el foco vuelve al botón que lo abrió",
        &format!("{vuelve:?}"),
    );

    // WCAG 2.5.8: los controles a la vista, en las cuatro secciones, por su marco en UIA.
    let escala = ui.window().scale_factor();
    let minimo = (48.0 * escala).floor() as i32 - 1;
    let (mut contados, mut chicos) = (0, Vec::new());
    for s in ["ronda", "historial", "ajustes", "ayuda"] {
        ui.invoke_ir(s.into());
        esperar(700).await;
        for v in vistos(w).await? {
            let control = [
                lector::BOTON,
                lector::CASILLA,
                lector::DESPLEGABLE,
                lector::CAMPO,
            ]
            .contains(&v.tipo);
            if control && v.ancho > 0 && v.alto > 0 {
                contados += 1;
                if v.ancho.min(v.alto) < minimo {
                    chicos.push(format!("{s}: «{}» {}×{}", v.nombre, v.ancho, v.alto));
                }
            }
        }
    }
    a.anotar(
        contados > 0 && chicos.is_empty(),
        "objetivos de 48 dp en las cuatro secciones",
        &format!(
            "{contados} controles; escala {escala}; menores que {minimo} px: [{}]",
            chicos.join("; ")
        ),
    );

    // PART-044 (C6): el logo arriba de la versión, 253 × 64, con su nombre para el lector.
    ui.invoke_ir("ayuda".into());
    esperar(700).await;
    let nodos = vistos(w).await?;
    let (ancho, alto) = (
        (253.0 * escala).round() as i32,
        (64.0 * escala).round() as i32,
    );
    let logo = nodos
        .iter()
        .find(|v| v.nombre == "ChatCouncil" && (v.ancho - ancho).abs() <= 2);
    a.anotar(
        logo.is_some_and(|v| (v.alto - alto).abs() <= 2),
        "el logo de la Ayuda mide 253 × 64 y se llama «ChatCouncil»",
        &format!("{:?}", logo.map(|v| (v.tipo, v.ancho, v.alto))),
    );

    // IFZ-022: una casilla cambia desde el lector, y vuelve. PART-044: Ajustes ya no tiene casillas; la de un
    // diálogo es la misma casilla, y marcada se pinta con el énfasis sin dejar de responder.
    ui.invoke_ir("ajustes".into());
    ui.set_dialogo_titulo("Prueba".into());
    ui.set_dialogo_casilla_texto("Casilla de prueba".into());
    ui.set_dialogo_casilla(false);
    ui.set_dialogo_aceptar_texto("Aceptar".into());
    ui.set_dialogo_cancelar_texto("Cancelar".into());
    ui.set_capa_cual(slint::SharedString::new());
    ui.set_capa_abierta(true);
    esperar(500).await;
    let casilla = uia(w, |u| {
        let n = u
            .nodos()?
            .into_iter()
            .find(|n| n.tipo == lector::CASILLA && n.habilitado)
            .ok_or("sin casillas")?;
        let antes = u.marcado(&n.elemento);
        u.alternar(&n.elemento)?;
        std::thread::sleep(Duration::from_millis(400));
        let medio = u.marcado(&n.elemento);
        u.alternar(&n.elemento)?;
        std::thread::sleep(Duration::from_millis(400));
        Ok((n.nombre, antes, medio, u.marcado(&n.elemento)))
    })
    .await;
    a.anotar(
        matches!(&casilla, Ok((_, Some(x), Some(y), Some(z))) if x != y && x == z),
        "una casilla cambia desde el lector",
        &format!("{casilla:?}"),
    );
    ui.set_capa_abierta(false);
    ui.set_dialogo_casilla_texto(slint::SharedString::new());
    esperar(300).await;

    // IFZ-020, 021 e INV-IFZ-005: la jerarquía de la Ronda.
    ui.invoke_ir("ronda".into());
    esperar(700).await;
    let nodos = vistos(w).await?;
    let paso_txt = ui.get_paso_texto().to_string();
    let boton = |n: &str| {
        nodos
            .iter()
            .any(|v| v.tipo == lector::BOTON && v.nombre == n && v.ancho > 0)
    };
    let nombres: Vec<String> = r.en_la_vista().iter().map(|id| nombre(id)).collect();
    let filas = nombres.iter().all(|n| {
        nodos
            .iter()
            .any(|v| v.tipo == lector::BOTON && v.nombre.starts_with(&format!("{n}, ")))
    });
    let actual = nodos.iter().find(|v| v.nombre.ends_with(", etapa actual"));
    let sueltos: Vec<&str> = nodos
        .iter()
        .filter(|v| nombres.contains(&v.nombre) || v.nombre.contains("Página del proveedor"))
        .map(|v| v.nombre.as_str())
        .collect();
    let ceros = nodos.iter().filter(|v| v.ancho <= 0 || v.alto <= 0).count();
    a.anotar(
        boton(&paso_txt) && boton("Ronda…") && filas && actual.is_some() && sueltos.is_empty() && ceros == 0,
        "la jerarquía para el lector de pantalla",
        &format!(
            "{} nodos; paso «{paso_txt}» {}; «Ronda…» {}; filas de [{}] {filas}; «{}»; sueltos {sueltos:?}; de tamaño cero {ceros}",
            nodos.len(),
            boton(&paso_txt),
            boton("Ronda…"),
            nombres.join(", "),
            actual.map_or("", |v| v.nombre.as_str())
        ),
    );

    // INV-IFZ-004: un texto nuevo no rearma la jerarquía.
    let h = lector::en_hilo(w, |u| {
        let buscar = || {
            u.nodos().and_then(|v| {
                v.into_iter()
                    .find(|n| n.tipo == lector::BOTON && n.nombre == "Ronda…")
                    .ok_or("sin «Ronda…»".to_string())
            })
        };
        let antes = buscar()?;
        std::thread::sleep(Duration::from_millis(1500));
        Ok(u.mismo(&antes.elemento, &buscar()?.elemento))
    });
    esperar(600).await;
    let viejo = ui.get_resultado();
    ui.set_resultado("Un texto nuevo para el lector.".into());
    let mismo = esperar_hilo(h).await;
    ui.set_resultado(viejo);
    a.anotar(
        mismo == Ok(true),
        "un texto nuevo no rearma la jerarquía",
        &format!("el mismo nodo «Ronda…»: {mismo:?}"),
    );

    // IFZ-022: activar una fila desde el lector la pone a la vista.
    let otro = r
        .en_la_vista()
        .into_iter()
        .find(|id| *id != visible())
        .ok_or("un solo panel en la vista")?;
    let prefijo = format!("{}, ", nombre(&otro));
    let fila = activar_por_uia(w, lector::BOTON, move |n| n.starts_with(&prefijo)).await;
    hasta(5, || visible() == otro).await;
    a.anotar(
        fila.is_ok() && visible() == otro,
        "activar una fila desde el lector la pone a la vista",
        &format!("{fila:?}; a la vista {}", visible()),
    );

    // Mantenimiento del panel visible (DIA-001).
    let id = visible();
    let n = nombre(&id);
    // C11: el aviso de una primera carga fallida se borra cuando la página carga bien.
    r.falla_al_abrir
        .borrow_mut()
        .insert(id.clone(), "no respondió a tiempo.".into());
    let recargar = renglon(i, "panel", "Recargar la página", true);
    let esperado = format!("Se recargó la página de {n}.");
    hasta(30, || resultado() == esperado).await;
    a.anotar(
        recargar == Some(true)
            && resultado() == esperado
            && !r.falla_al_abrir.borrow().contains_key(&id),
        "recargar la página",
        &format!("«{}»", resultado()),
    );

    let dir = i.datos.join("diagnosticos");
    let antes: Vec<_> = std::fs::read_dir(&dir)
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    *i.carpeta_abierta.borrow_mut() = None;
    let diag = renglon(i, "panel", "Diagnóstico de selectores", true);
    hasta(30, || {
        resultado().starts_with(&format!("Diagnóstico de {n} guardado en "))
    })
    .await;
    let nuevos: Vec<_> = std::fs::read_dir(&dir)
        .map(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| !antes.contains(p))
                .collect()
        })
        .unwrap_or_default();
    let valido = nuevos.first().and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|t| {
        matches!(json::parse(&t), Some(Value::Object(c)) if c.iter().any(|(k, _)| k.to_string_lossy() == "diagnostico"))
    });
    let abierta = i.carpeta_abierta.borrow().clone();
    a.anotar(
        diag == Some(true)
            && nuevos.len() == 1
            && valido
            && abierta.as_deref() == Some(dir.as_path()),
        "el diagnóstico en un archivo",
        &format!(
            "archivos nuevos {nuevos:?}; JSON con «diagnostico» {valido}; abierta {abierta:?}"
        ),
    );

    en(i, &id, "localStorage.setItem('cc-sesion', '1'); 'ok'").await?;
    let cerrar = renglon(i, "panel", "Cerrar la sesión de este panel…", true);
    let titulo = ui.get_dialogo_titulo().to_string();
    ui.invoke_dialogo_aceptar();
    let esperado = format!("Sesión de {n} cerrada. Entra con la cuenta que quieras en su página.");
    hasta(30, || resultado() == esperado).await;
    let mut queda = "1".to_string();
    for _ in 0..25 {
        if en(i, &id, "localStorage.getItem('cc-sesion')")
            .await
            .as_deref()
            == Ok("null")
        {
            queda = String::new();
            break;
        }
        esperar(200).await;
    }
    a.anotar(
        cerrar == Some(true)
            && titulo == format!("Cerrar la sesión de {n}")
            && resultado() == esperado
            && queda.is_empty(),
        "el cierre de sesión borra lo que el sitio guardó",
        &format!(
            "«{titulo}»; «{}»; lo guardado sigue: {}",
            resultado(),
            !queda.is_empty()
        ),
    );

    // D49 con teclas de verdad, con la ventana al frente.
    let v0 = visible();
    let ct = pulsar(w, &[CTRL, TAB]).await;
    let v1 = visible();
    let foco_app = lector::foco() == w;
    let cmt = pulsar(w, &[CTRL, MAYUS, TAB]).await;
    let v2 = visible();
    a.anotar(
        ct && cmt && v1 != v0 && v2 == v0 && foco_app,
        "Ctrl+Tab y Ctrl+Mayús+Tab cambian el panel sin mover el foco",
        &format!("{v0} → {v1} → {v2}; foco en la app {foco_app}"),
    );

    let f2 = pulsar(w, &[F2]).await;
    let v1 = visible();
    let f1 = pulsar(w, &[F1]).await;
    let v2 = visible();
    let paso_antes = ui.get_paso_texto().to_string();
    let f3 = pulsar(w, &[F3]).await;
    let aviso = f3_abre_el_aviso(i, w).await;
    a.anotar(
        f2 && f1
            && f3
            && v1 != v0
            && v2 == v0
            && paso_antes == "Pegar la revisión de pares en los paneles"
            && aviso,
        "F3, F2 y F1",
        &format!(
            "F2 {v0} → {v1}; F1 → {v2}; F3 sobre «{paso_antes}» abre el aviso de la revisión de pares y ni F2 ni Ctrl+Tab actúan con él abierto: {aviso}"
        ),
    );

    // El anillo de foco: F4 desde ninguna región lleva el foco al riel.
    i.region.set(None);
    let mut camino = Vec::new();
    let mut anillo = Err("sin F4".to_string());
    let mut foco_cabecera = String::new();
    for _ in 0..5 {
        pulsar(w, &[F4]).await;
        camino.push(i.region.get().unwrap_or("-"));
        if camino.len() == 1 {
            anillo = pixeles_de_foco(ui);
        }
        // PART-039 (E): la región «cabecera» es «Más…», ahora en la fila de la guía.
        if camino.len() == 4 {
            foco_cabecera = uia(w, |u| Ok(u.enfocado()?.nombre))
                .await
                .unwrap_or_default();
        }
    }
    a.anotar(
        foco_cabecera.starts_with("Más acciones del panel "),
        "F4 llega a «Más…»",
        &format!("foco en «{foco_cabecera}»"),
    );
    a.anotar(
        matches!(anillo, Ok(n) if n > 0),
        "el foco visible con el color 3A79E0",
        &format!("píxeles #3A79E0 con el riel enfocado: {anillo:?}"),
    );
    let id = visible();
    let dentro = pagina_con_foco(i, &id).await;
    pulsar(w, &[F4]).await;
    let sale_f4 = i.region.get().unwrap_or("-");
    let app_f4 = lector::foco() == w && !pagina_con_foco(i, &id).await;
    pulsar(w, &[F5]).await;
    let entra_f5 = i.region.get().unwrap_or("-");
    let dentro_f5 = pagina_con_foco(i, &id).await;
    pulsar(w, &[F5]).await;
    let sale_f5 = i.region.get().unwrap_or("-");
    let app_f5 = lector::foco() == w;
    // PART-039 (E): F5 desde la página vuelve a «Más…», ahora en la fila de la guía.
    let foco_f5 = uia(w, |u| Ok(u.enfocado()?.nombre))
        .await
        .unwrap_or_default();
    a.anotar(
        foco_f5.starts_with("Más acciones del panel "),
        "F5 llega a «Más…»",
        &format!("foco en «{foco_f5}»"),
    );
    a.anotar(
        camino == ["riel", "guia", "lista", "cabecera", "pagina"]
            && dentro
            && sale_f4 == "riel"
            && app_f4
            && entra_f5 == "pagina"
            && dentro_f5
            && sale_f5 == "cabecera"
            && app_f5,
        "F4 y F5 entran a la página y salen a la región siguiente o la anterior",
        &format!(
            "F4: {} (página con foco {dentro}); F4 → {sale_f4} (app {app_f4}); F5 → {entra_f5} (página {dentro_f5}); F5 → {sale_f5} (app {app_f5})",
            camino.join(" → ")
        ),
    );

    // A4 (D28): el anillo también en las clases angosta (sin guía, lista ni cabecera) y compacta (sin riel).
    let antes = ui.window().size().to_logical(ui.window().scale_factor());
    for (ancho, esperado) in [
        (700.0, ["riel", "pagina", "abajo", "riel", "pagina"]),
        (560.0, ["pagina", "abajo", "pagina", "abajo", "pagina"]),
    ] {
        ui.window()
            .set_size(slint::LogicalSize::new(ancho, antes.height));
        esperar(400).await;
        i.region.set(None);
        let mut camino = Vec::new();
        let mut en_pagina = true;
        for _ in 0..5 {
            pulsar(w, &[F4]).await;
            let r = i.region.get().unwrap_or("-");
            if r == "pagina" {
                en_pagina &= pagina_con_foco(i, &visible()).await;
            }
            camino.push(r);
        }
        pulsar(w, &[F4]).await;
        a.anotar(
            camino == esperado && en_pagina,
            "F4 recorre las regiones de la clase angosta y la compacta",
            &format!(
                "{ancho} de ancho: {} (página con foco {en_pagina})",
                camino.join(" → ")
            ),
        );
    }
    let desde = Instant::now();
    ui.window().set_size(antes);
    esperar(400).await;

    // F1, F2 y F3 desde la página: la página devuelve la tecla a la app.
    // PART-049 (D74, E-6): antes, la vista ancha ya publicada en UIA («Más…» del panel con alto).
    let medido_ancha = uia(w, move |u| {
        Ok(u.esperar_nodos(
            |v| {
                v.iter().any(|n| {
                    n.tipo == lector::BOTON
                        && n.nombre.starts_with("Más acciones del panel ")
                        && n.alto > 0
                })
            },
            desde,
        )?
        .medido)
    })
    .await
    .unwrap_or_else(|e| format!("error de UIA {e}"));
    let v0 = visible();
    let (e2, m2) = entrar_medido(i, &v0).await;
    pulsar(w, &[F2]).await;
    let v1 = visible();
    let (e1, m1) = entrar_medido(i, &v1).await;
    pulsar(w, &[F1]).await;
    let v2 = visible();
    let (e3, m3) = entrar_medido(i, &v2).await;
    pulsar(w, &[F3]).await;
    let aviso = f3_abre_el_aviso(i, w).await;
    a.anotar(
        e2 && e1 && e3 && v1 != v0 && v2 == v0 && aviso,
        "F1, F2 y F3 desde la página",
        &format!(
            "dentro {e2}/{e1}/{e3}; F2 {v0} → {v1}; F1 → {v2}; F3 abre el aviso: {aviso}{}{}{}{}",
            y_medido(&medido_ancha),
            y_medido(&m2),
            y_medido(&m1),
            y_medido(&m3)
        ),
    );

    // Tab que sale: pasado el último control de la página, el foco vuelve a la app.
    let id = visible();
    let dentro = entrar_a_la_pagina(i, &id).await;
    let mut tabs = 0;
    while tabs < 25 && lector::foco() != w {
        pulsar(w, &[TAB]).await;
        tabs += 1;
    }
    let sale = lector::foco() == w && !pagina_con_foco(i, &id).await;
    a.anotar(
        dentro && sale,
        "Tab que sale de la página",
        &format!("dentro {dentro}; vuelve a la app tras {tabs} Tab: {sale}"),
    );

    // Un clic de verdad en la app con el foco en la página: el teclado vuelve a la app. Sin esto, la
    // interfaz marca el control tocado y lo que se escribe va a la página escondida.
    let id = visible();
    let dentro = entrar_a_la_pagina(i, &id).await;
    let (x, y) = uia(w, |u| {
        u.nodos()?
            .into_iter()
            .find(|n| n.tipo == lector::BOTON && n.nombre == "Ronda")
            .map(|n| n.centro)
            .ok_or_else(|| "sin el botón Ronda del riel".to_string())
    })
    .await?;
    let clic = lector::al_frente(w) && lector::clic(w, x, y);
    esperar(500).await;
    let vuelve = lector::foco() == w && !pagina_con_foco(i, &id).await;
    a.anotar(
        dentro && clic && vuelve,
        "un clic en la app le devuelve el teclado",
        &format!("dentro {dentro}; clic {clic}; teclado en la app: {vuelve}"),
    );

    // Enter sobre una fila: F4 hasta la lista, Tab a la primera fila y Enter.
    let primera = i
        .filas
        .iter()
        .filter(|f| f.visible && !f.rol)
        .chain(i.filas.iter().filter(|f| f.visible && f.rol))
        .map(|f| f.id.to_string())
        .next()
        .ok_or("sin filas a la vista")?;
    let otra = r
        .en_la_vista()
        .into_iter()
        .find(|id| *id != primera)
        .ok_or("un solo panel en la vista")?;
    i.seleccionar(&otra);
    i.region.set(Some("guia"));
    pulsar(w, &[F4]).await;
    let en_lista = i.region.get() == Some("lista");
    pulsar(w, &[TAB]).await;
    pulsar(w, &[ENTER]).await;
    a.anotar(
        en_lista && visible() == primera,
        "Enter sobre una fila",
        &format!(
            "en la lista {en_lista}; {otra} → {} (primera fila {primera})",
            visible()
        ),
    );

    // INV-IFZ-002: con Alt, F4 no es de la app y pide cerrar la ventana.
    let pedido = Rc::new(std::cell::Cell::new(false));
    let p = pedido.clone();
    ui.window().on_close_requested(move || {
        p.set(true);
        slint::CloseRequestResponse::KeepWindowShown
    });
    let region_antes = i.region.get();
    let alt = pulsar(w, &[ALT, F4]).await;
    hasta(5, || pedido.get()).await;
    ui.window()
        .on_close_requested(|| slint::CloseRequestResponse::HideWindow);
    a.anotar(
        alt && pedido.get() && i.region.get() == region_antes,
        "con Alt pulsado, F4 no lo toma la app y la ventana se cierra",
        &format!(
            "cierre pedido {}; región {region_antes:?} → {:?}",
            pedido.get(),
            i.region.get()
        ),
    );
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_copia_de_evidencia_no_lleva_el_navegador() {
        // INV-PRU-002.
        let base = std::env::temp_dir().join(format!("cc-copiar-{}", std::process::id()));
        let desde = base.join("datos");
        std::fs::create_dir_all(desde.join("navegador")).unwrap();
        std::fs::create_dir_all(desde.join("registro")).unwrap();
        std::fs::write(desde.join("navegador").join("x"), "perfil").unwrap();
        std::fs::write(desde.join("registro").join("y"), "hechos").unwrap();
        let hasta = base.join("copia");
        copiar(&desde, &hasta).unwrap();
        assert!(!hasta.join("navegador").exists());
        assert_eq!(
            std::fs::read_to_string(hasta.join("registro").join("y")).unwrap(),
            "hechos"
        );
        std::fs::remove_dir_all(&base).unwrap();
    }
}

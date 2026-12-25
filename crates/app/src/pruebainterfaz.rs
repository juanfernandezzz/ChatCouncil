//! PRU-T19: `-pruebainterfaz RUTA -fase N`, el port de PruebaInterfaz.cs. Maneja los controles reales
//! de la interfaz sobre una carpeta de prueba (-datos), nunca la real, con páginas locales en lugar de
//! los proveedores. Tres fases, cada una en un arranque distinto con la misma carpeta:
//! 1, primer arranque: las combinaciones inválidas se rechazan con su texto y no escriben nada; una
//!    válida escribe el archivo; la sesión se deduce del compositor; se siembra una ronda en el registro.
//! 2, al reabrir: la Ronda usa el consejo guardado y restaura la ronda activa; un cambio en Ajustes se
//!    guarda y no se aplica hasta reabrir.
//! 3, al reabrir otra vez: el cambio quedó aplicado.

use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use nucleo::ajustes;
use nucleo::puerta::Puerta;
use nucleo::ronda::{self, RolesElegidos};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, Model, SharedString};

use crate::autoprueba::Anotador;
use crate::interfaz::Interfaz;

// En un orden distinto al de la lista: el elegido es el que se guarda y el de la ronda.
// PART-055 (AC5): solo los de clase investigador.
const INVESTIGADORES_ESPERADOS: [&str; 6] =
    ["gemini", "chatgpt", "claude", "grok", "mistral", "muse"];

async fn esperar(ms: u64) {
    let _ = chatcog::sleep(Duration::from_millis(ms)).await;
}

/// Espera hasta que la condición se cumpla o pase el límite.
async fn hasta(segundos: u64, mut condicion: impl FnMut() -> bool) {
    let limite = Instant::now() + Duration::from_secs(segundos);
    while Instant::now() < limite && !condicion() {
        esperar(100).await;
    }
}

pub async fn correr(i: Rc<Interfaz>, salida: &Path, fase: u32) -> i32 {
    let mut a = Anotador::default();
    a.linea(format!(
        "Prueba de la interfaz (T19), fase {fase}, {}, {}, {}",
        crate::ahora_local(),
        std::env::consts::OS,
        env!("CARGO_PKG_VERSION")
    ));
    esperar(300).await; // que se arme el diseño
    let r = match fase {
        1 => fase1(&mut a, &i).await,
        2 => fase2(&mut a, &i).await,
        _ => fase3(&mut a, &i).await,
    };
    a.grupo("prueba", r);
    let (texto, mut codigo) = a.cerrar();
    if let Err(e) = std::fs::write(salida, texto) {
        eprintln!("No se pudo escribir {}: {e}", salida.display());
        codigo = 1;
    }
    codigo
}

fn seleccion(i: &Interfaz) -> std::path::PathBuf {
    i.datos.join(ronda::ARCHIVO_SELECCION)
}

/// El lugar de {id} en las listas de los roles (PART-055: solo los de clase operador).
fn indice(i: &Interfaz, id: &str) -> i32 {
    i.ids_op
        .iter()
        .position(|c| c == id)
        .map_or(-1, |p| p as i32)
}

fn poner(i: &Interfaz, investigadores: &[&str], ri: &str, v1: &str, v2: &str, rr: &str) {
    i.poner_investigadores(investigadores);
    i.ui.set_idx_integrador(indice(i, ri));
    i.ui.set_idx_verificador1(indice(i, v1));
    i.ui.set_idx_verificador2(indice(i, v2));
    // PART-056: estas combinaciones van con dos verificadores («Ninguno» de verificador 3).
    i.ui.set_idx_verificador3(0);
    i.ui.set_idx_redactor(indice(i, rr));
}

fn estado_cuenta(i: &Interfaz, id: &str) -> String {
    i.cuentas
        .iter()
        .find(|c| c.id == id)
        .map(|c| c.estado.to_string())
        .unwrap_or_default()
}

/// Como el toque en «Entrar»: espera hasta que el estado deje de ser provisional (60 s, como la Unity).
async fn entrar_y_esperar(i: &Rc<Interfaz>, id: &str) -> String {
    i.ui.invoke_entrar(SharedString::from(id));
    let provisional = |t: &str| {
        t == ajustes::SIN_COMPROBAR || t == ajustes::ABRIENDO || t == ajustes::COMPROBANDO
    };
    hasta(60, || !provisional(&estado_cuenta(i, id))).await;
    estado_cuenta(i, id)
}

fn opcion(m: slint::ModelRc<SharedString>, indice: i32) -> String {
    usize::try_from(indice)
        .ok()
        .and_then(|n| m.row_data(n))
        .map(|s| s.to_string())
        .unwrap_or_default()
}

fn comprobar_ronda(a: &mut Anotador, i: &Interfaz, nombre: &str, investigadores: &[&str]) {
    // D62: las filas de los roles son las tres del consejo (la Unity esperaba solo claude y grok).
    let esperadas: Vec<&str> = investigadores
        .iter()
        .copied()
        .chain(["kimi", "qwen", "deepseek"])
        .collect();
    let filas: Vec<String> = i.filas.iter().map(|f| f.id.to_string()).collect();
    let integrador = i
        .filas
        .iter()
        .find(|f| f.id == "kimi")
        .map(|f| f.estado.to_string())
        .unwrap_or_default();
    a.anotar(
        filas == esperadas && integrador == "Integra y redacta",
        nombre,
        &format!("filas [{}], Kimi: \"{integrador}\"", filas.join(",")),
    );
}

async fn tecla(ui: &crate::ventana::Ventana, k: Key) {
    let t: SharedString = k.into();
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: t.clone() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: t });
    esperar(50).await;
}

/// PART-044 (C1): las opciones de los investigadores, el defecto (RON-002) y el recorrido de arriba abajo con Tab:
/// una flecha abajo cambia el Elegir con el foco, así se ve cuál lo tiene.
async fn comprobar_los_elegir(a: &mut Anotador, i: &Rc<Interfaz>) {
    let ui = &i.ui;
    let opciones: Vec<String> = ui
        .get_nombres_investigador()
        .iter()
        .map(|s| s.to_string())
        .collect();
    let defecto = i.investigadores_elegidos();
    a.anotar(
        opciones.len() == i.ids_inv.len() + 1
            && opciones.starts_with(&["Ninguno".into(), "ChatGPT".into(), "Claude".into()])
            && defecto == ronda::INVESTIGADORES_POR_DEFECTO,
        "los siete Elegir: «Ninguno», el orden de las specs y el defecto",
        &format!("[{}]; elegidos [{}]", opciones.join(","), defecto.join(",")),
    );
    // PART-056 (AC2): el verificador 3 ofrece «Ninguno» y los operadores, y por defecto es Perplexity.
    let v3: Vec<String> = ui
        .get_nombres_verificador3()
        .iter()
        .map(|s| s.to_string())
        .collect();
    let elegido = usize::try_from(ui.get_idx_verificador3())
        .ok()
        .and_then(|n| v3.get(n).cloned())
        .unwrap_or_default();
    a.anotar(
        v3.first().map(String::as_str) == Some("Ninguno")
            && v3.len() == i.ids_op.len() + 1
            && elegido == "Perplexity"
            && ui.get_etiquetas_rol().row_count() == 5,
        "el verificador 3: «Ninguno», los operadores y Perplexity por defecto",
        &format!("[{}]; elegido «{elegido}»", v3.join(",")),
    );
    let plazas = || -> Vec<i32> { i.plazas.iter().map(|p| p.indice).collect() };
    let (antes, integrador) = (plazas(), ui.get_idx_integrador());
    ui.invoke_enfocar(SharedString::from("formulario"));
    esperar(50).await;
    tecla(ui, Key::DownArrow).await;
    for _ in 0..6 {
        tecla(ui, Key::Tab).await;
    }
    // PART-055: el investigador 7 por defecto (MiniMax) es la última opción: ahí la flecha es hacia arriba.
    tecla(ui, Key::UpArrow).await;
    tecla(ui, Key::Tab).await;
    tecla(ui, Key::DownArrow).await;
    let despues = plazas();
    let mut esperado = antes.clone();
    if let Some(x) = esperado.get_mut(0) {
        *x += 1;
    }
    if let Some(x) = esperado.get_mut(6) {
        *x -= 1;
    }
    a.anotar(
        despues == esperado && ui.get_idx_integrador() == integrador + 1,
        "F4 y Tab: investigador 1, hasta el 7 y de ahí al integrador",
        &format!(
            "antes {antes:?} / {integrador}; después {despues:?} / {}",
            ui.get_idx_integrador()
        ),
    );

    // PART-055 (AC5), con teclado real: la flecha recorre en el investigador 1 solo los de clase investigador, y en
    // el integrador solo los de clase operador.
    let de_clase = |clase: &str| -> Vec<String> {
        let mut v: Vec<String> = nucleo::datos::ids_de_clase(&i.specs, clase)
            .iter()
            .map(|id| chatcog::specs::provider_name(id))
            .collect();
        v.sort();
        v
    };
    let (mut por_inv, mut por_op) = (Vec::new(), Vec::new());
    ui.invoke_enfocar(SharedString::from("formulario"));
    esperar(50).await;
    for _ in 0..opciones.len() {
        tecla(ui, Key::UpArrow).await;
    }
    for _ in 0..opciones.len() {
        tecla(ui, Key::DownArrow).await;
        por_inv.push(opcion(ui.get_nombres_investigador(), plazas()[0]));
    }
    for _ in 0..7 {
        tecla(ui, Key::Tab).await;
    }
    for _ in 0..ui.get_nombres().row_count() {
        tecla(ui, Key::UpArrow).await;
    }
    por_op.push(opcion(ui.get_nombres(), ui.get_idx_integrador()));
    for _ in 0..ui.get_nombres().row_count() {
        tecla(ui, Key::DownArrow).await;
        por_op.push(opcion(ui.get_nombres(), ui.get_idx_integrador()));
    }
    let limpio = |mut v: Vec<String>| {
        v.retain(|n| n != "Ninguno" && !n.is_empty());
        v.sort();
        v.dedup();
        v
    };
    let (por_inv, por_op) = (limpio(por_inv), limpio(por_op));
    a.anotar(
        por_inv == de_clase("investigador") && por_op == de_clase("operador"),
        "con el teclado, cada Elegir recorre solo los de su clase",
        &format!(
            "investigador 1 [{}]; integrador [{}]",
            por_inv.join(","),
            por_op.join(",")
        ),
    );
}

/// PART-044 (C4): con el riel a la vista hay un primario, y se pinta #00FFFF, no con el acento de Windows.
fn comprobar_enfasis(a: &mut Anotador, i: &Rc<Interfaz>) {
    let (cian, detalle) = match i.ui.window().take_snapshot() {
        Ok(foto) => {
            let n = foto
                .as_slice()
                .iter()
                .filter(|p| (p.r, p.g, p.b) == (0, 255, 255))
                .count();
            (n > 500, format!("{n} píxeles #00FFFF"))
        }
        Err(e) => (false, format!("sin foto: {e}")),
    };
    a.anotar(cian, "el énfasis de los primarios es #00FFFF", &detalle);
}

// ---------------------------------------------------------------- fase 1

async fn fase1(a: &mut Anotador, i: &Rc<Interfaz>) -> Result<(), String> {
    let ui = &i.ui;
    a.anotar(
        !seleccion(i).exists()
            && ui.get_primer_arranque()
            && ui.get_seccion() == "ajustes"
            && !ui.get_riel_visible(),
        "primer arranque",
        &format!(
            "sin archivo de selección arranca la guía, sin riel (sección visible: {})",
            if ui.get_seccion() == "ajustes" {
                "configuración"
            } else {
                "ronda"
            }
        ),
    );
    a.anotar(
        ui.get_texto_paso_guia() == "Paso 1 de 2: tu consejo" && ui.get_paso_guia() == 1,
        "paso 1",
        &ui.get_texto_paso_guia(),
    );

    // T24: F1 llevaba a la Ayuda, y en la clase ancha, sin riel, la persona quedaba sin salida.
    let f1: SharedString = Key::F1.into();
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: f1.clone() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: f1 });
    esperar(100).await;
    a.anotar(
        ui.get_seccion() == "ajustes",
        "F1 en la guía no la deja",
        &format!(
            "configuración visible: {}; ayuda visible: {}",
            ui.get_seccion() == "ajustes",
            ui.get_seccion() == "ayuda"
        ),
    );

    comprobar_los_elegir(a, i).await;

    type Combinacion<'a> = (&'a [&'a str], &'a str, &'a str, &'a str, &'a str, String);
    let dos = ["chatgpt", "gemini"];
    // PART-055: «uno en dos lugares» ya no se arma con las listas, que ofrecen cada clase por separado; lo prueba el núcleo.
    let invalidas: [Combinacion; 6] = [
        (
            &[],
            "deepseek",
            "glm",
            "qwen",
            "deepseek",
            ronda::ERROR_POCOS_INVESTIGADORES.into(),
        ),
        (
            &["chatgpt"],
            "deepseek",
            "glm",
            "qwen",
            "deepseek",
            ronda::ERROR_POCOS_INVESTIGADORES.into(),
        ),
        (
            &dos,
            "deepseek",
            "glm",
            "glm",
            "deepseek",
            ronda::ERROR_VERIFICADORES_IGUALES.into(),
        ),
        (
            &dos,
            "glm",
            "glm",
            "qwen",
            "glm",
            ronda::ERROR_ROLES_IGUALES.into(),
        ),
        (
            &dos,
            "deepseek",
            "glm",
            "qwen",
            "qwen",
            ronda::ERROR_REDACTOR_VERIFICADOR.into(),
        ),
        (
            &["chatgpt", "chatgpt"],
            "deepseek",
            "glm",
            "qwen",
            "deepseek",
            ronda::error_dos_lugares("chatgpt"),
        ),
    ];
    for (m, ri, v1, v2, rr, error) in invalidas {
        poner(i, m, ri, v1, v2, rr);
        ui.invoke_guardar();
        esperar(50).await;
        let mensaje = ui.get_mensaje();
        let escrito = seleccion(i).exists();
        a.anotar(
            mensaje == error && ui.get_mensaje_problema() && !escrito,
            "combinación inválida",
            &format!(
                "[{}] {ri}/{v1}/{v2}/{rr}: \"{mensaje}\"{}",
                m.join(","),
                if escrito {
                    " y escribió el archivo"
                } else {
                    ""
                }
            ),
        );
    }

    poner(
        i,
        &INVESTIGADORES_ESPERADOS,
        "kimi",
        "qwen",
        "deepseek",
        "kimi",
    );
    ui.invoke_guardar();
    esperar(50).await;
    let contenido = std::fs::read_to_string(seleccion(i)).ok();
    let c: Vec<&str> = i.conocidos.iter().map(String::as_str).collect();
    let leidos = ronda::leer_seleccion(contenido.as_deref(), &c);
    let roles = ronda::leer_roles(contenido.as_deref(), &c);
    let investigadores = ronda::leer_investigadores(contenido.as_deref(), &c, &roles);
    let cargados = ronda::consejo(&c, &INVESTIGADORES_ESPERADOS, &roles);
    let mensaje = ui.get_mensaje();
    a.anotar(
        leidos.as_ref() == Some(&cargados)
            && investigadores == INVESTIGADORES_ESPERADOS
            && roles == RolesElegidos::new("kimi", "qwen", "deepseek", "kimi")
            && mensaje == "Guardado.",
        "combinación válida",
        &format!(
            "\"{mensaje}\"; archivo: {}",
            contenido
                .as_deref()
                .map_or("no existe".into(), |t| t.replace('\n', " "))
        ),
    );
    a.anotar(ui.get_paso_guia() == 2, "paso 2", &ui.get_texto_paso_guia());

    let con_sesion = entrar_y_esperar(i, "chatgpt").await;
    a.anotar(
        con_sesion == "Sesión abierta",
        "sesión deducida, con compositor",
        &con_sesion,
    );
    ui.invoke_volver();
    let sin_sesion = entrar_y_esperar(i, "claude").await;
    a.anotar(
        sin_sesion.starts_with("Sin sesión"),
        "sesión deducida, sin compositor",
        &sin_sesion,
    );
    ui.invoke_volver();

    // Una ronda en el registro, para que el arranque siguiente la restaure.
    let pool = investigadores;
    let mut puerta = Puerta::new(
        i.datos.clone(),
        Box::new(crate::nuevo_id),
        Box::new(SystemTime::now),
        leidos.unwrap_or_default(),
        roles,
        pool,
    );
    puerta
        .abrir_ronda("Pregunta de prueba de T19")
        .map_err(|e| format!("no se pudo sembrar la ronda: {e}"))?;
    drop(puerta);

    ui.invoke_empezar();
    esperar(200).await;
    // En la clase compacta (el teléfono) no hay riel: se navega con el botón Menú, que abre el cajón (D3).
    let compacta = ui.get_compacta();
    let navegacion = compacta || ui.get_riel_visible();
    a.anotar(
        ui.get_seccion() == "ronda" && !ui.get_primer_arranque() && navegacion,
        "fin de la guía",
        &format!(
            "la Ronda queda a la vista, con {}",
            if compacta {
                "el botón del cajón"
            } else {
                "el riel"
            }
        ),
    );
    comprobar_enfasis(a, i);
    comprobar_ronda(
        a,
        i,
        "ronda con el consejo recién guardado",
        &INVESTIGADORES_ESPERADOS,
    );

    // IFZ-014: la ronda sembrada aparece en el historial, sin informe.
    ui.invoke_ir(SharedString::from("historial"));
    hasta(10, || ui.get_anteriores().row_count() > 0).await;
    let filas: Vec<_> = ui.get_anteriores().iter().collect();
    let pregunta = filas
        .first()
        .map(|f| f.pregunta.to_string())
        .unwrap_or_default();
    let detalle = filas
        .first()
        .map(|f| f.detalle.to_string())
        .unwrap_or_default();
    a.anotar(
        filas.len() == 1
            && pregunta == "Pregunta de prueba de T19"
            && detalle.ends_with(" · llegó a Investigación · sin informe"),
        "historial con la ronda sembrada",
        &format!("{} filas; \"{pregunta}\", \"{detalle}\"", filas.len()),
    );
    ui.invoke_ir(SharedString::from("ronda"));
    // Para la fase 2: unas preferencias con un tamaño que no es un número (T24: la app no arrancaba).
    std::fs::write(
        i.datos.join(ajustes::ARCHIVO_APARIENCIA),
        "{\"tema\":\"oscuro\",\"texto\":\"abc\"}",
    )
    .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- fase 2

async fn fase2(a: &mut Anotador, i: &Rc<Interfaz>) -> Result<(), String> {
    let ui = &i.ui;
    a.anotar(
        !ui.get_primer_arranque() && ui.get_seccion() == "ronda",
        "reabrir",
        "con archivo de selección arranca en la Ronda, sin la guía",
    );
    let tema = opcion(ui.get_nombres_tema(), ui.get_idx_tema());
    let tamano = opcion(ui.get_nombres_tamano(), ui.get_idx_tamano());
    a.anotar(
        tema == "Oscuro" && tamano == "El del sistema",
        "un tamaño ilegible: el del sistema, y el tema se conserva",
        &format!("tema «{tema}», texto «{tamano}»"),
    );
    comprobar_ronda(
        a,
        i,
        "el consejo guardado se aplica al reabrir",
        &INVESTIGADORES_ESPERADOS,
    );
    hasta(10, || ui.get_paso_texto() == "Capturar todos (0)").await;
    let titulo = ui.get_barra_titulo();
    let paso = ui.get_paso_texto();
    a.anotar(
        titulo == "Investigación · 2 de 7" && paso == "Capturar todos (0)",
        "ronda activa restaurada",
        &format!("\"{titulo}\", \"{paso}\""),
    );

    ui.invoke_ir(SharedString::from("ajustes"));
    esperar(50).await;
    let investigadores = i.investigadores_elegidos();
    let nombre = |idx: i32| opcion(ui.get_nombres(), idx);
    let (ri, v1, v2, rr) = (
        nombre(ui.get_idx_integrador()),
        nombre(ui.get_idx_verificador1()),
        nombre(ui.get_idx_verificador2()),
        nombre(ui.get_idx_redactor()),
    );
    a.anotar(
        ui.get_seccion() == "ajustes"
            && investigadores == INVESTIGADORES_ESPERADOS
            && ri == "Kimi"
            && v1 == "Qwen"
            && v2 == "DeepSeek"
            && rr == "Kimi",
        "ajustes con lo guardado",
        &format!("[{}] {ri}/{v1}/{v2}/{rr}", investigadores.join(",")),
    );
    let ruta = ui.get_ruta_datos();
    a.anotar(
        ui.get_seccion() == "ajustes" && ruta == i.datos.display().to_string(),
        "carpeta de datos",
        &ruta,
    );

    let sin_grok: Vec<&str> = INVESTIGADORES_ESPERADOS
        .iter()
        .copied()
        .filter(|id| *id != "grok")
        .collect();
    i.poner_investigadores(&sin_grok);
    ui.invoke_guardar();
    esperar(50).await;
    let mensaje = ui.get_mensaje();
    a.anotar(mensaje == ajustes::GUARDADO, "cambio guardado", &mensaje);

    // PART-055 (AC5): Muse es de clase investigador: no se ofrece de integrador, verificador ni redactor.
    let muse_de_operador = indice(i, "muse") >= 0 || ui.get_nombres().iter().any(|n| n == "Muse");
    let muse_investiga = ui.get_nombres_investigador().iter().any(|n| n == "Muse");
    a.anotar(
        !muse_de_operador && muse_investiga,
        "Muse se ofrece de investigador y no de operador",
        &format!("de operador {muse_de_operador}; de investigador {muse_investiga}"),
    );

    // D25: un cambio de apariencia se guarda y avisa; el tema no cambia antes de reabrir.
    let antes = ui.get_oscuro_aplicado();
    ui.set_idx_tema(1);
    ui.invoke_apariencia_elegida();
    esperar(50).await;
    let aviso = ui.get_mensaje_apariencia();
    let despues = ui.get_oscuro_aplicado();
    a.anotar(
        aviso == ajustes::GUARDADO && antes && despues,
        "un cambio de apariencia no se aplica antes de reabrir",
        &format!("\"{aviso}\"; oscuro antes {antes}, después {despues}"),
    );

    ui.invoke_ir(SharedString::from("ronda"));
    esperar(50).await;
    comprobar_ronda(
        a,
        i,
        "el cambio no se aplica antes de reabrir",
        &INVESTIGADORES_ESPERADOS,
    );
    // Para la fase 3: un archivo con el tema y sin el tamaño; el tema se conserva.
    std::fs::write(
        i.datos.join(ajustes::ARCHIVO_APARIENCIA),
        "{\"tema\":\"oscuro\"}",
    )
    .map_err(|e| e.to_string())?;
    arrastrar_una_fila(a, i).await;
    Ok(())
}

/// PART-059 (AC5): arrastra la primera fila de los investigadores una fila hacia abajo con el puntero de Slint; un
/// clic corto, aunque el puntero se corra 3 px, selecciona. El orden queda en apariencia.json sin tocar el tema; la
/// fase 3 lo comprueba al reabrir.
async fn arrastrar_una_fila(a: &mut Anotador, i: &Rc<Interfaz>) {
    let ui = &i.ui;
    let w = ui.window();
    let x = ui.get_filas_x() + 40.0;
    let y = ui.get_filas_y() + 24.0;
    let en = |y: f32| slint::LogicalPosition::new(x, y);
    let izquierdo = PointerEventButton::Left;
    let investigadores = |i: &Interfaz| -> Vec<String> {
        i.filas
            .iter()
            .filter(|f| !f.rol)
            .map(|f| f.id.to_string())
            .collect()
    };
    let actual = |i: &Interfaz| {
        i.filas
            .iter()
            .find(|f| f.actual)
            .map(|f| f.id.to_string())
            .unwrap_or_default()
    };
    let antes = investigadores(i);
    let actual_antes = actual(i);
    w.dispatch_event(WindowEvent::PointerMoved { position: en(y) });
    w.dispatch_event(WindowEvent::PointerPressed {
        position: en(y),
        button: izquierdo,
    });
    w.dispatch_event(WindowEvent::PointerMoved {
        position: en(y + 10.0),
    });
    w.dispatch_event(WindowEvent::PointerMoved {
        position: en(y + 50.0),
    });
    w.dispatch_event(WindowEvent::PointerReleased {
        position: en(y + 50.0),
        button: izquierdo,
    });
    esperar(200).await;
    let despues = investigadores(i);
    let actual_despues = actual(i);
    let archivo =
        std::fs::read_to_string(i.datos.join(ajustes::ARCHIVO_APARIENCIA)).unwrap_or_default();
    let mut esperado = antes.clone();
    esperado.swap(0, 1);
    a.anotar(
        despues == esperado
            && actual_despues == actual_antes
            && archivo.starts_with(&format!(
                r#"{{"tema":"oscuro","orden":["{}","{}","#,
                esperado[0], esperado[1]
            )),
        "arrastrar una fila la mueve y guarda el orden",
        &format!(
            "antes [{}], después [{}]; al frente «{actual_antes}» y después «{actual_despues}»; apariencia.json {archivo}",
            antes.join(","),
            despues.join(",")
        ),
    );
    // Una fila que no está al frente: así el clic tiene algo que cambiar.
    let k = usize::from(despues.first() == Some(&actual_despues));
    let objetivo = despues.get(k).cloned().unwrap_or_default();
    let yk = y + 50.0 * k as f32;
    w.dispatch_event(WindowEvent::PointerMoved { position: en(yk) });
    w.dispatch_event(WindowEvent::PointerPressed {
        position: en(yk),
        button: izquierdo,
    });
    w.dispatch_event(WindowEvent::PointerMoved {
        position: en(yk + 3.0),
    });
    w.dispatch_event(WindowEvent::PointerReleased {
        position: en(yk + 3.0),
        button: izquierdo,
    });
    hasta(10, || actual(i) == objetivo).await;
    a.anotar(
        actual(i) == objetivo && investigadores(i) == esperado,
        "un clic corto en una fila la selecciona",
        &format!(
            "al frente «{}», se esperaba «{objetivo}»; filas [{}]",
            actual(i),
            investigadores(i).join(",")
        ),
    );
}

// ---------------------------------------------------------------- fase 3

async fn fase3(a: &mut Anotador, i: &Rc<Interfaz>) -> Result<(), String> {
    let ui = &i.ui;
    let sin_grok: Vec<&str> = INVESTIGADORES_ESPERADOS
        .iter()
        .copied()
        .filter(|id| *id != "grok")
        .collect();
    // PART-059 (AC5): la fase 2 arrastró Gemini debajo de ChatGPT; el orden vale al reabrir.
    let mut en_su_orden = sin_grok.clone();
    en_su_orden.swap(0, 1);
    comprobar_ronda(a, i, "el cambio se aplica al reabrir", &en_su_orden);
    let investigadores: Vec<String> = i
        .filas
        .iter()
        .filter(|f| !f.rol)
        .map(|f| f.id.to_string())
        .collect();
    a.anotar(
        investigadores == en_su_orden,
        "el orden arrastrado vale al reabrir",
        &investigadores.join(","),
    );
    let tema = opcion(ui.get_nombres_tema(), ui.get_idx_tema());
    let tamano = opcion(ui.get_nombres_tamano(), ui.get_idx_tamano());
    a.anotar(
        tema == "Oscuro" && tamano == "El del sistema",
        "preferencias sin el tamaño: el tema se conserva",
        &format!("tema «{tema}», texto «{tamano}»"),
    );
    let oscuro = ui.get_oscuro_aplicado();
    a.anotar(
        oscuro,
        "el tema guardado se aplica al reabrir",
        &format!("oscuro: {oscuro}"),
    );

    // D26: el contenido llena la ventana en las dos clases anchas, sin banda vacía abajo ni a la derecha.
    for (w, h) in [(1280.0, 800.0), (1000.0, 700.0)] {
        ui.window().set_size(slint::LogicalSize::new(w, h));
        esperar(300).await;
        let (aw, ah) = (ui.get_ancho_contenido(), ui.get_alto_contenido());
        let riel = if ui.get_riel_visible() { 128.0 } else { 0.0 };
        a.anotar(
            (aw + riel - w).abs() < 1.0 && (ah - h).abs() < 1.0,
            "el contenido llena la ventana",
            &format!("ventana {w}x{h}: contenido {aw}x{ah}, riel {riel}"),
        );
    }

    // E9: la barra de versión nueva mide lo de su botón más un poco de aire (antes sumaba 64 px por el botón de 48).
    ui.window().set_size(slint::LogicalSize::new(1280.0, 800.0));
    esperar(300).await;
    let sin_barra = ui.get_area_alto();
    ui.set_aviso_texto(SharedString::from(nucleo::actualizacion::aviso(
        "0.2.7", "0.2.1",
    )));
    ui.set_aviso_boton(SharedString::from(nucleo::actualizacion::BOTON_ACTUALIZAR));
    ui.set_aviso_visible(true);
    esperar(300).await;
    let barra = sin_barra - ui.get_area_alto();
    ui.set_aviso_visible(false);
    a.anotar(
        barra > 0.0 && barra <= 48.0,
        "la barra de versión nueva no pasa de 48 px",
        &format!("alto de la barra: {barra} px"),
    );

    // PART-027 (E6): la ventana de «Buscar actualizaciones» abre con el foco en «Más tarde», Esc la cierra sin
    // instalar y «Actualizar ahora» es solo del botón. El texto nombra lo que se pierde.
    i.dialogo_version_nueva("0.2.99");
    esperar(100).await;
    // PART-028 (C6): los textos van literales, no por sus constantes: si alguien las cambia, la prueba lo dice.
    let actual = env!("CARGO_PKG_VERSION");
    let cuerpo = format!(
        "Hay una versión nueva (0.2.99); tienes la {actual}. Al actualizar, la app se cierra y se vuelve a abrir. Lo que ya capturaste queda guardado; se pierde la pregunta que hayas escrito sin pegar y la respuesta que un panel siga generando sin capturar. Si un panel está respondiendo, espera, captura y actualiza después."
    );
    let abierta = ui.get_capa_abierta()
        && ui.get_dialogo_titulo() == "Hay una versión nueva"
        && ui.get_dialogo_aceptar_texto() == "Actualizar ahora"
        && ui.get_dialogo_cancelar_texto() == "Más tarde"
        && ui.get_dialogo_foco_en_cancelar()
        && ui.get_dialogo_texto() == cuerpo.as_str();
    let esc: SharedString = Key::Escape.into();
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: esc.clone() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: esc });
    esperar(100).await;
    a.anotar(
        abierta
            && !ui.get_capa_abierta()
            && !ui.get_aviso_visible()
            && ui.get_aviso_progreso() < 0.0,
        "la ventana de versión nueva: foco en Más tarde y Esc no instala",
        &format!(
            "abierta con sus textos: {abierta}; sigue abierta tras Esc: {}; descargando: {}",
            ui.get_capa_abierta(),
            ui.get_aviso_visible()
        ),
    );

    // PART-028 (C6, hallazgo 4): con otro diálogo abierto la versión nueva no pisa la ventana: se ofrece en el
    // aviso de arriba, con «Actualizar», sin descargar nada. Esc cierra el diálogo que estaba y no instala.
    i.dialogo_version_nueva("0.2.99");
    esperar(100).await;
    i.dialogo_version_nueva("0.2.98");
    esperar(100).await;
    let ofrecida = ui.get_dialogo_titulo() == "Hay una versión nueva"
        && ui.get_aviso_visible()
        && ui.get_aviso_boton() == "Actualizar"
        && ui.get_aviso_progreso() < 0.0
        && ui.get_aviso_texto()
            == format!(
                "Hay una versión nueva (0.2.98); tienes la {actual}. Lo capturado queda guardado; antes de actualizar, captura lo que un panel siga generando."
            )
            .as_str();
    let esc: SharedString = Key::Escape.into();
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: esc.clone() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: esc });
    esperar(100).await;
    let sin_instalar = !ui.get_capa_abierta() && ui.get_aviso_progreso() < 0.0;
    ui.set_aviso_visible(false);
    ui.set_aviso_texto(SharedString::new());
    ui.set_aviso_boton(SharedString::new());
    ui.set_aviso_nueva(SharedString::new());
    a.anotar(
        ofrecida && sin_instalar,
        "con otro diálogo abierto, la versión nueva se ofrece arriba y no instala",
        &format!("ofrecida en el aviso: {ofrecida}; sin instalar tras Esc: {sin_instalar}"),
    );

    // D27, A3: el asa no deja el panel por debajo de su alto mínimo; con lugar de sobra, el tope es 600.
    for (h, tope) in [(600.0, false), (1400.0, true)] {
        ui.window().set_size(slint::LogicalSize::new(1280.0, h));
        ui.set_etapa_pregunta(true);
        ui.set_alto_pregunta(96.0);
        esperar(100).await;
        let m = ui.invoke_maximo_del_asa();
        let resta = ui.get_area_alto() - (m - 96.0);
        let ok = if tope {
            (m - 600.0).abs() < 0.5
        } else {
            m < 600.0 && (resta - crate::ventana::ALTO_MINIMO_PANEL).abs() < 1.0
        };
        a.anotar(
            ok,
            "el asa respeta el alto mínimo del panel",
            &format!("ventana 1280x{h}: máximo {m}, al panel le quedarían {resta}"),
        );
    }

    // IFZ-013: en la clase compacta no hay riel; el cajón aparta la página y se cierra al elegir.
    hasta(30, || i.panel_visible().is_some()).await;
    ui.window().set_size(slint::LogicalSize::new(500.0, 800.0));
    hasta(5, || ui.get_compacta()).await;
    let sin_riel = ui.get_compacta() && !ui.get_riel_visible();
    ui.set_cajon_abierto(true);
    esperar(200).await;
    let apartada = i.panel_visible().is_some_and(|p| p.real_rect().0 < 0);
    ui.invoke_ir(SharedString::from("historial"));
    esperar(50).await;
    a.anotar(
        sin_riel && apartada && !ui.get_cajon_abierto() && ui.get_seccion() == "historial",
        "cajón en la clase compacta",
        &format!(
            "compacta sin riel: {sin_riel}; página apartada: {apartada}; cajón abierto: {}; sección: {}",
            ui.get_cajon_abierto(),
            ui.get_seccion()
        ),
    );

    // PART-028 (C3, hallazgo 6): «Buscando actualizaciones…» no se queda pegado. Una búsqueda que no vuelve
    // (hilo colgado, red sin respuesta) pasa, al vencer el techo, a la falla; y cuando el hilo por fin
    // termine, su resultado tardío no pisa esa línea.
    let sin_revision =
        "No se pudo revisar si hay una versión nueva. Revisa tu conexión e inténtalo otra vez.";
    ui.set_busqueda_estado(SharedString::new());
    crate::actualizador::buscar_con(ui, Duration::from_millis(300), || {
        std::thread::sleep(Duration::from_millis(1500));
        nucleo::actualizacion::Busqueda::AlDia
    });
    let buscando = ui.get_busqueda_estado() == "Buscando actualizaciones…";
    esperar(800).await;
    let vencida = ui.get_busqueda_estado() == sin_revision;
    esperar(1500).await;
    let tardia = ui.get_busqueda_estado() == sin_revision;
    a.anotar(
        buscando && vencida && tardia,
        "Buscar actualizaciones no se queda en «Buscando…»",
        &format!(
            "buscando: {buscando}; a los 800 ms dice la falla: {vencida}; el resultado tardío no la pisa: {tardia}; línea: «{}»",
            ui.get_busqueda_estado()
        ),
    );

    // PART-028 (C4, hallazgo 7): la línea de estado se limpia al salir de Ayuda.
    ui.invoke_ir(SharedString::from("ayuda"));
    ui.set_busqueda_estado(SharedString::from("Tienes la última versión (0.2.5)."));
    ui.invoke_ir(SharedString::from("ajustes"));
    esperar(50).await;
    let limpia = ui.get_busqueda_estado().is_empty();
    // Una búsqueda en curso al salir de Ayuda tampoco pinta su resultado cuando llega tarde.
    ui.invoke_ir(SharedString::from("ayuda"));
    crate::actualizador::buscar_con(ui, Duration::from_secs(30), || {
        std::thread::sleep(Duration::from_millis(500));
        nucleo::actualizacion::Busqueda::AlDia
    });
    ui.invoke_ir(SharedString::from("ajustes"));
    esperar(1200).await;
    let tarde_limpia = ui.get_busqueda_estado().is_empty();
    ui.invoke_ir(SharedString::from("ayuda"));
    esperar(50).await;
    a.anotar(
        limpia && tarde_limpia && ui.get_busqueda_estado().is_empty(),
        "la línea de Buscar actualizaciones se limpia al salir de Ayuda",
        &format!(
            "tras salir: «{}»; resultado tardío no la pisa: {tarde_limpia}; al volver: «{}»",
            if limpia { "" } else { "con texto" },
            ui.get_busqueda_estado()
        ),
    );
    // PART-037 (B3): en Ayuda los créditos de terceros quedan plegados detrás de un botón, y se pliegan al salir.
    let w = crate::lector::hwnd_de(ui.window()).ok_or("sin el HWND de la ventana")?;
    let nombres = |w: isize| {
        let h = crate::lector::en_hilo(w, |u| {
            Ok(u.nodos()?.into_iter().map(|n| n.nombre).collect::<Vec<_>>())
        });
        async move {
            hasta(60, || h.is_finished()).await;
            if !h.is_finished() {
                return Vec::new();
            }
            h.join().ok().and_then(Result::ok).unwrap_or_default()
        }
    };
    // La lista de accesibilidad solo trae lo que cabe en la ventana: se alarga para ver Ayuda entera.
    ui.window()
        .set_size(slint::LogicalSize::new(1280.0, 4000.0));
    ui.invoke_ir(SharedString::from("ayuda"));
    esperar(500).await;
    let plegada = nombres(w).await;
    let tiene = |v: &[String], t: &str| v.iter().any(|n| n == t);
    a.anotar(
        tiene(&plegada, "Acerca de ChatCouncil")
            && tiene(&plegada, "Buscar actualizaciones")
            && tiene(&plegada, "Mostrar los créditos")
            && !tiene(&plegada, "Licencias de terceros"),
        "Ayuda abre con los créditos plegados",
        &format!("nodos: {plegada:?}"),
    );
    ui.set_creditos_abiertos(true);
    esperar(300).await;
    let abierta = nombres(w).await;
    a.anotar(
        tiene(&abierta, "Ocultar los créditos") && tiene(&abierta, "Licencias de terceros"),
        "«Mostrar los créditos» despliega las licencias",
        &format!("nodos: {abierta:?}"),
    );
    ui.invoke_ir(SharedString::from("ajustes"));
    ui.invoke_ir(SharedString::from("ayuda"));
    esperar(300).await;
    let vuelta = nombres(w).await;
    a.anotar(
        !ui.get_creditos_abiertos() && !tiene(&vuelta, "Licencias de terceros"),
        "al salir de Ayuda y volver, los créditos están plegados",
        &format!("creditos-abiertos: {}", ui.get_creditos_abiertos()),
    );

    // PART-039 (E, D61): en la vista ancha la página empieza a la altura de la lista, sin fila de cabecera encima.
    ui.window().set_size(slint::LogicalSize::new(1280.0, 800.0));
    ui.invoke_ir(SharedString::from("ronda"));
    let t_ronda = Instant::now();
    hasta(30, || i.panel_visible().is_some()).await;
    esperar(400).await;
    let (pagina_y, lista_y) = (ui.get_pagina_y(), ui.get_lista_y());
    a.anotar(
        i.panel_visible().is_some() && (pagina_y - lista_y).abs() <= 1.0,
        "la página empieza a la altura de la lista",
        &format!(
            "página en y {pagina_y}, lista en y {lista_y}, diferencia {} px",
            pagina_y - lista_y
        ),
    );

    // «Más…» y la acción del panel están en la fila de la guía; F4 y F5 llegan a «Más…» (enfocar("cabecera")).
    let id_visible = i
        .filas
        .iter()
        .find(|f| f.actual)
        .map(|f| f.id.to_string())
        .unwrap_or_default();
    // (El foco de F4 y F5 sobre «Más…» lo comprueba la prueba de la Ronda con teclas de verdad.)
    let titulo_fila = ui.get_cabecera_titulo().to_string();
    // PART-048 (E-5): si falta un nombre, lo que listó UIA y a los cuántos ms aparece; el error ya no se pierde.
    let buscado = format!("Más acciones del panel {titulo_fila}");
    let h = crate::lector::en_hilo(w, move |u| {
        let e = u.esperar_nodos(
            |v| v.iter().any(|n| n.nombre == buscado) && v.iter().any(|n| n.nombre == "Ronda"),
            t_ronda,
        )?;
        Ok((
            e.primeros.into_iter().map(|n| n.nombre).collect::<Vec<_>>(),
            e.medido,
        ))
    });
    hasta(60, || h.is_finished()).await;
    let leido_mas = if h.is_finished() {
        h.join()
            .unwrap_or_else(|_| Err("el hilo de UIA se cayó".into()))
    } else {
        Err("UIA no respondió en 60 s".into())
    };
    let error_mas = leido_mas.as_ref().err().cloned();
    let (mas, medido_mas) = leido_mas.unwrap_or_default();
    a.anotar(
        !titulo_fila.is_empty()
            && tiene(&mas, &format!("Más acciones del panel {titulo_fila}"))
            && tiene(&mas, "Ronda"),
        "«Más…» lleva el nombre del panel y está junto a «Ronda…» en la fila de la guía",
        // E-5: lo que leyó el lector y el título después de leerlo, para ver cuál de los dos cambió.
        &format!(
            "título «{titulo_fila}»; después «{}»; {} nombres; Ronda {}; {:?}; error {error_mas:?}{}",
            ui.get_cabecera_titulo(),
            mas.len(),
            tiene(&mas, "Ronda"),
            mas.iter()
                .filter(|n| n.starts_with("Más"))
                .collect::<Vec<_>>(),
            if medido_mas.is_empty() {
                String::new()
            } else {
                format!("; {medido_mas}")
            }
        ),
    );

    // El problema del panel se ve en la columna de la frase y desaparece cuando se vacía.
    let titulo = ui.get_cabecera_titulo().to_string();
    let con_problema = format!("{titulo}: no se pudo pegar");
    // El sondeo de la Ronda reescribe el problema cada 1,5 s: se reintenta hasta que una lectura lo alcance.
    let mut con = Vec::new();
    for _ in 0..8 {
        ui.set_cabecera_problema(SharedString::from("no se pudo pegar"));
        esperar(30).await;
        con = nombres(w).await;
        if tiene(&con, &con_problema) {
            break;
        }
    }
    ui.set_cabecera_problema(SharedString::new());
    esperar(100).await;
    let sin = nombres(w).await;
    a.anotar(
        !titulo.is_empty() && tiene(&con, &con_problema) && !tiene(&sin, &con_problema),
        "el problema del panel se ve en la columna de la frase y se va al vaciarse",
        &format!(
            "título «{titulo}»; con problema: {}; vacío: {}",
            tiene(&con, &con_problema),
            tiene(&sin, &con_problema)
        ),
    );

    // PART-040 (B): con el aviso del panel en cero, una y dos líneas, la página nativa queda sobre el área de la
    // interfaz (±1 px), también cuando el aviso cambia en el mismo panel.
    #[cfg(windows)]
    {
        let id = id_visible.clone();
        let escala = f64::from(ui.window().scale_factor());
        for (lineas, texto) in [
            (0, String::new()),
            (1, "no se pudo pegar".to_string()),
            (2, "x ".repeat(400)),
            (0, String::new()),
        ] {
            let mut resto = f64::MAX;
            let mut detalle = String::new();
            for _ in 0..12 {
                ui.set_cabecera_problema(SharedString::from(texto.as_str()));
                esperar(200).await;
                let (px, py, pw, ph) = (
                    f64::from(ui.get_area_x()) * escala,
                    f64::from(ui.get_area_y()) * escala,
                    f64::from(ui.get_area_ancho()) * escala,
                    f64::from(ui.get_area_alto()) * escala,
                );
                if let Some((_, (nx, ny, nw, nh))) = i.nativo_de(&id) {
                    let d = [
                        px - f64::from(nx),
                        py - f64::from(ny),
                        pw - f64::from(nw),
                        ph - f64::from(nh),
                    ]
                    .iter()
                    .fold(0.0_f64, |m, v| m.max(v.abs()));
                    detalle = format!(
                        "pagina ({px:.0},{py:.0},{pw:.0},{ph:.0}) nativa ({nx},{ny},{nw},{nh})"
                    );
                    resto = d;
                    if d <= 1.5 {
                        break;
                    }
                }
            }
            a.anotar(
                resto <= 1.5,
                &format!("la página nativa sigue al área con el aviso de {lineas} línea(s)"),
                &detalle,
            );
        }
        ui.set_cabecera_problema(SharedString::new());
    }

    // El zoom distinto de 100 % va en el estado de la fila del panel; en 100 % no.
    let estado_fila = |i: &Interfaz| {
        i.filas
            .iter()
            .find(|f| f.actual)
            .map(|f| f.estado.to_string())
            .unwrap_or_default()
    };
    // La página informa outerWidth / innerWidth: se fijan los dos y el sondeo de la Ronda (cada 1,5 s) lo lee.
    let con_ancho = async |afuera: i64, ve: &dyn Fn(&str) -> bool| {
        if let Some(p) = i.panel_de(&id_visible) {
            let js = format!(
                "window.__anchos ??= ['outerWidth', 'innerWidth'].map((k) => [k, Object.getOwnPropertyDescriptor(window, k)]); Object.defineProperty(window, 'outerWidth', {{ value: {afuera}, configurable: true }}); Object.defineProperty(window, 'innerWidth', {{ value: 100, configurable: true }}); 'ok'"
            );
            let _ = p.run_script(&js).await;
        }
        let mut estado = String::new();
        for _ in 0..50 {
            esperar(200).await;
            estado = estado_fila(i);
            if ve(&estado) {
                break;
            }
        }
        estado
    };
    let con_zoom = con_ancho(110, &|e| e.ends_with(" · Zoom 110 %")).await;
    let sin_zoom = con_ancho(100, &|e| !e.contains("Zoom")).await;
    if let Some(p) = i.panel_de(&id_visible) {
        let _ = p
            .run_script("window.__anchos.forEach(([k, d]) => Object.defineProperty(window, k, d)); delete window.__anchos; 'ok'")
            .await;
    }
    a.anotar(
        con_zoom.ends_with(" · Zoom 110 %") && !sin_zoom.contains("Zoom"),
        "el zoom distinto de 100 % se ve en el estado de la fila del panel",
        &format!("con 110: «{con_zoom}»; con 100: «{sin_zoom}»"),
    );
    Ok(())
}

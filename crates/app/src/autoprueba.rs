//! PRU-001: `-autoprueba RUTA`, con el formato de Autoprueba.cs de la Unity. Prueba lo que es de la app; lo que hacen
//! las páginas lo prueba el motor en crates/chatcog/tests/panels.rs. Todo en una carpeta temporal nueva (INV-PRU-001).

use std::path::Path;
use std::time::{Duration, Instant};

use chatcog::{Gateway, Text};

use crate::del_motor::EnTexto;
use crate::hilo::HiloNucleo;

/// La spec mínima que el script de página necesita para un textarea (la de Autoprueba.cs).
const SPEC_TEXTAREA: &str = r##"{"newConversationUrl":"https://chatcog.test/textarea.html","composer":{"selector":"#compositor","kind":"textarea"},"escritura":"insertText","assistantMessage":{"selector":".respuesta","pick":"last"},"completion":{"kind":"quiescence","quiescenceMs":10000},"version":1}"##;

#[derive(Default)]
pub struct Anotador {
    lineas: Vec<String>,
    pasadas: u32,
    total: u32,
}

impl Anotador {
    pub fn anotar(&mut self, ok: bool, nombre: &str, detalle: &str) {
        self.total += 1;
        if ok {
            self.pasadas += 1;
        }
        let marca = if ok { "OK" } else { "FALLA" };
        self.lineas.push(format!("{marca} {nombre}: {detalle}"));
    }

    /// Una línea que no es comprobación: el encabezado de la salida.
    pub fn linea(&mut self, texto: String) {
        self.lineas.push(texto);
    }

    /// INV-PRU-003: una medición se escribe pero no cuenta.
    pub fn medido(&mut self, texto: &str) {
        self.lineas.push(format!("MEDIDO {texto}"));
    }

    /// Un grupo que lanza queda como FALLA y los demás siguen.
    pub fn grupo(&mut self, nombre: &str, resultado: Result<(), String>) {
        if let Err(e) = resultado {
            self.anotar(false, nombre, &format!("se cortó con una excepción: {e}"));
        }
    }

    /// El texto del archivo de salida, con «Resultado: pasadas/total», y el código de salida.
    pub fn cerrar(mut self) -> (String, i32) {
        let codigo = if self.pasadas == self.total { 0 } else { 1 };
        self.lineas
            .push(format!("Resultado: {}/{}", self.pasadas, self.total));
        // Como File.WriteAllLines: cada línea con el salto del sistema.
        let salto = if cfg!(windows) { "\r\n" } else { "\n" };
        let mut texto = self.lineas.join(salto);
        texto.push_str(salto);
        (texto, codigo)
    }
}

pub async fn correr(ventana: &slint::Window, salida: &Path, arranque: Instant) -> i32 {
    let mut a = Anotador::default();
    a.lineas.push(format!(
        "Autoprueba del panel, {}, {}, {}",
        crate::ahora_local(),
        std::env::consts::OS,
        env!("CARGO_PKG_VERSION")
    ));
    let datos = std::env::temp_dir().join(format!(
        "cc-autoprueba-{}",
        crate::nuevo_id().replace('-', "")
    ));
    if let Err(e) = cuerpo(&mut a, ventana, &datos, arranque).await {
        a.anotar(
            false,
            "autoprueba",
            &format!("se cortó con una excepción: {e}"),
        );
    }
    // Revisión PART-011, hallazgo 10: la carpeta temporal no queda. Los paneles ya se soltaron con cuerpo;
    // el proceso del navegador tarda un poco en soltar sus archivos.
    let mut borrada = Err(String::new());
    for _ in 0..100 {
        borrada = std::fs::remove_dir_all(&datos).map_err(|e| e.to_string());
        if borrada.is_ok() || !datos.exists() {
            break;
        }
        let _ = chatcog::sleep(Duration::from_millis(100)).await;
    }
    a.anotar(
        !datos.exists(),
        "carpeta temporal borrada",
        &format!("{}: {borrada:?}", datos.display()),
    );
    let (texto, codigo) = a.cerrar();
    match std::fs::write(salida, texto) {
        Ok(()) => codigo,
        Err(e) => {
            eprintln!("No se pudo escribir {}: {e}", salida.display());
            1
        }
    }
}

async fn cuerpo(
    a: &mut Anotador,
    ventana: &slint::Window,
    datos: &Path,
    arranque: Instant,
) -> Result<(), String> {
    let paginas = crate::escribir_paginas_de_prueba(datos)?;
    let navegador = crate::navegador(datos, Some(paginas));
    crate::registrar_panicos(datos);
    let web = Gateway::new("");
    web.set_spec("prueba-a", SPEC_TEXTAREA);
    let carga = crate::con_ventana(|| {
        web.open(
            &navegador,
            &ventana.window_handle(),
            "prueba-a",
            "prueba-a",
            (0.0, 0.0, 800.0, 600.0),
        )
    })
    .await?;
    let panel = web.panel("prueba-a").ok_or("sin panel")?;
    let version = panel.browser_version().en_texto()?;
    a.anotar(true, "entorno", &format!("WebView2 {version}"));
    // ARR-006: la escala de la ventana de Slint es la que Windows da a su monitor; no se toca la configuración.
    let escala = ventana.scale_factor();
    let ppp = crate::ppp_de_la_ventana(ventana)?;
    a.anotar(
        (f64::from(escala) - f64::from(ppp) / 96.0).abs() < 0.001,
        "escala de la ventana",
        &format!("Slint {escala}, Windows {ppp} ppp"),
    );
    carga.await.en_texto()?;
    a.medido(&format!(
        "panel con su página {} ms después del arranque",
        arranque.elapsed().as_millis()
    ));
    // PART-044 (C5): las páginas de los paneles prefieren el esquema oscuro, sea cual sea el tema de Windows.
    let oscuro = panel
        .run_script("matchMedia('(prefers-color-scheme: dark)').matches")
        .await;
    a.anotar(
        oscuro.as_deref() == Ok("true"),
        "las páginas prefieren el esquema oscuro",
        &format!("{oscuro:?}"),
    );

    let r = motor(a, &web, f64::from(escala)).await;
    a.grupo("motor", r);
    let r = pdf(a, datos);
    a.grupo("pdf", r);
    let r = nucleo(a, datos).await;
    a.grupo("núcleo", r);
    Ok(())
}

/// ADR-0012: el motor, que no conoce Slint, trabaja dentro de su ventana y con su ejecutor.
async fn motor(a: &mut Anotador, web: &Gateway, escala: f64) -> Result<(), String> {
    let p = web.panel("prueba-a").ok_or("sin panel")?;
    p.set_rect(40.0, 20.0, 640.0, 480.0).en_texto()?;
    let esperado = [40.0, 20.0, 640.0, 480.0].map(|x| (x * escala).round() as i32);
    let r = p.real_rect();
    p.bring_to_front();
    let enfocado = p.focus();
    let limite = Instant::now() + Duration::from_secs(5);
    let mut tiene = String::new();
    while tiene != "true" && Instant::now() < limite {
        chatcog::sleep(Duration::from_millis(100))
            .await
            .en_texto()?;
        tiene = p.run_script("document.hasFocus()").await.en_texto()?;
    }
    let texto = Text::from("Pregunta con ñ\nen dos líneas");
    let pegado = web
        .paste(
            &[("prueba-a".into(), texto.clone())],
            Duration::from_secs(30),
        )
        .await
        .remove(0)
        .1;
    let leido = web.composer("prueba-a").await.en_texto()?;
    a.anotar(
        [r.0, r.1, r.2, r.3] == esperado
            && enfocado.is_ok()
            && tiene == "true"
            && pegado.is_ok()
            && leido == Some(texto),
        "el motor abre, ubica, enfoca y lee un panel dentro de la ventana de Slint",
        &format!(
            "mide {r:?} (se esperaba {esperado:?}), foco {enfocado:?} {tiene}, leyó {leido:?}"
        ),
    );
    Ok(())
}

/// PRU-005: el PDF del informe lo arma informe-pdf (en la Unity, ImprimirPdf del panel).
fn pdf(a: &mut Anotador, datos: &Path) -> Result<(), String> {
    let markdown = Text::from(
        "# Informe de prueba\n\nUn párrafo con ñ y acentos: áéíóú.\n\n- Un punto\n- Otro punto\n",
    );
    let ruta = datos.join("cc-autoprueba.pdf");
    std::fs::write(&ruta, informe_pdf::pdf_bytes(&markdown, "Autoprueba")?)
        .map_err(|e| e.to_string())?;
    let bytes = std::fs::read(&ruta).unwrap_or_default();
    let cabecera = String::from_utf8_lossy(&bytes[..bytes.len().min(5)]).into_owned();
    a.anotar(
        ruta.exists() && cabecera == "%PDF-" && bytes.len() > 1000,
        "PDF",
        &format!(
            "existe {}, cabecera \"{cabecera}\", {} bytes",
            ruta.exists(),
            bytes.len()
        ),
    );
    Ok(())
}

/// Una orden al núcleo, en su hilo, con su respuesta (ADR-0010, punto 2).
async fn nucleo(a: &mut Anotador, datos: &Path) -> Result<(), String> {
    let hilo = HiloNucleo::iniciar(datos.to_path_buf());
    let antes = Instant::now();
    let etapa = hilo
        .pedir(|p| {
            p.paso_siguiente()
                .map(|s| s.etapa)
                .map_err(|e| e.to_string())
        })
        .await??;
    let ida_y_vuelta = antes.elapsed();
    a.anotar(
        etapa == "pregunta",
        "orden al núcleo",
        &format!("paso siguiente: {etapa}"),
    );
    a.medido(&format!(
        "orden al núcleo de ida y vuelta: {} µs",
        ida_y_vuelta.as_micros()
    ));
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn un_grupo_que_lanza_queda_como_falla_y_los_demas_siguen() {
        let mut a = Anotador::default();
        a.grupo("panel", Err("se rompió".into()));
        a.anotar(true, "núcleo", "paso siguiente: pregunta");
        let (texto, codigo) = a.cerrar();
        let lineas: Vec<&str> = texto.lines().collect();
        assert_eq!(
            lineas,
            [
                "FALLA panel: se cortó con una excepción: se rompió",
                "OK núcleo: paso siguiente: pregunta",
                "Resultado: 1/2",
            ]
        );
        assert_eq!(codigo, 1);
    }

    #[test]
    fn una_medicion_nunca_cuenta_para_el_resultado() {
        // INV-PRU-003
        let mut a = Anotador::default();
        a.anotar(true, "entorno", "WebView2 1");
        a.medido("arranque hasta la ventana: 300 ms");
        let (texto, codigo) = a.cerrar();
        let lineas: Vec<&str> = texto.lines().collect();
        assert_eq!(
            lineas,
            [
                "OK entorno: WebView2 1",
                "MEDIDO arranque hasta la ventana: 300 ms",
                "Resultado: 1/1",
            ]
        );
        assert_eq!(codigo, 0);
    }
}

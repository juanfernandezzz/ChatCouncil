//! Roles y selección de proveedores (Roles.cs de la Unity) y la guía de cada etapa de la ronda:
//! RON-001 a RON-008, RON-012, RON-016, RON-017 e INV-RON-001 e INV-RON-002. La máquina de la ronda
//! (captura, paso siguiente y estado de cada panel) vive en la Puerta.

use crate::json::{self, Valor};
use crate::texto::Texto;

/// RON-001: los diez, en el orden de la configuración y del pool.
pub use crate::revision_pares::CONOCIDOS;

/// El archivo aparte en la carpeta de datos, nunca el registro.
pub const ARCHIVO_SELECCION: &str = "seleccion-proveedores.json";

pub const ERROR_POCOS_INVESTIGADORES: &str = "Elige al menos dos investigadores.";
pub const ERROR_VERIFICADORES_IGUALES: &str =
    "Los verificadores tienen que ser proveedores distintos.";
pub const ERROR_ROLES_IGUALES: &str =
    "El integrador y los verificadores tienen que ser proveedores distintos.";
pub const ERROR_REDACTOR_VERIFICADOR: &str =
    "El redactor y los verificadores tienen que ser proveedores distintos.";

/// RON-016 y RON-017: los diálogos de la interfaz, como textos del núcleo (E7 los muestra).
pub const DIALOGO_DECLARAR_TITULO: &str = "Declarar la pregunta de esta ronda";
pub const DIALOGO_DECLARAR_TEXTO: &str = "Las respuestas se capturaron sin pegar la pregunta con la app. Escribe la pregunta que hiciste: queda en el registro junto a la ronda, sin reescribirla.";
pub const DIALOGO_DECLARAR_BOTON: &str = "Declarar";
pub const DECLARADA_VACIA: &str = "La pregunta declarada no puede quedar vacía.";
pub const DECLARADA: &str = "Pregunta declarada.";
/// D29 (2): la pregunta ya está pegada en los paneles pero el registro no abrió la ronda.
pub fn ronda_no_abierta(e: &str) -> String {
    format!(
        "La pregunta quedó pegada en los paneles, pero no se pudo abrir la ronda: {e}. No la envíes todavía: vuelve a pegarla cuando esto se resuelva."
    )
}
/// Lo que devuelve el cierre del núcleo: los intentos sin anotar (si fallaron) y los pegados sin anotar.
pub type SinAnotar = (Option<String>, Vec<(String, String)>);
pub type CierreDelPegado = Result<SinAnotar, String>;

/// PART-037 (D1): el texto con que cierra «Pegar la pregunta». Si abrir la ronda falló, la ronda no se abrió; si
/// solo los intentos no se anotaron, la ronda sí está abierta y se sigue con lo demás.
pub fn cierre_del_pegado(hecho: &CierreDelPegado, ok: usize, n: usize) -> (String, bool) {
    let (mut dicho, mut problema) = match hecho {
        Err(e) => return (ronda_no_abierta(e), true),
        Ok(_) if ok == n => (
            format!(
                "Pegada en los {ok} paneles. Revísala y envíala con «Enviar a todos» o a mano."
            ),
            false,
        ),
        Ok(_) => (
            format!("Pegada en {ok} de {n}. Los que fallaron dicen qué hacer en su cabecera."),
            true,
        ),
    };
    if let Ok((intentos, fallos)) = hecho {
        if let Some(s) = pegado_sin_anotar(fallos) {
            dicho.push(' ');
            dicho.push_str(&s);
            problema = true;
        }
        if let Some(e) = intentos {
            dicho.push_str(&format!(
                " La ronda se abrió, pero los intentos de pegado no quedaron anotados en el registro: {e}."
            ));
            problema = true;
        }
    }
    (dicho, problema)
}
/// PART-036 (A5): la ronda sí se abrió y el pegado sí se hizo, pero el registro no anotó el pegado de esos paneles.
pub fn pegado_sin_anotar(fallos: &[(String, String)]) -> Option<String> {
    let (_, error) = fallos.first()?;
    let paneles: Vec<String> = fallos
        .iter()
        .map(|(id, _)| crate::dominio::nombre_proveedor(id))
        .collect();
    Some(format!(
        "Lo que se pegó en {} no quedó anotado en el registro: {error}. La ronda sí se abrió y el pegado sí se hizo.",
        lista_con_y(&paneles)
    ))
}
pub const DIALOGO_ABANDONAR_TITULO: &str = "Abandonar la ronda";
pub const DIALOGO_ABANDONAR_TEXTO: &str = "La ronda queda en el registro tal como está y vuelves a la etapa Pregunta. Si cierras la app antes de pegar la pregunta nueva, al abrirla vuelve esta ronda.";
pub const DIALOGO_ABANDONAR_BOTON: &str = "Abandonar la ronda";
pub const ABANDONADA: &str = "Ronda abandonada. Escribe la pregunta nueva.";

/// Quién integra, verifica (D62: dos; PART-056: más un tercero opcional) y redacta.
#[derive(Debug, Clone, PartialEq)]
pub struct RolesElegidos {
    pub integrador: String,
    pub verificador1: String,
    pub verificador2: String,
    /// PART-056 (AC1): «» es Ninguno.
    pub verificador3: String,
    pub redactor: String,
}

impl RolesElegidos {
    pub fn new(integrador: &str, verificador1: &str, verificador2: &str, redactor: &str) -> Self {
        RolesElegidos {
            integrador: integrador.into(),
            verificador1: verificador1.into(),
            verificador2: verificador2.into(),
            verificador3: String::new(),
            redactor: redactor.into(),
        }
    }

    /// PART-056 (AC1): con un tercer verificador («» es Ninguno).
    pub fn con_verificador3(mut self, verificador3: &str) -> Self {
        self.verificador3 = verificador3.into();
        self
    }

    /// RON-002 (PART-044, PART-056): Kimi integra; Qwen, DeepSeek y Perplexity verifican; GLM redacta.
    pub fn por_defecto() -> Self {
        Self::new("kimi", "qwen", "deepseek", "glm").con_verificador3(VERIFICADOR3_POR_DEFECTO)
    }

    /// Los verificadores, en orden: dos, o tres si hay un tercero.
    pub fn verificadores(&self) -> Vec<&str> {
        let mut v = vec![self.verificador1.as_str(), self.verificador2.as_str()];
        if !self.verificador3.is_empty() {
            v.push(&self.verificador3);
        }
        v
    }

    /// RON-008: los que trabajan en esa etapa de rol; ninguno en las de los investigadores.
    pub fn de_la_etapa(&self, etapa: &str) -> Vec<&str> {
        match etapa {
            "integracion" => vec![&self.integrador],
            "verificacion" => self.verificadores(),
            "redaccion" | "informe" => vec![&self.redactor],
            _ => Vec::new(),
        }
    }
}

fn campo<'a>(o: &'a [(Texto, Valor)], nombre: &str) -> Option<&'a Valor> {
    o.iter()
        .find(|(k, _)| k.como_str() == Some(nombre))
        .map(|(_, v)| v)
}

/// RON-005: los proveedores guardados, en el orden de `conocidos`; None si no hay archivo, es
/// ilegible o no queda ninguno: se cargan todos.
pub fn leer_seleccion(contenido: Option<&str>, conocidos: &[&str]) -> Option<Vec<String>> {
    let Some(Valor::Objeto(o)) = json::leer(contenido?) else {
        return None;
    };
    let Some(Valor::Lista(proveedores)) = campo(&o, "proveedores") else {
        return None;
    };
    let validos: Vec<String> = conocidos
        .iter()
        .filter(|id| {
            proveedores
                .iter()
                .any(|p| matches!(p, Valor::Texto(t) if t.como_str() == Some(**id)))
        })
        .map(|id| id.to_string())
        .collect();
    (!validos.is_empty()).then_some(validos)
}

/// RON-005: cada rol cae a su defecto si falta o no es conocido; si dos de integrador y
/// verificadores coinciden vuelven todos los defectos; un redactor ausente o igual a un verificador
/// pasa a ser el integrador. Un archivo anterior a D62 trae "verificador": es el 1.
pub fn leer_roles(contenido: Option<&str>, conocidos: &[&str]) -> RolesElegidos {
    leer_roles_con(contenido, conocidos, &[])
}

/// Como `leer_roles`, y además el integrador y el redactor pueden ser uno de los `solo_panel` (Muse): nunca un
/// verificador.
pub fn leer_roles_con(
    contenido: Option<&str>,
    conocidos: &[&str],
    solo_panel: &[&str],
) -> RolesElegidos {
    let mut defecto = RolesElegidos::por_defecto();
    // El tercero por defecto solo si su spec está en la ronda.
    if !conocidos.contains(&defecto.verificador3.as_str()) {
        defecto.verificador3.clear();
    }
    let Some(json) = contenido.and_then(json::leer) else {
        return defecto;
    };
    let o: &[(Texto, Valor)] = match &json {
        Valor::Nulo => return defecto,
        Valor::Objeto(o) => o,
        _ => &[],
    };
    let valido_en = |nombre: &str, por_defecto: &str, extra: &[&str]| match campo(o, nombre) {
        Some(Valor::Texto(t))
            if t.como_str()
                .is_some_and(|s| conocidos.contains(&s) || extra.contains(&s)) =>
        {
            t.para_mostrar().into_owned()
        }
        _ => por_defecto.to_string(),
    };
    let valido = |nombre: &str, por_defecto: &str| valido_en(nombre, por_defecto, &[]);
    // verificador1 ?? verificador de TypeScript: solo un null o un campo ausente pasan al viejo.
    let campo1 = match campo(o, "verificador1") {
        None | Some(Valor::Nulo) => "verificador",
        _ => "verificador1",
    };
    // Sin integrador guardado, el redactor que falte es el de defecto; con él, el redactor que falte es él (RON-005).
    let guardado = valido_en("integrador", "", solo_panel);
    let (integrador, sin_redactor) = if guardado.is_empty() {
        (defecto.integrador.clone(), defecto.redactor.clone())
    } else {
        (guardado.clone(), guardado)
    };
    let verificador1 = valido(campo1, &defecto.verificador1);
    let verificador2 = valido("verificador2", &defecto.verificador2);
    if integrador == verificador1 || integrador == verificador2 || verificador1 == verificador2 {
        return defecto;
    }
    // PART-056 (AC1): «» es Ninguno. Si falta o no se conoce, su defecto, salvo que choque con otro rol: un
    // archivo anterior con Perplexity de verificador conserva sus roles y queda sin tercero.
    let redactor = valido_en("redactor", &sin_redactor, solo_panel);
    let verificador3 = match campo(o, "verificador3") {
        Some(Valor::Texto(t)) if t.como_str() == Some("") => String::new(),
        _ => {
            let v = valido("verificador3", "");
            let choca =
                |x: &str| [&integrador, &verificador1, &verificador2].contains(&&x.to_string());
            if !v.is_empty() && choca(&v) {
                return defecto;
            }
            let d = defecto.verificador3.as_str();
            if !v.is_empty() {
                v
            } else if conocidos.contains(&d) && !choca(d) && d != redactor {
                d.to_string()
            } else {
                String::new()
            }
        }
    };
    let redactor = if [&verificador1, &verificador2, &verificador3].contains(&&redactor) {
        integrador.clone()
    } else {
        redactor
    };
    RolesElegidos {
        integrador,
        verificador1,
        verificador2,
        verificador3,
        redactor,
    }
}

/// PART-056 (AC1): el tercer verificador por defecto.
pub const VERIFICADOR3_POR_DEFECTO: &str = "perplexity";

/// RON-006: dónde viven los investigadores: como mucho siete (el esquema 7-1-2-1) y al menos dos.
pub const MAX_INVESTIGADORES: usize = 7;
pub const MIN_INVESTIGADORES: usize = 2;

/// RON-002: los siete investigadores por defecto, en su orden.
pub const INVESTIGADORES_POR_DEFECTO: [&str; MAX_INVESTIGADORES] = [
    "chatgpt", "gemini", "claude", "grok", "mistral", "muse", "minimax",
];

pub fn error_dos_lugares(id: &str) -> String {
    format!(
        "{} está en dos lugares. Un proveedor va en un solo lugar; solo el integrador y el redactor pueden ser el mismo.",
        crate::dominio::nombre_proveedor(id)
    )
}

fn operadores(roles: &RolesElegidos) -> Vec<&str> {
    let mut v = vec![roles.integrador.as_str()];
    v.extend(roles.verificadores());
    v.push(&roles.redactor);
    v
}

/// Los conocidos entre `ids`, en el orden de `ids`, sin repetidos ni operadores, hasta siete.
fn depurar<'a>(
    ids: impl Iterator<Item = &'a str>,
    conocidos: &[&str],
    roles: &RolesElegidos,
) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for id in ids {
        if conocidos.contains(&id) && !operadores(roles).contains(&id) && !v.iter().any(|x| x == id)
        {
            v.push(id.to_string());
        }
    }
    v.truncate(MAX_INVESTIGADORES);
    v
}

/// RON-002: los de defecto que se conocen y no son operadores con estos roles.
pub fn investigadores_por_defecto(conocidos: &[&str], roles: &RolesElegidos) -> Vec<String> {
    depurar(INVESTIGADORES_POR_DEFECTO.into_iter(), conocidos, roles)
}

/// RON-005: "investigadores" en su orden. Un archivo sin esa lista (anterior a PART-044) da los proveedores
/// marcados, sin los operadores. Con menos de dos, o sin archivo legible, los de defecto.
pub fn leer_investigadores(
    contenido: Option<&str>,
    conocidos: &[&str],
    roles: &RolesElegidos,
) -> Vec<String> {
    let guardados = match contenido.and_then(json::leer) {
        Some(Valor::Objeto(o)) => match campo(&o, "investigadores") {
            Some(Valor::Lista(l)) => Some(depurar(
                l.iter().filter_map(|v| match v {
                    Valor::Texto(t) => t.como_str(),
                    _ => None,
                }),
                conocidos,
                roles,
            )),
            _ => None,
        },
        _ => None,
    };
    let v = guardados.unwrap_or_else(|| {
        let marcados = leer_seleccion(contenido, conocidos).unwrap_or_default();
        depurar(marcados.iter().map(String::as_str), conocidos, roles)
    });
    if v.len() < MIN_INVESTIGADORES {
        investigadores_por_defecto(conocidos, roles)
    } else {
        v
    }
}

/// Los que se cargan: los investigadores y los operadores, en el orden de los conocidos.
pub fn consejo(conocidos: &[&str], investigadores: &[&str], roles: &RolesElegidos) -> Vec<String> {
    conocidos
        .iter()
        .filter(|c| investigadores.contains(c) || operadores(roles).contains(c))
        .map(|c| c.to_string())
        .collect()
}

/// PART-055 (AC5): un operador entre los investigadores o un investigador en un rol, según su clase en las specs.
pub fn fuera_de_clase(
    investigadores: &[&str],
    roles: &RolesElegidos,
    investigan: &[&str],
    operan: &[&str],
) -> Option<String> {
    let nombre = crate::dominio::nombre_proveedor;
    investigadores
        .iter()
        .find(|id| operan.contains(id))
        .map(|id| format!("{} solo puede ser operador.", nombre(id)))
        .or_else(|| {
            operadores(roles)
                .into_iter()
                .find(|id| investigan.contains(id))
                .map(|id| format!("{} solo puede ser investigador.", nombre(id)))
        })
}

/// RON-006 e INV-RON-002: el error que impide guardar este consejo, o None.
pub fn validar_consejo(investigadores: &[&str], roles: &RolesElegidos) -> Option<String> {
    let v = roles.verificadores();
    let (i, r) = (roles.integrador.as_str(), roles.redactor.as_str());
    if investigadores.len() < MIN_INVESTIGADORES {
        Some(ERROR_POCOS_INVESTIGADORES.into())
    } else if v.iter().enumerate().any(|(n, x)| v[..n].contains(x)) {
        Some(ERROR_VERIFICADORES_IGUALES.into())
    } else if v.contains(&i) {
        Some(ERROR_ROLES_IGUALES.into())
    } else if v.contains(&r) {
        Some(ERROR_REDACTOR_VERIFICADOR.into())
    } else {
        investigadores
            .iter()
            .enumerate()
            .find(|(n, id)| investigadores[..*n].contains(id) || operadores(roles).contains(id))
            .map(|(_, id)| error_dos_lugares(id))
    }
}

/// RON-007: el contenido del archivo de selección (sin escribirlo), con sangría de dos espacios y
/// LF como JSON.stringify(..., null, 2); o el error que impide guardarlo.
pub fn guardar(
    conocidos: &[&str],
    investigadores: &[&str],
    roles: &RolesElegidos,
    guardado_en: &str,
) -> Result<String, String> {
    guardar_con(conocidos, investigadores, roles, guardado_en, &[], &[])
}

/// Como `guardar`, con la clase de cada proveedor (PART-055): `investigan` solo investigan y `operan` solo operan.
pub fn guardar_con(
    conocidos: &[&str],
    investigadores: &[&str],
    roles: &RolesElegidos,
    guardado_en: &str,
    investigan: &[&str],
    operan: &[&str],
) -> Result<String, String> {
    let elegidos: Vec<&str> = investigadores
        .iter()
        .copied()
        .filter(|id| conocidos.contains(id))
        .collect();
    if let Some(e) = fuera_de_clase(&elegidos, roles, investigan, operan)
        .or_else(|| validar_consejo(&elegidos, roles))
    {
        return Err(e);
    }
    let cadena = |s: &str| {
        let mut b = Vec::new();
        json::escapar(&Texto::from(s), &mut b);
        String::from_utf8(b).expect("escapar deja UTF-8 si la entrada lo es")
    };
    let lista = |ids: &mut dyn Iterator<Item = &str>| {
        ids.map(|c| format!("    {}", cadena(c)))
            .collect::<Vec<_>>()
            .join(",\n")
    };
    // "proveedores" sigue en el archivo: es lo que se carga y lo que lee una versión anterior.
    let proveedores = consejo(conocidos, &elegidos, roles);
    Ok(format!(
        "{{\n  \"proveedores\": [\n{}\n  ],\n  \"investigadores\": [\n{}\n  ],\n  \"integrador\": {},\n  \"verificador1\": {},\n  \"verificador2\": {},\n  \"verificador3\": {},\n  \"redactor\": {},\n  \"guardadoEn\": {}\n}}",
        lista(&mut proveedores.iter().map(String::as_str)),
        lista(&mut elegidos.iter().copied()),
        cadena(&roles.integrador),
        cadena(&roles.verificador1),
        cadena(&roles.verificador2),
        cadena(&roles.verificador3),
        cadena(&roles.redactor),
        cadena(guardado_en)
    ))
}

/// RON-003 e INV-RON-001: todos, en su orden, menos los roles.
pub fn pool_de_investigadores(todos: &[&str], roles: &RolesElegidos) -> Vec<String> {
    todos
        .iter()
        .filter(|id| {
            **id != roles.integrador
                && !roles.verificadores().contains(id)
                && **id != roles.redactor
        })
        .map(|id| id.to_string())
        .collect()
}

/// RON-012: el recordatorio literal de cada etapa.
pub fn recordatorio(etapa: &str) -> &'static str {
    match etapa {
        "pregunta" => {
            "Escribe la pregunta. La app la pega en cada panel; la revisas y la envías con «Enviar a todos» o a mano."
        }
        "investigacion" => {
            "En cada panel, activa la búsqueda web o la investigación profunda del proveedor, revisa y envía. Antes de capturar, abre el panel de fuentes."
        }
        "revision-pares" => {
            "En cada panel, activa la búsqueda web y el razonamiento: la revisión de pares comprueba lo que afirman las respuestas. Revisa el prompt y envíalo. Si va con archivo, comprueba que quedó adjunto."
        }
        "integracion" => {
            "En el panel del integrador, activa el razonamiento, sin búsqueda web. Revisa el prompt y envíalo."
        }
        "verificacion" => {
            "En el panel de cada verificador, activa la búsqueda web y el razonamiento, no la investigación profunda (devuelve un informe, no las líneas que pide el prompt); revisa y envía."
        }
        "redaccion" => {
            "En el panel del redactor, activa el razonamiento, sin búsqueda web. Comprueba que el archivo quedó adjunto y envía."
        }
        "informe" => "La carpeta del informe se abre al terminar.",
        _ => panic!("etapa desconocida: {etapa}"),
    }
}

/// RON-016 (el diálogo «Declarar la pregunta» de PantallaRonda): una pregunta en blanco no se
/// escribe. Devuelve el mensaje de la interfaz; Err si es el de error.
pub fn declarar(
    puerta: &mut crate::puerta::Puerta,
    texto: &Texto,
) -> std::io::Result<Result<&'static str, &'static str>> {
    // string.IsNullOrWhiteSpace: un surrogate suelto no es blanco.
    if texto
        .puntos()
        .all(|c| char::from_u32(c).is_some_and(char::is_whitespace))
    {
        return Ok(Err(DECLARADA_VACIA));
    }
    puerta.declarar_pregunta(texto.clone())?;
    Ok(Ok(DECLARADA))
}

/// Las siete etapas, en orden, y su nombre a la vista (PantallaRonda.cs:31).
pub const ETAPAS: [&str; 7] = [
    "pregunta",
    "investigacion",
    "revision-pares",
    "integracion",
    "verificacion",
    "redaccion",
    "informe",
];
pub const NOMBRES_ETAPA: [&str; 7] = [
    "Pregunta",
    "Investigación",
    "Revisión de pares",
    "Integración",
    "Verificación",
    "Redacción",
    "Informe",
];

/// «a, b y c»: los nombres con comas y «y» antes del último.
pub fn lista_con_y(v: &[String]) -> String {
    match v {
        [] => String::new(),
        [a] => a.clone(),
        [resto @ .., u] => format!("{} y {u}", resto.join(", ")),
    }
}

pub fn nombre_de_etapa(etapa: &str) -> &'static str {
    ETAPAS
        .iter()
        .position(|e| *e == etapa)
        .map_or("", |i| NOMBRES_ETAPA[i])
}

/// La barra de la Ronda: «{Etapa} · {n} de 7» (PantallaRonda.cs:437).
pub fn titulo_de_etapa(etapa: &str) -> String {
    let i = ETAPAS.iter().position(|e| *e == etapa);
    // La etapa sale de etapa_de_ronda, que solo da valores de ETAPAS; en compilación de prueba se exige.
    debug_assert!(i.is_some(), "etapa desconocida: {etapa}");
    let i = i.unwrap_or(0);
    format!("{} · {} de {}", NOMBRES_ETAPA[i], i + 1, ETAPAS.len())
}

/// Los roles de la ronda sin repetir proveedor (integrador, verificadores, redactor) y la función de
/// cada uno en su fila (PantallaRonda.cs:96 y 202-206).
pub fn funciones_de_roles(roles: &RolesElegidos) -> Vec<(String, &'static str)> {
    let mismo = roles.redactor == roles.integrador;
    let mut v: Vec<(String, &'static str)> = Vec::new();
    // Como el diccionario de la Unity: la última asignación gana y el orden es el de la primera.
    let mut poner = |id: &str, f: &'static str| match v.iter_mut().find(|(i, _)| i == id) {
        Some(x) => x.1 = f,
        None => v.push((id.to_string(), f)),
    };
    let integra = if mismo {
        "Integra y redacta"
    } else {
        "Integra"
    };
    poner(&roles.integrador, integra);
    for id in roles.verificadores() {
        poner(id, "Verifica");
    }
    poner(&roles.redactor, if mismo { integra } else { "Redacta" });
    v
}

/// IFZ-005: el símbolo de IconoEstado y la palabra de cada estado de `Puerta::estado_de_panel`.
pub fn icono_y_palabra(estado: &str) -> (&'static str, &'static str) {
    match estado {
        "por-pegar" => ("por-pegar", "Por pegar"),
        "pegado-falta-enviar" => ("falta-enviar", "Pegado, falta que envíes"),
        "respondiendo" => ("respondiendo", "Respondiendo"),
        "parece-terminado-observado" | "parece-terminado-deducido" => {
            ("terminado", "Parece terminado")
        }
        "capturado" => ("capturado", "Capturado"),
        "con-problema" => ("problema", "Con problema"),
        _ => ("", ""),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    // D29 (2): la pregunta quedó pegada pero no se pudo abrir la ronda.
    #[test]
    fn el_pegado_sin_anotar_nombra_los_paneles_y_el_primer_error() {
        assert_eq!(pegado_sin_anotar(&[]), None);
        let f = |id: &str, e: &str| (id.to_string(), e.to_string());
        assert_eq!(
            pegado_sin_anotar(&[
                f("gemini", "disco lleno"),
                f("claude", "otro"),
                f("kimi", "otro")
            ])
            .unwrap(),
            "Lo que se pegó en Gemini, Claude y Kimi no quedó anotado en el registro: disco lleno. La ronda sí se abrió y el pegado sí se hizo."
        );
    }

    // PART-037 (D1): si los intentos no quedan anotados con la ronda ya abierta, no se dice «ronda no abierta».
    #[test]
    fn cierre_del_pegado_con_intentos_sin_anotar_no_dice_ronda_no_abierta() {
        let hecho: CierreDelPegado = Ok((Some("disco lleno".into()), vec![]));
        let (dicho, problema) = cierre_del_pegado(&hecho, 7, 7);
        assert!(problema);
        assert!(!dicho.contains("no se pudo abrir la ronda"), "{dicho}");
        assert!(dicho.ends_with(
            "La ronda se abrió, pero los intentos de pegado no quedaron anotados en el registro: disco lleno."
        ), "{dicho}");
        let sin_ronda: CierreDelPegado = Err("x".into());
        assert_eq!(
            cierre_del_pegado(&sin_ronda, 7, 7),
            (ronda_no_abierta("x"), true)
        );
    }

    #[test]
    fn ronda_no_abierta_dice_que_la_pregunta_quedo_pegada() {
        assert_eq!(
            ronda_no_abierta("disco lleno"),
            "La pregunta quedó pegada en los paneles, pero no se pudo abrir la ronda: disco lleno. No la envíes todavía: vuelve a pegarla cuando esto se resuelva."
        );
    }

    #[test]
    fn el_titulo_de_la_barra_dice_la_etapa_y_su_numero() {
        assert_eq!(titulo_de_etapa("investigacion"), "Investigación · 2 de 7");
        assert_eq!(titulo_de_etapa("pregunta"), "Pregunta · 1 de 7");
        assert_eq!(titulo_de_etapa("informe"), "Informe · 7 de 7");
        assert_eq!(nombre_de_etapa("verificacion"), "Verificación");
    }

    #[test]
    fn cada_estado_de_panel_tiene_su_simbolo_y_su_palabra() {
        assert_eq!(icono_y_palabra("por-pegar"), ("por-pegar", "Por pegar"));
        assert_eq!(
            icono_y_palabra("pegado-falta-enviar"),
            ("falta-enviar", "Pegado, falta que envíes")
        );
        assert_eq!(
            icono_y_palabra("respondiendo"),
            ("respondiendo", "Respondiendo")
        );
        assert_eq!(
            icono_y_palabra("parece-terminado-observado"),
            ("terminado", "Parece terminado")
        );
        assert_eq!(
            icono_y_palabra("parece-terminado-deducido"),
            ("terminado", "Parece terminado")
        );
        assert_eq!(icono_y_palabra("capturado"), ("capturado", "Capturado"));
        assert_eq!(
            icono_y_palabra("con-problema"),
            ("problema", "Con problema")
        );
        assert_eq!(icono_y_palabra("otro"), ("", ""));
    }

    #[test]
    fn cada_rol_de_la_ronda_tiene_su_funcion_sin_repetir_proveedor() {
        let r = RolesElegidos::new("claude", "grok", "kimi", "claude");
        assert_eq!(
            funciones_de_roles(&r),
            vec![
                ("claude".to_string(), "Integra y redacta"),
                ("grok".into(), "Verifica"),
                ("kimi".into(), "Verifica")
            ]
        );
        let r = RolesElegidos::new("deepseek", "glm", "qwen", "kimi");
        assert_eq!(
            funciones_de_roles(&r),
            vec![
                ("deepseek".to_string(), "Integra"),
                ("glm".into(), "Verifica"),
                ("qwen".into(), "Verifica"),
                ("kimi".into(), "Redacta")
            ]
        );
    }
    use crate::json::vector;
    use crate::registro::pruebas::{campo as de, lista, str_de};

    fn strs(v: &Valor) -> Vec<&str> {
        lista(v).iter().map(str_de).collect()
    }

    fn opcion(v: &Valor) -> Option<&str> {
        match v {
            Valor::Nulo => None,
            v => Some(str_de(v)),
        }
    }

    fn roles_de(v: &Valor) -> RolesElegidos {
        RolesElegidos::new(
            str_de(de(v, "integrador")),
            str_de(de(v, "verificador1")),
            str_de(de(v, "verificador2")),
            str_de(de(v, "redactor")),
        )
    }

    #[test]
    fn ronda_los_conocidos_son_los_de_typescript() {
        assert_eq!(strs(&vector("Conocidos")), CONOCIDOS);
    }

    #[test]
    fn ronda_los_roles_por_defecto_son_los_de_la_version_electron() {
        // D38.1: la prueba de roles del 2026-11-22 cambió el defecto de la Unity (deepseek integraba y
        // redactaba); el vector RolesPorDefecto queda como referencia histórica de la Unity.
        let d = RolesElegidos::por_defecto();
        assert_eq!(
            [
                d.integrador.as_str(),
                &d.verificador1,
                &d.verificador2,
                &d.redactor
            ],
            ["kimi", "qwen", "deepseek", "glm"]
        );
        assert_eq!(
            strs(&vector("RolesPorDefecto")),
            ["deepseek", "glm", "qwen", "deepseek"]
        );
        assert_eq!(validar_consejo(&["chatgpt", "gemini"], &d), None);
        assert_eq!(leer_roles(Some("{}"), &CONOCIDOS), d);
        assert_eq!(
            leer_roles(Some(r#"{"integrador":"claude"}"#), &CONOCIDOS).redactor,
            "claude"
        );
    }

    #[test]
    fn ronda_la_seleccion_y_los_roles_se_leen_como_en_typescript() {
        let v = vector("Selecciones");
        assert_eq!(lista(&v).len(), 18);
        for caso in lista(&v) {
            let contenido = opcion(de(caso, "contenido"));
            let esperada = json::leer(str_de(de(caso, "seleccion"))).unwrap();
            let leida = leer_seleccion(contenido, &CONOCIDOS).map_or(Valor::Nulo, |l| {
                Valor::Lista(l.iter().map(|s| Valor::Texto(s.as_str().into())).collect())
            });
            assert_eq!(leida, esperada, "{contenido:?}");
            let roles = json::leer(str_de(de(caso, "roles"))).unwrap();
            // D38.1: donde la Unity espera el defecto de un rol (deepseek integra, glm y qwen verifican,
            // deepseek redacta), aquí va el defecto nuevo de ese rol.
            let u = RolesElegidos::new("deepseek", "glm", "qwen", "deepseek");
            let n = RolesElegidos::por_defecto();
            let e = roles_de(&roles);
            let l = leer_roles(contenido, &CONOCIDOS);
            let pares = [
                (&l.integrador, &e.integrador, &u.integrador, &n.integrador),
                (
                    &l.verificador1,
                    &e.verificador1,
                    &u.verificador1,
                    &n.verificador1,
                ),
                (
                    &l.verificador2,
                    &e.verificador2,
                    &u.verificador2,
                    &n.verificador2,
                ),
                (&l.redactor, &e.redactor, &u.redactor, &n.redactor),
            ];
            let a_igual =
                |(leido, esperado, unity, nuevo): &(&String, &String, &String, &String)| {
                    leido == esperado || (esperado == unity && leido == nuevo)
                };
            // Con el defecto nuevo, un rol dado puede chocar distinto que en la Unity (por ejemplo qwen
            // como integrador ya no choca con su verificador 2). Solo esos dos contenidos, listados, se
            // comparan por validez; todos los demás, rol a rol, con igualdad exacta salvo el defecto.
            const CHOQUES: [&str; 2] = [
                "{\"integrador\":\"qwen\",\"verificador1\":\"glm\"}",
                "{\"integrador\":\"claude\",\"verificador1\":null,\"verificador2\":\"qwen\"}",
            ];
            if contenido.is_some_and(|c| CHOQUES.contains(&c)) {
                assert_eq!(
                    validar_consejo(&["chatgpt", "gemini"], &l),
                    None,
                    "{contenido:?}: {l:?}"
                );
            } else {
                assert!(pares.iter().all(a_igual), "{contenido:?}: {l:?} vs {e:?}");
            }
        }
    }

    #[test]
    fn ronda_el_consejo_se_valida_en_orden() {
        let r = RolesElegidos::new;
        let ok = ["chatgpt", "gemini"];
        let casos: [(&[&str], RolesElegidos, Option<String>); 10] = [
            (&ok, RolesElegidos::por_defecto(), None),
            (&ok, r("claude", "qwen", "deepseek", "claude"), None),
            (
                &[],
                RolesElegidos::por_defecto(),
                Some(ERROR_POCOS_INVESTIGADORES.into()),
            ),
            (
                &["chatgpt"],
                RolesElegidos::por_defecto(),
                Some(ERROR_POCOS_INVESTIGADORES.into()),
            ),
            (
                &ok,
                r("kimi", "qwen", "qwen", "glm"),
                Some(ERROR_VERIFICADORES_IGUALES.into()),
            ),
            (
                &ok,
                r("qwen", "qwen", "deepseek", "glm"),
                Some(ERROR_ROLES_IGUALES.into()),
            ),
            (
                &ok,
                r("kimi", "qwen", "deepseek", "deepseek"),
                Some(ERROR_REDACTOR_VERIFICADOR.into()),
            ),
            (
                &["chatgpt", "gemini", "chatgpt"],
                RolesElegidos::por_defecto(),
                Some(error_dos_lugares("chatgpt")),
            ),
            (
                &["chatgpt", "glm"],
                RolesElegidos::por_defecto(),
                Some(error_dos_lugares("glm")),
            ),
            (
                &["kimi", "gemini"],
                RolesElegidos::por_defecto(),
                Some(error_dos_lugares("kimi")),
            ),
        ];
        for (investigadores, roles, esperado) in casos {
            assert_eq!(
                validar_consejo(investigadores, &roles),
                esperado,
                "{investigadores:?} {roles:?}"
            );
        }
        assert_eq!(
            error_dos_lugares("glm"),
            "GLM está en dos lugares. Un proveedor va en un solo lugar; solo el integrador y el redactor pueden ser el mismo."
        );
    }

    #[test]
    fn ronda_los_investigadores_por_defecto_son_los_de_ron_002() {
        let ids = crate::datos::ids_de_la_ronda(crate::datos::SPECS_JSON);
        let c: Vec<&str> = ids.iter().map(String::as_str).collect();
        let d = RolesElegidos::por_defecto();
        assert_eq!(
            investigadores_por_defecto(&c, &d),
            INVESTIGADORES_POR_DEFECTO
        );
        assert_eq!(
            leer_investigadores(None, &c, &d),
            INVESTIGADORES_POR_DEFECTO
        );
        assert_eq!(validar_consejo(&INVESTIGADORES_POR_DEFECTO, &d), None);
    }

    #[test]
    fn ronda_el_formato_viejo_migra_a_investigadores() {
        let ids = crate::datos::ids_de_la_ronda(crate::datos::SPECS_JSON);
        let c: Vec<&str> = ids.iter().map(String::as_str).collect();
        let leer = |s: &str| leer_investigadores(Some(s), &c, &leer_roles(Some(s), &c));
        // Los marcados, en el orden de la lista, sin los operadores y hasta siete. PART-056: sin «verificador3», el
        // archivo viejo toma a Perplexity de tercer verificador.
        assert_eq!(
            leer(
                r#"{"proveedores":["perplexity","gemini","claude","grok","mistral","glm","kimi","qwen","deepseek","chatgpt"],"integrador":"glm","verificador1":"qwen","verificador2":"deepseek","redactor":"glm"}"#
            ),
            ["chatgpt", "gemini", "claude", "grok", "mistral", "kimi"]
        );
        // Quedan menos de dos: los de defecto, sin los operadores guardados.
        assert_eq!(
            leer(
                r#"{"proveedores":["claude","qwen","deepseek","gemini"],"integrador":"claude","verificador1":"qwen","verificador2":"deepseek","redactor":"claude"}"#
            ),
            ["chatgpt", "gemini", "grok", "mistral", "muse", "minimax"]
        );
        // El formato nuevo conserva el orden elegido y descarta operadores, repetidos y desconocidos.
        assert_eq!(
            leer(
                r#"{"investigadores":["muse","claude","nadie","claude","kimi","chatgpt"],"integrador":"kimi"}"#
            ),
            ["muse", "claude", "chatgpt"]
        );
        assert_eq!(leer("no es json"), INVESTIGADORES_POR_DEFECTO);
    }

    #[test]
    fn ronda_la_seleccion_se_escribe_con_el_orden_elegido() {
        let roles = RolesElegidos::new("chatgpt", "glm", "qwen", "chatgpt");
        let escrito = guardar(
            &CONOCIDOS,
            &["kimi", "claude"],
            &roles,
            "2026-10-10T12:00:00.000Z",
        );
        assert_eq!(
            escrito.as_deref(),
            Ok(
                "{\n  \"proveedores\": [\n    \"chatgpt\",\n    \"claude\",\n    \"glm\",\n    \"kimi\",\n    \"qwen\"\n  ],\n  \"investigadores\": [\n    \"kimi\",\n    \"claude\"\n  ],\n  \"integrador\": \"chatgpt\",\n  \"verificador1\": \"glm\",\n  \"verificador2\": \"qwen\",\n  \"verificador3\": \"\",\n  \"redactor\": \"chatgpt\",\n  \"guardadoEn\": \"2026-10-10T12:00:00.000Z\"\n}"
            )
        );
        let s = escrito.unwrap_or_default();
        assert_eq!(leer_roles(Some(&s), &CONOCIDOS), roles);
        assert_eq!(
            leer_investigadores(Some(&s), &CONOCIDOS, &roles),
            ["kimi", "claude"]
        );
        assert_eq!(
            guardar(&CONOCIDOS, &["kimi"], &roles, ""),
            Err(ERROR_POCOS_INVESTIGADORES.into())
        );
    }

    #[test]
    fn ronda_el_pool_son_todos_menos_los_roles() {
        let v = vector("Pooles");
        for caso in lista(&v) {
            let roles = roles_de(&json::leer(str_de(de(caso, "roles"))).unwrap());
            assert_eq!(
                pool_de_investigadores(&CONOCIDOS, &roles),
                strs(de(caso, "pool"))
            );
        }
        let d = leer_roles(None, &CONOCIDOS);
        assert_eq!(
            pool_de_investigadores(&CONOCIDOS, &d),
            ["chatgpt", "gemini", "claude", "grok", "mistral"]
        );
    }

    /// PART-056 (AC1): el tercer verificador es opcional («» es Ninguno), cae a Perplexity si falta y no choca, y los
    /// tres verificadores, el integrador y el redactor van cada uno en su lugar.
    #[test]
    fn ronda_el_verificador_3_es_opcional_y_va_en_su_lugar() {
        let leer = |s: &str| leer_roles(Some(s), &CONOCIDOS);
        let base = r#""integrador":"kimi","verificador1":"qwen","verificador2":"deepseek","redactor":"glm""#;
        let defecto = RolesElegidos::por_defecto();
        assert_eq!(leer(&format!("{{{base}}}")), defecto);
        assert_eq!(
            leer(&format!(r#"{{{base},"verificador3":""}}"#)),
            RolesElegidos::new("kimi", "qwen", "deepseek", "glm")
        );
        // Un archivo viejo con Perplexity de verificador conserva sus roles y queda sin tercero.
        assert_eq!(
            leer(
                r#"{"integrador":"kimi","verificador1":"qwen","verificador2":"perplexity","redactor":"glm"}"#
            ),
            RolesElegidos::new("kimi", "qwen", "perplexity", "glm")
        );
        // Un tercero guardado que choca con otro verificador: vuelven los defectos (RON-005).
        assert_eq!(
            leer(&format!(r#"{{{base},"verificador3":"qwen"}}"#)),
            defecto
        );
        // El redactor que es el tercer verificador pasa a ser el integrador.
        assert_eq!(
            leer(
                r#"{"integrador":"kimi","verificador1":"qwen","verificador2":"deepseek","verificador3":"glm","redactor":"glm"}"#
            ),
            RolesElegidos::new("kimi", "qwen", "deepseek", "kimi").con_verificador3("glm")
        );
        let inv = ["chatgpt", "gemini"];
        let con = |v3: &str, r: &str| {
            RolesElegidos::new("kimi", "qwen", "deepseek", r).con_verificador3(v3)
        };
        assert_eq!(
            validar_consejo(&inv, &con("qwen", "glm")),
            Some(ERROR_VERIFICADORES_IGUALES.into())
        );
        assert_eq!(
            validar_consejo(&inv, &con("kimi", "glm")),
            Some(ERROR_ROLES_IGUALES.into())
        );
        assert_eq!(
            validar_consejo(&inv, &con("glm", "glm")),
            Some(ERROR_REDACTOR_VERIFICADOR.into())
        );
        assert_eq!(validar_consejo(&inv, &con("perplexity", "glm")), None);
        assert_eq!(validar_consejo(&inv, &con("", "glm")), None);
        assert_eq!(
            con("perplexity", "glm").de_la_etapa("verificacion"),
            ["qwen", "deepseek", "perplexity"]
        );
        assert!(
            !pool_de_investigadores(&CONOCIDOS, &con("perplexity", "glm"))
                .contains(&"perplexity".into())
        );
        let escrito = guardar(&CONOCIDOS, &inv, &con("perplexity", "glm"), "").unwrap();
        assert!(escrito.contains("\"verificador3\": \"perplexity\""));
        assert_eq!(leer(&escrito), con("perplexity", "glm"));
        assert_eq!(
            ERROR_VERIFICADORES_IGUALES,
            "Los verificadores tienen que ser proveedores distintos."
        );
    }

    #[test]
    fn ronda_cada_etapa_tiene_sus_roles_y_su_recordatorio() {
        let d = RolesElegidos::por_defecto();
        let etapas = [
            ("pregunta", vec![]),
            ("investigacion", vec![]),
            ("revision-pares", vec![]),
            ("integracion", vec!["kimi"]),
            ("verificacion", vec!["qwen", "deepseek", "perplexity"]),
            ("redaccion", vec!["glm"]),
            ("informe", vec!["glm"]),
        ];
        for (etapa, roles) in etapas {
            assert_eq!(d.de_la_etapa(etapa), roles, "{etapa}");
            assert!(!recordatorio(etapa).is_empty());
        }
        assert_eq!(
            recordatorio("verificacion"),
            "En el panel de cada verificador, activa la búsqueda web y el razonamiento, no la investigación profunda (devuelve un informe, no las líneas que pide el prompt); revisa y envía."
        );
        // PART-039 (A): la revisión de pares lleva búsqueda web (D60.2).
        assert_eq!(
            recordatorio("revision-pares"),
            "En cada panel, activa la búsqueda web y el razonamiento: la revisión de pares comprueba lo que afirman las respuestas. Revisa el prompt y envíalo. Si va con archivo, comprueba que quedó adjunto."
        );
        assert!(!recordatorio("revision-pares").contains("sin búsqueda web"));
    }

    /// PART-055 (AC5): uno fuera de su clase no se guarda; al leer una selección guardada, se descarta como un id
    /// desconocido (RON-005).
    #[test]
    fn un_proveedor_fuera_de_su_clase_no_se_guarda_y_al_leer_se_descarta() {
        let investigan = ["chatgpt", "gemini", "claude", "grok", "mistral", "muse"];
        let operan = ["kimi", "qwen", "deepseek", "perplexity", "glm"];
        let conocidos: Vec<&str> = investigan.iter().chain(&operan).copied().collect();
        let guardar = |inv: &[&str], r: &RolesElegidos| {
            guardar_con(
                &conocidos,
                inv,
                r,
                "2026-12-13T12:00:00.000Z",
                &investigan,
                &operan,
            )
        };
        let defecto = RolesElegidos::por_defecto();
        assert_eq!(
            guardar(&["chatgpt", "perplexity"], &defecto),
            Err("Perplexity solo puede ser operador.".into())
        );
        let claude_integra = RolesElegidos::new("claude", "qwen", "deepseek", "glm");
        assert_eq!(
            guardar(&["chatgpt", "gemini"], &claude_integra),
            Err("Claude solo puede ser investigador.".into())
        );
        assert!(guardar(&["chatgpt", "gemini"], &defecto).is_ok());
        let guardado = r#"{"investigadores":["chatgpt","perplexity","gemini"],"integrador":"claude","verificador1":"qwen","verificador2":"deepseek","redactor":"muse"}"#;
        let roles = leer_roles(Some(guardado), &operan);
        assert_eq!(roles, defecto);
        assert_eq!(
            leer_investigadores(Some(guardado), &investigan, &roles),
            ["chatgpt", "gemini"]
        );
    }

    /// PART-031 (E1 B): un proveedor que es solo panel se lee como integrador o redactor, nunca como verificador.
    #[test]
    fn ronda_un_proveedor_solo_panel_puede_ser_integrador_o_redactor_y_nada_mas() {
        let solo = ["muse"];
        let en_roles = RolesElegidos::new("muse", "qwen", "deepseek", "glm");
        let investigadores = ["chatgpt", "gemini"];
        let contenido = guardar_con(
            &CONOCIDOS,
            &investigadores,
            &en_roles,
            "2026-11-27T12:00:00.000Z",
            &[],
            &[],
        )
        .unwrap_or_default();
        assert_eq!(
            leer_roles_con(Some(&contenido), &CONOCIDOS, &solo),
            en_roles
        );
        // "proveedores": los investigadores y los operadores conocidos.
        assert_eq!(
            leer_seleccion(Some(&contenido), &CONOCIDOS).map(|l| l.len()),
            Some(5)
        );
        // Sin pasar los solo panel, Muse no es un rol conocido y cae al defecto.
        assert_ne!(leer_roles(Some(&contenido), &CONOCIDOS).integrador, "muse");
        // Muse de verificador en el archivo no vale: ese campo vuelve a su defecto (RON-005) y Muse no verifica.
        let malo = contenido.replace("\"verificador1\": \"qwen\"", "\"verificador1\": \"muse\"");
        assert_eq!(leer_roles_con(Some(&malo), &CONOCIDOS, &solo), en_roles);
        assert!(
            !leer_roles_con(Some(&malo), &CONOCIDOS, &solo)
                .verificadores()
                .contains(&"muse")
        );
        assert_eq!(
            leer_roles_con(None, &CONOCIDOS, &solo),
            RolesElegidos::por_defecto()
        );
        // Muse nunca entra al pool: los siete investigadores de siempre.
        assert_eq!(
            pool_de_investigadores(&CONOCIDOS, &en_roles),
            [
                "chatgpt",
                "gemini",
                "claude",
                "grok",
                "mistral",
                "kimi",
                "perplexity"
            ]
        );
        assert_eq!(
            funciones_de_roles(&en_roles)[0],
            ("muse".to_string(), "Integra")
        );
    }

    #[test]
    fn el_tercero_por_defecto_no_desplaza_al_redactor_guardado() {
        let r = leer_roles(
            Some(
                r#"{"integrador":"kimi","verificador1":"qwen","verificador2":"deepseek","redactor":"perplexity"}"#,
            ),
            &CONOCIDOS,
        );
        assert_eq!(
            (r.redactor.as_str(), r.verificador3.as_str()),
            ("perplexity", "")
        );
        // Sin su spec en la ronda, no hay tercero por defecto.
        assert_eq!(
            leer_roles(None, &["kimi", "qwen", "deepseek", "glm"]).verificador3,
            ""
        );
    }
}

//! La revisión de pares: anonimización y barajado (Anonimizacion.cs), cuerpos ciegos con marcas y control de
//! fugas (Cuerpos.cs) y su prompt (Prompts.cs:80-99). Todo se calcula en unidades UTF-16, como C#:
//! largos, cortes e índices son los de la Unity.

use crate::datos;
use crate::registro::es_blanco;
use chatcog::Text;
use std::collections::HashMap;
// D97 (PART-063 AC2): IndexOf ordinal desde `desde`, demostrado con Verus; parseos.rs usa el mismo.
use verificado::buscar;

/// PART-055 (AC6, AC7): lo que delata a los investigadores de la ronda: sus «terminos» (los largos primero), sus ids
/// en la query de una URL, el host de su newConversationUrl (sin «www.») y sus «dominios» (PART-057). Los de un operador no cuentan mientras no
/// investigue.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Delatores {
    terminos: Vec<String>,
    ids: Vec<String>,
    dominios: Vec<String>,
}

impl Delatores {
    pub fn de_la_ronda(specs: &str, investigadores: &[&str]) -> Self {
        let mut terminos = Vec::new();
        let mut dominios = Vec::new();
        for id in investigadores {
            let propios = datos::terminos_de(specs, id);
            // PART-057 (AC4): sin «terminos» se tapa al menos su nombre visible.
            if propios.is_empty() {
                terminos.push(chatcog::specs::provider_name(id));
            }
            terminos.extend(propios);
            dominios.extend(chatcog::specs::url(specs, id).map(|url| {
                let h = host_de(&u(&url));
                String::from_utf16_lossy(&h)
            }));
            dominios.extend(datos::dominios_de(specs, id));
        }
        let terminos: Vec<&str> = terminos.iter().map(String::as_str).collect();
        let dominios: Vec<&str> = dominios.iter().map(String::as_str).collect();
        Self::con(&terminos, investigadores, &dominios)
    }

    /// Los términos, los largos primero.
    pub fn terminos(&self) -> &[String] {
        &self.terminos
    }

    pub fn con(terminos: &[&str], ids: &[&str], dominios: &[&str]) -> Self {
        // Un término o dominio vacío taparía todo el texto: no cuenta.
        let mut terminos: Vec<String> = terminos
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect();
        // Estable, como OrderByDescending: «GPT-4» se prueba antes que «GPT».
        terminos.sort_by_key(|x| std::cmp::Reverse(x.encode_utf16().count()));
        let dominios = dominios
            .iter()
            .map(|d| d.strip_prefix("www.").unwrap_or(d).to_string())
            .filter(|d| !d.is_empty())
            .collect();
        Self {
            terminos,
            ids: ids.iter().map(|s| s.to_string()).collect(),
            dominios,
        }
    }
}

/// Token uniforme: no insinúa el largo ni la inicial del término tapado.
pub const TOKEN_REDACCION: &str = "▮▮▮";

pub const INTERVALO_MARCA: usize = 1000;
const TOLERANCIA_MARCAS: usize = 3;

/// Roles.Conocidos: el orden del pool, de donde salen los P#. Desde PART-055 la guarda no bloquea por esta lista sino
/// por los Delatores de la ronda.
pub const CONOCIDOS: [&str; 10] = [
    "chatgpt",
    "gemini",
    "claude",
    "grok",
    "mistral",
    "glm",
    "kimi",
    "qwen",
    "deepseek",
    "perplexity",
];

fn u(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn mostrar(u: &[u16]) -> String {
    String::from_utf16_lossy(u)
}

/// D97 (PART-063 AC3): los trozos los elige verificado::partir, demostrada con Verus. El separador no va vacío
/// (todos son literales); con uno vacío tampoco terminaba el de antes.
fn partir<'a>(t: &'a [u16], separador: &[u16]) -> Vec<&'a [u16]> {
    debug_assert!(
        !separador.is_empty(),
        "partir con un separador vacío no termina"
    );
    verificado::partir(t, separador)
        .into_iter()
        .map(|(a, b)| &t[a..b])
        .collect()
}

/// Js.ToLowerCase: U+0130 da "i" + U+0307 y el signo Kelvin da "k"; lo demás, unidad por unidad.
pub(crate) fn minusculas(t: &[u16]) -> Vec<u16> {
    let mut s = Vec::with_capacity(t.len());
    for &c in t {
        match c {
            0x0130 => s.extend([b'i' as u16, 0x0307]),
            0x212A => s.push(b'k' as u16),
            _ => {
                let mut m = char::from_u32(c as u32)
                    .into_iter()
                    .flat_map(char::to_lowercase);
                match (m.next(), m.next()) {
                    (Some(l), None) if (l as u32) < 0x10000 => s.push(l as u32 as u16),
                    _ => s.push(c),
                }
            }
        }
    }
    s
}

// ------------------------------------------------------------------ anonimización

/// FNV-1a de 32 bits sobre unidades UTF-16 (como charCodeAt): la semilla de la ronda a número.
pub fn hash_semilla(semilla: &Text) -> u32 {
    semilla.to_utf16().iter().fold(0x811c9dc5u32, |h, &c| {
        (h ^ c as u32).wrapping_mul(0x01000193)
    })
}

/// Fisher-Yates con mulberry32. No toca la entrada. D97: la permutación sale de verificado::barajar_indices,
/// demostrada con Verus.
// shortcut: barajar_indices pide menos de 2^21 elementos (se baraja el pool o sus respuestas, 10 como mucho); con
// más, el orden dejaría de ser el de la Unity.
pub fn barajar<T: Clone>(items: &[T], semilla: u32) -> Vec<T> {
    verificado::barajar_indices(items.len(), semilla)
        .into_iter()
        .map(|i| items[i].clone())
        .collect()
}

/// Una entrada del sello: etiqueta → panel. Sin id ni rondaId, que los pone quien lo escribe.
#[derive(Debug, Clone, PartialEq)]
pub struct EntradaSello {
    pub label: String,
    pub codigo_estable: String,
    pub panel_source_id: String,
    pub reply_id: Text,
    pub attempt_id: Text,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RespuestaParaOperar {
    pub proveedor_id: String,
    pub reply_id: Text,
    pub attempt_id: Text,
    pub texto: Text,
    pub urls_citadas: Vec<Text>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Anonimizado {
    pub etiquetadas: Vec<(String, Text)>,
    /// Sin código estable: lo pone armar_cuerpos_por_investigador.
    pub sello: Vec<EntradaSello>,
    /// Solo las etiquetas con al menos un término tapado.
    pub redacciones: Vec<(String, usize)>,
}

/// anonymizeReplies: baraja, etiqueta «Modelo A».. en el orden barajado y tapa los términos.
pub fn anonimizar_respuestas(
    respuestas: &[RespuestaParaOperar],
    semilla: u32,
    d: &Delatores,
) -> Anonimizado {
    let mut a = Anonimizado {
        etiquetadas: Vec::new(),
        sello: Vec::new(),
        redacciones: Vec::new(),
    };
    let refs: Vec<&RespuestaParaOperar> = respuestas.iter().collect();
    for (i, r) in barajar(&refs, semilla).into_iter().enumerate() {
        let label = format!("Modelo {}", (b'A' + (i % 26) as u8) as char);
        let (texto, cuenta) = tapar(&r.texto.to_utf16(), d);
        a.etiquetadas
            .push((label.clone(), Text::from_utf16(&texto)));
        a.sello.push(EntradaSello {
            label: label.clone(),
            codigo_estable: String::new(),
            panel_source_id: r.proveedor_id.clone(),
            reply_id: r.reply_id.clone(),
            attempt_id: r.attempt_id.clone(),
        });
        if cuenta > 0 {
            a.redacciones.push((label, cuenta));
        }
    }
    a
}

/// /(?<![\p{L}\p{N}])(?:términos)(?![\p{L}\p{N}])/giu: límites por punto de código, los largos primero.
pub(crate) fn tapar(t: &[u16], d: &Delatores) -> (Vec<u16>, usize) {
    let por_largo: Vec<Vec<u16>> = d.terminos.iter().map(|x| u(x)).collect();
    let token = u(TOKEN_REDACCION);
    let (mut s, mut cuenta, mut i) = (Vec::with_capacity(t.len()), 0, 0);
    while i < t.len() {
        let termino = if hay_letra_o_numero_antes(t, i) {
            None
        } else {
            por_largo.iter().find(|x| coincide_en(t, i, x))
        };
        match termino {
            None => {
                s.push(t[i]);
                i += 1;
            }
            Some(x) => {
                s.extend_from_slice(&token);
                cuenta += 1;
                i += x.len();
            }
        }
    }
    (s, cuenta)
}

fn coincide_en(t: &[u16], i: usize, termino: &[u16]) -> bool {
    let fin = i + termino.len();
    fin <= t.len()
        && termino
            .iter()
            .zip(&t[i..fin])
            .all(|(&a, &b)| plegar(b) == plegar(a))
        && (fin == t.len() || !es_letra_o_numero(t, fin))
}

// Pliegue simple de Unicode, el de /i con /u: fuera de ASCII solo ſ y el signo Kelvin dan una letra ASCII.
fn plegar(c: u16) -> u16 {
    match c {
        0x41..=0x5A => c + 32,
        0x017F => b's' as u16,
        0x212A => b'k' as u16,
        _ => c,
    }
}

fn es_alto(c: u16) -> bool {
    (0xD800..0xDC00).contains(&c)
}

fn es_bajo(c: u16) -> bool {
    (0xDC00..0xE000).contains(&c)
}

fn hay_letra_o_numero_antes(t: &[u16], i: usize) -> bool {
    if i == 0 {
        return false;
    }
    let mut k = i - 1;
    if k > 0 && es_bajo(t[k]) && es_alto(t[k - 1]) {
        k -= 1;
    }
    es_letra_o_numero(t, k)
}

/// \p{L} o \p{N} del punto de código en `i` (el par de surrogates entero).
fn es_letra_o_numero(t: &[u16], i: usize) -> bool {
    let c = t[i] as u32;
    let punto = if es_alto(t[i]) && i + 1 < t.len() && es_bajo(t[i + 1]) {
        0x10000 + ((c - 0xD800) << 10) + (t[i + 1] as u32 - 0xDC00)
    } else {
        c
    };
    // shortcut: is_alphanumeric es Alphabetic + N, y Alphabetic suma Other_Alphabetic (marcas
    // combinantes como U+0345, letras en círculo) a \p{L}; si un texto real lo pide, tabla de categorías.
    char::from_u32(punto).is_some_and(char::is_alphanumeric)
}

/// PART-058 (AC5): el orden de los P de una ronda nueva, el pool barajado con una semilla derivada de la de la ronda
/// («|p»), para que no sea el barajado de los O## del integrador. El sello lo persiste.
pub fn orden_de_los_p<'a>(pool: &[&'a str], semilla: &Text) -> Vec<&'a str> {
    let mut s = semilla.clone();
    s.push_str("|p");
    barajar(pool, hash_semilla(&s))
}

/// P1..Pn en el orden dado (el del pool, o el de orden_de_los_p); un id repetido se queda con su última posición.
pub fn codigos_estables(ids: &[&str]) -> HashMap<String, String> {
    ids.iter()
        .enumerate()
        .map(|(i, id)| (id.to_string(), format!("P{}", i + 1)))
        .collect()
}

/// PART-053 (AC6): el prompt con el párrafo de los archivos de las respuestas al final, tras una línea en
/// blanco; sin archivos, el prompt tal cual. Sin archivo de marcas va la variante sin la frase que lo nombra.
pub fn con_parrafo_de_archivos(prompt: &Text, nombres: &[String], con_marcas: bool) -> Text {
    if nombres.is_empty() {
        return prompt.clone();
    }
    let nombre = if con_marcas {
        "ARCHIVOS_DE_LAS_RESPUESTAS"
    } else {
        "ARCHIVOS_DE_LAS_RESPUESTAS_SIN_MARCAS"
    };
    let plantilla = u(datos::plantilla(datos::PROMPT_REVISION_PARES, nombre).expect(nombre));
    let (n, lista) = (u(&nombres.len().to_string()), u(&nombres.join(", ")));
    let mut t = prompt.to_utf16();
    t.extend(u("\n\n"));
    t.extend(sustituir(
        &plantilla,
        &[("{{N}}", &n), ("{{LISTA}}", &lista)],
    ));
    Text::from_utf16(&t)
}

// ------------------------------------------------------------------ fuentes y fugas

/// Quita todo parámetro de query salvo «model»; el fragmento queda tal cual.
pub fn limpiar_query_lista_blanca(url: &Text) -> Text {
    Text::from_utf16(&limpiar_query(&url.to_utf16()))
}

fn limpiar_query(url: &[u16]) -> Vec<u16> {
    let Some(q) = url.iter().position(|&c| c == b'?' as u16) else {
        return url.to_vec();
    };
    let h = url[q..]
        .iter()
        .position(|&c| c == b'#' as u16)
        .map(|p| p + q);
    let query = &url[q + 1..h.unwrap_or(url.len())];
    let conservados: Vec<&[u16]> = query
        .split(|&c| c == b'&' as u16)
        .filter(|par| {
            !par.is_empty() && es_model(par.split(|&c| c == b'=' as u16).next().unwrap_or(&[]))
        })
        .collect();
    let mut s = url[..q].to_vec();
    if !conservados.is_empty() {
        s.push(b'?' as u16);
        s.extend(conservados.join(&(b'&' as u16)));
    }
    s.extend_from_slice(h.map_or(&[][..], |h| &url[h..]));
    s
}

/// Uri.UnescapeDataString(nombre) == "model": un escape mal formado queda literal, y uno que da un
/// byte no ASCII ya no puede ser «model».
fn es_model(nombre: &[u16]) -> bool {
    let hex = |c: u16| char::from_u32(c as u32).and_then(|c| c.to_digit(16));
    let mut b = Vec::with_capacity(nombre.len());
    let mut i = 0;
    while i < nombre.len() {
        if nombre[i] > 0x7F {
            return false;
        }
        if nombre[i] == b'%' as u16
            && i + 2 < nombre.len()
            && let (Some(a), Some(z)) = (hex(nombre[i + 1]), hex(nombre[i + 2]))
        {
            b.push((a * 16 + z) as u8);
            i += 3;
            continue;
        }
        b.push(nombre[i] as u8);
        i += 1;
    }
    b == b"model"
}

/// Las URL http(s) del texto que delatan al proveedor: por host de interfaz, o por el id de un
/// proveedor en la query. Reproduce /https?:\/\/\S+/gi.
pub fn fugas_de_proveedor_en_urls(texto: &Text, d: &Delatores) -> Vec<Text> {
    fugas(&texto.to_utf16(), d)
        .iter()
        .map(|f| Text::from_utf16(f))
        .collect()
}

fn fugas(t: &[u16], d: &Delatores) -> Vec<Vec<u16>> {
    let mut fugas = Vec::new();
    let mut i = 0;
    while i < t.len() {
        let prefijo = largo_prefijo_http(t, i);
        if prefijo == 0 {
            i += 1;
            continue;
        }
        let mut fin = i + prefijo;
        while fin < t.len() && !char::from_u32(t[fin] as u32).is_some_and(es_blanco) {
            fin += 1;
        }
        if fin == i + prefijo {
            i += 1;
            continue;
        }
        let url = &t[i..fin];
        let query = query_de(url);
        // «muse» está dentro de palabras comunes: tiene su propia regla.
        if es_interfaz_propia(url, d)
            || (!query.is_empty()
                && d.ids.iter().any(|id| {
                    if id == "muse" {
                        nombra_a_muse(&query)
                    } else {
                        buscar(&query, &u(id), 0).is_some()
                    }
                }))
        {
            fugas.push(url.to_vec());
        }
        i = fin;
    }
    fugas
}

// «http://» o «https://» sin distinguir mayúsculas ASCII (la /i sin /u no pliega ſ a s).
fn largo_prefijo_http(t: &[u16], i: usize) -> usize {
    if i + 7 > t.len()
        || !t[i..i + 4]
            .iter()
            .zip(b"http")
            .all(|(&c, &h)| c < 0x80 && (c as u8).to_ascii_lowercase() == h)
    {
        return 0;
    }
    let mut k = i + 4;
    if t[k] == b's' as u16 || t[k] == b'S' as u16 {
        k += 1;
    }
    if k + 3 <= t.len() && t[k..k + 3] == u("://")[..] {
        k + 3 - i
    } else {
        0
    }
}

fn host_de(url: &[u16]) -> Vec<u16> {
    let l = minusculas(url);
    let sin = l
        .strip_prefix(&u("https://")[..])
        .or_else(|| l.strip_prefix(&u("http://")[..]))
        .unwrap_or(&l);
    let fin = sin
        .iter()
        .position(|&c| c == b'/' as u16 || c == b'?' as u16 || c == b'#' as u16);
    sin[..fin.unwrap_or(sin.len())].to_vec()
}

// La interfaz es el host de la app o su www.: un subdominio de docs (learn., platform.) es una fuente más.
fn es_interfaz_propia(url: &[u16], d: &Delatores) -> bool {
    let host = host_de(url);
    if !d
        .dominios
        .iter()
        .any(|d| host == u(d) || host == u(&format!("www.{d}")))
    {
        return false;
    }
    // shortcut: solo /blog (www.kimi.ai, 2026-10-23), /help-center (2026-10-27), /hub (2026-11-02,
    // www.perplexity.ai) y, desde PART-031, /changelog, /docs y /help (www.kimi.ai/help/features, 2026-11-26) medidos como contenido público en un host de
    // interfaz, con un prefijo de idioma opcional (/xx, /xx-YY, /xx-NNN); sumar rutas si aparecen otras.
    let desde = buscar(url, &u("//"), 0).unwrap_or(0) + 2 + host.len();
    let l = minusculas(url);
    let ruta = sin_prefijo_de_idioma(l.get(desde..).unwrap_or(&[]));
    // Una ruta con «..», «.» o %2e puede salir de la página pública hacia el chat: es fuga.
    if ["/.", "%2e"]
        .iter()
        .any(|s| buscar(ruta, &u(s), 0).is_some())
    {
        return true;
    }
    ![
        "/blog",
        "/help-center",
        "/hub",
        "/changelog",
        "/docs",
        "/help",
    ]
    .iter()
    .any(|r| {
        let r = u(r);
        ruta == &r[..]
            || ["/", "?", "#"]
                .iter()
                .any(|c| ruta.starts_with(&[&r[..], &u(c)[..]].concat()))
    })
}

/// «/en-gb/changelog/x» -> «/changelog/x»: quita un primer segmento /xx, /xx-yy o /xx-nnn (la ruta ya viene en
/// minúsculas) solo si lo sigue otra ruta; «/en» a secas se queda como está.
fn sin_prefijo_de_idioma(ruta: &[u16]) -> &[u16] {
    let fin = ruta
        .iter()
        .skip(1)
        .position(|&c| c == b'/' as u16 || c == b'?' as u16 || c == b'#' as u16)
        .map(|p| p + 1);
    let Some(fin) = fin.filter(|&f| ruta[f] == b'/' as u16 && ruta[0] == b'/' as u16) else {
        return ruta;
    };
    let seg = &ruta[1..fin];
    let letras = |s: &[u16]| s.iter().all(|&c| (b'a' as u16..=b'z' as u16).contains(&c));
    let es_idioma = match seg.len() {
        2 => letras(seg),
        5 => letras(&seg[..2]) && seg[2] == b'-' as u16 && letras(&seg[3..]),
        6 => {
            letras(&seg[..2])
                && seg[2] == b'-' as u16
                && seg[3..]
                    .iter()
                    .all(|&c| (b'0' as u16..=b'9' as u16).contains(&c))
        }
        _ => false,
    };
    if es_idioma { &ruta[fin..] } else { ruta }
}

/// «muse» está dentro de palabras comunes (museum): en la query solo delata como valor entero o como
/// comienzo de un modelo suyo (muse-spark).
fn nombra_a_muse(query: &[u16]) -> bool {
    partir(query, &u("&")).iter().any(|par| {
        let valor = partir(par, &u("=")).pop().unwrap_or_default();
        valor == u("muse") || valor == u("muse.ai") || valor.starts_with(&u("muse-"))
    })
}

fn query_de(url: &[u16]) -> Vec<u16> {
    let Some(q) = url.iter().position(|&c| c == b'?' as u16) else {
        return Vec::new();
    };
    let h = url[q..]
        .iter()
        .position(|&c| c == b'#' as u16)
        .map_or(url.len(), |p| p + q);
    minusculas(&url[q + 1..h])
}

fn unir_fugas(f: &[Vec<u16>]) -> String {
    f.iter().map(|x| mostrar(x)).collect::<Vec<_>>().join(" | ")
}

/// El texto más sus fuentes con la query limpia. Error si el cuerpo armado todavía delata al
/// proveedor: nunca devuelve un cuerpo que no pasó su propia verificación.
pub fn armar_cuerpo_con_fuentes(
    texto: &Text,
    urls: &[Text],
    d: &Delatores,
) -> Result<Text, String> {
    cuerpo_con_fuentes(&texto.to_utf16(), urls, d).map(|c| Text::from_utf16(&c))
}

fn cuerpo_con_fuentes(texto: &[u16], urls: &[Text], d: &Delatores) -> Result<Vec<u16>, String> {
    let mut cuerpo = texto.to_vec();
    if !urls.is_empty() {
        cuerpo.extend(u("\n\nFuentes citadas:"));
        for url in urls {
            cuerpo.extend(u("\n- "));
            cuerpo.extend(limpiar_query(&url.to_utf16()));
        }
    }
    let f = fugas(&cuerpo, d);
    if !f.is_empty() {
        return Err(format!(
            "cuerpo anonimizado filtra identidad de proveedor por URL ({}): {}",
            f.len(),
            unir_fugas(&f)
        ));
    }
    Ok(cuerpo)
}

// ------------------------------------------------------------------ marcas e integridad

/// [[CC-MARCA-NNNN-token]] en su propia línea en el primer espacio o salto a partir de cada
/// `intervalo` caracteres, nunca en medio de una palabra; si el tramo no tiene ninguno, al final.
pub fn insertar_marcas_intercaladas(
    texto: &Text,
    token: &str,
    intervalo: usize,
) -> (Text, Vec<String>) {
    let (t, marcas) = marcas_intercaladas(&texto.to_utf16(), token, intervalo);
    (Text::from_utf16(&t), marcas)
}

pub(crate) fn marcas_intercaladas(
    t: &[u16],
    token: &str,
    intervalo: usize,
) -> (Vec<u16>, Vec<String>) {
    let (mut s, mut marcas, mut pos) = (Vec::with_capacity(t.len() + t.len() / 20), Vec::new(), 0);
    while pos < t.len() {
        let mut corte = (pos + intervalo).min(t.len());
        while corte < t.len() && t[corte] != b' ' as u16 && t[corte] != b'\n' as u16 {
            corte += 1;
        }
        let marca = format!("[[CC-MARCA-{:04}-{token}]]", marcas.len());
        s.extend_from_slice(&t[pos..corte]);
        s.push(b'\n' as u16);
        s.extend(marca.encode_utf16());
        s.push(b'\n' as u16);
        marcas.push(marca);
        pos = corte;
    }
    (s, marcas)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Integridad {
    pub estado: &'static str,
    pub esperadas: usize,
    pub presentes: usize,
    pub faltantes: Vec<usize>,
}

/// «completo» con todas las marcas; «truncado» si faltan en un tramo contiguo; «indeterminado» si
/// faltan dispersas.
pub fn evaluar_integridad(respuesta: &Text, marcas: &[String]) -> Integridad {
    // Las marcas son ASCII: buscarlas en los bytes WTF-8 da lo mismo que en UTF-16.
    let b = respuesta.as_bytes();
    let faltantes: Vec<usize> = (0..marcas.len())
        .filter(|&i| {
            // Una marca vacía está siempre, como Contains("") en la Unity; windows(0) entraría en pánico.
            !(marcas[i].is_empty()
                || b.windows(marcas[i].len())
                    .any(|w| w == marcas[i].as_bytes()))
        })
        .collect();
    let estado = if faltantes.is_empty() {
        "completo"
    } else if faltantes.windows(2).all(|p| p[1] == p[0] + 1) {
        "truncado"
    } else {
        "indeterminado"
    };
    Integridad {
        estado,
        esperadas: marcas.len(),
        presentes: marcas.len() - faltantes.len(),
        faltantes,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Perdida {
    pub indice: usize,
    pub largo_original: usize,
    pub largo_final: usize,
    pub delta: i64,
}

/// Los segmentos entre marcas cuyo largo cambió. Solo tiene sentido con integridad «completo».
pub fn localizar_perdida(original: &Text, final_: &Text, marcas: &[String]) -> Vec<Perdida> {
    let marcas: Vec<Vec<u16>> = marcas.iter().map(|m| u(m)).collect();
    let partir_por_marcas = |t: &[u16]| {
        let (mut largos, mut desde) = (Vec::new(), 0);
        for m in &marcas {
            let Some(i) = buscar(t, m, desde) else { break };
            largos.push(i - desde);
            desde = i + m.len();
        }
        largos.push(t.len() - desde);
        largos
    };
    let o = partir_por_marcas(&original.to_utf16());
    let f = partir_por_marcas(&final_.to_utf16());
    (0..o.len().max(f.len()))
        .filter_map(|i| {
            let (lo, lf) = (
                o.get(i).copied().unwrap_or(0),
                f.get(i).copied().unwrap_or(0),
            );
            (lo != lf).then(|| Perdida {
                indice: i,
                largo_original: lo,
                largo_final: lf,
                delta: lf as i64 - lo as i64,
            })
        })
        .collect()
}

/// Comprobación cruzada de la exclusión de autoevaluación: lo esperado sale del pool menos la
/// respuesta propia, nunca de lo que el cuerpo terminó incluyendo.
pub fn comprobar_exclusion(
    investigador_id: &str,
    marcas_reales: usize,
    tamano_esperado: usize,
) -> Result<(), String> {
    let esperadas = ((tamano_esperado as f64 / INTERVALO_MARCA as f64).round() as usize).max(1);
    if marcas_reales.abs_diff(esperadas) > TOLERANCIA_MARCAS {
        return Err(format!(
            "cuerpo de {investigador_id}: {marcas_reales} marcas, esperadas ~{esperadas} (±{TOLERANCIA_MARCAS}) a partir de \"pool menos la respuesta propia\" — posible fallo de exclusión de autoevaluación u otro cambio en qué se incluye."
        ));
    }
    Ok(())
}

// ------------------------------------------------------------------ cuerpos por investigador

#[derive(Debug, Clone, PartialEq)]
pub struct CuerpoInvestigador {
    /// El proveedor que VA A OPERAR este cuerpo.
    pub investigador_id: String,
    pub cuerpo: Text,
    /// Las intercaladas y al final la de FIN.
    pub marcas: Vec<String>,
    /// Solo para verificar la exclusión; nunca es lo que el investigador lee.
    pub proveedores_incluidos: Vec<String>,
    /// Código estable P# y texto limpio de fuentes, sin marcas: lo que arma el prompt de revisión de pares.
    pub respuestas_para_investigador: Vec<(String, Text)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CuerposPorInvestigador {
    pub cuerpos: Vec<CuerpoInvestigador>,
    pub sello: Vec<EntradaSello>,
    /// Todo el pool, en el orden barajado: lo que lee el redactor.
    pub respuestas_todas: Vec<(String, Text)>,
}

/// Los cuerpos de todos los investigadores. `respuestas` es exactamente el pool y `pool_orden` el mismo
/// conjunto en el orden declarado; los P# salen de `orden_p` (PART-058: el del sello o el de orden_de_los_p). El
/// token va inyectado para las pruebas.
pub fn armar_cuerpos_por_investigador(
    respuestas: &[RespuestaParaOperar],
    pool_orden: &[&str],
    orden_p: &[&str],
    semilla: u32,
    d: &Delatores,
    generar_token: &mut dyn FnMut() -> String,
) -> Result<CuerposPorInvestigador, String> {
    let mut a = anonimizar_respuestas(respuestas, semilla, d);
    let urls_por: HashMap<&str, &[Text]> = respuestas
        .iter()
        .map(|r| (r.proveedor_id.as_str(), r.urls_citadas.as_slice()))
        .collect();
    // Cada respuesta tal como entra al cuerpo: texto ya anonimizado más la lista de fuentes.
    let mut limpios = Vec::with_capacity(a.etiquetadas.len());
    let mut largo_por: HashMap<&str, usize> = HashMap::new();
    for ((_, texto), s) in a.etiquetadas.iter().zip(&a.sello) {
        let urls = urls_por
            .get(s.panel_source_id.as_str())
            .copied()
            .unwrap_or(&[]);
        let c = cuerpo_con_fuentes(&texto.to_utf16(), urls, d)?;
        largo_por.insert(&s.panel_source_id, c.len());
        limpios.push(c);
    }
    // Cada respuesta limpia pasa a Texto una sola vez; los cuerpos de los investigadores la clonan.
    let limpios_texto: Vec<Text> = limpios.iter().map(|c| Text::from_utf16(c)).collect();
    let suma_total: usize = largo_por.values().sum();
    let codigos = codigos_estables(orden_p);
    let codigo_de = |id: &str| codigos.get(id).cloned().unwrap_or_default();

    let mut cuerpos = Vec::with_capacity(pool_orden.len());
    for &investigador in pool_orden {
        let (mut bloques, mut incluidos, mut para_investigador) =
            (Vec::new(), Vec::new(), Vec::new());
        for ((s, limpio), limpio_texto) in a.sello.iter().zip(&limpios).zip(&limpios_texto) {
            if s.panel_source_id == investigador {
                continue; // exclusión de autoevaluación
            }
            bloques.push([u(&format!("### Respuesta {}\n", s.label)), limpio.clone()].concat());
            incluidos.push(s.panel_source_id.clone());
            // El prompt de revisión de pares promete «P1 a P7»: el investigador lee el código estable.
            para_investigador.push((codigo_de(&s.panel_source_id), limpio_texto.clone()));
        }
        let token = generar_token();
        let (con_marcas, mut marcas) =
            marcas_intercaladas(&bloques.join(&u("\n\n")[..]), &token, INTERVALO_MARCA);
        let fin = format!("[[CC-MARCA-FIN-{token}]]");
        let cuerpo = [con_marcas, u(&format!("\n{fin}\n"))].concat();
        comprobar_exclusion(
            investigador,
            marcas.len(),
            suma_total - largo_por.get(investigador).copied().unwrap_or(0),
        )?;
        let f = fugas(&cuerpo, d);
        if !f.is_empty() {
            return Err(format!(
                "cuerpo del investigador {investigador} filtra identidad de proveedor por URL: {}",
                unir_fugas(&f)
            ));
        }
        marcas.push(fin);
        cuerpos.push(CuerpoInvestigador {
            investigador_id: investigador.to_string(),
            cuerpo: Text::from_utf16(&cuerpo),
            marcas,
            proveedores_incluidos: incluidos,
            respuestas_para_investigador: para_investigador,
        });
    }
    for s in &mut a.sello {
        s.codigo_estable = codigo_de(&s.panel_source_id);
    }
    let respuestas_todas = a
        .sello
        .iter()
        .zip(limpios_texto)
        .map(|(s, c)| (s.codigo_estable.clone(), c))
        .collect();
    Ok(CuerposPorInvestigador {
        cuerpos,
        sello: a.sello,
        respuestas_todas,
    })
}

// ------------------------------------------------------------------ prompt de revisión de pares

// Partiendo y juntando, en una sola pasada: lo insertado no se vuelve a recorrer.
pub(crate) fn sustituir(texto: &[u16], pares: &[(&str, &[u16])]) -> Vec<u16> {
    let Some(((marcador, valor), resto)) = pares.split_first() else {
        return texto.to_vec();
    };
    partir(texto, &u(marcador))
        .iter()
        .map(|p| sustituir(p, resto))
        .collect::<Vec<_>>()
        .join(*valor)
}

pub(crate) fn cuerpo_de(respuestas: &[(String, Text)]) -> Vec<u16> {
    respuestas
        .iter()
        .map(|(e, t)| [u(&format!("=== {e} ===\n")), t.to_utf16()].concat())
        .collect::<Vec<_>>()
        .join(&u("\n\n")[..])
}

fn plantilla(nombre: &str) -> Vec<u16> {
    u(datos::plantilla(datos::PROMPT_REVISION_PARES, nombre)
        .expect("plantilla de revisión de pares en datos/prompts"))
}

pub fn armar_prompt_revision_pares(pregunta: &Text, respuestas: &[(String, Text)]) -> Text {
    Text::from_utf16(&prompt_revision_pares_utf16(pregunta, respuestas))
}

/// El prompt de revisión de pares en unidades UTF-16, para intercalarle las marcas sin pasar por Texto.
pub(crate) fn prompt_revision_pares_utf16(
    pregunta: &Text,
    respuestas: &[(String, Text)],
) -> Vec<u16> {
    sustituir(
        &plantilla("PLANTILLA"),
        &[
            ("{{PREGUNTA}}", &pregunta.to_utf16()),
            ("{{CUERPO}}", &cuerpo_de(respuestas)),
            ("{{N}}", &cifras(respuestas.len())),
        ],
    )
}

/// PART-022, R05: la cantidad de respuestas que recibe ese investigador, en cifras.
fn cifras(n: usize) -> Vec<u16> {
    u(&n.to_string())
}

/// `n` es la cantidad de respuestas que trae el archivo de ese investigador (PART-022, R05).
pub(crate) fn prompt_con_archivo(pregunta: &Text, n: usize) -> Text {
    Text::from_utf16(&sustituir(
        &plantilla("PLANTILLA_CON_ARCHIVO"),
        &[
            ("{{PREGUNTA}}", &pregunta.to_utf16()),
            ("{{N}}", &cifras(n)),
        ],
    ))
}

/// La vía de archivo: el prompt sin el cuerpo, y el cuerpo con sus separadores === P# ===. Las
/// marcas las intercala quien llama.
pub fn armar_prompt_revision_pares_con_archivo(
    pregunta: &Text,
    respuestas: &[(String, Text)],
) -> (Text, Text) {
    (
        prompt_con_archivo(pregunta, respuestas.len()),
        Text::from_utf16(&cuerpo_de(respuestas)),
    )
}

/// Las diez cadenas que tiene que contener el prompt de revisión de pares (REQUISITOS_PROMPT_REVISION_PARES).
pub const REQUISITOS_PROMPT_REVISION_PARES: [&str; 10] = [
    "CONVERGENCIA",
    "DIVERGENCIA",
    "TENSION",
    "SINGULARIDAD",
    "AUSENCIA",
    "LIMITACION:CORPUS",
    "LIMITACION:AMBIGUEDAD",
    "LIMITACION:TAREA",
    "LIMITACION:OTRA",
    "LA PREGUNTA ORIGINAL FUE:",
];

const CR: u16 = b'\r' as u16;
const LF: u16 = b'\n' as u16;

/// \r\n → \n (sin solaparse).
fn sin_cr(t: &[u16]) -> Vec<u16> {
    let mut r = Vec::with_capacity(t.len());
    for (i, &c) in t.iter().enumerate() {
        if !(c == CR && t.get(i + 1) == Some(&LF)) {
            r.push(c);
        }
    }
    r
}

/// Cuerpos.Normalizar: \r\n → \n y el espacio duro a espacio.
fn normalizar(t: &[u16]) -> Vec<u16> {
    let mut r = sin_cr(t);
    for c in &mut r {
        if *c == 0xA0 {
            *c = b' ' as u16;
        }
    }
    r
}

/// MarcaConSaltos: \n\[\[CC-MARCA-[^\]\n]*\]\]\n? fuera.
fn sin_marcas_con_saltos(t: &[u16]) -> Vec<u16> {
    let inicio: Vec<u16> = "\n[[CC-MARCA-".encode_utf16().collect();
    let mut r = Vec::with_capacity(t.len());
    let mut i = 0;
    while i < t.len() {
        if t[i..].starts_with(&inicio) {
            let j = i + inicio.len();
            let k = j + t[j..]
                .iter()
                .take_while(|&&c| c != b']' as u16 && c != LF)
                .count();
            if t.get(k) == Some(&(b']' as u16)) && t.get(k + 1) == Some(&(b']' as u16)) {
                i = k + 2 + usize::from(t.get(k + 2) == Some(&LF));
                continue;
            }
        }
        r.push(t[i]);
        i += 1;
    }
    r
}

/// PART-054 (AC2, E1 A): la única tolerancia del pegado. Lo leído pasa si es lo esperado con solo espacios U+0020 o
/// saltos U+000A agregados junto a un signo de puntuación ASCII y fuera de las marcas [[CC-…]]: ChatGPT vuelve cada URL
/// un chip y su compositor deja «( https://…». Una letra cambiada, un espacio quitado o uno entre dos letras no pasan.
pub fn solo_espacios_junto_a_puntuacion(esperado: &Text, leido: &Text) -> bool {
    solo_espacios(&esperado.to_utf16(), &leido.to_utf16())
}

fn solo_espacios(esperado: &[u16], leido: &[u16]) -> bool {
    let blanco = |c: u16| c == b' ' as u16 || c == LF;
    // Los caracteres que no son blancos, y los blancos antes de cada uno y al final.
    let partes = |t: &[u16]| {
        let (mut letras, mut huecos) = (Vec::new(), vec![Vec::new()]);
        for c in normalizar(t) {
            if blanco(c) {
                huecos.last_mut().expect("nunca vacío").push(c);
            } else {
                letras.push(c);
                huecos.push(Vec::new());
            }
        }
        (letras, huecos)
    };
    let ((letras, huecos_e), (letras_l, huecos_l)) = (partes(esperado), partes(leido));
    if letras != letras_l {
        return false;
    }
    // Cada carácter, con el número de la marca [[CC-…]] que lo contiene (0: ninguna).
    let mut marca = vec![0usize; letras.len()];
    let (inicio, fin): (Vec<u16>, Vec<u16>) = (
        "[[CC-".encode_utf16().collect(),
        "]]".encode_utf16().collect(),
    );
    let mut i = 0;
    while let Some(a) = buscar(&letras, &inicio, i) {
        let Some(b) = buscar(&letras, &fin, a + inicio.len()) else {
            break;
        };
        marca[a..b + fin.len()].fill(a + 1);
        i = b + fin.len();
    }
    let puntuacion = |k: usize| {
        letras
            .get(k)
            .is_some_and(|&c| c < 128 && (c as u8).is_ascii_punctuation())
    };
    huecos_e
        .iter()
        .zip(&huecos_l)
        .enumerate()
        .all(|(k, (e, l))| {
            let mut resto = l.iter();
            let solo_agrega = e.iter().all(|c| resto.any(|d| d == c));
            let junto = (k > 0 && puntuacion(k - 1)) || puntuacion(k);
            let en_marca = k > 0 && marca[k - 1] != 0 && marca.get(k) == Some(&marca[k - 1]);
            e == l || (solo_agrega && junto && !en_marca)
        })
}

/// Cuerpos.VerificarEscritura (ESC-010, T21): el error de la revisión de pares escrita en el compositor, o
/// None si quedó bien. Primero las diez cadenas, buscadas sin las marcas que pueden partirlas;
/// después la igualdad.
pub fn verificar_escritura(esperado: &Text, leido: &Text) -> Option<String> {
    let (e16, l16) = (esperado.to_utf16(), leido.to_utf16());
    // Igual primero: la tolerancia recorre el texto entero.
    let leido = if normalizar(&l16) == normalizar(&e16) || solo_espacios(&e16, &l16) {
        esperado
    } else {
        leido
    };
    let sin_marcas = sin_marcas_con_saltos(&normalizar(&leido.to_utf16()));
    let faltantes: Vec<&str> = REQUISITOS_PROMPT_REVISION_PARES
        .into_iter()
        .filter(|r| {
            let r: Vec<u16> = r.encode_utf16().collect();
            !sin_marcas.windows(r.len()).any(|w| w == r)
        })
        .collect();
    if !faltantes.is_empty() {
        return Some(format!(
            "prompt incompleto: faltan {}",
            faltantes.join(", ")
        ));
    }
    verificar_igualdad(esperado, leido)
}

/// Cuerpos.VerificarIgualdad (ESC-011, T22): la igualdad carácter por carácter con \r\n y el
/// espacio duro normalizados; las cuentas son de unidades UTF-16, como string.Length.
pub fn verificar_igualdad(esperado: &Text, leido: &Text) -> Option<String> {
    let (esperado, leido) = (esperado.to_utf16(), leido.to_utf16());
    let final_ = normalizar(&leido);
    if final_ == normalizar(&esperado) || solo_espacios(&esperado, &leido) {
        return None;
    }
    let saltos = |t: &[u16]| t.iter().filter(|&&c| c == LF).count() + 1;
    let lineas_prompt = saltos(&sin_cr(&esperado));
    let lineas_compositor = if final_.is_empty() {
        0
    } else {
        saltos(&final_)
    };
    Some(format!(
        "el compositor no es igual al prompt: {lineas_compositor} de {lineas_prompt} líneas, {} de {} caracteres",
        final_.len(),
        esperado.len()
    ))
}

/// Las verificaciones etiquetadas (A, B) y su sello (etiqueta, verificadorId).
pub type VerificacionesAnonimas = (Vec<(String, Text)>, Vec<(String, String)>);

/// Anonimizacion.AnonimizarVerificaciones (D62, RED-002): las verificaciones para el redactor con
/// los términos tapados y barajadas con una semilla derivada de la ronda: A, B y, con un tercero, C. El sello es
/// (etiqueta, verificadorId).
pub fn anonimizar_verificaciones(
    salidas: &[(String, Text)],
    semilla_ronda: &Text,
    d: &Delatores,
) -> VerificacionesAnonimas {
    let respuestas: Vec<RespuestaParaOperar> = salidas
        .iter()
        .map(|(id, texto)| RespuestaParaOperar {
            proveedor_id: id.clone(),
            reply_id: Text::default(),
            attempt_id: Text::default(),
            texto: texto.clone(),
            urls_citadas: Vec::new(),
        })
        .collect();
    let mut semilla = semilla_ronda.clone();
    semilla.push_str("|verificaciones");
    let a = anonimizar_respuestas(&respuestas, hash_semilla(&semilla), d);
    let etiqueta = |label: &str| label["Modelo ".len()..].to_string();
    (
        a.etiquetadas
            .into_iter()
            .map(|(l, t)| (etiqueta(&l), t))
            .collect(),
        a.sello
            .into_iter()
            .map(|s| (etiqueta(&s.label), s.panel_source_id))
            .collect(),
    )
}

/// PART-026 (4.3): junto al archivo de revisión de pares, mismo nombre y extensión .marcas.
pub fn ruta_de_marcas(archivo: &std::path::Path) -> std::path::PathBuf {
    archivo.with_extension("marcas")
}

/// Guarda las marcas del archivo de revisión de pares (una por línea) para que el control de lectura las
/// encuentre aunque la app se reinicie entre pegar y capturar. El registro no cambia de formato.
pub fn guardar_marcas(archivo: &std::path::Path, marcas: &[String]) -> std::io::Result<()> {
    std::fs::write(ruta_de_marcas(archivo), marcas.join("\n"))
}

/// Las marcas guardadas por `guardar_marcas`, o None si no hay archivo (revisión de pares pegada antes de
/// este cambio) o no se pudo leer.
pub fn leer_marcas(archivo: &std::path::Path) -> Option<Vec<String>> {
    let texto = std::fs::read_to_string(ruta_de_marcas(archivo)).ok()?;
    let marcas: Vec<String> = texto.lines().map(str::to_string).collect();
    (!marcas.is_empty()).then_some(marcas)
}

/// El nombre del archivo adjunto que el prompt pegado declara en su cabecera.
pub fn nombre_de_archivo_adjunto(prompt: &Text) -> Option<String> {
    const ABRE: &str = "=== ARCHIVO ADJUNTO: ";
    let texto = prompt.to_string_lossy();
    let desde = texto.rfind(ABRE)? + ABRE.len();
    let nombre = texto[desde..].lines().next()?.strip_suffix(" ===")?;
    // Solo un nombre de archivo: nunca una ruta que salga de la carpeta de revisiones de pares.
    (!nombre.is_empty() && nombre != ".." && !nombre.contains(['/', '\\', ':']))
        .then(|| nombre.to_string())
}

/// El control de lectura de un investigador: las marcas salen del archivo guardado junto al adjunto.
pub fn lectura_de_investigador(
    revisiones_pares: &std::path::Path,
    prompt_completo: &Text,
    cruda: &Text,
    html: Option<&Text>,
) -> &'static str {
    let marcas = nombre_de_archivo_adjunto(prompt_completo)
        .and_then(|n| leer_marcas(&revisiones_pares.join(n)));
    let (primera, ultima) = match &marcas {
        Some(m) => (m.first().map(String::as_str), m.last().map(String::as_str)),
        None => (None, None),
    };
    crate::prompts::controles_redaccion(cruda, html, primera, ultima, &[], &[])
        .map_or("sin-marcas-registradas", |c| c.lectura_archivo)
}

/// PART-027 (D2): el control de lectura de un investigador YA registrado: Some(lectura) si la revisión de pares
/// tiene su .marcas, None si no (pegada antes de 0.2.16, D5) o si no se pudo leer la salida.
pub fn lectura_registrada(
    revisiones_pares: &std::path::Path,
    prompt_completo: &Text,
    cruda: &Text,
    html: Option<&Text>,
) -> Option<&'static str> {
    let marcas = leer_marcas(&revisiones_pares.join(nombre_de_archivo_adjunto(prompt_completo)?))?;
    let primera = marcas.first().map(String::as_str);
    let ultima = marcas.last().map(String::as_str);
    crate::prompts::controles_redaccion(cruda, html, primera, ultima, &[], &[])
        .ok()
        .map(|c| c.lectura_archivo)
}

/// PART-027 (D3): lo que dice la cabecera del panel si el investigador no confirmó la lectura entera.
/// La línea de control ya termina en punto: se le quita para que no queden dos.
pub fn aviso_de_lectura(lectura: &str) -> Option<String> {
    (lectura != "entero").then(|| {
        let texto = crate::prompts::texto_de_lectura(lectura).trim_end_matches('.');
        // Tras los dos puntos va minúscula; ninguna línea de lectura empieza con un nombre propio.
        let mut letras = texto.chars();
        let primera: String = letras.next().into_iter().flat_map(char::to_lowercase).collect();
        format!(
            "el investigador no confirmó que leyó el archivo entero: {primera}{}. Revisa el panel o repite la revisión de pares en él.",
            letras.as_str()
        )
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::parseos::pruebas::todas;
    use crate::registro::pruebas::{campo, lista, str_de, texto_de};
    use crate::vector;
    use chatcog::json::{self, Value};

    // PART-063 (AC2): los dos buscar de antes de D97: el IndexOf de aquí y el de parseos.rs, con literal ASCII.
    fn viejo_buscar(t: &[u16], aguja: &[u16], desde: usize) -> Option<usize> {
        if aguja.is_empty() {
            return Some(desde);
        }
        t.get(desde..)?
            .windows(aguja.len())
            .position(|w| w == aguja)
            .map(|p| p + desde)
    }

    fn viejo_buscar_de_parseos(s: &[u16], desde: usize, lit: &[u16]) -> Option<usize> {
        (desde..s.len())
            .find(|&k| s.len() >= k + lit.len() && s[k..].iter().zip(lit).all(|(a, b)| a == b))
    }

    fn viejo_partir<'a>(t: &'a [u16], separador: &[u16]) -> Vec<&'a [u16]> {
        let mut partes = Vec::new();
        let mut desde = 0;
        while let Some(i) = viejo_buscar(t, separador, desde) {
            partes.push(&t[desde..i]);
            desde = i + separador.len();
        }
        partes.push(&t[desde..]);
        partes
    }

    /// PART-063 (AC3): verificado::partir da los mismos trozos que el partir de antes con todo separador no
    /// vacío (con uno vacío, el de antes no terminaba).
    #[test]
    fn partir_de_verificado_es_el_de_antes() {
        let ab = [b'a' as u16, b'b' as u16];
        let separadores = todas(&ab, 3);
        for t in todas(&ab, 8) {
            for sep in separadores.iter().filter(|s| !s.is_empty()) {
                let trozos: Vec<&[u16]> = verificado::partir(&t, sep)
                    .into_iter()
                    .map(|(a, b)| &t[a..b])
                    .collect();
                assert_eq!(trozos, viejo_partir(&t, sep), "{t:?} {sep:?}");
            }
        }
    }

    /// PART-063 (AC2): verificado::buscar es el IndexOf de antes y, con una aguja no vacía (las únicas que pasa
    /// parseos.rs), también el buscar de parseos.rs: queda uno solo.
    #[test]
    fn buscar_de_verificado_es_el_de_antes() {
        let ab = [b'a' as u16, b'b' as u16];
        let agujas = todas(&ab, 3);
        for t in todas(&ab, 7) {
            for aguja in &agujas {
                for desde in 0..=t.len() + 1 {
                    let r = verificado::buscar(&t, aguja, desde);
                    assert_eq!(r, viejo_buscar(&t, aguja, desde), "{t:?} {aguja:?} {desde}");
                    if !aguja.is_empty() {
                        assert_eq!(
                            r,
                            viejo_buscar_de_parseos(&t, desde, aguja),
                            "{t:?} {aguja:?} {desde}"
                        );
                    }
                }
            }
        }
    }

    // PART-062 (AC2): la versión f64 de barajar de antes de D97, como referencia de paridad.
    fn barajar_f64(n: usize, semilla: u32) -> Vec<usize> {
        fn mulberry32(a: &mut u32) -> f64 {
            *a = a.wrapping_add(0x6d2b79f5);
            let mut t = *a;
            t = (t ^ (t >> 15)).wrapping_mul(t | 1);
            t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
            f64::from(t ^ (t >> 14)) / 4294967296.0
        }
        let mut salida: Vec<usize> = (0..n).collect();
        let mut estado = semilla;
        for i in (1..n).rev() {
            let j = (mulberry32(&mut estado) * (i + 1) as f64).floor() as usize;
            salida.swap(i, j);
        }
        salida
    }

    /// PART-062 (AC2): barajar_indices, en enteros, da lo mismo que la versión f64 con n de 0 a 64 y 10.000 semillas.
    #[test]
    fn barajar_indices_da_lo_mismo_que_la_version_f64() {
        for n in 0..=64 {
            for k in 0..10_000u32 {
                // Semillas repartidas por todo u32, no solo las chicas.
                let semilla = k.wrapping_mul(2_654_435_761);
                assert_eq!(
                    verificado::barajar_indices(n, semilla),
                    barajar_f64(n, semilla),
                    "n={n} semilla={semilla}"
                );
            }
        }
    }

    /// PART-057 (AC6): los «dominios» de specs.json (donde su agente publica) delatan como su interfaz.
    #[test]
    fn los_dominios_de_specs_delatan_como_su_interfaz() {
        let specs = r#"{"specs":{"nuevo":{"clase":"investigador","newConversationUrl":"https://nuevo.example/","dominios":["archivos.nuevo-cdn.example"]}}}"#;
        let d = Delatores::de_la_ronda(specs, &["nuevo"]);
        let f = |s: &str, d: &Delatores| fugas(&u(s), d).len();
        assert_eq!(
            f(
                "https://archivos.nuevo-cdn.example/a.png https://otro.example/x",
                &d
            ),
            1
        );
        // MiniMax: el host de las imágenes que publica su agente (bench/resultados/minimax-57.json).
        let d = Delatores::de_la_ronda(&datos::SPECS_JSON, &["minimax"]);
        assert_eq!(
            f(
                "https://matrix-internal.oss-us-east-1.aliyuncs.com/a/b.png",
                &d
            ),
            1
        );
    }

    // PART-057 (AC4): un investigador sin «terminos» en specs.json tapa al menos su nombre visible.
    #[test]
    fn un_investigador_sin_terminos_tapa_su_nombre_visible() {
        let specs = r#"{"specs":{"nuevo":{"clase":"investigador","newConversationUrl":"https://nuevo.example/"}}}"#;
        let d = Delatores::de_la_ronda(specs, &["nuevo"]);
        assert_eq!(d.terminos(), ["Nuevo"]);
        let t: Vec<u16> = "Según Nuevo, sí".encode_utf16().collect();
        assert_eq!(
            String::from_utf16(&tapar(&t, &d).0).unwrap(),
            "Según ▮▮▮, sí"
        );
    }

    // PART-026 (4.3): tras reiniciar, el control sale de lo guardado junto al archivo.
    #[test]
    fn marcas_guardadas_sobreviven_al_reinicio_y_dan_la_lectura_real() {
        let dir = std::env::temp_dir().join(format!("cc-marcas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let nombre = "respuestas-2026-10-06-1200-abc123.txt";
        let archivo = dir.join(nombre);
        let marcas = vec![
            "[[CC-MARCA-0000-TK]]".to_string(),
            "[[CC-MARCA-0001-TK]]".to_string(),
            "[[CC-MARCA-FIN-TK]]".to_string(),
        ];
        guardar_marcas(&archivo, &marcas).unwrap();
        assert_eq!(
            ruta_de_marcas(&archivo),
            dir.join("respuestas-2026-10-06-1200-abc123.marcas")
        );
        assert_eq!(leer_marcas(&archivo), Some(marcas));
        let prompt = t(&format!(
            "Haz esto.\n\n=== ARCHIVO ADJUNTO: {nombre} ===\ncuerpo"
        ));
        assert_eq!(nombre_de_archivo_adjunto(&prompt).as_deref(), Some(nombre));
        let lectura = |cruda: &str| lectura_de_investigador(&dir, &prompt, &t(cruda), None);
        assert_eq!(
            lectura("ARCHIVO: [[CC-MARCA-0000-TK]] y [[CC-MARCA-FIN-TK]]\nH01 ..."),
            "entero"
        );
        assert_eq!(
            lectura("ARCHIVO: [[CC-MARCA-0000-OTRO]] y [[CC-MARCA-FIN-OTRO]]\nH01 ..."),
            "marcas-distintas"
        );
        assert_eq!(lectura("H01 sin la línea de archivo"), "sin-linea");
        assert_eq!(
            lectura("ARCHIVO: no pude leer el archivo adjunto"),
            "no-pudo-leer"
        );
        // Una revisión de pares pegada antes de este cambio no tiene .marcas: sigue sin poder comprobarse.
        let antigua = t(
            "Haz esto.\n\n=== ARCHIVO ADJUNTO: respuestas-2026-10-05-0900-ffffff.txt ===\ncuerpo",
        );
        assert_eq!(
            lectura_de_investigador(
                &dir,
                &antigua,
                &t("ARCHIVO: [[CC-MARCA-0000-TK]] y [[CC-MARCA-FIN-TK]]"),
                None
            ),
            "sin-marcas-registradas"
        );
        // Nombres que salen de la carpeta, con unidad o sin cierre: no se usan.
        for malo in ["../x.txt", "a\\b.txt", "C:x.txt", ".."] {
            let p = t(&format!("=== ARCHIVO ADJUNTO: {malo} ==="));
            assert_eq!(nombre_de_archivo_adjunto(&p), None, "{malo}");
        }
        assert_eq!(
            nombre_de_archivo_adjunto(&t("=== ARCHIVO ADJUNTO: x.txt")),
            None
        );
        // Un .marcas vacío no cuenta, y uno con CRLF se lee igual.
        let vacio = dir.join("vacio.txt");
        guardar_marcas(&vacio, &[]).unwrap();
        assert_eq!(leer_marcas(&vacio), None);
        std::fs::write(dir.join("crlf.marcas"), "a\r\nb").unwrap();
        assert_eq!(
            leer_marcas(&dir.join("crlf.txt")),
            Some(vec!["a".into(), "b".into()])
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // PART-027 (D2 a D5): el control de lectura de la captura en vivo y lo que dice la cabecera.
    #[test]
    fn el_control_de_lectura_en_vivo_avisa_solo_con_marcas_y_si_no_dio_entero() {
        let dir = std::env::temp_dir().join(format!("cc-lectura-vivo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let nombre = "respuestas-2026-11-23-0900-aaaaaa.txt";
        guardar_marcas(
            &dir.join(nombre),
            &["[[CC-MARCA-0000-TK]]".into(), "[[CC-MARCA-FIN-TK]]".into()],
        )
        .unwrap();
        let prompt = t(&format!(
            "Haz esto.\n\n=== ARCHIVO ADJUNTO: {nombre} ===\ncuerpo"
        ));
        let lectura = |cruda: &str| lectura_registrada(&dir, &prompt, &t(cruda), None);
        let entero = lectura("ARCHIVO: [[CC-MARCA-0000-TK]] y [[CC-MARCA-FIN-TK]]\nH01 ...");
        assert_eq!(entero, Some("entero"));
        assert_eq!(aviso_de_lectura("entero"), None);
        let distintas = lectura("ARCHIVO: [[CC-MARCA-0000-X]] y [[CC-MARCA-FIN-X]]\nH01 ...");
        assert_eq!(distintas, Some("marcas-distintas"));
        assert_eq!(
            aviso_de_lectura("marcas-distintas").as_deref(),
            Some(
                "el investigador no confirmó que leyó el archivo entero: las marcas de la primera línea no son las del archivo: leyó parcial o resumió. Revisa el panel o repite la revisión de pares en él."
            )
        );
        let sin_linea = lectura("H01 sin la línea de archivo");
        assert_eq!(sin_linea, Some("sin-linea"));
        assert!(aviso_de_lectura("sin-linea").unwrap().starts_with(
            "el investigador no confirmó que leyó el archivo entero: se saltó la primera línea ARCHIVO"
        ));
        // PART-028 (C7): tras los dos puntos va minúscula, en cada texto de lectura que avisa.
        for lectura in [
            "no-pudo-leer",
            "marcas-distintas",
            "sin-linea",
            "sin-marcas-registradas",
        ] {
            let aviso = aviso_de_lectura(lectura).unwrap();
            let tras = aviso.split_once(": ").unwrap().1;
            assert!(
                tras.chars().next().unwrap().is_lowercase(),
                "mayúscula tras los dos puntos en «{aviso}»"
            );
        }
        // D5: sin .marcas (pegada antes de 0.2.16) no hay control ni aviso nuevo, diga lo que diga la salida.
        let antigua = t(
            "Haz esto.\n\n=== ARCHIVO ADJUNTO: respuestas-2026-10-05-0900-ffffff.txt ===\ncuerpo",
        );
        assert_eq!(
            lectura_registrada(&dir, &antigua, &t("H01 sin la línea de archivo"), None),
            None
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn t(s: &str) -> Text {
        Text::from(s)
    }

    fn entero(v: &Value) -> i64 {
        match v {
            Value::Integer(n) => *n,
            _ => panic!("se esperaba entero: {v:?}"),
        }
    }

    fn textos(v: &Value) -> Vec<Text> {
        lista(v).iter().map(|x| texto_de(x).clone()).collect()
    }

    fn strs(v: &Value) -> Vec<String> {
        lista(v).iter().map(|x| str_de(x).to_string()).collect()
    }

    fn obj(campos: Vec<(&str, Value)>) -> Value {
        Value::Object(campos.into_iter().map(|(k, v)| (t(k), v)).collect())
    }

    fn vt(x: &Text) -> Value {
        Value::Text(x.clone())
    }

    fn vs(x: &str) -> Value {
        Value::Text(t(x))
    }

    fn vn(n: usize) -> Value {
        Value::Integer(n as i64)
    }

    fn json_de(v: &Value) -> Value {
        json::parse(str_de(v)).expect("JSON del vector")
    }

    fn etiquetadas(xs: &[(String, Text)]) -> Value {
        Value::List(
            xs.iter()
                .map(|(e, x)| obj(vec![("etiqueta", vs(e)), ("texto", vt(x))]))
                .collect(),
        )
    }

    fn sello(s: &[EntradaSello], con_codigo: bool) -> Value {
        Value::List(
            s.iter()
                .map(|s| {
                    let mut c = vec![
                        ("label", vs(&s.label)),
                        ("panelSourceId", vs(&s.panel_source_id)),
                        ("replyId", vt(&s.reply_id)),
                        ("attemptId", vt(&s.attempt_id)),
                    ];
                    if con_codigo {
                        c.push(("codigoEstable", vs(&s.codigo_estable)));
                    }
                    obj(c)
                })
                .collect(),
        )
    }

    /// Anonimizados usa panelSourceId/text; Cuerpos, proveedorId/texto/urlsCitadas.
    fn respuestas_de(entrada: &Value, cuerpos: bool) -> Vec<RespuestaParaOperar> {
        let (id, texto) = if cuerpos {
            ("proveedorId", "texto")
        } else {
            ("panelSourceId", "text")
        };
        lista(entrada)
            .iter()
            .map(|r| RespuestaParaOperar {
                proveedor_id: str_de(campo(r, id)).into(),
                reply_id: texto_de(campo(r, "replyId")).clone(),
                attempt_id: texto_de(campo(r, "attemptId")).clone(),
                texto: texto_de(campo(r, texto)).clone(),
                urls_citadas: if cuerpos {
                    textos(campo(r, "urlsCitadas"))
                } else {
                    Vec::new()
                },
            })
            .collect()
    }

    fn pool_cuerpos() -> Vec<String> {
        strs(&vector("PoolCuerpos"))
    }

    /// Referencias.g.cs:203 (SemillaCuerpos): constante de la Unity, sin vector propio.
    const SEMILLA_CUERPOS: u32 = 3680786241;

    #[test]
    fn revision_pares_el_hash_de_la_semilla_es_el_de_la_unity() {
        let obtenidos: Vec<i64> = lista(&vector("Semillas"))
            .iter()
            .map(|s| hash_semilla(texto_de(s)) as i64)
            .collect();
        let esperados: Vec<i64> = lista(&vector("HashSemillas")).iter().map(entero).collect();
        assert!(!obtenidos.is_empty());
        assert_eq!(obtenidos, esperados);
    }

    #[test]
    fn revision_pares_el_barajado_es_el_de_la_unity_y_no_toca_la_entrada() {
        let v = vector("Barajados");
        assert!(!lista(&v).is_empty());
        for caso in lista(&v) {
            let semilla = entero(campo(caso, "semilla")) as u32;
            let n = entero(campo(caso, "n")) as usize;
            let orden: Vec<usize> = lista(campo(caso, "orden"))
                .iter()
                .map(|x| entero(x) as usize)
                .collect();
            let entrada: Vec<usize> = (0..n).collect();
            assert_eq!(
                barajar(&entrada, semilla),
                orden,
                "semilla {semilla}, n {n}"
            );
            assert_eq!(entrada, (0..n).collect::<Vec<_>>());
        }
    }

    fn semillas_de_prueba(cuantas: usize) -> Vec<u32> {
        (0..cuantas)
            .map(|k| hash_semilla(&t(&format!("semilla-de-prueba-{k}"))))
            .collect()
    }

    #[test]
    fn revision_pares_el_barajado_es_uniforme() {
        let pool: Vec<usize> = (0..8).collect();
        let ordenes: Vec<Vec<usize>> = semillas_de_prueba(200)
            .iter()
            .map(|&s| barajar(&pool, s))
            .collect();
        let (mut coincidencias, mut pares) = (0u64, 0u64);
        for a in 0..ordenes.len() {
            for b in a + 1..ordenes.len() {
                pares += 1;
                coincidencias += (0..8).filter(|&i| ordenes[a][i] == ordenes[b][i]).count() as u64;
            }
        }
        let media = coincidencias as f64 / pares as f64;
        assert!((media - 1.0).abs() <= 0.15, "media {media}");
        let mut celdas = [[0u32; 8]; 8];
        for s in semillas_de_prueba(400) {
            for (pos, &e) in barajar(&pool, s).iter().enumerate() {
                celdas[e][pos] += 1;
            }
        }
        assert!(celdas.iter().flatten().all(|&c| (24..=76).contains(&c)));
    }

    /// Las listas de la Unity como dato de la prueba (tests/vectores no cambia): sus 30 términos, sus diez ids y
    /// los hosts de sus newConversationUrl.
    fn unity() -> Delatores {
        let terminos = strs(&vector("TerminosBloqueados"));
        let ids = strs(&vector("Conocidos"));
        let terminos: Vec<&str> = terminos.iter().map(String::as_str).collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        Delatores::con(&terminos, &ids, &DOMINIOS_UNITY)
    }

    const DOMINIOS_UNITY: [&str; 10] = [
        "chatgpt.com",
        "chat.z.ai",
        "claude.ai",
        "gemini.google.com",
        "grok.com",
        "chat.mistral.ai",
        "chat.qwen.ai",
        "kimi.ai",
        "chat.deepseek.com",
        "www.perplexity.ai",
    ];

    /// Todos los de specs.json investigando a la vez.
    fn todos() -> Delatores {
        let ids = datos::ids_de_la_ronda(&datos::SPECS_JSON);
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        Delatores::de_la_ronda(&datos::SPECS_JSON, &ids)
    }

    /// PART-055 (AC6): los términos de las specs son los de la Unity sin Groq ni OpenRouter (no son del consejo), más
    /// los de Muse y MiniMax (con su agente y su modelo, PART-057); el token y el orden del pool siguen siendo los de la Unity.
    #[test]
    fn revision_pares_terminos_token_y_conocidos_son_los_de_la_unity() {
        let mut unity = strs(&vector("TerminosBloqueados"));
        unity.retain(|t| t != "Groq" && t != "OpenRouter");
        unity.extend([
            "Muse".into(),
            "Meta AI".into(),
            "MiniMax".into(),
            "Mavis".into(),
            "M3.1".into(),
            "M4".into(),
        ]);
        let mut de_specs = todos().terminos().to_vec();
        unity.sort();
        de_specs.sort();
        assert_eq!(de_specs, unity);
        assert_eq!(str_de(&vector("TokenRedaccion")), TOKEN_REDACCION);
        assert_eq!(strs(&vector("Conocidos")), CONOCIDOS);
    }

    /// PART-055 (AC6, AC7): solo los investigadores de la ronda delatan. Kimi, que opera, no se tapa ni bloquea su
    /// URL; Claude, que investiga, sí.
    #[test]
    fn revision_pares_tapa_y_bloquea_solo_lo_de_los_investigadores_de_la_ronda() {
        let d = Delatores::de_la_ronda(&datos::SPECS_JSON, &["chatgpt", "claude"]);
        let (s, n) = tapar(&u("Claude cita a Kimi y a Moonshot"), &d);
        assert_eq!(
            (mostrar(&s), n),
            ("▮▮▮ cita a Kimi y a Moonshot".to_string(), 1)
        );
        let f = |s: &str| fugas(&u(s), &d).len();
        assert_eq!(f("https://claude.ai/chat/1 https://x.org/a?ref=chatgpt"), 2);
        assert_eq!(f("https://kimi.ai/chat/1 https://x.org/a?ref=kimi"), 0);
        assert!(armar_cuerpo_con_fuentes(&t("r"), &[t("https://www.kimi.ai/chat/1")], &d).is_ok());
        assert!(armar_cuerpo_con_fuentes(&t("r"), &[t("https://claude.ai/new")], &d).is_err());
    }

    #[test]
    fn revision_pares_anonimizar_da_etiquetas_textos_sello_y_conteo_de_la_unity() {
        let v = vector("Anonimizados");
        assert!(!lista(&v).is_empty());
        for caso in lista(&v) {
            let semilla = entero(campo(caso, "semilla")) as u32;
            let a = anonimizar_respuestas(
                &respuestas_de(&json_de(campo(caso, "entrada")), false),
                semilla,
                &unity(),
            );
            let obtenido = obj(vec![
                (
                    "labeled",
                    Value::List(
                        a.etiquetadas
                            .iter()
                            .map(|(l, x)| obj(vec![("label", vs(l)), ("text", vt(x))]))
                            .collect(),
                    ),
                ),
                ("seal", sello(&a.sello, false)),
                (
                    "redactions",
                    Value::List(
                        a.redacciones
                            .iter()
                            .map(|(l, n)| obj(vec![("label", vs(l)), ("count", vn(*n))]))
                            .collect(),
                    ),
                ),
            ]);
            assert_eq!(obtenido, json_de(campo(caso, "esperado")));
        }
    }

    #[test]
    fn revision_pares_las_urls_de_muse_delatan_como_las_de_los_demas() {
        let f = |s: &str| fugas(&u(s), &todos()).len();
        assert_eq!(f("https://muse.ai/thread/abc https://www.muse.ai/"), 2);
        assert_eq!(
            f("https://x.org/a?utm_source=muse https://x.org/a?r=muse.ai&b=1"),
            2
        );
        // Un nombre de modelo suyo, como «claude-3» en los demás.
        assert_eq!(f("https://x.org/a?model=muse-spark"), 1);
        // «muse» dentro de otra palabra no es el proveedor.
        assert_eq!(
            f("https://x.org/a?q=museum+of+amusement https://x.org/muse"),
            0
        );
    }

    #[test]
    fn revision_pares_muse_y_meta_ai_se_tapan_como_palabra_entera() {
        let (s, cuenta) = tapar(
            &u("Muse y META AI; el Museo, museum, la meta y Meta AIs"),
            &todos(),
        );
        assert_eq!(
            (mostrar(&s), cuenta),
            (
                "▮▮▮ y ▮▮▮; el Museo, museum, la meta y Meta AIs".to_string(),
                2
            )
        );
    }

    #[test]
    fn revision_pares_los_terminos_se_tapan_por_punto_de_codigo() {
        let tapado = |s: &str| {
            let (x, n) = tapar(&u(s), &todos());
            (mostrar(&x), n)
        };
        assert_eq!(tapado("Claude dice"), ("▮▮▮ dice".into(), 1));
        // 𝐀 (letra) y 𝟏 (dígito) vienen en pares de surrogates: el límite se mira por punto de código.
        assert_eq!(tapado("𝐀Claude y Claude𝟏"), ("𝐀Claude y Claude𝟏".into(), 0));
        assert_eq!(tapado("GPT-4o y GPT-5"), ("▮▮▮-4o y ▮▮▮".into(), 2));
    }

    // PART-058 (AC5): el orden de los P sale de la semilla de la ronda, con otro barajado que el de los O##.
    #[test]
    fn el_orden_de_los_p_cambia_con_la_semilla_y_no_es_el_de_los_o() {
        let pool = [
            "chatgpt", "gemini", "claude", "grok", "mistral", "muse", "minimax",
        ];
        let a = orden_de_los_p(&pool, &t("semilla-a"));
        let b = orden_de_los_p(&pool, &t("semilla-b"));
        assert_ne!(a, b, "dos semillas, dos permutaciones");
        assert_eq!(
            a,
            orden_de_los_p(&pool, &t("semilla-a")),
            "la misma semilla, la misma"
        );
        let mut ordenada = a.clone();
        ordenada.sort_unstable();
        let mut esperada = pool.to_vec();
        esperada.sort_unstable();
        assert_eq!(ordenada, esperada, "es una permutación del pool");
        for s in ["semilla-a", "semilla-b"] {
            assert_ne!(
                orden_de_los_p(&pool, &t(s)),
                barajar(&pool, hash_semilla(&t(s))),
                "no es el barajado de los O##"
            );
        }
    }

    #[test]
    fn revision_pares_los_codigos_estables_siguen_el_orden_del_pool() {
        let v = vector("Codigos");
        assert!(!lista(&v).is_empty());
        for caso in lista(&v) {
            let ids = strs(campo(caso, "ids"));
            let mapa = codigos_estables(&ids.iter().map(String::as_str).collect::<Vec<_>>());
            let claves = strs(campo(caso, "claves"));
            assert_eq!(mapa.len(), claves.len());
            let codigos: Vec<&str> = claves.iter().map(|k| mapa[k].as_str()).collect();
            assert_eq!(codigos, strs(campo(caso, "codigos")));
        }
    }

    #[test]
    fn revision_pares_la_query_solo_conserva_model() {
        let v = vector("Limpiezas");
        assert!(!lista(&v).is_empty());
        for caso in lista(&v) {
            let url = texto_de(campo(caso, "url"));
            assert_eq!(
                &limpiar_query_lista_blanca(url),
                texto_de(campo(caso, "limpia")),
                "{url:?}"
            );
        }
    }

    #[test]
    fn revision_pares_las_fugas_son_las_de_la_unity() {
        let v = vector("Fugas");
        assert!(!lista(&v).is_empty());
        for caso in lista(&v) {
            let texto = texto_de(campo(caso, "texto"));
            assert_eq!(
                fugas_de_proveedor_en_urls(texto, &unity()),
                textos(campo(caso, "fugas")),
                "{texto:?}"
            );
        }
    }

    #[test]
    fn revision_pares_una_direccion_de_fuente_en_un_hallazgo_pasa_y_una_de_chat_no() {
        // PART-038, E3: el hallazgo con estado trae la dirección pública de la fuente que el investigador abrió.
        let fuente =
            t("CONVERGENCIA|HECHOS|P1,P3|VERIFICADO|misma fecha (https://example.org/comunicado)");
        assert_eq!(
            fugas_de_proveedor_en_urls(&fuente, &todos()),
            Vec::<Text>::new()
        );
        let chat = t("CONVERGENCIA|HECHOS|P1|VERIFICADO|lo dice https://chatgpt.com/c/abc123");
        assert_eq!(fugas_de_proveedor_en_urls(&chat, &todos()).len(), 1);
    }

    #[test]
    fn revision_pares_una_fuente_de_docs_o_blog_de_un_proveedor_no_es_fuga() {
        for url in [
            "https://learn.chatgpt.com/guides/best-practices,",
            "https://platform.kimi.ai/docs/guide/use-thinking-models",
            "https://www.kimi.ai/blog/",
            "https://www.kimi.ai/blog/kimi-k2-6#:~:text=open",
            "https://kimi.ai/blog",
            "https://platform.claude.com/docs/claude-prompting",
            "http://sub.claude.ai/",
            "https://ai.google.dev/gemini-api/docs",
        ] {
            let texto = t(&format!("ver {url} y sigue"));
            assert_eq!(
                fugas_de_proveedor_en_urls(&texto, &todos()),
                Vec::<Text>::new(),
                "{url}"
            );
        }
        // /blogs-de-otro no es /blog: sigue siendo la interfaz.
        let url = "https://www.kimi.ai/blogs-de-otro";
        assert_eq!(
            fugas_de_proveedor_en_urls(&t(&format!("ver {url} y sigue")), &todos()),
            vec![t(url)]
        );
    }

    /// PART-031 (D49.2): las páginas públicas del proveedor (/blog, /help-center, /hub, /changelog, /docs) pasan
    /// con un prefijo de idioma opcional (/xx, /xx-YY, /xx-NNN); la interfaz de chat sigue siendo fuga, también
    /// con ese prefijo.
    #[test]
    fn revision_pares_paginas_publicas_con_prefijo_de_idioma_no_son_fuga() {
        for url in [
            "https://www.perplexity.ai/en-GB/changelog/x",
            "https://www.perplexity.ai/changelog/x",
            "https://chatgpt.com/es-419/docs/x",
            "https://claude.ai/help-center/x",
            "https://claude.ai/EN-us/Help-Center/x",
            "https://www.kimi.ai/en/blog/x",
            "https://www.perplexity.ai/fr/hub",
            "https://www.kimi.ai/help/features/abc",
            "https://www.kimi.ai/en/help/features/abc",
            "https://www.kimi.ai/help",
        ] {
            assert_eq!(
                fugas_de_proveedor_en_urls(&t(&format!("ver {url} y sigue")), &todos()),
                Vec::<Text>::new(),
                "{url}"
            );
        }
        for url in [
            "https://www.perplexity.ai/search/abc123",
            "https://www.perplexity.ai/en-GB/search/abc123",
            "https://chatgpt.com/c/abc123",
            "https://chatgpt.com/es-419/c/abc123",
            "https://chatgpt.com/share/abc123",
            "https://claude.ai/chat/abc123",
            "https://gemini.google.com/app/abc123",
            "https://www.kimi.ai/en",
            "https://www.kimi.ai/en/docsx/x",
            "https://www.kimi.ai/helpx/features/abc",
            "https://www.kimi.ai/en/helper",
            "https://www.kimi.ai/help/../chat/abc",
            "https://www.kimi.ai/docs/%2E%2e/c/abc",
        ] {
            assert_eq!(
                fugas_de_proveedor_en_urls(&t(&format!("ver {url} y sigue")), &todos()),
                vec![t(url)],
                "{url}"
            );
        }
    }

    #[test]
    fn revision_pares_un_enlace_a_la_interfaz_del_proveedor_sigue_siendo_fuga() {
        for url in [
            "https://chatgpt.com/share/abc123",
            "https://chatgpt.com/c/6812",
            "https://www.chatgpt.com/c/6812",
            "https://CLAUDE.AI/chat/1",
            "https://chat.z.ai/c/1",
            "https://gemini.google.com/app/abc",
            "https://grok.com/share/x",
            "https://chat.mistral.ai/chat/1",
            "https://chat.qwen.ai/c/1",
            "https://www.kimi.ai/chat/d1",
            "https://kimi.ai",
            "https://chat.deepseek.com/a/chat/s/1",
        ] {
            let texto = t(&format!("ver {url} y sigue"));
            assert_eq!(
                fugas_de_proveedor_en_urls(&texto, &todos()),
                vec![t(url)],
                "{url}"
            );
        }
    }

    #[test]
    fn revision_pares_el_cuerpo_limpio_pasa_y_el_que_delata_al_proveedor_tira() {
        let limpio = armar_cuerpo_con_fuentes(
            &t("texto de respuesta sin nada raro"),
            &[t("https://arxiv.org/abs/2212.10001")],
            &todos(),
        );
        assert!(limpio.is_ok());
        let delator = armar_cuerpo_con_fuentes(
            &t("texto de respuesta"),
            &[t("https://chatgpt.com/share/abc123")],
            &todos(),
        );
        assert!(delator.is_err());
    }

    /// AC de PART-004: una URL de la interfaz de un proveedor (claude.ai/new) bloquea la revisión de pares
    /// con el mismo aviso que la Unity.
    #[test]
    fn revision_pares_caso_de_falla_claude_ai_new_bloquea_con_el_aviso_de_la_unity() {
        let r = armar_cuerpo_con_fuentes(
            &t("Respuesta con fuente."),
            &[t("https://claude.ai/new")],
            &todos(),
        );
        println!("resultado: {r:?}");
        assert_eq!(
            r,
            Err("cuerpo anonimizado filtra identidad de proveedor por URL (1): https://claude.ai/new".into())
        );
    }

    #[test]
    fn revision_pares_el_cuerpo_con_fuentes_es_el_de_la_unity() {
        let v = vector("Armados");
        assert!(!lista(&v).is_empty());
        for caso in lista(&v) {
            let r = armar_cuerpo_con_fuentes(
                texto_de(campo(caso, "texto")),
                &textos(campo(caso, "urls")),
                &unity(),
            );
            match campo(caso, "error") {
                Value::Null => assert_eq!(&r.unwrap(), texto_de(campo(caso, "cuerpo"))),
                e => assert_eq!(r.unwrap_err(), str_de(e)),
            }
        }
    }

    #[test]
    fn revision_pares_las_marcas_van_en_el_primer_blanco_despues_del_intervalo() {
        let v = vector("Marcas");
        assert!(!lista(&v).is_empty());
        for caso in lista(&v) {
            let texto = texto_de(campo(caso, "texto"));
            let (con, marcas) = insertar_marcas_intercaladas(
                texto,
                str_de(campo(caso, "token")),
                entero(campo(caso, "intervalo")) as usize,
            );
            assert_eq!(&con, texto_de(campo(caso, "conMarcas")), "{texto:?}");
            assert_eq!(marcas, strs(campo(caso, "marcas")), "{texto:?}");
        }
        // OPE-010: 3.500 caracteres llevan 4 marcas.
        let (_, m) =
            insertar_marcas_intercaladas(&t(&"palabra ".repeat(3500 / 8)), "t", INTERVALO_MARCA);
        assert_eq!(m.len(), 4);
    }

    #[test]
    fn revision_pares_la_integridad_distingue_completo_truncado_e_indeterminado() {
        let v = vector("Integridades");
        let marcas = strs(&vector("MarcasIntegridad"));
        let estados: Vec<&str> = lista(&v)
            .iter()
            .map(|c| str_de(campo(c, "estado")))
            .collect();
        assert_eq!(
            estados,
            [
                "completo",
                "truncado",
                "truncado",
                "indeterminado",
                "truncado"
            ]
        );
        for caso in lista(&v) {
            let r = evaluar_integridad(texto_de(campo(caso, "respuesta")), &marcas);
            let nombre = str_de(campo(caso, "caso"));
            assert_eq!(r.estado, str_de(campo(caso, "estado")), "{nombre}");
            assert_eq!(
                r.esperadas as i64,
                entero(campo(caso, "esperadas")),
                "{nombre}"
            );
            assert_eq!(
                r.presentes as i64,
                entero(campo(caso, "presentes")),
                "{nombre}"
            );
            let faltantes: Vec<usize> = lista(campo(caso, "faltantes"))
                .iter()
                .map(|x| entero(x) as usize)
                .collect();
            assert_eq!(r.faltantes, faltantes, "{nombre}");
        }
    }

    #[test]
    fn revision_pares_la_perdida_se_localiza_en_el_segmento_que_cambio() {
        let v = vector("Perdidas");
        let marcas = strs(&vector("MarcasIntegridad"));
        let original = vector("ConMarcas");
        assert!(!lista(&v).is_empty());
        for caso in lista(&v) {
            let r = localizar_perdida(texto_de(&original), texto_de(campo(caso, "final")), &marcas);
            let obtenido = Value::List(
                r.iter()
                    .map(|p| {
                        obj(vec![
                            ("indice", vn(p.indice)),
                            ("largoOriginal", vn(p.largo_original)),
                            ("largoFinal", vn(p.largo_final)),
                            ("delta", Value::Integer(p.delta)),
                        ])
                    })
                    .collect(),
            );
            assert_eq!(obtenido, json_de(campo(caso, "segmentos")));
        }
    }

    #[test]
    fn revision_pares_la_comprobacion_cruzada_tira_si_el_cuerpo_incluye_la_respuesta_propia() {
        let marcas = |largo: usize| {
            insertar_marcas_intercaladas(&t(&"palabra ".repeat(largo / 8)), "t", INTERVALO_MARCA)
                .1
                .len()
        };
        assert!(comprobar_exclusion("chatgpt", marcas(14000), 14000).is_ok());
        let e = comprobar_exclusion("chatgpt", marcas(20000), 14000).unwrap_err();
        assert!(e.starts_with("cuerpo de chatgpt: "), "{e}");
        assert!(
            e.contains("marcas, esperadas ~14 (±3) a partir de \"pool menos la respuesta propia\""),
            "{e}"
        );
    }

    #[test]
    fn revision_pares_cada_cuerpo_excluye_la_respuesta_de_su_investigador() {
        let pool = pool_cuerpos();
        let pool: Vec<&str> = pool.iter().map(String::as_str).collect();
        let respuestas: Vec<RespuestaParaOperar> = pool
            .iter()
            .map(|id| RespuestaParaOperar {
                proveedor_id: id.to_string(),
                reply_id: t(&format!("r-{id}")),
                attempt_id: t(&format!("a-{id}")),
                texto: t(&"palabra ".repeat(5000 / 8)),
                urls_citadas: vec![],
            })
            .collect();
        let a = armar_cuerpos_por_investigador(&respuestas, &pool, &pool, 7, &todos(), &mut || {
            "t".into()
        })
        .unwrap();
        assert_eq!(a.cuerpos.len(), pool.len());
        for k in &a.cuerpos {
            let mut incluidos = k.proveedores_incluidos.clone();
            incluidos.sort();
            let mut esperados: Vec<String> = pool
                .iter()
                .filter(|id| **id != k.investigador_id)
                .map(|s| s.to_string())
                .collect();
            esperados.sort();
            assert_eq!(incluidos, esperados, "{}", k.investigador_id);
        }
    }

    #[test]
    fn revision_pares_los_cuerpos_son_los_de_la_unity() {
        let v = vector("Cuerpos");
        let pool = pool_cuerpos();
        let pool: Vec<&str> = pool.iter().map(String::as_str).collect();
        assert!(!lista(&v).is_empty());
        for caso in lista(&v) {
            let respuestas = respuestas_de(&json_de(campo(caso, "entrada")), true);
            let mut n = 0;
            let r = armar_cuerpos_por_investigador(
                &respuestas,
                &pool,
                &pool,
                SEMILLA_CUERPOS,
                &unity(),
                &mut || {
                    n += 1;
                    format!("tok{n}")
                },
            );
            if let e @ Value::Text(_) = campo(caso, "error") {
                assert_eq!(r.unwrap_err(), str_de(e));
                continue;
            }
            let a = r.unwrap();
            let cuerpos = a
                .cuerpos
                .iter()
                .map(|k| {
                    obj(vec![
                        ("investigadorId", vs(&k.investigador_id)),
                        ("cuerpo", vt(&k.cuerpo)),
                        (
                            "marcas",
                            Value::List(k.marcas.iter().map(|m| vs(m)).collect()),
                        ),
                        (
                            "proveedoresIncluidos",
                            Value::List(k.proveedores_incluidos.iter().map(|m| vs(m)).collect()),
                        ),
                        (
                            "respuestasParaInvestigador",
                            etiquetadas(&k.respuestas_para_investigador),
                        ),
                    ])
                })
                .collect();
            let obtenido = obj(vec![
                ("cuerpos", Value::List(cuerpos)),
                ("sello", sello(&a.sello, true)),
                ("respuestasTodas", etiquetadas(&a.respuestas_todas)),
            ]);
            assert_eq!(obtenido, json_de(campo(caso, "esperado")));
        }
    }

    fn respuestas_etiquetadas() -> Vec<(String, Text)> {
        lista(&json_de(&vector("Etiquetadas")))
            .iter()
            .map(|r| {
                (
                    str_de(campo(r, "etiqueta")).to_string(),
                    texto_de(campo(r, "texto")).clone(),
                )
            })
            .collect()
    }

    /// PART-022, B5: la cantidad de respuestas la pone la ronda; ninguna plantilla dice "seis".
    #[test]
    fn revision_pares_el_prompt_lleva_la_cantidad_de_respuestas_de_la_ronda() {
        let respuestas = respuestas_etiquetadas();
        let n = respuestas.len();
        let pregunta = Text::from("¿Qué dice la evidencia sobre X?");
        let sin_archivo = armar_prompt_revision_pares(&pregunta, &respuestas)
            .to_string_lossy()
            .into_owned();
        let (con_archivo, _) = armar_prompt_revision_pares_con_archivo(&pregunta, &respuestas);
        let con_archivo = con_archivo.to_string_lossy().into_owned();
        for t in [&sin_archivo, &con_archivo] {
            assert!(t.starts_with(&format!("Vas a leer {n} respuestas")));
            assert!(!t.contains("seis") && !t.contains("{{N}}"));
        }
    }

    /// PART-039 (B): las líneas LIMITACION llevan tres campos en vez de cinco (categoría, etiquetas y
    /// descripción; sin eje ni estado), en las dos plantillas (D60.2).
    #[test]
    fn revision_pares_la_limitacion_dice_tres_campos_en_vez_de_cinco_en_las_dos_plantillas() {
        let respuestas = respuestas_etiquetadas();
        let pregunta = Text::from("¿Qué dice la evidencia sobre X?");
        let sin_archivo = armar_prompt_revision_pares(&pregunta, &respuestas)
            .to_string_lossy()
            .into_owned();
        let (con_archivo, _) = armar_prompt_revision_pares_con_archivo(&pregunta, &respuestas);
        let con_archivo = con_archivo.to_string_lossy().into_owned();
        for t in [&sin_archivo, &con_archivo] {
            assert!(t.contains("tres campos en vez de cinco y no llevan eje ni estado"));
            assert!(!t.contains("en vez de cuatro"));
        }
    }

    #[test]
    #[ignore = "PART-022: los prompts se apartaron de la Unity a propósito (D35 a D38); el vector de la Unity ya no es el criterio, ver DESVIACIONES.md"]
    fn revision_pares_los_prompts_de_revision_pares_son_los_de_la_unity() {
        let v = vector("Prompts");
        let respuestas = respuestas_etiquetadas();
        assert!(!lista(&v).is_empty());
        for caso in lista(&v) {
            let pregunta = texto_de(campo(caso, "pregunta"));
            assert_eq!(
                &armar_prompt_revision_pares(pregunta, &respuestas),
                texto_de(campo(caso, "revision-pares"))
            );
            let (prompt, archivo) = armar_prompt_revision_pares_con_archivo(pregunta, &respuestas);
            assert_eq!(&prompt, texto_de(campo(caso, "revisionParesConArchivo")));
            assert_eq!(&archivo, texto_de(campo(caso, "cuerpoArchivo")));
        }
    }

    #[test]
    fn revision_pares_un_marcador_dentro_de_la_pregunta_queda_literal() {
        let v = vector("Prompts");
        let pregunta = texto_de(campo(&lista(&v)[1], "pregunta"));
        let prompt = armar_prompt_revision_pares(pregunta, &respuestas_etiquetadas());
        assert!(
            prompt
                .to_string_lossy()
                .contains(&*pregunta.to_string_lossy())
        );
    }

    fn reemplazar(x: &Text, de: &str, a: &str) -> Text {
        Text::from(x.as_str().expect("prompt sin surrogates").replace(de, a))
    }

    fn unidades(x: &Text) -> usize {
        x.to_utf16().len()
    }

    fn lineas(x: &Text) -> usize {
        x.to_utf16().iter().filter(|&&c| c == b'\n' as u16).count() + 1
    }

    // ESC-010 (T21): las diez cadenas sin las marcas, que pueden partirlas; después la igualdad
    // carácter por carácter, con \r\n y el espacio duro normalizados.
    #[test]
    fn prompts_la_revision_pares_escrita_se_verifica_como_en_la_unity() {
        let pregunta = t("¿La pregunta?");
        let respuestas = respuestas_etiquetadas();
        let (pegado, _) = insertar_marcas_intercaladas(
            &armar_prompt_revision_pares(&pregunta, &respuestas),
            "t",
            INTERVALO_MARCA,
        );
        let (con_archivo, _) = armar_prompt_revision_pares_con_archivo(&pregunta, &respuestas);
        assert_eq!(verificar_escritura(&pegado, &pegado), None);
        assert_eq!(verificar_escritura(&con_archivo, &con_archivo), None);
        let duro = reemplazar(&reemplazar(&pegado, "\n", "\r\n"), " ", "\u{A0}");
        assert_eq!(verificar_escritura(&pegado, &duro), None);
        let partido = reemplazar(
            &pegado,
            "LIMITACION:CORPUS",
            "LIMITACION:\n[[CC-MARCA-099-t]]\nCORPUS",
        );
        assert_eq!(verificar_escritura(&partido, &partido), None);
        assert_eq!(
            verificar_escritura(&pegado, &reemplazar(&pegado, "DIVERGENCIA", "DIVERGENC1A")),
            Some("prompt incompleto: faltan DIVERGENCIA".into())
        );
        let mut mas = pegado.clone();
        mas.push_str("x");
        let (l, n) = (lineas(&pegado), unidades(&pegado));
        assert_eq!(
            verificar_escritura(&pegado, &mas),
            Some(format!(
                "el compositor no es igual al prompt: {l} de {l} líneas, {} de {n} caracteres",
                n + 1
            ))
        );
    }

    // ESC-011 (T22): el prompt de un rol se verifica solo por igualdad, con la misma normalización.
    #[test]
    fn prompts_el_de_un_rol_se_verifica_por_igualdad() {
        let prompt = crate::prompts::armar_prompt_redactor(&t("¿La pregunta?"));
        let duro = reemplazar(&reemplazar(&prompt, "\n", "\r\n"), " ", "\u{A0}");
        assert_eq!(verificar_igualdad(&prompt, &duro), None);
        let (l, n) = (lineas(&prompt), unidades(&prompt));
        let sin_primero = Text::from_utf16(&prompt.to_utf16()[1..]);
        assert_eq!(
            verificar_igualdad(&prompt, &sin_primero),
            Some(format!(
                "el compositor no es igual al prompt: {l} de {l} líneas, {} de {n} caracteres",
                n - 1
            ))
        );
        assert_eq!(
            verificar_igualdad(&prompt, &Text::default()),
            Some(format!(
                "el compositor no es igual al prompt: 0 de {l} líneas, 0 de {n} caracteres"
            ))
        );
    }

    // PART-054 (AC2, E1 A): ChatGPT vuelve cada URL un chip y deja un espacio o un salto después de «(»; se tolera
    // solo eso, junto a un signo de puntuación ASCII y fuera de las marcas.
    #[test]
    fn la_comprobacion_tolera_solo_espacios_junto_a_la_puntuacion() {
        let e = t("Ver el comunicado oficial (https://example.org/c) y\n[[CC-MARCA-001-t]]\nfin.");
        let ok = |a: &str, b: &str| verificar_igualdad(&e, &reemplazar(&e, a, b)).is_none();
        assert!(ok("(https", "( https"));
        assert!(ok("(https", "(\nhttps"));
        assert!(ok("/c)", "/c )"));
        assert!(!ok("oficial", "oficiel"));
        assert!(!ok("oficial (", "oficial("));
        assert!(!ok("comunicado", "comu nicado"));
        assert!(!ok("CC-MARCA", "CC- MARCA"));
        let (pegado, _) = insertar_marcas_intercaladas(
            &armar_prompt_revision_pares(&t("¿La pregunta?"), &respuestas_etiquetadas()),
            "t",
            INTERVALO_MARCA,
        );
        let chip = reemplazar(&pegado, "LIMITACION:CORPUS", "LIMITACION:\nCORPUS");
        assert_eq!(verificar_escritura(&pegado, &chip), None);
    }

    // D62 (RED-002): las verificaciones al redactor sin nombres, barajadas con la semilla de la
    // ronda, A y B.
    #[test]
    fn prompts_las_verificaciones_se_anonimizan_como_en_la_unity() {
        let v = vector("VerificacionesAnonimas");
        assert!(!lista(&v).is_empty());
        for caso in lista(&v) {
            let entrada: Vec<(String, Text)> = lista(&json_de(campo(caso, "salidas")))
                .iter()
                .map(|s| {
                    (
                        str_de(campo(s, "verificadorId")).to_string(),
                        texto_de(campo(s, "texto")).clone(),
                    )
                })
                .collect();
            let semilla = texto_de(campo(caso, "semilla"));
            let (verificaciones, sello) = anonimizar_verificaciones(&entrada, semilla, &unity());
            let obtenido = obj(vec![
                ("verificaciones", etiquetadas(&verificaciones)),
                (
                    "sello",
                    Value::List(
                        sello
                            .iter()
                            .map(|(e, id)| {
                                obj(vec![("etiqueta", vs(e)), ("verificadorId", vs(id))])
                            })
                            .collect(),
                    ),
                ),
            ]);
            assert_eq!(obtenido, json_de(campo(caso, "esperado")), "{semilla:?}");
        }
    }

    #[test]
    fn una_marca_vacia_cuenta_como_presente_como_contains_de_la_unity() {
        // revisión PART-004 (F5): Cuerpos.cs usa respuesta.Contains(marca), que da true con "".
        let i = evaluar_integridad(&Text::from("abc"), &["".to_string()]);
        assert_eq!(i.estado, "completo");
        assert_eq!(i.presentes, 1);
    }

    /// PART-056 (AC1): con tres verificadores las letras son A, B y C, cada una con su verificador.
    #[test]
    fn tres_verificaciones_llevan_a_b_y_c() {
        let salidas: Vec<(String, Text)> = ["glm", "qwen", "perplexity"]
            .iter()
            .map(|id| {
                (
                    id.to_string(),
                    Text::from(format!("CONFIRMA|OFICIAL|H1|https://e.org/{id}|\"x\"").as_str()),
                )
            })
            .collect();
        let (verificaciones, sello) =
            anonimizar_verificaciones(&salidas, &Text::from("ronda-1"), &todos());
        let mut letras: Vec<String> = verificaciones.iter().map(|(l, _)| l.clone()).collect();
        letras.sort();
        assert_eq!(letras, ["A", "B", "C"]);
        let mut ids: Vec<String> = sello.iter().map(|(_, id)| id.to_string()).collect();
        ids.sort();
        assert_eq!(ids, ["glm", "perplexity", "qwen"]);
    }

    #[test]
    fn un_termino_o_dominio_vacio_no_cuenta() {
        let d = Delatores::con(&["", "X"], &["x"], &["", "www."]);
        assert_eq!(d.terminos(), ["X"]);
        assert!(d.dominios.is_empty());
    }
}

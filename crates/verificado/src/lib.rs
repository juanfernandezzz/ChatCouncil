//! D97: la lógica central que decide el anonimato y los roles de una ronda, demostrada con Verus en el CI
//! (`cargo verus verify`). Compila también con un `cargo build` normal: lo verificado es lo que se embarca.

use vstd::prelude::*;

verus! {

/// Un paso de mulberry32 (Math.imul y >>> de JS son la aritmética de u32 con desborde): el estado nuevo y la
/// salida, que antes se dividía por 2^32 en f64.
pub fn mulberry32(estado: u32) -> (u32, u32) {
    let a = estado.wrapping_add(0x6d2b79f5);
    let mut t = a;
    t = (t ^ (t >> 15u32)).wrapping_mul(t | 1);
    t ^= t.wrapping_add((t ^ (t >> 7u32)).wrapping_mul(t | 61));
    (a, t ^ (t >> 14u32))
}

/// floor(t / 2^32 · (i + 1)) en enteros: (t · (i + 1)) >> 32. Es lo mismo que en f64 porque con i < 2^21 el
/// producto queda bajo 2^53 y f64 lo representa exacto.
fn indice(t: u32, i: usize) -> (j: usize)
    requires
        i < 0x20_0000,
    ensures
        j <= i,
{
    let k: u64 = (i + 1) as u64;
    let tt: u64 = t as u64;
    proof {
        assert((tt as int) * (k as int) < 0x1_0000_0000 * (k as int)) by (nonlinear_arith)
            requires
                0 <= tt < 0x1_0000_0000,
                0 < k,
        ;
    }
    let x: u64 = tt * k;
    proof {
        assert(x >> 32u64 == x / 0x1_0000_0000) by (bit_vector);
        assert((x as int) / 0x1_0000_0000 < k as int) by (nonlinear_arith)
            requires
                0 <= x < 0x1_0000_0000 * (k as int),
        ;
    }
    (x >> 32u64) as usize
}

/// La posición de x después de cambiar las de i y j.
spec fn trueque(x: int, i: int, j: int) -> int {
    if x == i {
        j
    } else if x == j {
        i
    } else {
        x
    }
}

/// PART-062 (AC2): Fisher-Yates con mulberry32 sobre 0..n, en el mismo orden de sorteos que la Unity. Da una
/// permutación de 0..n: el largo es n, cada valor es menor que n y no hay repetidos. Verus demuestra la
/// permutación; que el orden sea el de la Unity lo prueba el test de paridad de revision_pares.rs.
pub fn barajar_indices(n: usize, semilla: u32) -> (r: Vec<usize>)
    requires
        n < 0x20_0000,
    ensures
        r@.len() == n,
        forall|k: int| 0 <= k < n ==> #[trigger] r@[k] < n,
        forall|a: int, b: int| 0 <= a < n && 0 <= b < n && a != b ==> #[trigger] r@[a] != #[trigger] r@[b],
{
    let mut r: Vec<usize> = Vec::new();
    let mut k: usize = 0;
    while k < n
        invariant
            k <= n,
            r@.len() == k,
            forall|m: int| 0 <= m < k ==> #[trigger] r@[m] as int == m,
        decreases n - k,
    {
        r.push(k);
        k += 1;
    }
    let mut estado = semilla;
    let mut i = n;
    while i > 1
        invariant
            i <= n,
            n < 0x20_0000,
            r@.len() == n,
            forall|k: int| 0 <= k < n ==> #[trigger] r@[k] < n,
            forall|a: int, b: int| 0 <= a < n && 0 <= b < n && a != b ==> #[trigger] r@[a] != #[trigger] r@[b],
        decreases i,
    {
        i -= 1;
        let (nuevo, t) = mulberry32(estado);
        estado = nuevo;
        let j = indice(t, i);
        let ghost antes = r@;
        let ri = r[i];
        let rj = r[j];
        r.set(i, rj);
        r.set(j, ri);
        proof {
            assert forall|a: int| 0 <= a < n implies #[trigger] r@[a] == antes[trueque(a, i as int, j as int)]
                && 0 <= trueque(a, i as int, j as int) < n by {}
            assert forall|a: int, b: int| 0 <= a < n && 0 <= b < n && a != b implies #[trigger] r@[a]
                != #[trigger] r@[b] by {
                assert(r@[a] == antes[trueque(a, i as int, j as int)]);
                assert(r@[b] == antes[trueque(b, i as int, j as int)]);
                assert(trueque(a, i as int, j as int) != trueque(b, i as int, j as int));
            }
        }
    }
    r
}

/// PART-062 (AC3), RON-003 e INV-RON-001 sobre índices: los índices libres (no ocupados por un rol), en su orden.
/// Ningún índice ocupado está, todo índice libre está y el orden de entrada se conserva.
pub fn libres(ocupado: &[bool]) -> (r: Vec<usize>)
    ensures
        forall|k: int| 0 <= k < r@.len() ==> #[trigger] r@[k] < ocupado@.len() && !ocupado@[r@[k] as int],
        forall|i: int|
            0 <= i < ocupado@.len() && !#[trigger] ocupado@[i] ==> exists|k: int|
                0 <= k < r@.len() && #[trigger] r@[k] as int == i,
        forall|a: int, b: int| 0 <= a < b < r@.len() ==> #[trigger] r@[a] < #[trigger] r@[b],
{
    let mut r: Vec<usize> = Vec::new();
    let mut i: usize = 0;
    while i < ocupado.len()
        invariant
            i <= ocupado@.len(),
            forall|k: int| 0 <= k < r@.len() ==> #[trigger] r@[k] < i && !ocupado@[r@[k] as int],
            forall|m: int|
                0 <= m < i && !#[trigger] ocupado@[m] ==> exists|k: int|
                    0 <= k < r@.len() && #[trigger] r@[k] as int == m,
            forall|a: int, b: int| 0 <= a < b < r@.len() ==> #[trigger] r@[a] < #[trigger] r@[b],
        decreases ocupado@.len() - i,
    {
        let ghost antes = r@;
        if !ocupado[i] {
            r.push(i);
        }
        proof {
            assert forall|m: int| 0 <= m < i + 1 && !#[trigger] ocupado@[m] implies exists|k: int|
                0 <= k < r@.len() && #[trigger] r@[k] as int == m by {
                if m < i {
                    let k = choose|k: int| 0 <= k < antes.len() && #[trigger] antes[k] as int == m;
                    assert(r@[k] == antes[k]);
                } else {
                    assert(r@[r@.len() - 1] as int == m);
                }
            }
        }
        i += 1;
    }
    r
}

/// PART-062 (AC4): qué archivos van a la página de un destino. duenos[i] es la posición en el pool del investigador
/// del archivo i; destino, la del destino (una fuera del pool si no investiga). Ningún archivo de un investigador
/// va a su propio destino y todo archivo de otro investigador va; lo que pasó el anonimato y entra en el tope de la
/// página lo decide después filtrar_para_la_pagina. Verus demuestra el filtro; las posiciones las calcula
/// Puerta::adjuntos_para y las prueba su test de nucleo.
pub fn van_al_destino(duenos: &[usize], destino: usize) -> (van: Vec<bool>)
    ensures
        van@.len() == duenos@.len(),
        forall|i: int| 0 <= i < duenos@.len() ==> (#[trigger] van@[i] <==> duenos@[i] != destino),
{
    let mut van: Vec<bool> = Vec::new();
    let mut i: usize = 0;
    while i < duenos.len()
        invariant
            i <= duenos@.len(),
            van@.len() == i,
            forall|k: int| 0 <= k < i ==> (#[trigger] van@[k] <==> duenos@[k] != destino),
        decreases duenos@.len() - i,
    {
        van.push(duenos[i] != destino);
        i += 1;
    }
    van
}

// ------------------------------------------------------------------ parseo (PART-063)

/// La clase \s de JS sobre una unidad UTF-16 (Js.EsBlanco); un surrogate nunca es blanco.
// Verus no admite RangeInclusive::contains: las comparaciones van a mano.
#[allow(clippy::manual_range_contains)]
pub open spec fn blanco(c: u16) -> bool {
    (0x9 <= c && c <= 0xd) || c == 0x20 || c == 0xa0 || c == 0x1680 || (0x2000 <= c && c <= 0x200a) || c
        == 0x2028 || c == 0x2029 || c == 0x202f || c == 0x205f || c == 0x3000 || c == 0xfeff
}

/// PART-063 (AC1): blanco, en ejecución.
// Verus no admite RangeInclusive::contains: las comparaciones van a mano.
#[allow(clippy::manual_range_contains)]
pub fn es_blanco(c: u16) -> (r: bool)
    ensures
        r == blanco(c),
{
    (0x9 <= c && c <= 0xd) || c == 0x20 || c == 0xa0 || c == 0x1680 || (0x2000 <= c && c <= 0x200a) || c
        == 0x2028 || c == 0x2029 || c == 0x202f || c == 0x205f || c == 0x3000 || c == 0xfeff
}

/// PART-063 (AC1): desde i, el primer índice que no es blanco, o el largo. No pasa del largo (salvo que i ya
/// estuviera fuera, y entonces lo devuelve tal cual) y todo lo que salta es blanco.
pub fn saltar_blancos(s: &[u16], i: usize) -> (r: usize)
    ensures
        i > s@.len() ==> r == i,
        i <= s@.len() ==> i <= r <= s@.len() && (forall|k: int| i <= k < r ==> blanco(#[trigger] s@[k])) && (r
            < s@.len() ==> !blanco(s@[r as int])),
{
    let mut r = i;
    while r < s.len() && es_blanco(s[r])
        invariant
            i <= r,
            i > s@.len() ==> r == i,
            i <= s@.len() ==> r <= s@.len(),
            forall|k: int| i <= k < r ==> blanco(#[trigger] s@[k]),
        decreases s@.len() - r,
    {
        r += 1;
    }
    r
}

/// PART-063 (AC1), Js.Trim: el trozo [i, j) de s sin los blancos de los extremos. Lo que quita es blanco y el
/// trozo, si no está vacío, no empieza ni termina en blanco.
pub fn trim(s: &[u16]) -> (r: (usize, usize))
    ensures
        r.0 <= r.1 <= s@.len(),
        forall|k: int| 0 <= k < r.0 ==> blanco(#[trigger] s@[k]),
        forall|k: int| r.1 <= k < s@.len() ==> blanco(#[trigger] s@[k]),
        r.0 < r.1 ==> !blanco(s@[r.0 as int]) && !blanco(s@[r.1 - 1]),
{
    let i = saltar_blancos(s, 0);
    let mut j = s.len();
    while j > i && es_blanco(s[j - 1])
        invariant
            i <= j <= s@.len(),
            forall|k: int| j <= k < s@.len() ==> blanco(#[trigger] s@[k]),
        decreases j,
    {
        j -= 1;
    }
    (i, j)
}

/// La aguja está en t desde p.
pub open spec fn esta_en(t: Seq<u16>, aguja: Seq<u16>, p: int) -> bool {
    0 <= p && p + aguja.len() <= t.len() && t.subrange(p, p + aguja.len()) == aguja
}

/// PART-063 (AC2), IndexOf ordinal desde `desde`: si devuelve una posición, la aguja está ahí y no está antes,
/// desde `desde`; si no devuelve nada, la aguja no está desde ese punto. Con una aguja vacía devuelve `desde`, aunque
/// pase del largo (como el IndexOf de antes).
pub fn buscar(t: &[u16], aguja: &[u16], desde: usize) -> (r: Option<usize>)
    ensures
        aguja@.len() == 0 ==> r == Some(desde),
        aguja@.len() > 0 ==> (match r {
            Some(p) => desde <= p && esta_en(t@, aguja@, p as int) && (forall|q: int|
                desde <= q < p ==> !esta_en(t@, aguja@, q)),
            None => forall|q: int| desde <= q ==> !esta_en(t@, aguja@, q),
        }),
{
    if aguja.is_empty() {
        return Some(desde);
    }
    // n es usize: así Verus sabe que p + k no desborda.
    let n = t.len();
    if desde > n || aguja.len() > n - desde {
        return None;
    }
    let mut p = desde;
    while p <= n - aguja.len()
        invariant
            n == t@.len(),
            desde <= p,
            0 < aguja@.len() <= t@.len(),
            forall|q: int| desde <= q < p ==> !esta_en(t@, aguja@, q),
        decreases t@.len() - p,
    {
        let mut k: usize = 0;
        while k < aguja.len() && t[p + k] == aguja[k]
            invariant
                n == t@.len(),
                k <= aguja@.len(),
                p + aguja@.len() <= t@.len(),
                forall|m: int| 0 <= m < k ==> t@[p + m] == #[trigger] aguja@[m],
            decreases aguja@.len() - k,
        {
            k += 1;
        }
        if k == aguja.len() {
            proof {
                assert(t@.subrange(p as int, p + aguja@.len()) =~= aguja@);
            }
            return Some(p);
        }
        proof {
            assert(t@.subrange(p as int, p + aguja@.len())[k as int] == t@[p + k]);
            assert(!esta_en(t@, aguja@, p as int));
        }
        p += 1;
    }
    proof {
        assert forall|q: int| desde <= q implies !esta_en(t@, aguja@, q) by {
            if q >= p {
                assert(q + aguja@.len() > t@.len());
            }
        }
    }
    None
}

/// En [a, b) de t no empieza el separador.
pub open spec fn sin_separador(t: Seq<u16>, separador: Seq<u16>, a: int, b: int) -> bool {
    forall|q: int| #![trigger esta_en(t, separador, q)] a <= q < b ==> !esta_en(t, separador, q)
}

/// PART-063 (AC3), String.Split ordinal por un separador no vacío: los trozos [a, b) de t. Unidos con el
/// separador rehacen t (el primero empieza en 0, el último termina en el largo y entre un trozo y el siguiente
/// está el separador) y en ningún trozo empieza el separador.
pub fn partir(t: &[u16], separador: &[u16]) -> (r: Vec<(usize, usize)>)
    requires
        separador@.len() > 0,
    ensures
        r@.len() > 0,
        r@[0].0 == 0,
        r@[r@.len() - 1].1 == t@.len(),
        forall|k: int|
            #![trigger r@[k]]
            0 <= k < r@.len() ==> r@[k].0 <= r@[k].1 <= t@.len() && sin_separador(
                t@,
                separador@,
                r@[k].0 as int,
                r@[k].1 as int,
            ),
        forall|k: int|
            #![trigger r@[k]]
            0 <= k < r@.len() - 1 ==> esta_en(t@, separador@, r@[k].1 as int) && r@[k + 1].0 == r@[k].1
                + separador@.len(),
{
    let mut r: Vec<(usize, usize)> = Vec::new();
    let mut desde: usize = 0;
    loop
        invariant
            separador@.len() > 0,
            desde <= t@.len(),
            r@.len() == 0 ==> desde == 0,
            r@.len() > 0 ==> r@[0].0 == 0 && esta_en(t@, separador@, r@[r@.len() - 1].1 as int) && desde
                == r@[r@.len() - 1].1 + separador@.len(),
            forall|k: int|
                #![trigger r@[k]]
                0 <= k < r@.len() ==> r@[k].0 <= r@[k].1 <= t@.len() && sin_separador(
                    t@,
                    separador@,
                    r@[k].0 as int,
                    r@[k].1 as int,
                ),
            forall|k: int|
                #![trigger r@[k]]
                0 <= k < r@.len() - 1 ==> esta_en(t@, separador@, r@[k].1 as int) && r@[k + 1].0 == r@[k].1
                    + separador@.len(),
        decreases t@.len() - desde,
    {
        let encontrado = buscar(t, separador, desde);
        let fin = encontrado.unwrap_or(t.len());
        proof {
            assert(desde <= fin <= t@.len());
            assert(sin_separador(t@, separador@, desde as int, fin as int));
        }
        let ghost antes = r@;
        r.push((desde, fin));
        proof {
            assert(r@[r@.len() - 1] == (desde, fin));
            if antes.len() > 0 {
                assert(r@[0] == antes[0]);
            }
            assert forall|k: int|
                #![trigger r@[k]]
                0 <= k < r@.len() implies r@[k].0 <= r@[k].1 <= t@.len() && sin_separador(
                    t@,
                    separador@,
                    r@[k].0 as int,
                    r@[k].1 as int,
                ) by {
                if k < antes.len() {
                    assert(r@[k] == antes[k]);
                }
            }
            assert forall|k: int|
                #![trigger r@[k]]
                0 <= k < r@.len() - 1 implies esta_en(t@, separador@, r@[k].1 as int) && r@[k + 1].0
                    == r@[k].1 + separador@.len() by {
                assert(r@[k] == antes[k]);
                if k + 1 < antes.len() {
                    assert(r@[k + 1] == antes[k + 1]);
                }
            }
        }
        match encontrado {
            Some(_) => {
                desde = fin + separador.len();
            },
            None => {
                return r;
            },
        }
    }
}

/// El salto \r?\n ocupa [a, b) de s.
pub open spec fn salto_en(s: Seq<u16>, a: int, b: int) -> bool {
    (b == a + 1 && s[a] == 10) || (b == a + 2 && s[a] == 13 && s[a + 1] == 10)
}

/// En [a, b) de s no está c.
#[verifier::opaque]
pub open spec fn no_esta(s: Seq<u16>, c: u16, a: int, b: int) -> bool {
    forall|q: int| a <= q < b ==> #[trigger] s[q] != c
}

proof fn lema_no_esta_vacio(s: Seq<u16>, c: u16, a: int)
    ensures
        no_esta(s, c, a, a),
{
    reveal(no_esta);
}

proof fn lema_sigue_no_esta(s: Seq<u16>, c: u16, a: int, i: int)
    requires
        no_esta(s, c, a, i),
        s[i] != c,
    ensures
        no_esta(s, c, a, i + 1),
{
    reveal(no_esta);
}

/// En [a, b) de s no hay \n.
pub open spec fn sin_salto(s: Seq<u16>, a: int, b: int) -> bool {
    no_esta(s, 10, a, b)
}

/// La línea k que arma lineas: el trozo k de partir por \n, sin su \r final salvo en el último trozo.
pub open spec fn sin_cr_final(s: Seq<u16>, p: Seq<(usize, usize)>, k: int) -> (usize, usize) {
    if k < p.len() - 1 && p[k].0 < p[k].1 && s[p[k].1 - 1] == 13 {
        (p[k].0, (p[k].1 - 1) as usize)
    } else {
        p[k]
    }
}

/// Con un separador que es un solo \n, «no empieza el separador» quiere decir «no hay \n».
proof fn lema_sin_salto_de_partir(s: Seq<u16>, salto: Seq<u16>, a: int, b: int, f: int)
    requires
        salto.len() == 1,
        salto[0] == 10,
        0 <= a <= f <= b <= s.len(),
        sin_separador(s, salto, a, b),
    ensures
        sin_salto(s, a, f),
{
    reveal(no_esta);
    assert forall|q: int| a <= q < f implies #[trigger] s[q] != 10 by {
        assert(!esta_en(s, salto, q));
        if s[q] == 10 {
            assert(s.subrange(q, q + 1) =~= salto);
        }
    }
}

/// Con un separador que es un solo \n, el separador en b es un \n en b.
proof fn lema_salto_de_partir(s: Seq<u16>, salto: Seq<u16>, b: int)
    requires
        salto.len() == 1,
        salto[0] == 10,
        esta_en(s, salto, b),
    ensures
        0 <= b < s.len(),
        s[b] == 10,
{
    assert(s.subrange(b, b + 1)[0] == s[b]);
}

/// Las líneas que salen de los trozos de partir por \n cumplen lo que promete lineas.
proof fn lema_lineas(s: Seq<u16>, salto: Seq<u16>, p: Seq<(usize, usize)>, r: Seq<(usize, usize)>)
    requires
        salto.len() == 1,
        salto[0] == 10,
        p.len() > 0,
        p[0].0 == 0,
        p[p.len() - 1].1 == s.len(),
        forall|k: int|
            #![trigger p[k]]
            0 <= k < p.len() ==> p[k].0 <= p[k].1 <= s.len() && sin_separador(s, salto, p[k].0 as int, p[k].1 as int),
        forall|k: int|
            #![trigger p[k]]
            0 <= k < p.len() - 1 ==> esta_en(s, salto, p[k].1 as int) && p[k + 1].0 == p[k].1 + salto.len(),
        r.len() == p.len(),
        forall|k: int| #![trigger r[k]] 0 <= k < r.len() ==> r[k] == sin_cr_final(s, p, k),
    ensures
        r.len() > 0,
        r[0].0 == 0,
        r[r.len() - 1].1 == s.len(),
        forall|k: int|
            #![trigger r[k]]
            0 <= k < r.len() ==> r[k].0 <= r[k].1 <= s.len() && sin_salto(s, r[k].0 as int, r[k].1 as int),
        forall|k: int|
            #![trigger r[k]]
            0 <= k < r.len() - 1 ==> salto_en(s, r[k].1 as int, r[k + 1].0 as int) && (r[k + 1].0 == r[k].1 + 1
                ==> r[k].0 == r[k].1 || s[r[k].1 - 1] != 13),
{
    assert(r[0] == sin_cr_final(s, p, 0));
    assert(r[r.len() - 1] == sin_cr_final(s, p, r.len() - 1));
    assert forall|k: int|
        #![trigger r[k]]
        0 <= k < r.len() implies r[k].0 <= r[k].1 <= s.len() && sin_salto(s, r[k].0 as int, r[k].1 as int) by {
        assert(r[k] == sin_cr_final(s, p, k));
        assert(p[k].0 <= p[k].1 <= s.len() && sin_separador(s, salto, p[k].0 as int, p[k].1 as int));
        lema_sin_salto_de_partir(s, salto, p[k].0 as int, p[k].1 as int, r[k].1 as int);
    }
    assert forall|k: int|
        #![trigger r[k]]
        0 <= k < r.len() - 1 implies salto_en(s, r[k].1 as int, r[k + 1].0 as int) && (r[k + 1].0 == r[k].1 + 1
            ==> r[k].0 == r[k].1 || s[r[k].1 - 1] != 13) by {
        assert(r[k] == sin_cr_final(s, p, k));
        assert(r[k + 1] == sin_cr_final(s, p, k + 1));
        assert(p[k].0 <= p[k].1 <= s.len());
        assert(esta_en(s, salto, p[k].1 as int) && p[k + 1].0 == p[k].1 + 1);
        lema_salto_de_partir(s, salto, p[k].1 as int);
    }
}

/// Quita el \r final de cada trozo [a, b) de s, salvo del último.
fn quitar_cr_final(s: &[u16], trozos: Vec<(usize, usize)>) -> (r: Vec<(usize, usize)>)
    requires
        forall|k: int| #![trigger trozos@[k]] 0 <= k < trozos@.len() ==> trozos@[k].1 <= s@.len(),
    ensures
        r@.len() == trozos@.len(),
        forall|k: int| #![trigger r@[k]] 0 <= k < r@.len() ==> r@[k] == sin_cr_final(s@, trozos@, k),
{
    let ghost p = trozos@;
    let mut r = trozos;
    let n = r.len();
    let mut j: usize = 0;
    while j < n
        invariant
            n == p.len(),
            r@.len() == n,
            j <= n,
            forall|k: int| #![trigger p[k]] 0 <= k < n ==> p[k].1 <= s@.len(),
            forall|k: int| #![trigger r@[k]] 0 <= k < j ==> r@[k] == sin_cr_final(s@, p, k),
            forall|k: int| #![trigger r@[k]] j <= k < n ==> r@[k] == p[k],
        decreases n - j,
    {
        let trozo = r[j];
        let a = trozo.0;
        let b = trozo.1;
        proof {
            assert(r@[j as int] == p[j as int]);
            assert(b <= s@.len());
        }
        if j + 1 < n && a < b && s[b - 1] == 13 {
            r[j] = (a, b - 1);
        }
        proof {
            assert(r@[j as int] == sin_cr_final(s@, p, j as int));
        }
        j += 1;
    }
    r
}

/// PART-063 (AC3), SaltoDeLinea.Split por \r?\n: las líneas [a, b) de s. Unidas con sus saltos rehacen s (la
/// primera empieza en 0, la última termina en el largo y entre una y la siguiente hay un \n o un \r\n) y ninguna
/// tiene un \n. Un \r justo antes del \n va con el salto: si el salto es un \n solo, la línea no termina en \r.
/// Son los trozos de partir por \n, sin su \r final salvo en el último (E1 de la Serie E: A).
// vec! no tiene spec en vstd: el separador se arma con push.
#[allow(clippy::vec_init_then_push)]
pub fn lineas(s: &[u16]) -> (r: Vec<(usize, usize)>)
    ensures
        r@.len() > 0,
        r@[0].0 == 0,
        r@[r@.len() - 1].1 == s@.len(),
        forall|k: int|
            #![trigger r@[k]]
            0 <= k < r@.len() ==> r@[k].0 <= r@[k].1 <= s@.len() && sin_salto(s@, r@[k].0 as int, r@[k].1 as int),
        forall|k: int|
            #![trigger r@[k]]
            0 <= k < r@.len() - 1 ==> salto_en(s@, r@[k].1 as int, r@[k + 1].0 as int) && (r@[k + 1].0 == r@[k].1
                + 1 ==> r@[k].0 == r@[k].1 || s@[r@[k].1 - 1] != 13),
{
    let mut salto: Vec<u16> = Vec::with_capacity(1);
    salto.push(10);
    let trozos = partir(s, salto.as_slice());
    let ghost p = trozos@;
    let r = quitar_cr_final(s, trozos);
    proof {
        lema_lineas(s@, salto@, p, r@);
    }
    r
}

/// En [a, b) de s hay dos \n o más.
#[verifier::opaque]
pub open spec fn dos_saltos(s: Seq<u16>, a: int, b: int) -> bool {
    exists|p: int, q: int| #![trigger s[p], s[q]] a <= p < q < b && s[p] == 10 && s[q] == 10
}

/// [a, b) de s separa párrafos: no está vacío, es todo blanco y tiene dos \n o más.
#[verifier::opaque]
pub open spec fn corte(s: Seq<u16>, a: int, b: int) -> bool {
    a < b && (forall|q: int| a <= q < b ==> blanco(#[trigger] s[q])) && dos_saltos(s, a, b)
}

/// Ningún tramo de [a, b) de s separa párrafos.
#[verifier::opaque]
pub open spec fn sin_corte(s: Seq<u16>, a: int, b: int) -> bool {
    forall|x: int, y: int| a <= x <= y <= b ==> !#[trigger] corte(s, x, y)
}

proof fn lema_dos_saltos(s: Seq<u16>, a: int, p: int, q: int, b: int)
    requires
        a <= p < q < b,
        s[p] == 10,
        s[q] == 10,
    ensures
        dos_saltos(s, a, b),
{
    reveal(dos_saltos);
}

proof fn lema_no_dos_saltos(s: Seq<u16>, a: int, b: int, primero: int, saltos: int)
    requires
        0 <= saltos < 2,
        saltos == 0 ==> forall|p: int| a <= p < b ==> #[trigger] s[p] != 10,
        saltos == 1 ==> forall|p: int| a <= p < b && p != primero ==> #[trigger] s[p] != 10,
    ensures
        !dos_saltos(s, a, b),
{
    reveal(dos_saltos);
    if dos_saltos(s, a, b) {
        let (p, q) = choose|p: int, q: int| #![trigger s[p], s[q]] a <= p < q < b && s[p] == 10 && s[q] == 10;
        assert(s[p] == 10 && s[q] == 10);
    }
}

proof fn lema_es_corte(s: Seq<u16>, a: int, b: int)
    requires
        a < b,
        forall|q: int| a <= q < b ==> blanco(#[trigger] s[q]),
        dos_saltos(s, a, b),
    ensures
        corte(s, a, b),
{
    reveal(corte);
}

proof fn lema_sin_corte_vacio(s: Seq<u16>, a: int)
    ensures
        sin_corte(s, a, a),
{
    reveal(sin_corte);
    reveal(corte);
}

/// Un no blanco no cierra ningún corte.
proof fn lema_sigue_sin_corte(s: Seq<u16>, desde: int, i: int)
    requires
        0 <= desde <= i < s.len(),
        sin_corte(s, desde, i),
        !blanco(s[i]),
    ensures
        sin_corte(s, desde, i + 1),
{
    reveal(sin_corte);
    reveal(corte);
    assert forall|x: int, y: int| desde <= x <= y <= i + 1 implies !#[trigger] corte(s, x, y) by {
        if y == i + 1 && x < y {
            assert(!blanco(s[i]));
        }
    }
}

/// Un tramo en blanco con menos de dos \n, después de un no blanco, no agrega cortes.
proof fn lema_tramo_sin_corte(s: Seq<u16>, desde: int, i: int, fin: int)
    requires
        0 <= desde <= i < fin <= s.len(),
        sin_corte(s, desde, i),
        i > 0 ==> !blanco(s[i - 1]),
        !dos_saltos(s, i, fin),
    ensures
        sin_corte(s, desde, fin),
{
    reveal(sin_corte);
    reveal(corte);
    reveal(dos_saltos);
    assert forall|x: int, y: int| desde <= x <= y <= fin implies !#[trigger] corte(s, x, y) by {
        if x < y && y > i {
            if x < i {
                assert(!blanco(s[i - 1]));
            } else if corte(s, x, y) {
                let (p, q) = choose|p: int, q: int|
                    #![trigger s[p], s[q]]
                    x <= p < q < y && s[p] == 10 && s[q] == 10;
                assert(i <= p < q < fin && s[p] == 10 && s[q] == 10);
            }
        }
    }
}

/// PART-063 (AC3), SeparadorDeParrafos.Split: los párrafos [a, b) de s, cortados en cada tramo en blanco con dos
/// saltos o más. Unidos con sus cortes rehacen s (el primero empieza en 0, el último termina en el largo y entre
/// uno y el siguiente hay un corte) y ningún párrafo contiene un corte. Cada corte es el tramo en blanco entero:
/// antes y después de él no hay blanco.
pub fn parrafos(s: &[u16]) -> (r: Vec<(usize, usize)>)
    ensures
        r@.len() > 0,
        r@[0].0 == 0,
        r@[r@.len() - 1].1 == s@.len(),
        forall|k: int|
                #![trigger r@[k]]
                0 <= k < r@.len() ==> r@[k].0 <= r@[k].1 <= s@.len() && sin_corte(
                    s@,
                    r@[k].0 as int,
                    r@[k].1 as int,
                ),
        forall|k: int|
                #![trigger r@[k]]
                0 <= k < r@.len() - 1 ==> corte(s@, r@[k].1 as int, r@[k + 1].0 as int) && (r@[k].1 == 0
                    || !blanco(s@[r@[k].1 - 1])) && (r@[k + 1].0 == s@.len() || !blanco(s@[r@[k + 1].0 as int])),
{
    let mut r: Vec<(usize, usize)> = Vec::new();
    let mut desde: usize = 0;
    let mut i: usize = 0;
    proof {
        lema_sin_corte_vacio(s@, 0);
    }
    while i < s.len()
        invariant
            desde <= i <= s@.len(),
            0 < i < s@.len() && blanco(s@[i as int]) ==> !blanco(s@[i - 1]),
            sin_corte(s@, desde as int, i as int),
            r@.len() == 0 ==> desde == 0,
            r@.len() > 0 ==> r@[0].0 == 0 && corte(s@, r@[r@.len() - 1].1 as int, desde as int) && (r@[r@.len()
                - 1].1 == 0 || !blanco(s@[r@[r@.len() - 1].1 - 1])) && (desde == s@.len() || !blanco(
                s@[desde as int],
            )),
            forall|k: int|
                #![trigger r@[k]]
                0 <= k < r@.len() ==> r@[k].0 <= r@[k].1 <= s@.len() && sin_corte(
                    s@,
                    r@[k].0 as int,
                    r@[k].1 as int,
                ),
            forall|k: int|
                #![trigger r@[k]]
                0 <= k < r@.len() - 1 ==> corte(s@, r@[k].1 as int, r@[k + 1].0 as int) && (r@[k].1 == 0
                    || !blanco(s@[r@[k].1 - 1])) && (r@[k + 1].0 == s@.len() || !blanco(s@[r@[k + 1].0 as int])),
        decreases s@.len() - i,
    {
        if es_blanco(s[i]) {
            let fin = saltar_blancos(s, i);
            // ¿Hay dos \n en el tramo [i, fin)?
            let mut saltos: usize = 0;
            let ghost mut primero: int = i as int;
            let mut k: usize = i;
            while k < fin && saltos < 2
                invariant
                    i <= k <= fin <= s@.len(),
                    saltos <= 2,
                    saltos == 0 ==> forall|p: int| i <= p < k ==> #[trigger] s@[p] != 10,
                    saltos == 1 ==> i <= primero < k && s@[primero] == 10 && forall|p: int|
                        i <= p < k && p != primero ==> #[trigger] s@[p] != 10,
                    saltos == 2 ==> dos_saltos(s@, i as int, fin as int),
                decreases fin - k,
            {
                if s[k] == 10 {
                    proof {
                        if saltos == 0 {
                            primero = k as int;
                        } else {
                            lema_dos_saltos(s@, i as int, primero, k as int, fin as int);
                        }
                    }
                    saltos += 1;
                }
                k += 1;
            }
            if saltos == 2 {
                let ghost antes = r@;
                r.push((desde, i));
                proof {
                    lema_es_corte(s@, i as int, fin as int);
                    lema_sin_corte_vacio(s@, fin as int);
                    assert(r@[r@.len() - 1] == (desde, i));
                    if antes.len() > 0 {
                        assert(r@[0] == antes[0]);
                    }
                    assert forall|k: int|
                        #![trigger r@[k]]
                        0 <= k < r@.len() implies r@[k].0 <= r@[k].1 <= s@.len() && sin_corte(
                            s@,
                            r@[k].0 as int,
                            r@[k].1 as int,
                        ) by {
                        if k < antes.len() {
                            assert(r@[k] == antes[k]);
                        }
                    }
                    assert forall|k: int|
                        #![trigger r@[k]]
                        0 <= k < r@.len() - 1 implies corte(s@, r@[k].1 as int, r@[k + 1].0 as int) && (r@[k].1 == 0
                            || !blanco(s@[r@[k].1 - 1])) && (r@[k + 1].0 == s@.len() || !blanco(s@[r@[k + 1].0 as int])) by {
                        assert(r@[k] == antes[k]);
                        if k + 1 < antes.len() {
                            assert(r@[k + 1] == antes[k + 1]);
                        }
                    }
                }
                desde = fin;
            } else {
                proof {
                    lema_no_dos_saltos(s@, i as int, fin as int, primero, saltos as int);
                    lema_tramo_sin_corte(s@, desde as int, i as int, fin as int);
                }
            }
            i = fin;
        } else {
            proof {
                lema_sigue_sin_corte(s@, desde as int, i as int);
            }
            i += 1;
        }
    }
    let ghost antes = r@;
    r.push((desde, s.len()));
    proof {
        assert(r@[r@.len() - 1].0 == desde && r@[r@.len() - 1].1 == s@.len());
        if antes.len() > 0 {
            assert(r@[0] == antes[0]);
        }
        assert forall|k: int|
            #![trigger r@[k]]
            0 <= k < r@.len() implies r@[k].0 <= r@[k].1 <= s@.len() && sin_corte(
                s@,
                r@[k].0 as int,
                r@[k].1 as int,
            ) by {
            if k < antes.len() {
                assert(r@[k] == antes[k]);
            }
        }
        assert forall|k: int|
            #![trigger r@[k]]
            0 <= k < r@.len() - 1 implies corte(s@, r@[k].1 as int, r@[k + 1].0 as int) && (r@[k].1 == 0
                || !blanco(s@[r@[k].1 - 1])) && (r@[k + 1].0 == s@.len() || !blanco(s@[r@[k + 1].0 as int])) by {
            assert(r@[k] == antes[k]);
            if k + 1 < antes.len() {
                assert(r@[k + 1] == antes[k + 1]);
            }
        }
    }
    r
}

/// Cuántas veces está c en [a, b) de s.
pub open spec fn cuenta(s: Seq<u16>, c: u16, a: int, b: int) -> int
    decreases b - a,
{
    if b <= a {
        0
    } else {
        cuenta(s, c, a, b - 1) + if s[b - 1] == c {
            1int
        } else {
            0int
        }
    }
}

proof fn lema_cuenta_suma(s: Seq<u16>, c: u16, a: int, m: int, b: int)
    requires
        a <= m <= b,
    ensures
        cuenta(s, c, a, b) == cuenta(s, c, a, m) + cuenta(s, c, m, b),
    decreases b - m,
{
    if b > m {
        lema_cuenta_suma(s, c, a, m, b - 1);
    }
}

proof fn lema_cuenta_cero(s: Seq<u16>, c: u16, a: int, b: int)
    requires
        no_esta(s, c, a, b),
    ensures
        cuenta(s, c, a, b) == 0,
    decreases b - a,
{
    reveal(no_esta);
    if b > a {
        lema_cuenta_cero(s, c, a, b - 1);
    }
}

proof fn lema_cuenta_no_negativa(s: Seq<u16>, c: u16, a: int, b: int)
    ensures
        cuenta(s, c, a, b) >= 0,
    decreases b - a,
{
    if b > a {
        lema_cuenta_no_negativa(s, c, a, b - 1);
    }
}

/// Cuántos campos da campos(_, n) cuando devuelve Some: n, o uno si n es 0.
pub open spec fn esperados(n: usize) -> int {
    if n == 0 {
        1
    } else {
        n as int
    }
}

/// En [a, b) de l no hay "|".
pub open spec fn sin_barra(l: Seq<u16>, a: int, b: int) -> bool {
    no_esta(l, 124, a, b)
}

/// PART-063 (AC4), Parseos.SplitCampos: exactamente esperados(n) campos [a, b) de l separados por "|", el
/// último con el resto. Devuelve Some justo cuando l tiene al menos esperados(n) - 1 barras; entonces los campos,
/// unidos con sus barras, rehacen l y ninguno antes del último tiene una barra.
pub fn campos(l: &[u16], n: usize) -> (r: Option<Vec<(usize, usize)>>)
    ensures
        match r {
            Some(v) => cuenta(l@, 124, 0, l@.len() as int) >= esperados(n) - 1 && v@.len() == esperados(n)
                && v@[0].0 == 0 && v@[v@.len() - 1].1 == l@.len() && (forall|k: int|
                #![trigger v@[k]]
                0 <= k < v@.len() ==> v@[k].0 <= v@[k].1 <= l@.len()) && (forall|k: int|
                #![trigger v@[k]]
                0 <= k < v@.len() - 1 ==> l@[v@[k].1 as int] == 124 && v@[k + 1].0 == v@[k].1 + 1 && sin_barra(
                    l@,
                    v@[k].0 as int,
                    v@[k].1 as int,
                )),
            None => cuenta(l@, 124, 0, l@.len() as int) < esperados(n) - 1,
        },
{
    let mut r: Vec<(usize, usize)> = Vec::with_capacity(n);
    let mut desde: usize = 0;
    let mut j: usize = 1;
    while j < n
        invariant
            1 <= j,
            n == 0 ==> j == 1,
            n > 0 ==> j <= n,
            r@.len() == j - 1,
            desde <= l@.len(),
            cuenta(l@, 124, 0, desde as int) == j - 1,
            r@.len() == 0 ==> desde == 0,
            r@.len() > 0 ==> r@[0].0 == 0 && desde == r@[r@.len() - 1].1 + 1 && l@[r@[r@.len() - 1].1 as int]
                == 124,
            forall|k: int|
                #![trigger r@[k]]
                0 <= k < r@.len() ==> r@[k].0 <= r@[k].1 < l@.len() && sin_barra(
                    l@,
                    r@[k].0 as int,
                    r@[k].1 as int,
                ),
            forall|k: int|
                #![trigger r@[k]]
                0 <= k < r@.len() - 1 ==> l@[r@[k].1 as int] == 124 && r@[k + 1].0 == r@[k].1 + 1,
        decreases n - j,
    {
        let mut p = desde;
        proof {
            lema_no_esta_vacio(l@, 124, desde as int);
        }
        while p < l.len() && l[p] != 124
            invariant
                desde <= p <= l@.len(),
                sin_barra(l@, desde as int, p as int),
            decreases l@.len() - p,
        {
            proof {
                lema_sigue_no_esta(l@, 124, desde as int, p as int);
            }
            p += 1;
        }
        proof {
            lema_cuenta_cero(l@, 124, desde as int, p as int);
            lema_cuenta_suma(l@, 124, 0, desde as int, p as int);
        }
        if p == l.len() {
            return None;
        }
        proof {
            assert(cuenta(l@, 124, 0, p + 1) == cuenta(l@, 124, 0, p as int) + 1);
        }
        let ghost antes = r@;
        r.push((desde, p));
        proof {
            assert(r@[r@.len() - 1] == (desde, p));
            if antes.len() > 0 {
                assert(r@[0] == antes[0]);
            }
            assert forall|k: int|
                #![trigger r@[k]]
                0 <= k < r@.len() implies r@[k].0 <= r@[k].1 < l@.len() && sin_barra(
                    l@,
                    r@[k].0 as int,
                    r@[k].1 as int,
                ) by {
                if k < antes.len() {
                    assert(r@[k] == antes[k]);
                }
            }
            assert forall|k: int|
                #![trigger r@[k]]
                0 <= k < r@.len() - 1 implies l@[r@[k].1 as int] == 124 && r@[k + 1].0 == r@[k].1 + 1 by {
                assert(r@[k] == antes[k]);
                if k + 1 < antes.len() {
                    assert(r@[k + 1] == antes[k + 1]);
                }
            }
        }
        desde = p + 1;
        j += 1;
    }
    let ghost antes = r@;
    r.push((desde, l.len()));
    proof {
        lema_cuenta_suma(l@, 124, 0, desde as int, l@.len() as int);
        lema_cuenta_no_negativa(l@, 124, desde as int, l@.len() as int);
        assert(r@[r@.len() - 1].0 == desde && r@[r@.len() - 1].1 == l@.len());
        if antes.len() > 0 {
            assert(r@[0] == antes[0]);
        }
        assert forall|k: int| #![trigger r@[k]] 0 <= k < r@.len() implies r@[k].0 <= r@[k].1 <= l@.len() by {
            if k < antes.len() {
                assert(r@[k] == antes[k]);
            }
        }
        assert forall|k: int|
            #![trigger r@[k]]
            0 <= k < r@.len() - 1 implies l@[r@[k].1 as int] == 124 && r@[k + 1].0 == r@[k].1 + 1 && sin_barra(
                l@,
                r@[k].0 as int,
                r@[k].1 as int,
            ) by {
            assert(r@[k] == antes[k]);
            if k + 1 < antes.len() {
                assert(r@[k + 1] == antes[k + 1]);
            }
        }
    }
    Some(r)
}

} // verus!

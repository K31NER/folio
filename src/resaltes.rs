//! Resaltados como los de un libro: `==texto==` y, pegado detrás, un comentario con el color y la nota.
//!
//! ```markdown
//! La derivada es la ==razón de cambio==<!--folio verde: es el límite del cociente-->.
//! ```
//!
//! Los visores de Markdown esconden el comentario; Obsidian y Typora dibujan `==…==`. Todo vive dentro del .md,
//! así que viaja con el archivo. El amarillo sin nota es solo `==texto==`.

use crate::doc::{self, Bloque, Tipo};
use std::ops::Range;

/// Los cinco colores de resaltador (nombre en el archivo, nombre para mostrar, color).
pub const COLORES: [(&str, &str, [u8; 3]); 5] = [
    ("amarillo", "Amarillo", [0xFA, 0xCC, 0x15]),
    ("verde", "Verde", [0x4A, 0xDE, 0x80]),
    ("rosa", "Rosa", [0xF4, 0x72, 0xB6]),
    ("azul", "Azul", [0x60, 0xA5, 0xFA]),
    ("naranja", "Naranja", [0xFB, 0x92, 0x3C]),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Resalte {
    /// Desde el primer `==` hasta el final del comentario (o del segundo `==`).
    pub todo: Range<usize>,
    /// El texto resaltado (sin los `==`).
    pub interior: Range<usize>,
    /// Lo que ocupa el comentario (vacío si no hay).
    pub comentario: Range<usize>,
    pub color: u8,
    pub nota: String,
}

const PREFIJO: &str = "<!--folio";

/// Los resaltados de un trozo de texto en línea (posiciones relativas al trozo).
pub fn en_texto(s: &str) -> Vec<Resalte> {
    let codigo = spans_codigo(s);
    // El siguiente `==` desde `i` que no esté dentro de código en línea.
    let buscar = |mut i: usize| -> Option<usize> {
        loop {
            let p = s[i..].find("==")? + i;
            match codigo.iter().find(|c| c.start <= p && p < c.end) {
                Some(c) => i = c.end,
                None => return Some(p),
            }
        }
    };
    let mut v = vec![];
    let mut i = 0;
    while let Some(a) = buscar(i) {
        let Some(b) = buscar(a + 2) else { break };
        let interior = &s[a + 2..b];
        let valido = !interior.is_empty() && !interior.starts_with(char::is_whitespace) && !interior.ends_with(char::is_whitespace) && !interior.contains("\n\n");
        if !valido {
            i = a + 2;
            continue;
        }
        let fin = b + 2;
        let (comentario, color, nota) = match leer_comentario(&s[fin..]) {
            Some((largo, color, nota)) => (fin..fin + largo, color, nota),
            None => (fin..fin, 0, String::new()),
        };
        v.push(Resalte { todo: a..comentario.end, interior: a + 2..b, comentario: comentario.clone(), color, nota });
        i = comentario.end;
    }
    v
}

/// Los tramos de código en línea (`` `…` ``, con sus comillas) de un texto.
fn spans_codigo(s: &str) -> Vec<Range<usize>> {
    let b = s.as_bytes();
    let mut v = vec![];
    let mut i = 0;
    while let Some(p) = s[i..].find('`').map(|p| p + i) {
        let mut n = 0;
        while p + n < b.len() && b[p + n] == b'`' {
            n += 1;
        }
        // Cierre: otra corrida de exactamente `n` comillas.
        let mut q = p + n;
        let mut fin = None;
        while let Some(k) = s[q..].find('`').map(|k| k + q) {
            let mut m = 0;
            while k + m < b.len() && b[k + m] == b'`' {
                m += 1;
            }
            if m == n {
                fin = Some(k + m);
                break;
            }
            q = k + m;
        }
        match fin {
            Some(f) => {
                v.push(p..f);
                i = f;
            }
            None => i = p + n,
        }
    }
    v
}

/// `<!--folio verde: nota-->` al principio de `s`: (largo, color, nota).
fn leer_comentario(s: &str) -> Option<(usize, u8, String)> {
    let resto = s.strip_prefix(PREFIJO)?;
    let fin = resto.find("-->")?;
    let dentro = resto[..fin].trim_start();
    let (nombre, nota) = match dentro.split_once(':') {
        Some((n, nota)) => (n.trim(), decodificar(nota.trim())),
        None => (dentro.trim(), String::new()),
    };
    let color = COLORES.iter().position(|c| c.0 == nombre).unwrap_or(0) as u8;
    Some((PREFIJO.len() + fin + 3, color, nota))
}

/// El comentario que va detrás de `==…==` (vacío para el amarillo sin nota).
pub fn comentario(color: u8, nota: &str) -> String {
    let nota = nota.trim();
    let nombre = COLORES.get(color as usize).map(|c| c.0).unwrap_or("amarillo");
    match (color, nota.is_empty()) {
        (0, true) => String::new(),
        (_, true) => format!("{PREFIJO} {nombre}-->"),
        _ => format!("{PREFIJO} {nombre}: {}-->", codificar(nota)),
    }
}

/// La nota en una línea y sin nada que cierre o rompa el comentario: `\` → `\\`, salto → `\n`, y un `-`
/// detrás de otro `-` (o al final) → `\-`.
fn codificar(nota: &str) -> String {
    let mut out = String::with_capacity(nota.len());
    let cs: Vec<char> = nota.chars().collect();
    for (k, &c) in cs.iter().enumerate() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '-' if out.ends_with('-') || k + 1 == cs.len() => out.push_str("\\-"),
            _ => out.push(c),
        }
    }
    out
}

fn decodificar(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => out.push('\n'),
                Some(o) => out.push(o),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Bloques donde se puede resaltar (texto corrido).
pub fn admite(t: &Tipo) -> bool {
    matches!(t, Tipo::Parrafo | Tipo::Titulo(_) | Tipo::Lista { .. } | Tipo::Cita)
}

/// Todos los resaltados del documento, con posiciones en el texto completo, en orden.
pub fn del_documento(texto: &str, bloques: &[Bloque]) -> Vec<Resalte> {
    let mut v = vec![];
    for bl in bloques.iter().filter(|b| admite(&b.tipo)) {
        if !texto[bl.rango.clone()].contains("==") {
            continue;
        }
        let it = doc::interior(texto, bl);
        for r in en_texto(&it.texto) {
            let a = |p: usize| it.original(p);
            let b = |p: usize| it.original_fin(p);
            v.push(Resalte {
                todo: a(r.todo.start)..b(r.todo.end),
                interior: a(r.interior.start)..b(r.interior.end),
                comentario: a(r.comentario.start)..b(r.comentario.end),
                color: r.color,
                nota: r.nota,
            });
        }
    }
    v
}

/// Resalta `sel` (posiciones del texto completo) con `color` y `nota`. Ajusta los bordes a palabras y a elementos
/// enteros (no corta enlaces, código, fórmulas ni negritas), reemplaza los resaltados que pise y, si abarca varios
/// bloques, resalta cada uno (la nota va en el primero). Devuelve el rango a reemplazar y el texto nuevo (un solo
/// cambio, para deshacerlo de una vez), o `None` si no hay nada que resaltar.
pub fn resaltar(texto: &str, bloques: &[Bloque], sel: Range<usize>, color: u8, nota: &str) -> Option<(Range<usize>, String)> {
    let existentes = del_documento(texto, bloques);
    // Tramos por bloque.
    let mut tramos: Vec<Range<usize>> = vec![];
    for bl in bloques.iter().filter(|b| admite(&b.tipo) && b.rango.start < sel.end && b.rango.end > sel.start) {
        let it = doc::interior(texto, bl);
        if it.texto.trim().is_empty() {
            continue;
        }
        let ini = it.original(0);
        let fin = it.original_fin(it.texto.len());
        let a = sel.start.max(ini);
        let b = sel.end.min(fin);
        if a >= b {
            continue;
        }
        if let Some(r) = ajustar(texto, &it, a..b) {
            tramos.push(r);
        }
    }
    if tramos.is_empty() {
        return None;
    }
    // Lo que pisan: se quitan y su texto queda dentro del nuevo.
    let mut cambios: Vec<(Range<usize>, String)> = vec![];
    for (k, t) in tramos.iter().enumerate() {
        let pisados: Vec<&Resalte> = existentes.iter().filter(|r| r.todo.start < t.end && r.todo.end > t.start).collect();
        // Un borde que caiga en las marcas de un resaltado se lleva a su texto.
        let (mut ta, mut tb) = (t.start, t.end);
        for r in &pisados {
            if r.todo.start <= ta && ta < r.interior.start {
                ta = r.interior.start;
            }
            if r.interior.end < tb && tb <= r.todo.end {
                tb = r.interior.end;
            }
        }
        let a = pisados.iter().map(|r| r.interior.start).chain([ta]).min().unwrap();
        let b = pisados.iter().map(|r| r.interior.end).chain([tb]).max().unwrap();
        let todo_a = pisados.iter().map(|r| r.todo.start).chain([a]).min().unwrap();
        let todo_b = pisados.iter().map(|r| r.todo.end).chain([b]).max().unwrap();
        // El texto de adentro sin las marcas de los que se quitan.
        let mut quitar: Vec<Range<usize>> = pisados
            .iter()
            .flat_map(|r| [r.todo.start..r.interior.start, r.interior.end..r.todo.end])
            .map(|q| q.start.max(a)..q.end.min(b))
            .filter(|q| q.start < q.end)
            .collect();
        quitar.sort_by_key(|q| q.start);
        let mut dentro = String::new();
        let mut p = a;
        for q in quitar {
            if q.start > p {
                dentro.push_str(&texto[p..q.start]);
            }
            p = p.max(q.end);
        }
        if p < b {
            dentro.push_str(&texto[p..b]);
        }
        // Algo que no se puede resaltar sin romperlo (un `==` adentro, bordes en blanco): se deja como está.
        if dentro.is_empty() || dentro.contains("==") || dentro.contains("\n\n") || dentro.starts_with(char::is_whitespace) || dentro.ends_with(char::is_whitespace) {
            continue;
        }
        // Ninguna nota se pierde: la nueva (solo en el primer tramo) y las de los resaltados que se pisan.
        let mut notas: Vec<&str> = vec![];
        if k == 0 && !nota.trim().is_empty() {
            notas.push(nota.trim());
        }
        for r in &pisados {
            let n = r.nota.trim();
            if !n.is_empty() && !notas.contains(&n) {
                notas.push(n);
            }
        }
        let nuevo = format!("=={dentro}=={}", comentario(color, &notas.join("\n")));
        cambios.push((todo_a..todo_b, nuevo));
    }
    if cambios.is_empty() {
        return None;
    }
    Some(juntar(texto, cambios))
}

/// Quita el resaltado (deja el texto como estaba).
pub fn quitar(texto: &str, r: &Resalte) -> (Range<usize>, String) {
    (r.todo.clone(), texto[r.interior.clone()].to_string())
}

/// Cambia el color o la nota de un resaltado.
pub fn cambiar(texto: &str, r: &Resalte, color: u8, nota: &str) -> (Range<usize>, String) {
    (r.todo.clone(), format!("=={}=={}", &texto[r.interior.clone()], comentario(color, nota)))
}

/// Varios cambios (sin solaparse, en orden) como uno solo sobre el tramo que los cubre.
fn juntar(texto: &str, mut cambios: Vec<(Range<usize>, String)>) -> (Range<usize>, String) {
    cambios.sort_by_key(|c| c.0.start);
    let ini = cambios.first().map(|c| c.0.start).unwrap_or(0);
    let fin = cambios.iter().map(|c| c.0.end).max().unwrap_or(ini);
    let mut out = String::new();
    let mut p = ini;
    for (r, s) in cambios {
        if r.start < p {
            continue;
        }
        out.push_str(&texto[p..r.start]);
        out.push_str(&s);
        p = r.end;
    }
    out.push_str(&texto[p..fin]);
    (ini..fin, out)
}

/// Lleva los bordes de una selección (dentro de un bloque) a palabras enteras y a elementos enteros.
fn ajustar(texto: &str, it: &doc::Interior, sel: Range<usize>) -> Option<Range<usize>> {
    // Solo lo que se ve: los bordes nunca quedan en marcas ocultas (`**`, `](…)`, `==`, el comentario…).
    let piezas: Vec<(Range<usize>, doc::Pieza)> = doc::en_linea(&it.texto)
        .into_iter()
        .filter(|p| !p.con_nota && !matches!(p.texto.as_deref(), Some("") | Some("\n")))
        .map(|p| (it.original(p.rango.start)..it.original_fin(p.rango.end), p))
        .filter(|(r, _)| r.start < r.end)
        .collect();
    let a0 = piezas.iter().find(|(r, _)| r.end > sel.start)?.0.start;
    let b0 = piezas.iter().rev().find(|(r, _)| r.start < sel.end)?.0.end;
    let mut a = sel.start.max(a0);
    let mut b = sel.end.min(b0);
    // Si un borde cae en un hueco entre piezas (marcas), se lleva a la pieza siguiente / anterior.
    if !piezas.iter().any(|(r, _)| r.start <= a && a < r.end) {
        a = piezas.iter().find(|(r, _)| r.start >= a).map(|x| x.0.start)?;
    }
    if !piezas.iter().any(|(r, _)| r.start < b && b <= r.end) {
        b = piezas.iter().rev().find(|(r, _)| r.end <= b).map(|x| x.0.end)?;
    }
    if a >= b {
        return None;
    }
    let es_palabra = |c: char| c.is_alphanumeric() || c == '\'';
    // Sin espacios en los bordes.
    while a < b && texto[a..].starts_with(char::is_whitespace) {
        a += texto[a..].chars().next().unwrap().len_utf8();
    }
    while b > a && texto[..b].ends_with(char::is_whitespace) {
        b -= texto[..b].chars().next_back().unwrap().len_utf8();
    }
    if a >= b {
        return None;
    }
    // Palabras enteras.
    while a > 0 && texto[..a].chars().next_back().is_some_and(es_palabra) && texto[a..].chars().next().is_some_and(es_palabra) {
        a -= texto[..a].chars().next_back().unwrap().len_utf8();
    }
    while b < texto.len() && texto[b..].chars().next().is_some_and(es_palabra) && texto[..b].chars().next_back().is_some_and(es_palabra) {
        b += texto[b..].chars().next().unwrap().len_utf8();
    }
    // Lo indivisible, con sus marcas: código (con las comillas), fórmulas, HTML y enlaces enteros (de `[` al `)`).
    let mut unidades: Vec<Range<usize>> = vec![];
    let mut k = 0;
    while k < piezas.len() {
        let (r, p) = &piezas[k];
        if let Some(u) = &p.enlace {
            let mut fin = r.end;
            while k + 1 < piezas.len() && piezas[k + 1].1.enlace.as_ref() == Some(u) {
                k += 1;
                fin = piezas[k].0.end;
            }
            unidades.push(enlace_entero(texto, r.start, fin));
        } else if p.estilo & doc::CODIGO != 0 {
            let bs = texto.as_bytes();
            let mut x = r.start;
            if x >= 2 && bs[x - 1] == b' ' && bs[x - 2] == b'`' {
                x -= 1;
            }
            while x > 0 && bs[x - 1] == b'`' {
                x -= 1;
            }
            let mut y = r.end;
            if y + 1 < bs.len() && bs[y] == b' ' && bs[y + 1] == b'`' {
                y += 1;
            }
            while y < bs.len() && bs[y] == b'`' {
                y += 1;
            }
            unidades.push(x..y);
        } else if p.estilo & (doc::MATE | doc::HTML) != 0 {
            unidades.push(r.clone());
        }
        k += 1;
    }
    for u in &unidades {
        if u.start < a && a < u.end {
            a = u.start;
        }
        if u.start < b && b < u.end {
            b = u.end;
        }
    }
    // Una negrita (cursiva, tachado) entra entera si un borde queda adentro y el otro afuera.
    for (r, p) in &piezas {
        if p.estilo & (doc::NEGRITA | doc::CURSIVA | doc::TACHADO) == 0 || p.enlace.is_some() || p.estilo & doc::CODIGO != 0 {
            continue;
        }
        let corta_a = r.start < a && a < r.end;
        let corta_b = r.start < b && b < r.end;
        if corta_a != corta_b {
            if corta_a {
                a = r.start;
            } else {
                b = r.end;
            }
        }
        // Si el borde queda justo en el elemento, sus marcas (**, _, ~~) quedan adentro.
        if r.start == a {
            while a > 0 && matches!(texto.as_bytes()[a - 1], b'*' | b'_' | b'~') {
                a -= 1;
            }
        }
        if r.end == b {
            while b < texto.len() && matches!(texto.as_bytes()[b], b'*' | b'_' | b'~') {
                b += 1;
            }
        }
    }
    (a < b).then_some(a..b)
}

/// Un enlace cuyo texto va de `ini` a `fin`, con sus marcas: `[…](…)`, `[…][…]`, `[…]` o `<…>`.
fn enlace_entero(texto: &str, ini: usize, fin: usize) -> Range<usize> {
    let bs = texto.as_bytes();
    let mut a = ini;
    while a > 0 && matches!(bs[a - 1], b'*' | b'_' | b'~' | b'`') {
        a -= 1;
    }
    let mut b = fin;
    while b < bs.len() && matches!(bs[b], b'*' | b'_' | b'~' | b'`') {
        b += 1;
    }
    if a > 0 && bs[a - 1] == b'<' && b < bs.len() && bs[b] == b'>' {
        return a - 1..b + 1;
    }
    if a == 0 || bs[a - 1] != b'[' || b >= bs.len() || bs[b] != b']' {
        return ini..fin;
    }
    a -= 1;
    b += 1;
    if b < bs.len() && bs[b] == b'(' {
        let mut nivel = 0;
        for (k, &c) in bs[b..].iter().enumerate() {
            match c {
                b'(' => nivel += 1,
                b')' => {
                    nivel -= 1;
                    if nivel == 0 {
                        return a..b + k + 1;
                    }
                }
                _ => {}
            }
        }
    } else if b < bs.len() && bs[b] == b'[' {
        if let Some(k) = texto[b..].find(']') {
            return a..b + k + 1;
        }
    }
    a..b
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn aplicar(t: &str, c: (Range<usize>, String)) -> String {
        let mut s = t.to_string();
        s.replace_range(c.0, &c.1);
        s
    }

    #[test]
    fn leer_formato() {
        let s = "a ==uno== b ==dos==<!--folio verde: nota \\-\\- con \\n salto--> c ==tres==<!--folio azul-->";
        let v = en_texto(s);
        assert_eq!(v.len(), 3);
        assert_eq!((v[0].color, v[0].nota.as_str()), (0, ""));
        assert_eq!(&s[v[0].interior.clone()], "uno");
        assert_eq!((v[1].color, v[1].nota.as_str()), (1, "nota -- con \n salto"));
        assert!(s[v[1].todo.clone()].ends_with("-->"));
        assert_eq!((v[2].color, v[2].nota.as_str()), (3, ""));
        assert!(en_texto("x == y == z").is_empty());
    }

    #[test]
    fn nota_ida_y_vuelta() {
        for nota in ["simple", "con --> dentro", "a\\b", "dos\nlíneas", "acaba en -", "---"] {
            let c = comentario(2, nota);
            assert!(!c[PREFIJO.len()..c.len() - 3].contains("--"), "{c}");
            let s = format!("==x=={c}");
            assert_eq!(en_texto(&s)[0].nota, nota.trim());
        }
        assert_eq!(comentario(0, ""), "");
    }

    #[test]
    fn resaltar_palabras_enteras_y_reemplazar() {
        let t = "La derivada es la razón de cambio.\n";
        let b = doc::bloques(t);
        let i = t.find("eriv").unwrap();
        let c = resaltar(t, &b, i..i + 4, 1, "ojo").unwrap();
        let s = aplicar(t, c);
        assert_eq!(s, "La ==derivada==<!--folio verde: ojo--> es la razón de cambio.\n");
        // Encima, con otro color y sin nota: se conserva la nota y no se anidan.
        let b = doc::bloques(&s);
        let (i, j) = (s.find("derivada").unwrap(), s.find(" es ").unwrap() + 3);
        let s2 = aplicar(&s, resaltar(&s, &b, i..j, 3, "").unwrap());
        assert_eq!(s2, "La ==derivada es==<!--folio azul: ojo--> la razón de cambio.\n");
        // Quitar deja el texto original.
        let b = doc::bloques(&s2);
        let r = &del_documento(&s2, &b)[0];
        assert_eq!(aplicar(&s2, quitar(&s2, r)), "La derivada es la razón de cambio.\n");
    }

    #[test]
    fn no_corta_elementos() {
        let t = "Ver **muy importante** y [el enlace](https://x.y) y `codigo`.\n";
        let b = doc::bloques(t);
        let i = t.find("importante").unwrap();
        let s = aplicar(t, resaltar(t, &b, i..i + 15, 0, "").unwrap());
        assert_eq!(s, "Ver ==**muy importante** y== [el enlace](https://x.y) y `codigo`.\n");
        let i = t.find("enlace").unwrap();
        let s = aplicar(t, resaltar(t, &b, i..i + 3, 0, "").unwrap());
        assert_eq!(s, "Ver **muy importante** y ==[el enlace](https://x.y)== y `codigo`.\n");
    }

    #[test]
    fn bordes_en_marcas_y_notas() {
        // Seleccionar hasta el comentario oculto no rompe nada y conserva la nota.
        let t = "La ==derivada==<!--folio verde: ojo--> es.\n";
        let b = doc::bloques(t);
        let i = t.find("derivada").unwrap();
        let j = t.find("<!--").unwrap();
        let s = aplicar(t, resaltar(t, &b, i..j, 3, "").unwrap());
        assert_eq!(s, "La ==derivada==<!--folio azul: ojo--> es.\n");
        // Dentro de las marcas de apertura.
        let s = aplicar(t, resaltar(t, &b, 4..j - 3, 2, "").unwrap());
        assert_eq!(s, "La ==derivada==<!--folio rosa: ojo--> es.\n");
        // Dos resaltados con nota: se juntan las dos.
        let t = "==a==<!--folio rosa: n1--> y ==b==<!--folio azul: n2-->\n";
        let b = doc::bloques(t);
        let s = aplicar(t, resaltar(t, &b, 0..t.len() - 1, 1, "").unwrap());
        assert_eq!(s, "==a y b==<!--folio verde: n1\\nn2-->\n");
        assert_eq!(en_texto(&s)[0].nota, "n1\nn2");
    }

    #[test]
    fn codigo_enlaces_e_iguales() {
        let t = "Ver `codigo` aquí.\n";
        let b = doc::bloques(t);
        let i = t.find("odi").unwrap();
        assert_eq!(aplicar(t, resaltar(t, &b, i..i + 3, 1, "").unwrap()), "Ver ==`codigo`==<!--folio verde--> aquí.\n");
        // `==` dentro de código no es un resaltado.
        assert!(en_texto("`a==b` y `c==d`").is_empty());
        // Un `==` en el texto: no se resalta.
        let t = "si a == b entonces\n";
        let b = doc::bloques(t);
        assert!(resaltar(t, &b, 3..9, 1, "").is_none());
        // Enlace con formato adentro: entra entero.
        let t = "Ver [**negra** y mas](https://x.y/a_(b)) fin.\n";
        let b = doc::bloques(t);
        let i = t.find("mas").unwrap();
        assert_eq!(aplicar(t, resaltar(t, &b, i..i + 3, 0, "").unwrap()), "Ver ==[**negra** y mas](https://x.y/a_(b))== fin.\n");
        // Cita de varias líneas: las marcas `>` quedan fuera.
        let t = "> uno dos\n> tres cuatro\n";
        let b = doc::bloques(t);
        let i = t.find("dos").unwrap();
        let j = t.find("tres").unwrap() + 4;
        let s = aplicar(t, resaltar(t, &b, i..j, 0, "").unwrap());
        assert_eq!(s, "> uno ==dos\n> tres== cuatro\n");
        assert_eq!(del_documento(&s, &doc::bloques(&s)).len(), 1);
    }

    #[test]
    fn varios_parrafos_y_bloques_sin_texto() {
        let t = "uno dos\n\n```\ncodigo\n```\n\ntres cuatro\n";
        let b = doc::bloques(t);
        let s = aplicar(t, resaltar(t, &b, 4..t.len() - 1, 2, "n").unwrap());
        assert_eq!(s, "uno ==dos==<!--folio rosa: n-->\n\n```\ncodigo\n```\n\n==tres cuatro==<!--folio rosa-->\n");
        let b = doc::bloques(&s);
        assert_eq!(del_documento(&s, &b).len(), 2);
    }
}

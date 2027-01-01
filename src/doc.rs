//! El Markdown partido en bloques (por líneas) y, dentro de cada bloque, los tramos con estilo.
//!
//! Todo trabaja sobre el texto real del archivo: cada bloque y cada tramo sabe qué bytes del original ocupa.
//! Así el editor puede mostrar un bloque formateado (sin signos) o tal cual (con los signos atenuados) y,
//! en los dos casos, cada clic cae en un byte exacto del archivo.

use std::ops::Range;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Marca {
    Vineta,
    /// El número tal como está escrito («1.», «3)»).
    Numero(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Tipo {
    Vacio,
    Parrafo,
    Titulo(u8),
    Lista { nivel: u8, marca: Marca, tarea: Option<bool> },
    Cita,
    Codigo { lenguaje: String },
    Mermaid,
    Matematica,
    Tabla,
    Regla,
    Imagen { alt: String, ruta: String },
    Html,
    /// Encabezado YAML entre «---» al principio del archivo.
    Portada,
    /// Un archivo que no es Markdown (.env, .gitignore…): entero, tal cual.
    Plano { lenguaje: &'static str },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bloque {
    /// Bytes del texto que ocupa, sin el salto de línea final. Los bloques van seguidos: el siguiente empieza
    /// en `rango.end + 1`.
    pub rango: Range<usize>,
    pub tipo: Tipo,
}

impl Bloque {
    /// Contiene la posición del cursor (el final del bloque cuenta como dentro).
    pub fn contiene(&self, p: usize) -> bool {
        self.rango.start <= p && p <= self.rango.end
    }
}

/// Las líneas del texto (sin el «\n»). Un texto que termina en salto tiene una última línea vacía.
pub fn lineas(t: &str) -> Vec<Range<usize>> {
    let mut v = Vec::new();
    let mut ini = 0;
    for (i, b) in t.bytes().enumerate() {
        if b == b'\n' {
            v.push(ini..i);
            ini = i + 1;
        }
    }
    v.push(ini..t.len());
    v
}

/// Columnas de sangría (el tabulador cuenta 4) y bytes que ocupa.
fn sangria(s: &str) -> (usize, usize) {
    let mut col = 0;
    for (i, c) in s.char_indices() {
        match c {
            ' ' => col += 1,
            '\t' => col += 4 - col % 4,
            _ => return (col, i),
        }
    }
    (col, s.len())
}

/// «```lenguaje» o «~~~»: (carácter, cuántos, información).
fn cerca(t: &str) -> Option<(char, usize, &str)> {
    let c = t.chars().next()?;
    if c != '`' && c != '~' {
        return None;
    }
    let n = t.chars().take_while(|&x| x == c).count();
    if n < 3 {
        return None;
    }
    let info = t[n..].trim();
    if c == '`' && info.contains('`') {
        return None;
    }
    Some((c, n, info))
}

fn cierra_cerca(linea: &str, c: char, n: usize) -> bool {
    let t = linea.trim();
    t.len() >= n && t.chars().all(|x| x == c)
}

fn es_titulo(t: &str) -> Option<u8> {
    let n = t.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&n) && (t.len() == n || matches!(t.as_bytes()[n], b' ' | b'\t')) { Some(n as u8) } else { None }
}

pub fn es_regla(t: &str) -> bool {
    let t = t.trim();
    let Some(c) = t.chars().next() else { return false };
    if !matches!(c, '-' | '*' | '_') {
        return false;
    }
    let mut n = 0;
    for x in t.chars() {
        if x == c {
            n += 1;
        } else if x != ' ' && x != '\t' {
            return false;
        }
    }
    n >= 3
}

/// Marca de lista al principio de la línea: (columna, marca, byte donde empieza el contenido, tarea).
pub fn marca_lista(linea: &str) -> Option<(usize, Marca, usize, Option<bool>)> {
    let (col, b) = sangria(linea);
    let t = &linea[b..];
    let (marca, largo) = match t.as_bytes().first()? {
        b'-' | b'*' | b'+' => (Marca::Vineta, 1),
        b'0'..=b'9' => {
            let d = t.bytes().take_while(u8::is_ascii_digit).count();
            if d > 9 || !matches!(t.as_bytes().get(d), Some(b'.' | b')')) {
                return None;
            }
            (Marca::Numero(t[..=d].to_string()), d + 1)
        }
        _ => return None,
    };
    let resto = &t[largo..];
    if !resto.is_empty() && !resto.starts_with([' ', '\t']) {
        return None;
    }
    let espacios = resto.len() - resto.trim_start_matches([' ', '\t']).len();
    let mut contenido = b + largo + espacios.min(4).max(usize::from(!resto.is_empty()));
    if resto.trim().is_empty() {
        contenido = linea.len();
    }
    let mut tarea = None;
    let c = &linea[contenido.min(linea.len())..];
    if c.len() >= 3 && c.as_bytes()[0] == b'[' && c.as_bytes()[2] == b']' && matches!(c.as_bytes()[1], b' ' | b'x' | b'X') {
        if c.len() == 3 || matches!(c.as_bytes()[3], b' ' | b'\t') {
            tarea = Some(c.as_bytes()[1] != b' ');
            contenido = (contenido + 4).min(linea.len());
        }
    }
    Some((col, marca, contenido, tarea))
}

/// `![alt](ruta "título")` solo en la línea.
fn es_imagen(t: &str) -> Option<(String, String)> {
    let t = t.trim();
    let r = t.strip_prefix("![")?;
    let cierre = r.find("](")?;
    let alt = &r[..cierre];
    let resto = r[cierre + 2..].strip_suffix(')')?;
    if resto.contains(')') && !resto.starts_with('<') {
        return None;
    }
    let resto = resto.trim();
    let ruta = if let Some(r) = resto.strip_prefix('<') {
        r.split('>').next()?.to_string()
    } else {
        resto.split_whitespace().next().unwrap_or("").to_string()
    };
    Some((alt.to_string(), ruta))
}

fn es_separador_tabla(linea: &str) -> bool {
    let t = linea.trim();
    if !t.contains('-') {
        return false;
    }
    let t = t.trim_start_matches('|').trim_end_matches('|');
    let mut celdas = 0;
    for c in t.split('|') {
        let c = c.trim();
        let c = c.trim_start_matches(':').trim_end_matches(':');
        if c.is_empty() || !c.chars().all(|x| x == '-') {
            return false;
        }
        celdas += 1;
    }
    celdas >= 1 && (linea.contains('|') || celdas > 1)
}

fn es_html(t: &str) -> bool {
    let b = t.as_bytes();
    b.first() == Some(&b'<') && b.get(1).is_some_and(|c| c.is_ascii_alphabetic() || *c == b'/' || *c == b'!')
}

/// ¿Esta línea corta un párrafo para empezar otro bloque?
fn interrumpe(t: &str, sig: Option<&str>) -> bool {
    let (col, b) = sangria(t);
    if col >= 4 {
        return false;
    }
    let s = &t[b..];
    s.is_empty()
        || es_titulo(s).is_some()
        || cerca(s).is_some()
        || s.starts_with('>')
        || s.starts_with("$$")
        || es_regla(s)
        || marca_lista(t).is_some_and(|(_, _, c, _)| c < t.len())
        || es_imagen(s).is_some()
        || (t.contains('|') && sig.is_some_and(es_separador_tabla))
}

/// Si el archivo no es Markdown y se lee tal cual, con qué colores.
pub fn formato(ruta: &Path) -> Option<&'static str> {
    let n = ruta.file_name()?.to_string_lossy().to_lowercase();
    if n.ends_with(".md") || n.ends_with(".markdown") {
        None
    } else if n.ends_with(".env") || n.starts_with(".env.") {
        Some("env")
    } else if n.ends_with(".gitignore") || (n.starts_with('.') && n.ends_with("ignore")) {
        Some("gitignore")
    } else {
        None
    }
}

/// Los bloques del archivo: uno solo si va tal cual, los del Markdown si no.
pub fn partir(t: &str, formato: Option<&'static str>) -> Vec<Bloque> {
    match formato {
        Some(lenguaje) => vec![Bloque { rango: 0..t.len(), tipo: Tipo::Plano { lenguaje } }],
        None => bloques(t),
    }
}

pub fn bloques(t: &str) -> Vec<Bloque> {
    let ls = lineas(t);
    let l = |i: usize| &t[ls[i].clone()];
    let mut v = Vec::new();
    let mut i = 0;
    let rango = |a: usize, b: usize| ls[a].start..ls[b].end;

    if l(0).trim_end() == "---" {
        if let Some(j) = (1..ls.len()).find(|&j| matches!(l(j).trim_end(), "---" | "...")) {
            v.push(Bloque { rango: rango(0, j), tipo: Tipo::Portada });
            i = j + 1;
        }
    }
    // Sangrías de las listas abiertas, para saber el nivel de cada elemento.
    let mut pila: Vec<usize> = Vec::new();

    while i < ls.len() {
        let s = l(i);
        let (col, b) = sangria(s);
        let tt = &s[b..];
        let sig = (i + 1 < ls.len()).then(|| l(i + 1));
        if tt.is_empty() {
            v.push(Bloque { rango: ls[i].clone(), tipo: Tipo::Vacio });
            i += 1;
            continue;
        }
        let es_item = marca_lista(s);
        if es_item.is_none() {
            pila.clear();
        }
        if col < 4 || es_item.is_some() {
            if let Some((c, n, info)) = cerca(tt) {
                let j = (i + 1..ls.len()).find(|&j| cierra_cerca(l(j), c, n)).unwrap_or(ls.len() - 1);
                let lenguaje = info.split_whitespace().next().unwrap_or("").to_lowercase();
                let tipo = if lenguaje == "mermaid" { Tipo::Mermaid } else { Tipo::Codigo { lenguaje } };
                v.push(Bloque { rango: rango(i, j), tipo });
                i = j + 1;
                continue;
            }
            if tt.starts_with("$$") {
                let una = tt.trim_end().len() > 4 && tt.trim_end().ends_with("$$");
                let j = if una { i } else { (i + 1..ls.len()).find(|&j| l(j).trim_end().ends_with("$$")).unwrap_or(ls.len() - 1) };
                v.push(Bloque { rango: rango(i, j), tipo: Tipo::Matematica });
                i = j + 1;
                continue;
            }
            if let Some(n) = es_titulo(tt) {
                v.push(Bloque { rango: ls[i].clone(), tipo: Tipo::Titulo(n) });
                i += 1;
                continue;
            }
            if es_regla(tt) {
                v.push(Bloque { rango: ls[i].clone(), tipo: Tipo::Regla });
                i += 1;
                continue;
            }
            if s.contains('|') && sig.is_some_and(es_separador_tabla) {
                let mut j = i + 1;
                while j + 1 < ls.len() && l(j + 1).contains('|') && !l(j + 1).trim().is_empty() {
                    j += 1;
                }
                v.push(Bloque { rango: rango(i, j), tipo: Tipo::Tabla });
                i = j + 1;
                continue;
            }
            if tt.starts_with('>') {
                let mut j = i;
                while j + 1 < ls.len() && l(j + 1).trim_start().starts_with('>') {
                    j += 1;
                }
                v.push(Bloque { rango: rango(i, j), tipo: Tipo::Cita });
                i = j + 1;
                continue;
            }
            if let Some((col, marca, _, tarea)) = es_item {
                while pila.last().is_some_and(|&c| c > col) {
                    pila.pop();
                }
                if pila.last() != Some(&col) {
                    pila.push(col);
                }
                let nivel = (pila.len() - 1).min(8) as u8;
                let mut j = i;
                while j + 1 < ls.len() {
                    let n = l(j + 1);
                    if n.trim().is_empty() || marca_lista(n).is_some() || interrumpe(n, (j + 2 < ls.len()).then(|| l(j + 2))) {
                        break;
                    }
                    j += 1;
                }
                v.push(Bloque { rango: rango(i, j), tipo: Tipo::Lista { nivel, marca, tarea } });
                i = j + 1;
                continue;
            }
            if let Some((alt, ruta)) = es_imagen(tt) {
                v.push(Bloque { rango: ls[i].clone(), tipo: Tipo::Imagen { alt, ruta } });
                i += 1;
                continue;
            }
            if es_html(tt) {
                let mut j = i;
                while j + 1 < ls.len() && !l(j + 1).trim().is_empty() {
                    j += 1;
                }
                v.push(Bloque { rango: rango(i, j), tipo: Tipo::Html });
                i = j + 1;
                continue;
            }
        }
        let mut j = i;
        while j + 1 < ls.len() && !interrumpe(l(j + 1), (j + 2 < ls.len()).then(|| l(j + 2))) {
            j += 1;
        }
        v.push(Bloque { rango: rango(i, j), tipo: Tipo::Parrafo });
        i = j + 1;
    }
    v
}

/// El contenido de un bloque sin sus signos de bloque («# », «- », «> »), con el mapa a bytes del original.
#[derive(Debug, Default)]
pub struct Interior {
    pub texto: String,
    /// (inicio en `texto`, inicio en el original, largo): trozos copiados tal cual.
    pub trozos: Vec<(usize, usize, usize)>,
}

impl Interior {
    fn poner(&mut self, t: &str, r: Range<usize>) {
        if let Some(u) = self.trozos.last_mut() {
            if u.0 + u.2 == self.texto.len() && u.1 + u.2 == r.start {
                u.2 += r.len();
                self.texto.push_str(&t[r]);
                return;
            }
        }
        self.trozos.push((self.texto.len(), r.start, r.len()));
        self.texto.push_str(&t[r]);
    }

    /// Como `original`, pero en una juntura prefiere el final del trozo anterior (para finales de rango).
    pub fn original_fin(&self, p: usize) -> usize {
        for &(i, o, n) in &self.trozos {
            if p > i && p <= i + n {
                return o + (p - i);
            }
        }
        self.original(p)
    }

    /// Byte del original que corresponde a un byte del interior.
    pub fn original(&self, p: usize) -> usize {
        let mut final_de = None;
        for &(i, o, n) in &self.trozos {
            if p >= i && p < i + n {
                return o + (p - i);
            }
            if p == i + n {
                final_de = Some(o + n);
            }
        }
        final_de.or(self.trozos.last().map(|&(_, o, n)| o + n)).unwrap_or(0)
    }
}

/// Contenido de una línea de cita, sin «>» ni el espacio que lo sigue.
fn sin_cita(linea: &str) -> usize {
    let b = linea.len() - linea.trim_start().len();
    let r = &linea[b..];
    match r.strip_prefix('>') {
        Some(x) if x.starts_with(' ') => b + 2,
        Some(_) => b + 1,
        None => b,
    }
}

pub fn interior(t: &str, bl: &Bloque) -> Interior {
    let mut it = Interior::default();
    let r = bl.rango.clone();
    let ls: Vec<Range<usize>> = lineas(&t[r.clone()]).into_iter().map(|x| x.start + r.start..x.end + r.start).collect();
    let salto = |it: &mut Interior, k: usize| {
        if k + 1 < ls.len() {
            it.poner(t, ls[k].end..ls[k].end + 1);
        }
    };
    match &bl.tipo {
        Tipo::Titulo(n) => {
            let s = &t[r.clone()];
            let b = sangria(s).1 + *n as usize;
            let resto = &s[b..];
            let ini = b + (resto.len() - resto.trim_start().len());
            let mut fin = s.trim_end().len().max(ini);
            let cuerpo = &s[ini..fin];
            let sin = cuerpo.trim_end_matches('#');
            if sin.len() < cuerpo.len() && (sin.is_empty() || sin.ends_with([' ', '\t'])) {
                fin = ini + sin.trim_end().len();
            }
            it.poner(t, r.start + ini..r.start + fin);
        }
        Tipo::Lista { .. } => {
            for (k, l) in ls.iter().enumerate() {
                let s = &t[l.clone()];
                let ini = if k == 0 { marca_lista(s).map(|m| m.2).unwrap_or(0) } else { sangria(s).1 };
                it.poner(t, l.start + ini..l.end);
                salto(&mut it, k);
            }
        }
        Tipo::Cita => {
            for (k, l) in ls.iter().enumerate() {
                let s = &t[l.clone()];
                it.poner(t, l.start + sin_cita(s)..l.end);
                salto(&mut it, k);
            }
        }
        Tipo::Codigo { .. } | Tipo::Mermaid | Tipo::Matematica | Tipo::Portada => {
            let un_solo = ls.len() == 1;
            if un_solo {
                let s = &t[ls[0].clone()];
                let a = s.find("$$").map(|x| x + 2).unwrap_or(0);
                let b = s.rfind("$$").filter(|&x| x >= a).unwrap_or(s.len());
                it.poner(t, ls[0].start + a..ls[0].start + b);
            } else {
                let cerrado = match &bl.tipo {
                    Tipo::Matematica => t[ls[ls.len() - 1].clone()].trim() == "$$",
                    Tipo::Portada => true,
                    _ => {
                        let p = t[ls[0].clone()].trim_start();
                        let c = p.chars().next().unwrap_or('`');
                        let n = p.chars().take_while(|&x| x == c).count();
                        cierra_cerca(&t[ls[ls.len() - 1].clone()], c, n)
                    }
                };
                let fin = if cerrado { ls.len() - 1 } else { ls.len() };
                for k in 1..fin {
                    it.poner(t, ls[k].clone());
                    if k + 1 < fin {
                        it.poner(t, ls[k].end..ls[k].end + 1);
                    }
                }
                if it.trozos.is_empty() {
                    let p = ls[0].end.min(t.len());
                    it.trozos.push((0, p, 0));
                }
            }
        }
        Tipo::Imagen { .. } => {
            let s = &t[r.clone()];
            let a = s.find("![").map(|x| x + 2).unwrap_or(0);
            let b = s.find("](").unwrap_or(a).max(a);
            it.poner(t, r.start + a..r.start + b);
        }
        _ => {
            for (k, l) in ls.iter().enumerate() {
                it.poner(t, l.clone());
                salto(&mut it, k);
            }
        }
    }
    if it.trozos.is_empty() {
        it.trozos.push((0, r.end, 0));
    }
    it
}

/// Celdas de una fila de tabla: rangos (en el original) del contenido de cada una, sin espacios.
pub fn celdas(t: &str, fila: Range<usize>) -> Vec<Range<usize>> {
    let s = &t[fila.clone()];
    let mut cortes = vec![];
    let mut escapado = false;
    let mut en_codigo = false;
    for (i, c) in s.char_indices() {
        match c {
            '\\' if !escapado => {
                escapado = true;
                continue;
            }
            '`' if !escapado => en_codigo = !en_codigo,
            '|' if !escapado && !en_codigo => cortes.push(i),
            _ => {}
        }
        escapado = false;
    }
    let lleno = s.trim();
    let ini_b = s.len() - s.trim_start().len();
    let mut bordes = vec![];
    let empieza = lleno.starts_with('|');
    let termina = lleno.ends_with('|') && lleno.len() > 1;
    let mut a = if empieza { None } else { Some(ini_b) };
    for &c in &cortes {
        if let Some(x) = a {
            bordes.push(x..c);
        }
        a = Some(c + 1);
    }
    if let Some(x) = a {
        if !(termina && x >= s.trim_end().len()) {
            bordes.push(x..s.trim_end().len().max(x));
        }
    }
    bordes
        .into_iter()
        .map(|r| {
            let c = &s[r.clone()];
            let i = r.start + (c.len() - c.trim_start().len());
            let f = (r.start + c.trim_end().len()).max(i);
            fila.start + i..fila.start + f
        })
        .collect()
}

/// Alineación de cada columna según la fila de guiones.
pub fn alineaciones(t: &str, fila: Range<usize>) -> Vec<u8> {
    celdas(t, fila)
        .into_iter()
        .map(|r| {
            let c = t[r].trim();
            match (c.starts_with(':'), c.ends_with(':')) {
                (true, true) => 1,
                (false, true) => 2,
                _ => 0,
            }
        })
        .collect()
}

pub const NEGRITA: u8 = 1;
pub const CURSIVA: u8 = 2;
pub const TACHADO: u8 = 4;
pub const CODIGO: u8 = 8;
pub const ENLACE: u8 = 16;
pub const HTML: u8 = 32;
pub const RESALTADO: u8 = 64;
/// Fórmula `$…$` (o `$$…$$` dentro de un párrafo): `texto` es el LaTeX, `rango` incluye los `$`.
pub const MATE: u8 = 128;

/// Un trozo de texto con estilo, con su rango en el interior. `texto` solo si se ve distinto del original
/// (entidades, código con espacios recortados, saltos).
#[derive(Debug, Clone, PartialEq)]
#[derive(Default)]
pub struct Pieza {
    pub rango: Range<usize>,
    pub texto: Option<String>,
    pub estilo: u8,
    pub enlace: Option<String>,
    /// Color del resaltado (si lleva RESALTADO), índice en `resaltes::COLORES`.
    pub color: u8,
    /// Es el comentario de un resaltado con nota: se dibuja como un puntito.
    pub con_nota: bool,
}

/// Estilos en línea (negrita, cursiva, código, enlaces…) del interior de un bloque.
pub fn en_linea(s: &str) -> Vec<Pieza> {
    let v = en_linea_md(s);
    let marcas = crate::resaltes::en_texto(s);
    if marcas.is_empty() {
        return v;
    }
    let mut out = Vec::with_capacity(v.len() + 4);
    for p in v {
        // El comentario de color y nota no se ve (con nota, deja un hueco fino para el puntito).
        if let Some(m) = marcas.iter().find(|m| !m.comentario.is_empty() && p.rango.start >= m.comentario.start && p.rango.end <= m.comentario.end) {
            let con_nota = !m.nota.is_empty();
            out.push(Pieza { rango: p.rango, texto: Some(if con_nota { "\u{2009}".into() } else { String::new() }), color: m.color, con_nota, ..Default::default() });
            continue;
        }
        if p.texto.is_some() || p.estilo & (CODIGO | HTML) != 0 {
            out.push(p);
            continue;
        }
        let mut pos = p.rango.start;
        let fin = p.rango.end;
        let trozo = |out: &mut Vec<Pieza>, r: Range<usize>, extra: u8, color: u8| {
            if !r.is_empty() {
                out.push(Pieza { rango: r, texto: None, estilo: p.estilo | extra, enlace: p.enlace.clone(), color, con_nota: false });
            }
        };
        for m in &marcas {
            let (w, inn) = (&m.todo, &m.interior);
            if w.end <= pos || w.start >= fin {
                continue;
            }
            if w.start > pos {
                trozo(&mut out, pos..w.start, 0, 0);
            }
            trozo(&mut out, inn.start.max(pos)..inn.end.min(fin), RESALTADO, m.color);
            pos = w.end.min(fin).max(pos);
        }
        if pos < fin {
            trozo(&mut out, pos..fin, 0, 0);
        }
    }
    out
}

/// Etiquetas HTML en línea que se entienden como formato (y no se muestran).
const ETIQUETAS_FORMATO: &[&str] = &[
    "br", "b", "strong", "i", "em", "s", "del", "strike", "code", "kbd", "mark", "a", "u", "ins", "span", "sup", "sub", "small", "font", "abbr",
];

fn en_linea_md(s: &str) -> Vec<Pieza> {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
    let mut v = Vec::new();
    if s.is_empty() {
        return v;
    }
    let simple = |v: &mut Vec<Pieza>| v.push(Pieza { rango: 0..s.len(), ..Default::default() });
    let mut it = Parser::new_ext(s, Options::ENABLE_STRIKETHROUGH | Options::ENABLE_MATH).into_offset_iter();
    match it.next() {
        Some((Event::Start(Tag::Paragraph), _)) => {}
        _ => {
            simple(&mut v);
            return v;
        }
    }
    let mut estilo = 0u8;
    let (mut neg, mut cur, mut tach) = (0, 0, 0);
    // Etiquetas HTML de formato dentro del párrafo (<kbd>, <mark>…).
    let (mut cod_h, mut marca_h) = (0, 0);
    let mut enlaces: Vec<String> = Vec::new();
    let pon = |v: &mut Vec<Pieza>, r: Range<usize>, tx: &str, extra: u8, enlaces: &[String], estilo: u8| {
        let texto = (&s[r.clone()] != tx).then(|| tx.to_string());
        v.push(Pieza { rango: r, texto, estilo: estilo | extra, enlace: enlaces.last().cloned(), ..Default::default() });
    };
    for (ev, r) in it {
        match ev {
            Event::Start(Tag::Strong) => neg += 1,
            Event::End(TagEnd::Strong) => neg -= 1,
            Event::Start(Tag::Emphasis) => cur += 1,
            Event::End(TagEnd::Emphasis) => cur -= 1,
            Event::Start(Tag::Strikethrough) => tach += 1,
            Event::End(TagEnd::Strikethrough) => tach -= 1,
            Event::Start(Tag::Link { dest_url, .. }) | Event::Start(Tag::Image { dest_url, .. }) => enlaces.push(dest_url.to_string()),
            Event::End(TagEnd::Link) | Event::End(TagEnd::Image) => {
                enlaces.pop();
            }
            Event::Start(Tag::Paragraph) | Event::End(TagEnd::Paragraph) => {}
            Event::Start(_) | Event::End(_) => {
                // Algo de bloque dentro del interior (no debería): se muestra tal cual.
                v.clear();
                simple(&mut v);
                return v;
            }
            Event::Text(tx) => {
                estilo = if neg > 0 { NEGRITA } else { 0 } | if cur > 0 { CURSIVA } else { 0 } | if tach > 0 { TACHADO } else { 0 };
                let e = if enlaces.is_empty() { 0 } else { ENLACE } | if cod_h > 0 { CODIGO } else { 0 } | if marca_h > 0 { RESALTADO } else { 0 };
                pon(&mut v, r, &tx, e, &enlaces, estilo);
            }
            Event::Code(tx) => {
                estilo = if neg > 0 { NEGRITA } else { 0 } | if cur > 0 { CURSIVA } else { 0 } | if tach > 0 { TACHADO } else { 0 };
                let e = CODIGO | if enlaces.is_empty() { 0 } else { ENLACE };
                let crudo = &s[r.clone()];
                let r2 = match crudo.find(&*tx) {
                    Some(i) if !tx.is_empty() => r.start + i..r.start + i + tx.len(),
                    _ => r.clone(),
                };
                pon(&mut v, r2, &tx, e, &enlaces, estilo);
            }
            // Un salto simple dentro del párrafo es un espacio (como en cualquier visor de Markdown); el
            // salto «duro» (dos espacios o \ al final de la línea) sí corta la línea.
            Event::SoftBreak | Event::HardBreak => {
                let r2 = match s[r.clone()].find('\n') {
                    Some(i) => r.start + i..r.start + i + 1,
                    None => r.clone(),
                };
                let duro = matches!(ev, Event::HardBreak);
                pon(&mut v, r2, if duro { "\n" } else { " " }, 0, &[], estilo);
            }
            Event::InlineHtml(tx) => match crate::html::etiqueta_en_linea(&tx) {
                Some((n, cierra, attrs)) if ETIQUETAS_FORMATO.contains(&n.as_str()) => {
                    let paso = |x: &mut i32| if cierra { *x = (*x - 1).max(0) } else { *x += 1 };
                    match n.as_str() {
                        "br" => {
                            pon(&mut v, r, "\n", 0, &[], estilo);
                            continue;
                        }
                        "b" | "strong" => paso(&mut neg),
                        "i" | "em" => paso(&mut cur),
                        "s" | "del" | "strike" => paso(&mut tach),
                        "code" | "kbd" => paso(&mut cod_h),
                        "mark" => paso(&mut marca_h),
                        "a" if cierra => {
                            enlaces.pop();
                        }
                        "a" => enlaces.push(attrs.iter().find(|(k, _)| k == "href").map(|(_, u)| u.clone()).unwrap_or_default()),
                        _ => {}
                    }
                    // La etiqueta no se ve (en crudo sí, atenuada).
                    v.push(Pieza { rango: r, texto: Some(String::new()), ..Default::default() });
                }
                _ => pon(&mut v, r, &tx, HTML, &[], estilo),
            },
            Event::Html(tx) => pon(&mut v, r, &tx, HTML, &[], estilo),
            Event::InlineMath(tx) | Event::DisplayMath(tx) => {
                v.push(Pieza { rango: r, texto: Some(tx.to_string()), estilo: MATE, ..Default::default() });
            }
            _ => {}
        }
    }
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn tipos(t: &str) -> Vec<(String, Tipo)> {
        bloques(t).into_iter().map(|b| (t[b.rango.clone()].to_string(), b.tipo)).collect()
    }

    #[test]
    fn que_archivos_van_tal_cual() {
        let f = |n: &str| formato(std::path::Path::new(n));
        for n in [".env", r"C:\p\.ENV", ".env.local", ".env.example", "produccion.env", ".env.md.bak"] {
            assert_eq!(f(n), Some("env"), "{n}");
        }
        for n in [".gitignore", ".dockerignore", ".npmignore", "Node.gitignore"] {
            assert_eq!(f(n), Some("gitignore"), "{n}");
        }
        for n in ["nota.md", ".env.md", "environment.txt", "env", "ignore.txt", "gitignore.markdown"] {
            assert_eq!(f(n), None, "{n}");
        }
    }

    #[test]
    fn el_texto_tal_cual_no_se_lee_como_markdown() {
        let t = "# comentario\n\n- A=1\nB=`x`\n---\n| a |\n";
        let v = partir(t, Some("env"));
        assert_eq!(v, vec![Bloque { rango: 0..t.len(), tipo: Tipo::Plano { lenguaje: "env" } }]);
        let it = interior(t, &v[0]);
        assert_eq!(it.texto, t);
        for p in (0..=t.len()).filter(|&p| t.is_char_boundary(p)) {
            assert_eq!(it.original(p), p);
        }
        assert_eq!(partir("", Some("env")).len(), 1);
        assert_eq!(partir(t, None), bloques(t));
    }

    #[test]
    fn bloques_basicos() {
        let t = "# Hola\n\nUn párrafo\nque sigue\n- uno\n- [x] dos\n  sigue\n\n```rust\nfn x(){}\n```\n> cita\n> más\n---\n| a | b |\n|---|:-:|\n| 1 | 2 |\n![foto](img/a.png)\n";
        let v = tipos(t);
        assert_eq!(v[0], ("# Hola".into(), Tipo::Titulo(1)));
        assert_eq!(v[1].1, Tipo::Vacio);
        assert_eq!(v[2], ("Un párrafo\nque sigue".into(), Tipo::Parrafo));
        assert_eq!(v[3].1, Tipo::Lista { nivel: 0, marca: Marca::Vineta, tarea: None });
        assert_eq!(v[4], ("- [x] dos\n  sigue".into(), Tipo::Lista { nivel: 0, marca: Marca::Vineta, tarea: Some(true) }));
        assert_eq!(v[6], ("```rust\nfn x(){}\n```".into(), Tipo::Codigo { lenguaje: "rust".into() }));
        assert_eq!(v[7], ("> cita\n> más".into(), Tipo::Cita));
        assert_eq!(v[8].1, Tipo::Regla);
        assert_eq!(v[9].1, Tipo::Tabla);
        assert_eq!(v[10].1, Tipo::Imagen { alt: "foto".into(), ruta: "img/a.png".into() });
        assert_eq!(v[11], (String::new(), Tipo::Vacio));
        // Cubren todo el texto, seguidos.
        let b = bloques(t);
        for w in b.windows(2) {
            assert_eq!(w[0].rango.end + 1, w[1].rango.start);
        }
        assert_eq!(b.last().unwrap().rango.end, t.len());
    }

    #[test]
    fn niveles_de_lista() {
        let t = "- a\n  - b\n    - c\n  - d\n- e\n1. f";
        let n: Vec<u8> = bloques(t).into_iter().map(|b| if let Tipo::Lista { nivel, .. } = b.tipo { nivel } else { 99 }).collect();
        assert_eq!(n, vec![0, 1, 2, 1, 0, 0]);
    }

    #[test]
    fn mermaid_y_vacio() {
        assert_eq!(tipos("```mermaid\ngraph TD\nA-->B\n```")[0].1, Tipo::Mermaid);
        assert_eq!(tipos(""), vec![(String::new(), Tipo::Vacio)]);
        assert_eq!(tipos("```\nsin cerrar")[0].1, Tipo::Codigo { lenguaje: String::new() });
    }

    #[test]
    fn interiores() {
        let t = "## Título ##\n- [ ] tarea **ya**\n  sigue\n> a\n>b";
        let b = bloques(t);
        let i = interior(t, &b[0]);
        assert_eq!(i.texto, "Título");
        assert_eq!(&t[i.original(0)..i.original(i.texto.len())], "Título");
        let i = interior(t, &b[1]);
        assert_eq!(i.texto, "tarea **ya**\nsigue");
        assert_eq!(&t[i.original(0)..i.original(5)], "tarea");
        assert_eq!(&t[i.original(13)..i.original(18)], "sigue");
        let i = interior(t, &b[2]);
        assert_eq!(i.texto, "a\nb");
    }

    #[test]
    fn estilos() {
        let p = en_linea("hola **negra** y `x y` [enlace](http://a.b) &amp;");
        let neg = p.iter().find(|x| x.estilo & NEGRITA != 0).unwrap();
        assert_eq!(neg.rango, 7..12);
        let cod = p.iter().find(|x| x.estilo & CODIGO != 0).unwrap();
        assert_eq!(cod.rango, 18..21);
        let enl = p.iter().find(|x| x.estilo & ENLACE != 0).unwrap();
        assert_eq!(enl.enlace.as_deref(), Some("http://a.b"));
        let amp = p.last().unwrap();
        assert_eq!(amp.texto.as_deref(), Some("&"));
        // Algo que parece lista dentro de un título se queda tal cual.
        assert_eq!(en_linea("1. no es lista").len(), 1);
        let p = en_linea("La energía es $E = mc^2$, y $5 no.");
        let f = p.iter().find(|x| x.estilo & MATE != 0).unwrap();
        assert_eq!(f.texto.as_deref(), Some("E = mc^2"));
        assert_eq!(&"La energía es $E = mc^2$, y $5 no."[f.rango.clone()], "$E = mc^2$");
        assert_eq!(p.iter().filter(|x| x.estilo & MATE != 0).count(), 1);
        // Salto simple = espacio; <br> y etiquetas de formato.
        let p = en_linea("una\nlínea");
        assert!(p.iter().any(|x| x.texto.as_deref() == Some(" ")));
        let t = "Pulsa <kbd>Ctrl</kbd> y <b>listo</b><br>fin";
        let p = en_linea(t);
        assert!(p.iter().any(|x| &t[x.rango.clone()] == "Ctrl" && x.estilo & CODIGO != 0));
        assert!(p.iter().any(|x| &t[x.rango.clone()] == "listo" && x.estilo & NEGRITA != 0));
        assert!(p.iter().any(|x| &t[x.rango.clone()] == "<br>" && x.texto.as_deref() == Some("\n")));
        assert!(p.iter().any(|x| &t[x.rango.clone()] == "<kbd>" && x.texto.as_deref() == Some("")));
        let p = en_linea("antes ==ojo== después");
        let r = p.iter().find(|x| x.estilo & RESALTADO != 0).unwrap();
        assert_eq!(r.rango, 8..11);
        assert!(p.iter().all(|x| !"antes ==ojo== después"[x.rango.clone()].contains("==")));
    }

    #[test]
    fn tablas() {
        let t = "| a | b \\| c | `x|y` |";
        let c: Vec<&str> = celdas(t, 0..t.len()).into_iter().map(|r| &t[r]).collect();
        assert_eq!(c, vec!["a", "b \\| c", "`x|y`"]);
        let t = "a | b";
        let c: Vec<&str> = celdas(t, 0..t.len()).into_iter().map(|r| &t[r]).collect();
        assert_eq!(c, vec!["a", "b"]);
        assert_eq!(alineaciones("|:-|:-:|-:|", 0..11), vec![0, 1, 2]);
    }
}

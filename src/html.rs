//! HTML mínimo dentro de las notas, sin navegador: lo que suele aparecer en un README (`<p align="center">`,
//! `<img width>`, `<h1>`, `<br>`, negrita, cursiva, enlaces, código). Se convierte en líneas de texto con estilos,
//! filas de imágenes y reglas, y se dibuja con lo mismo que el resto de la nota. Lo que no se conoce se ignora
//! (se ve su contenido); `<script>`, `<style>` y comentarios no se muestran.

use crate::doc::{CODIGO, CURSIVA, ENLACE, NEGRITA, RESALTADO, TACHADO};

#[derive(Clone, Copy, PartialEq, Debug, Default, Hash)]
pub enum Alinear {
    #[default]
    Izquierda,
    Centro,
    Derecha,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Img {
    pub src: String,
    pub alt: String,
    pub ancho: Option<f32>,
    pub alto: Option<f32>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Item {
    /// Un párrafo o título (`nivel` 1–6; 0 = texto normal). `piezas`: texto, estilo y enlace.
    Texto { nivel: u8, alinear: Alinear, piezas: Vec<(String, u8, Option<String>)> },
    Imagenes { alinear: Alinear, imgs: Vec<Img> },
    Regla,
}

enum Ficha {
    Texto(String),
    Abre { nombre: String, attrs: Vec<(String, String)> },
    Cierra(String),
}

/// `&amp;`, `&lt;`, `&#233;`…
pub fn entidades(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut resto = s;
    while let Some(i) = resto.find('&') {
        out.push_str(&resto[..i]);
        let tras = &resto[i..];
        let fin = tras.find(';').filter(|&f| f <= 10);
        let ent = fin.map(|f| &tras[1..f]);
        let c = ent.and_then(|e| match e {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            "copy" => Some('©'),
            "reg" => Some('®'),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "hellip" => Some('…'),
            _ if e.starts_with("#x") || e.starts_with("#X") => u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32),
            _ if e.starts_with('#') => e[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        });
        match (c, fin) {
            (Some(c), Some(f)) => {
                out.push(c);
                resto = &tras[f + 1..];
            }
            _ => {
                out.push('&');
                resto = &tras[1..];
            }
        }
    }
    out.push_str(resto);
    out
}

fn fichas(s: &str) -> Vec<Ficha> {
    let mut v = Vec::new();
    let mut i = 0;
    let b = s.as_bytes();
    while i < s.len() {
        if b[i] == b'<' {
            if s[i..].starts_with("<!--") {
                i = s[i..].find("-->").map(|f| i + f + 3).unwrap_or(s.len());
                continue;
            }
            if let Some(f) = s[i..].find('>') {
                let dentro = &s[i + 1..i + f];
                i += f + 1;
                if let Some(n) = dentro.strip_prefix('/') {
                    v.push(Ficha::Cierra(n.trim().to_ascii_lowercase()));
                } else if !dentro.starts_with('!') && !dentro.starts_with('?') {
                    let dentro = dentro.trim_end_matches('/');
                    let fin_nombre = dentro.find(|c: char| c.is_whitespace()).unwrap_or(dentro.len());
                    let nombre = dentro[..fin_nombre].to_ascii_lowercase();
                    v.push(Ficha::Abre { nombre, attrs: atributos(&dentro[fin_nombre..]) });
                }
                continue;
            }
        }
        let fin = s[i..].find('<').map(|f| i + f).unwrap_or(s.len());
        let fin = if fin == i { i + 1 } else { fin };
        v.push(Ficha::Texto(s[i..fin].to_string()));
        i = fin;
    }
    v
}

fn atributos(s: &str) -> Vec<(String, String)> {
    let mut v = Vec::new();
    let mut rest = s.trim();
    while !rest.is_empty() {
        let fin_n = rest.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(rest.len());
        let nombre = rest[..fin_n].to_ascii_lowercase();
        rest = rest[fin_n..].trim_start();
        let mut valor = String::new();
        if let Some(r) = rest.strip_prefix('=') {
            let r = r.trim_start();
            let (val, sig) = match r.chars().next() {
                Some(q @ ('"' | '\'')) => {
                    let f = r[1..].find(q).map(|f| f + 1).unwrap_or(r.len());
                    (&r[1..f], r.get(f + 1..).unwrap_or(""))
                }
                _ => {
                    let f = r.find(char::is_whitespace).unwrap_or(r.len());
                    (&r[..f], &r[f..])
                }
            };
            valor = entidades(val);
            rest = sig.trim_start();
        }
        if !nombre.is_empty() {
            v.push((nombre, valor));
        }
    }
    v
}

fn attr<'a>(attrs: &'a [(String, String)], n: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str())
}

fn alineacion(attrs: &[(String, String)]) -> Option<Alinear> {
    let estilo = attr(attrs, "style").unwrap_or("").to_ascii_lowercase().replace(' ', "");
    let a = attr(attrs, "align").map(str::to_ascii_lowercase).or_else(|| {
        estilo.split(';').find_map(|d| d.strip_prefix("text-align:").map(str::to_string))
    })?;
    match a.as_str() {
        "center" => Some(Alinear::Centro),
        "right" => Some(Alinear::Derecha),
        "left" => Some(Alinear::Izquierda),
        _ => None,
    }
}

/// `width="112"` o `width="112px"` (los porcentajes no se usan).
fn medida(v: Option<&str>) -> Option<f32> {
    let v = v?.trim().trim_end_matches("px");
    v.parse::<f32>().ok().filter(|x| *x > 0.0 && *x < 5000.0)
}

const BLOQUES: &[&str] = &[
    "p", "div", "center", "section", "header", "footer", "article", "main", "nav", "aside", "blockquote", "figure", "figcaption",
    "details", "summary", "ul", "ol", "li", "table", "thead", "tbody", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "pre", "dl", "dt", "dd",
];

struct Armado {
    items: Vec<Item>,
    nivel: u8,
    piezas: Vec<(String, u8, Option<String>)>,
    imgs: Vec<Img>,
    /// Alineación de cada bloque abierto (se hereda).
    alin: Vec<(String, Alinear)>,
    neg: u32,
    cur: u32,
    tach: u32,
    cod: u32,
    marca: u32,
    enlaces: Vec<String>,
    oculto: u32,
}

impl Armado {
    fn alinear(&self) -> Alinear {
        self.alin.last().map(|a| a.1).unwrap_or_default()
    }

    fn estilo(&self) -> u8 {
        (if self.neg > 0 || self.nivel > 0 { NEGRITA } else { 0 })
            | if self.cur > 0 { CURSIVA } else { 0 }
            | if self.tach > 0 { TACHADO } else { 0 }
            | if self.cod > 0 { CODIGO } else { 0 }
            | if self.marca > 0 { RESALTADO } else { 0 }
            | if self.enlaces.is_empty() { 0 } else { ENLACE }
    }

    fn texto(&mut self, t: &str) {
        if self.oculto > 0 {
            return;
        }
        let t = entidades(t);
        // Como en HTML: los espacios y saltos seguidos cuentan como uno.
        let mut s = String::with_capacity(t.len());
        let mut espacio = false;
        for c in t.chars() {
            if c.is_whitespace() && c != '\u{a0}' {
                espacio = true;
            } else {
                if espacio && (!s.is_empty() || self.piezas.last().is_some_and(|p| !p.0.ends_with([' ', '\n']))) {
                    s.push(' ');
                }
                espacio = false;
                s.push(c);
            }
        }
        if espacio && !s.is_empty() {
            s.push(' ');
        }
        if s.trim().is_empty() && self.piezas.is_empty() {
            return;
        }
        if s.is_empty() {
            if espacio && self.piezas.last().is_some_and(|p| !p.0.ends_with([' ', '\n'])) {
                s.push(' ');
            } else {
                return;
            }
        }
        self.cerrar_imgs();
        let e = self.estilo();
        let enlace = self.enlaces.last().cloned();
        self.piezas.push((s, e, enlace));
    }

    fn cerrar_imgs(&mut self) {
        if !self.imgs.is_empty() {
            let al = self.alinear();
            self.items.push(Item::Imagenes { alinear: al, imgs: std::mem::take(&mut self.imgs) });
        }
    }

    fn cerrar_texto(&mut self) {
        if self.piezas.iter().any(|p| !p.0.trim().is_empty()) {
            // Sin espacios sobrantes al principio y al final.
            if let Some(p) = self.piezas.first_mut() {
                p.0 = p.0.trim_start().to_string();
            }
            if let Some(p) = self.piezas.last_mut() {
                p.0 = p.0.trim_end().to_string();
            }
            let al = self.alinear();
            self.items.push(Item::Texto { nivel: self.nivel, alinear: al, piezas: std::mem::take(&mut self.piezas) });
        }
        self.piezas.clear();
    }

    fn cortar(&mut self) {
        self.cerrar_texto();
        self.cerrar_imgs();
    }
}

pub fn items(s: &str) -> Vec<Item> {
    let mut a = Armado { items: vec![], nivel: 0, piezas: vec![], imgs: vec![], alin: vec![], neg: 0, cur: 0, tach: 0, cod: 0, marca: 0, enlaces: vec![], oculto: 0 };
    for f in fichas(s) {
        match f {
            Ficha::Texto(t) => a.texto(&t),
            Ficha::Abre { nombre, attrs } => {
                let n = nombre.as_str();
                if a.oculto > 0 {
                    if matches!(n, "script" | "style") {
                        a.oculto += 1;
                    }
                    continue;
                }
                match n {
                    "script" | "style" | "head" | "title" => a.oculto += 1,
                    "br" => {
                        if a.piezas.is_empty() {
                            a.cerrar_imgs();
                        } else {
                            a.piezas.push(("\n".into(), 0, None));
                        }
                    }
                    "hr" => {
                        a.cortar();
                        a.items.push(Item::Regla);
                    }
                    "img" => {
                        a.cerrar_texto();
                        if let Some(src) = attr(&attrs, "src").filter(|s| !s.is_empty()) {
                            a.imgs.push(Img {
                                src: src.to_string(),
                                alt: attr(&attrs, "alt").unwrap_or("").to_string(),
                                ancho: medida(attr(&attrs, "width")),
                                alto: medida(attr(&attrs, "height")),
                            });
                        }
                    }
                    "b" | "strong" => a.neg += 1,
                    "i" | "em" | "cite" => a.cur += 1,
                    "s" | "del" | "strike" => a.tach += 1,
                    "code" | "kbd" | "samp" | "tt" => a.cod += 1,
                    "mark" => a.marca += 1,
                    "a" => a.enlaces.push(attr(&attrs, "href").unwrap_or("").to_string()),
                    "td" | "th" => {
                        if !a.piezas.is_empty() {
                            a.piezas.push(("  ·  ".into(), 0, None));
                        }
                        if n == "th" {
                            a.neg += 1;
                        }
                    }
                    _ if BLOQUES.contains(&n) => {
                        a.cortar();
                        let al = alineacion(&attrs).or_else(|| (n == "center").then_some(Alinear::Centro)).unwrap_or(a.alinear());
                        a.alin.push((n.to_string(), al));
                        if let Some(k) = n.strip_prefix('h').and_then(|k| k.parse::<u8>().ok()) {
                            a.nivel = k;
                        }
                        if n == "li" {
                            a.piezas.push(("•  ".into(), 0, None));
                        }
                        if n == "summary" {
                            a.neg += 1;
                        }
                    }
                    _ => {}
                }
            }
            Ficha::Cierra(nombre) => {
                let n = nombre.as_str();
                if a.oculto > 0 {
                    if matches!(n, "script" | "style" | "head" | "title") {
                        a.oculto -= 1;
                    }
                    continue;
                }
                let menos = |x: &mut u32| *x = x.saturating_sub(1);
                match n {
                    "b" | "strong" => menos(&mut a.neg),
                    "i" | "em" | "cite" => menos(&mut a.cur),
                    "s" | "del" | "strike" => menos(&mut a.tach),
                    "code" | "kbd" | "samp" | "tt" => menos(&mut a.cod),
                    "mark" => menos(&mut a.marca),
                    "a" => {
                        a.enlaces.pop();
                    }
                    "th" => menos(&mut a.neg),
                    _ if BLOQUES.contains(&n) => {
                        a.cortar();
                        if let Some(k) = a.alin.iter().rposition(|(x, _)| x == n) {
                            a.alin.truncate(k);
                        }
                        if n.starts_with('h') && n.len() == 2 {
                            a.nivel = 0;
                        }
                        if n == "summary" {
                            menos(&mut a.neg);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    a.cortar();
    a.items
}

/// Etiqueta de formato en línea dentro de un párrafo de Markdown (`<b>`, `</em>`, `<br>`…):
/// nombre en minúsculas y si es de cierre. `None` si no es una etiqueta simple.
pub fn etiqueta_en_linea(s: &str) -> Option<(String, bool, Vec<(String, String)>)> {
    let s = s.trim();
    let dentro = s.strip_prefix('<')?.strip_suffix('>')?;
    if let Some(n) = dentro.strip_prefix('/') {
        return Some((n.trim().to_ascii_lowercase(), true, vec![]));
    }
    if dentro.starts_with('!') {
        return None;
    }
    let dentro = dentro.trim_end_matches('/');
    let fin = dentro.find(char::is_whitespace).unwrap_or(dentro.len());
    Some((dentro[..fin].to_ascii_lowercase(), false, atributos(&dentro[fin..])))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn readme_tipico() {
        let v = items("<p align=\"center\">\n  <img src=\"assets/icono.png\" width=\"112\" alt=\"Logo\">\n</p>");
        assert_eq!(v, vec![Item::Imagenes { alinear: Alinear::Centro, imgs: vec![Img { src: "assets/icono.png".into(), alt: "Logo".into(), ancho: Some(112.0), alto: None }] }]);
        let v = items("<h1 align=\"center\">Folio</h1>");
        assert_eq!(v, vec![Item::Texto { nivel: 1, alinear: Alinear::Centro, piezas: vec![("Folio".into(), NEGRITA, None)] }]);
    }

    #[test]
    fn estilos_y_espacios() {
        let v = items("<p>Hola   <b>mundo</b>\n y <a href=\"https://x.y\">enlace</a> &amp; más<br>abajo</p><!-- nada --><script>x()</script>");
        let Item::Texto { piezas, .. } = &v[0] else { panic!() };
        let texto: String = piezas.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(texto, "Hola mundo y enlace & más\nabajo");
        assert!(piezas.iter().any(|p| p.0 == "mundo" && p.1 & NEGRITA != 0));
        assert!(piezas.iter().any(|p| p.0 == "enlace" && p.2.as_deref() == Some("https://x.y")));
        assert_eq!(v.len(), 1);
    }

    #[test]
    fn insignias_en_fila_y_regla() {
        let v = items("<div align=center><img src=a.png> <img src=b.png height=20></div><hr/>texto suelto");
        assert!(matches!(&v[0], Item::Imagenes { imgs, alinear: Alinear::Centro } if imgs.len() == 2 && imgs[1].alto == Some(20.0)));
        assert_eq!(v[1], Item::Regla);
        assert!(matches!(&v[2], Item::Texto { nivel: 0, .. }));
        assert_eq!(entidades("a &lt;b&gt; &#233; &#x41; &zz;"), "a <b> é A &zz;");
    }
}

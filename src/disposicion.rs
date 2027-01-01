//! Cómo se ve cada bloque: texto con forma (cosmic-text) y adornos (viñetas, casillas, fondos, imágenes).
//!
//! Un bloque se dispone «formateado» (sin signos de Markdown) o «crudo» (el texto tal cual, con los signos
//! atenuados) cuando el cursor está dentro. Cada texto guarda un mapa entre lo que se ve y los bytes del
//! archivo, para que el cursor, los clics y la selección caigan siempre en el lugar exacto.

use crate::doc::{self, Bloque, Marca, Tipo};
use crate::formula::{Formula, Formulas};
use crate::html::{self, Alinear, Item};
use crate::letras::{self, Fam, Letras, Recorte, Rgba};
use crate::pincel;
use crate::taller::{self, Estado, Pedido, Recurso};
use crate::tema::{con_alfa, Tema};
use cosmic_text::{Align, Attrs, Buffer, Color, Cursor, Metrics, Shaping, Style, Weight, Wrap};
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;
use tiny_skia::Pixmap;

/// Trozo del mapa: `dl` bytes que se ven desde `d` corresponden a `sl` bytes del bloque desde `s`.
#[derive(Clone, Copy, Debug)]
pub struct Tramo {
    pub d: usize,
    pub s: usize,
    pub dl: usize,
    pub sl: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Deco {
    Codigo,
    Tachado,
    /// Resaltado con su color (índice en `resaltes::COLORES`).
    Resaltado(u8),
    /// El puntito de un resaltado con nota.
    Nota(u8),
}

pub struct Puesto {
    pub buf: Buffer,
    pub x: f32,
    pub y: f32,
    pub alto: f32,
    pub ancho: f32,
    pub mapa: Vec<Tramo>,
    /// Byte donde empieza cada línea del texto que se ve.
    pub lineas: Vec<usize>,
    pub decos: Vec<(Range<usize>, Deco)>,
    pub enlaces: Vec<(Range<usize>, String)>,
    pub color: Rgba,
    /// Fórmulas en la línea: byte del hueco reservado en el texto que se ve, y la imagen.
    pub formulas: Vec<(usize, Rc<Formula>)>,
}

pub enum Adorno {
    Rect { x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgba },
    Borde { x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgba },
    Punto { x: f32, y: f32, r: f32, color: Rgba },
    /// Casilla de tarea; `pos` es el «[» (relativo al bloque).
    Casilla { x: f32, y: f32, t: f32, marcada: bool, pos: usize },
    Etiqueta { buf: Rc<Buffer>, x: f32, y: f32, color: Rgba },
    Grafico { clave: u64, x: f32, y: f32, w: f32, h: f32, r: f32 },
    Formula { f: Rc<Formula>, x: f32, y: f32, w: f32, h: f32 },
}

pub struct Caja {
    pub bloque: usize,
    pub inicio: usize,
    pub fin: usize,
    pub y: f32,
    pub alto: f32,
    pub textos: Vec<Puesto>,
    pub adornos: Vec<Adorno>,
}

pub enum Golpe {
    Texto { pos: usize, enlace: Option<String> },
    Casilla(usize),
}

/// Medidas en píxeles de pantalla.
#[derive(Clone, Copy)]
pub struct Medidas {
    pub e: f32,
    pub tam: f32,
    pub lh: f32,
}

impl Medidas {
    pub fn nuevas(escala: f32) -> Self {
        let tam = (15.0 * escala).round();
        Medidas { e: escala, tam, lh: (tam * 1.6).round() }
    }
}

pub struct Ctx<'a> {
    pub letras: &'a mut Letras,
    pub tema: &'a Tema,
    pub m: Medidas,
    pub ancho: f32,
    pub recursos: &'a HashMap<u64, Recurso>,
    pub pedidos: &'a mut Vec<Pedido>,
    pub carpeta: &'a Path,
    pub formulas: &'a mut Formulas,
}

fn color(c: Rgba) -> Color {
    Color::rgba(c[0], c[1], c[2], c[3])
}

/// Texto con estilos por tramos, listo para darle forma.
#[derive(Default)]
struct Rico {
    disp: String,
    spans: Vec<(Range<usize>, Attrs<'static>)>,
    mapa: Vec<Tramo>,
    decos: Vec<(Range<usize>, Deco)>,
    enlaces: Vec<(Range<usize>, String)>,
    formulas: Vec<(usize, Rc<Formula>)>,
}

impl Rico {
    fn poner(&mut self, s: &str, a: Attrs<'static>) -> Range<usize> {
        let d = self.disp.len();
        self.disp.push_str(s);
        let r = d..self.disp.len();
        if !r.is_empty() {
            self.spans.push((r.clone(), a));
        }
        r
    }
}

#[derive(Clone, Copy)]
struct Base {
    tam: f32,
    lh: f32,
    peso: u16,
    fam: Fam,
    color: Rgba,
}

impl Ctx<'_> {
    fn attrs(&self, b: Base, estilo: u8, marca: bool) -> Attrs<'static> {
        let t = self.tema;
        let mut a = Attrs::new().family(self.letras.familia(b.fam)).weight(Weight(b.peso)).color(color(b.color));
        if estilo & doc::NEGRITA != 0 {
            a = a.weight(Weight(if b.peso >= 600 { 800 } else { 700 }));
        }
        if estilo & doc::CURSIVA != 0 {
            a = a.style(Style::Italic);
        }
        if estilo & doc::CODIGO != 0 {
            a = a.family(self.letras.familia(Fam::Mono)).metrics(Metrics::new((b.tam * 0.88).round(), b.lh)).weight(Weight(400));
        }
        if estilo & doc::ENLACE != 0 {
            a = a.color(color(t.acento));
        }
        if estilo & (doc::TACHADO | doc::HTML) != 0 {
            a = a.color(color(t.tenue));
        }
        if marca {
            a = a.color(color(con_alfa(t.tenue, 200)));
        }
        a
    }

    fn resaltar(&self, b: Base, codigo: &str, lenguaje: &str) -> Vec<(Range<usize>, Attrs<'static>)> {
        let t = self.tema;
        let normal = self.attrs(b, 0, false);
        resaltado(codigo, lenguaje)
            .into_iter()
            .map(|(r, cl)| {
                let a = match cl {
                    Clase::Texto => normal.clone(),
                    Clase::Clave => normal.clone().color(color(t.clave)),
                    Clase::Cadena => normal.clone().color(color(t.cadena)),
                    Clase::Numero => normal.clone().color(color(t.numero)),
                    Clase::Comentario => normal.clone().color(color(t.tenue)).style(Style::Italic),
                };
                (r, a)
            })
            .collect()
    }

    /// Avance del espacio duro con este estilo (el hueco de una fórmula se agranda a partir de él).
    fn avance_hueco(&mut self, b: Base) -> f32 {
        let a = self.attrs(b, 0, false);
        let mut buf = Buffer::new(&mut self.letras.fs, Metrics::new(b.tam, b.lh));
        buf.set_text("\u{a0}", &a, Shaping::Advanced, None);
        buf.shape_until_scroll(&mut self.letras.fs, false);
        buf.layout_runs().next().and_then(|r| r.glyphs.first().map(|g| g.w)).unwrap_or(b.tam * 0.27)
    }

    /// Reserva en el texto el lugar de una fórmula: un espacio duro tan ancho como ella, y la línea
    /// más alta si hace falta. Devuelve el rango que se ve.
    fn hueco_formula(&mut self, r: &mut Rico, b: Base, f: Rc<Formula>) -> Range<usize> {
        let adv = self.avance_hueco(b);
        let (sobre, bajo) = (f.sobre, f.alto() - f.sobre);
        // Alto y fondo aproximados de Segoe UI a este tamaño.
        let (a, d) = (b.tam * 0.92, b.tam * 0.26);
        let exceso = (sobre - a).max(bajo - d).max(0.0);
        let lh = if exceso > 0.0 { b.lh.max(a + d + 2.0 * exceso + 4.0 * self.m.e).ceil() } else { b.lh };
        let mut attrs = self.attrs(b, 0, false);
        attrs.letter_spacing_opt = Some(cosmic_text::LetterSpacing((f.ancho() - adv) / b.tam));
        if lh > b.lh {
            attrs = attrs.metrics(Metrics::new(b.tam, lh));
        }
        let d = r.poner("\u{a0}", attrs);
        r.formulas.push((d.start, f));
        d
    }

    /// El contenido formateado (sin signos).
    fn formateado(&mut self, texto: &str, bl: &Bloque, b: Base) -> Rico {
        let mut r = Rico::default();
        let it = doc::interior(texto, bl);
        let ini = bl.rango.start;
        for p in doc::en_linea(&it.texto) {
            let s0 = it.original(p.rango.start) - ini;
            let s1 = (it.original_fin(p.rango.end) - ini).max(s0);
            if p.estilo & doc::MATE != 0 {
                let latex = p.texto.as_deref().unwrap_or("");
                let bloque = it.texto[p.rango.clone()].starts_with("$$");
                let d = match self.formulas.dar(latex, b.tam, b.color, bloque) {
                    Ok(f) => self.hueco_formula(&mut r, b, f),
                    // Si no se entiende, se ve el LaTeX tal cual, en rojo.
                    Err(_) => r.poner(&it.texto[p.rango.clone()], self.attrs(b, 0, false).color(color(self.tema.error))),
                };
                r.mapa.push(Tramo { d: d.start, s: s0, dl: d.len(), sl: s1.saturating_sub(s0) });
                continue;
            }
            let tx = p.texto.as_deref().unwrap_or(&it.texto[p.rango.clone()]);
            let d = r.poner(tx, self.attrs(b, p.estilo, false));
            if p.con_nota {
                r.decos.push((d.clone(), Deco::Nota(p.color)));
            }
            r.mapa.push(Tramo { d: d.start, s: s0, dl: d.len(), sl: s1.saturating_sub(s0) });
            if p.estilo & doc::CODIGO != 0 {
                r.decos.push((d.clone(), Deco::Codigo));
            }
            if p.estilo & doc::TACHADO != 0 {
                r.decos.push((d.clone(), Deco::Tachado));
            }
            if p.estilo & doc::RESALTADO != 0 {
                r.decos.push((d.clone(), Deco::Resaltado(p.color)));
            }
            if let Some(u) = p.enlace {
                r.enlaces.push((d, u));
            }
        }
        if r.mapa.is_empty() {
            r.mapa.push(Tramo { d: 0, s: it.original(0).saturating_sub(ini), dl: 0, sl: 0 });
        }
        r
    }

    /// Bloques de código: el contenido (sin las vallas) con colores.
    fn codigo_formateado(&self, texto: &str, bl: &Bloque, b: Base, lenguaje: &str) -> Rico {
        let mut r = Rico::default();
        let it = doc::interior(texto, bl);
        r.disp = it.texto.clone();
        r.spans = self.resaltar(b, &it.texto, lenguaje);
        for &(i, o, n) in &it.trozos {
            r.mapa.push(Tramo { d: i, s: o - bl.rango.start, dl: n, sl: n });
        }
        r
    }

    /// El texto tal cual, con los signos atenuados.
    fn crudo(&self, texto: &str, bl: &Bloque, b: Base) -> Rico {
        let src = &texto[bl.rango.clone()];
        let ini = bl.rango.start;
        let mut r = Rico { disp: src.to_string(), ..Default::default() };
        r.mapa.push(Tramo { d: 0, s: 0, dl: src.len(), sl: src.len() });
        let marca = self.attrs(b, 0, true);
        let it = doc::interior(texto, bl);
        let mut tramos: Vec<(Range<usize>, Attrs<'static>, u8, u8)> = Vec::new();
        match &bl.tipo {
            Tipo::Codigo { lenguaje } => {
                for &(i, o, n) in &it.trozos {
                    for (rr, a) in self.resaltar(b, &it.texto[i..i + n], lenguaje) {
                        tramos.push((o - ini + rr.start..o - ini + rr.end, a, 0, 0));
                    }
                }
            }
            Tipo::Mermaid | Tipo::Matematica | Tipo::Portada | Tipo::Html => {
                for &(_, o, n) in &it.trozos {
                    tramos.push((o - ini..o - ini + n, self.attrs(b, 0, false), 0, 0));
                }
            }
            _ => {
                for p in doc::en_linea(&it.texto) {
                    let s0 = it.original(p.rango.start) - ini;
                    let s1 = (it.original_fin(p.rango.end) - ini).max(s0);
                    if p.con_nota || matches!(p.texto.as_deref(), Some("\n") | Some("")) {
                        continue;
                    }
                    tramos.push((s0..s1, self.attrs(b, p.estilo, false), p.estilo, p.color));
                }
            }
        }
        tramos.sort_by_key(|t| t.0.start);
        let mut pos = 0;
        for (rr, a, estilo, color) in tramos {
            if rr.start < pos || rr.end > src.len() {
                continue;
            }
            if rr.start > pos {
                r.spans.push((pos..rr.start, marca.clone()));
            }
            if !rr.is_empty() {
                r.spans.push((rr.clone(), a));
            }
            if estilo & doc::CODIGO != 0 {
                r.decos.push((rr.clone(), Deco::Codigo));
            }
            if estilo & doc::RESALTADO != 0 {
                r.decos.push((rr.clone(), Deco::Resaltado(color)));
            }
            pos = rr.end;
        }
        if pos < src.len() {
            r.spans.push((pos..src.len(), marca));
        }
        r
    }

    fn puesto(&mut self, mut r: Rico, b: Base, x: f32, y: f32, ancho: f32, alinear: Option<Align>, envolver: bool) -> Puesto {
        // cosmic-text también corta líneas en un \r suelto; nuestro mapa solo cuenta \n. Mismo largo en bytes.
        if r.disp.contains('\r') {
            r.disp = r.disp.replace('\r', " ");
        }
        let fs = &mut self.letras.fs;
        let mut buf = Buffer::new(fs, Metrics::new(b.tam, b.lh));
        buf.set_wrap(if envolver { Wrap::WordOrGlyph } else { Wrap::None });
        buf.set_size(envolver.then_some(ancho.max(8.0)), None);
        let defecto = self.attrs(b, 0, false);
        if r.disp.is_empty() {
            buf.set_text("", &defecto, Shaping::Advanced, alinear);
        } else {
            buf.set_rich_text(r.spans.iter().map(|(rr, a)| (&r.disp[rr.clone()], a.clone())), &defecto, Shaping::Advanced, alinear);
        }
        buf.shape_until_scroll(&mut self.letras.fs, false);
        let mut lineas = vec![0];
        lineas.extend(r.disp.match_indices('\n').map(|(i, _)| i + 1));
        let alto = letras::alto(&buf);
        Puesto { buf, x, y, alto, ancho, mapa: r.mapa, lineas, decos: r.decos, enlaces: r.enlaces, color: b.color, formulas: r.formulas }
    }

    fn base(&self) -> Base {
        Base { tam: self.m.tam, lh: self.m.lh, peso: 400, fam: Fam::Sans, color: self.tema.texto }
    }

    fn base_mono(&self) -> Base {
        let tam = (self.m.tam * 0.88).round();
        Base { tam, lh: (tam * 1.55).round(), peso: 400, fam: Fam::Mono, color: self.tema.texto }
    }

    fn etiqueta(&mut self, s: &str, tam: f32) -> Rc<Buffer> {
        self.letras.etiqueta(s, (tam * self.m.e).round(), 400, Fam::Sans, 0.0)
    }

    /// Estado del recurso (imagen o diagrama); si no está, lo pide.
    fn recurso(&mut self, clave: u64, pedir: impl FnOnce() -> Pedido) -> (u8, u32, u32, String) {
        match self.recursos.get(&clave).map(|r| &r.estado) {
            Some(Estado::Listo { w, h }) => (2, *w, *h, String::new()),
            Some(Estado::Error(e)) => (3, 0, 0, e.clone()),
            Some(Estado::Pendiente) => (1, 0, 0, String::new()),
            None => {
                self.pedidos.push(pedir());
                (1, 0, 0, String::new())
            }
        }
    }
}

/// Clave para reusar la disposición de un bloque que no cambió.
pub fn clave_caja(texto: &str, bl: &Bloque, crudo: bool, ctx: &Ctx) -> u64 {
    let recurso = match &bl.tipo {
        Tipo::Mermaid | Tipo::Imagen { .. } => clave_recurso(texto, bl, ctx).map(|k| match ctx.recursos.get(&k).map(|r| &r.estado) {
            Some(Estado::Listo { w, h }) => (2u8, *w, *h),
            Some(Estado::Error(_)) => (3, 0, 0),
            _ => (1, 0, 0),
        }),
        _ => None,
    };
    let imagenes_html = if bl.tipo == Tipo::Html && !crudo {
        let mut v = Vec::new();
        for it in html::items(&texto[bl.rango.clone()]) {
            if let Item::Imagenes { imgs, .. } = it {
                for i in imgs {
                    if let Some(p) = ruta_imagen(ctx.carpeta, &i.src) {
                        v.push(match ctx.recursos.get(&taller::clave(p)).map(|r| &r.estado) {
                            Some(Estado::Listo { w, h }) => (2u8, *w, *h),
                            Some(Estado::Error(_)) => (3, 0, 0),
                            _ => (1, 0, 0),
                        });
                    }
                }
            }
        }
        taller::clave(v)
    } else {
        0
    };
    taller::clave((&texto[bl.rango.clone()], &bl.tipo, crudo, ctx.ancho.to_bits(), ctx.m.tam.to_bits(), ctx.tema.oscuro, recurso, imagenes_html))
}

fn ruta_imagen(carpeta: &Path, ruta: &str) -> Option<std::path::PathBuf> {
    if ruta.contains("://") || ruta.starts_with("data:") {
        return None;
    }
    let mut dec = Vec::with_capacity(ruta.len());
    let b = ruta.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            // Por bytes: después del % puede venir una letra con tilde (cortar el texto ahí sería un pánico).
            let hex = |c: u8| (c as char).to_digit(16);
            if let (Some(a), Some(c)) = (hex(b[i + 1]), hex(b[i + 2])) {
                dec.push((a * 16 + c) as u8);
                i += 3;
                continue;
            }
        }
        dec.push(b[i]);
        i += 1;
    }
    let r = String::from_utf8_lossy(&dec).replace('/', "\\");
    let p = Path::new(&r);
    Some(if p.is_absolute() { p.to_path_buf() } else { carpeta.join(p) })
}

fn clave_recurso(texto: &str, bl: &Bloque, ctx: &Ctx) -> Option<u64> {
    match &bl.tipo {
        Tipo::Mermaid => Some(taller::clave((doc::interior(texto, bl).texto, ctx.tema.oscuro, ctx.m.e.to_bits()))),
        Tipo::Imagen { ruta, .. } => ruta_imagen(ctx.carpeta, ruta).map(|p| taller::clave(p)),
        _ => None,
    }
}

fn base_titulo(base: Base, n: u8) -> Base {
    let (k, peso) = match n {
        1 => (1.75, 700),
        2 => (1.42, 650),
        3 => (1.2, 600),
        4 => (1.07, 600),
        _ => (1.0, 600),
    };
    let tam = (base.tam * k).round();
    Base { tam, lh: (tam * 1.3).round(), peso, ..base }
}

/// Un bloque HTML dibujado: párrafos y títulos (con su alineación), filas de imágenes y reglas.
fn html_formateado(ctx: &mut Ctx, texto: &str, bl: &Bloque, caja: &mut Caja) {
    let m = ctx.m;
    let e = m.e;
    let ancho = ctx.ancho;
    let t = ctx.tema.clone();
    let largo = bl.rango.len();
    let items = html::items(&texto[bl.rango.clone()]);
    let n = items.len();
    let mut y = 0.0;
    let alinear = |a: Alinear| match a {
        Alinear::Centro => Some(Align::Center),
        Alinear::Derecha => Some(Align::Right),
        Alinear::Izquierda => None,
    };
    for (k, it) in items.into_iter().enumerate() {
        match it {
            Item::Texto { nivel, alinear: al, piezas } => {
                let b = if nivel > 0 { base_titulo(ctx.base(), nivel) } else { ctx.base() };
                let mut r = Rico::default();
                for (s, estilo, enlace) in &piezas {
                    // El título ya es grueso: la negrita de <hN> no lo vuelve más.
                    let estilo = if nivel > 0 { estilo & !doc::NEGRITA } else { *estilo };
                    let d = r.poner(s, ctx.attrs(b, estilo, false));
                    for (bit, deco) in [(doc::CODIGO, Deco::Codigo), (doc::TACHADO, Deco::Tachado), (doc::RESALTADO, Deco::Resaltado(0))] {
                        if estilo & bit != 0 {
                            r.decos.push((d.clone(), deco));
                        }
                    }
                    if let Some(u) = enlace.as_ref().filter(|u| !u.is_empty()) {
                        r.enlaces.push((d, u.clone()));
                    }
                }
                // Todo el texto apunta al bloque: con un clic se entra a editar el HTML.
                r.mapa.push(Tramo { d: 0, s: 0, dl: r.disp.len(), sl: largo });
                if nivel > 0 && nivel <= 2 && k > 0 {
                    y += (b.tam * 0.3).round();
                }
                let p = ctx.puesto(r, b, 0.0, y, ancho, alinear(al), true);
                y += p.alto;
                caja.textos.push(p);
            }
            Item::Imagenes { alinear: al, imgs } => {
                enum Cosa {
                    Img(u64, f32, f32),
                    Hueco(f32, f32),
                    Texto(Rc<Buffer>, f32, f32),
                }
                let mut cosas = Vec::new();
                for img in &imgs {
                    let aviso = |ctx: &mut Ctx, s: &str| {
                        let et = ctx.letras.etiqueta(s, (12.5 * e).round(), 400, Fam::Sans, ancho);
                        let (w, h) = (letras::ancho(&et), et.metrics().line_height);
                        Cosa::Texto(et, w, h)
                    };
                    let Some(camino) = ruta_imagen(ctx.carpeta, &img.src) else {
                        let alt = if img.alt.is_empty() { "imagen de internet".to_string() } else { img.alt.clone() };
                        cosas.push(aviso(ctx, &format!("[{alt}]")));
                        continue;
                    };
                    let clave = taller::clave(&camino);
                    let max = (ancho.max(400.0) as u32).min(2400);
                    let (estado, w0, h0, _) = ctx.recurso(clave, || Pedido::Imagen { clave, ruta: camino, max });
                    let prop = if w0 > 0 { h0 as f32 / w0 as f32 } else { 1.0 };
                    let (dw, dh) = match (img.ancho, img.alto) {
                        (Some(w), Some(h)) => (w * e, h * e),
                        (Some(w), None) => (w * e, w * e * prop),
                        (None, Some(h)) => (h * e / prop.max(0.01), h * e),
                        (None, None) => (w0 as f32 * e, h0 as f32 * e),
                    };
                    cosas.push(match estado {
                        2 => Cosa::Img(clave, dw, dh),
                        3 => aviso(ctx, &format!("[{}]", if img.alt.is_empty() { "imagen no encontrada" } else { &img.alt })),
                        _ => Cosa::Hueco(img.ancho.map(|w| w * e).unwrap_or(48.0 * e), img.alto.map(|h| h * e).unwrap_or(48.0 * e)),
                    });
                }
                let hueco = (6.0 * e).round();
                let medidas = |c: &Cosa| match c {
                    Cosa::Img(_, w, h) | Cosa::Hueco(w, h) | Cosa::Texto(_, w, h) => (*w, *h),
                };
                let total: f32 = cosas.iter().map(|c| medidas(c).0).sum::<f32>() + hueco * cosas.len().saturating_sub(1) as f32;
                // Si no caben, todas se achican igual.
                let k_esc = if total > ancho { (ancho - hueco * cosas.len().saturating_sub(1) as f32).max(1.0) / (total - hueco * cosas.len().saturating_sub(1) as f32).max(1.0) } else { 1.0 };
                let fila_h = cosas.iter().map(|c| medidas(c).1 * k_esc).fold(0.0, f32::max);
                let usado = total.min(ancho);
                let mut x = match al {
                    Alinear::Centro => ((ancho - usado) / 2.0).round(),
                    Alinear::Derecha => (ancho - usado).round(),
                    Alinear::Izquierda => 0.0,
                };
                for c in cosas {
                    let (w, h) = medidas(&c);
                    let (w, h) = (w * k_esc, h * k_esc);
                    let yy = y + ((fila_h - h) / 2.0).round();
                    match c {
                        Cosa::Img(clave, ..) => caja.adornos.push(Adorno::Grafico { clave, x, y: yy, w, h, r: 0.0 }),
                        Cosa::Hueco(..) => caja.adornos.push(Adorno::Rect { x, y: yy, w, h, r: (6.0 * e).round(), color: t.superficie }),
                        Cosa::Texto(buf, ..) => caja.adornos.push(Adorno::Etiqueta { buf, x, y: yy, color: t.tenue }),
                    }
                    x += w + hueco;
                }
                y += fila_h;
            }
            Item::Regla => {
                y += (m.lh * 0.5).round();
                caja.adornos.push(Adorno::Rect { x: 0.0, y, w: ancho, h: e.round().max(1.0), r: 0.0, color: t.borde });
                y += (m.lh * 0.5).round();
            }
        }
        if k + 1 < n {
            y += (m.lh * 0.45).round();
        }
    }
    caja.alto = y.max((m.lh * 0.6).round());
}

pub fn disponer(ctx: &mut Ctx, texto: &str, bloques: &[Bloque], i: usize, crudo: bool) -> Caja {
    let bl = &bloques[i];
    let m = ctx.m;
    let e = m.e;
    let ancho = ctx.ancho;
    let t = ctx.tema.clone();
    let mut caja = Caja { bloque: i, inicio: bl.rango.start, fin: bl.rango.end, y: 0.0, alto: 0.0, textos: vec![], adornos: vec![] };
    let base = ctx.base();
    match &bl.tipo {
        Tipo::Vacio => {
            caja.alto = (m.lh * 0.7).round();
        }
        Tipo::Html if !crudo => html_formateado(ctx, texto, bl, &mut caja),
        Tipo::Parrafo | Tipo::Html => {
            let mut b = base;
            if bl.tipo == Tipo::Html {
                b.color = t.suave;
            }
            let r = if crudo { ctx.crudo(texto, bl, b) } else { ctx.formateado(texto, bl, b) };
            let p = ctx.puesto(r, b, 0.0, 0.0, ancho, None, true);
            caja.alto = p.alto;
            caja.textos.push(p);
        }
        Tipo::Titulo(n) => {
            let b = base_titulo(base, *n);
            let tam = b.tam;
            let arriba = (tam * if *n <= 2 { 0.55 } else { 0.35 }).round();
            let r = if crudo { ctx.crudo(texto, bl, b) } else { ctx.formateado(texto, bl, b) };
            let p = ctx.puesto(r, b, 0.0, arriba, ancho, None, true);
            caja.alto = arriba + p.alto + (tam * 0.2).round();
            caja.textos.push(p);
        }
        Tipo::Lista { nivel, marca, tarea } => {
            let sangria = (*nivel as f32 * 1.5 * m.tam).round();
            let canal = (1.5 * m.tam).round();
            let x = sangria + canal;
            let mut b = base;
            if *tarea == Some(true) && !crudo {
                b.color = t.tenue;
            }
            let mut r = if crudo { ctx.crudo(texto, bl, b) } else { ctx.formateado(texto, bl, b) };
            if *tarea == Some(true) && !crudo {
                let largo = r.disp.len();
                r.decos.push((0..largo, Deco::Tachado));
            }
            let mut p = ctx.puesto(r, b, x, 0.0, ancho - x, None, true);
            // Centro de la primera línea (puede ser más alta si lleva una fórmula).
            let medio = p.buf.layout_runs().next().map(|r| r.line_top + r.line_height / 2.0).unwrap_or(m.lh / 2.0);
            if crudo {
                // Que el texto quede donde estaba: los signos se corren a la izquierda.
                let linea = &texto[bl.rango.start..texto[bl.rango.start..].find('\n').map(|k| bl.rango.start + k).unwrap_or(bl.rango.end)];
                let cont = doc::marca_lista(linea).map(|m| m.2).unwrap_or(0);
                let (xc, _, _) = p.caret(cont);
                p.x = x - xc;
            } else {
                match (tarea, marca) {
                    (Some(hecha), _) => {
                        let tc = (m.tam * 1.0).round();
                        let linea_ini = &texto[bl.rango.clone()];
                        let pos = linea_ini.find('[').unwrap_or(0);
                        caja.adornos.push(Adorno::Casilla { x: sangria + (canal - tc) / 2.0 - 2.0 * e, y: medio - tc / 2.0, t: tc, marcada: *hecha, pos });
                    }
                    (None, Marca::Vineta) => {
                        let rr = (m.tam * 0.16).max(2.0);
                        let c = if *nivel % 2 == 0 { t.suave } else { t.tenue };
                        caja.adornos.push(Adorno::Punto { x: sangria + canal * 0.45, y: medio, r: rr, color: c });
                    }
                    (None, Marca::Numero(n)) => {
                        let et = ctx.letras.etiqueta(n, m.tam, 400, Fam::Sans, 0.0);
                        let w = letras::ancho(&et);
                        let y = medio - et.metrics().line_height / 2.0;
                        caja.adornos.push(Adorno::Etiqueta { buf: et, x: sangria + canal - w - 0.35 * m.tam, y, color: t.suave });
                    }
                }
            }
            caja.alto = p.alto;
            caja.textos.push(p);
        }
        Tipo::Cita => {
            let x = (m.tam * 1.1).round();
            let b = Base { color: t.suave, ..base };
            let r = if crudo { ctx.crudo(texto, bl, b) } else { ctx.formateado(texto, bl, b) };
            let p = ctx.puesto(r, b, x, 0.0, ancho - x, None, true);
            caja.alto = p.alto;
            caja.adornos.push(Adorno::Rect { x: 0.0, y: 2.0 * e, w: (3.0 * e).round(), h: p.alto - 4.0 * e, r: 1.5 * e, color: t.acento_suave });
            caja.textos.push(p);
        }
        Tipo::Codigo { .. } | Tipo::Matematica | Tipo::Portada | Tipo::Mermaid => {
            let pad = (12.0 * e).round();
            let mut b = ctx.base_mono();
            if bl.tipo == Tipo::Portada {
                b.color = t.suave;
            }
            let lenguaje = match &bl.tipo {
                Tipo::Codigo { lenguaje } => lenguaje.clone(),
                Tipo::Matematica => "tex".into(),
                Tipo::Portada => "propiedades".into(),
                _ => "mermaid".into(),
            };
            let mut y = 0.0;
            let mut mostrar_codigo = crudo || !matches!(bl.tipo, Tipo::Mermaid | Tipo::Matematica);
            let mut grafico = None;
            let mut error = None;
            let mut formula = None;
            if let Tipo::Matematica = bl.tipo {
                let latex = doc::interior(texto, bl).texto;
                match ctx.formulas.dar(&latex, m.tam, t.texto, true) {
                    Ok(f) => formula = Some(f),
                    Err(err) => {
                        error = Some(err);
                        mostrar_codigo = true;
                    }
                }
            }
            if let Tipo::Mermaid = bl.tipo {
                let codigo = doc::interior(texto, bl).texto;
                let oscuro = t.oscuro;
                let k = clave_recurso(texto, bl, ctx).unwrap_or(0);
                let (estado, w, h, err) = ctx.recurso(k, || Pedido::Diagrama { clave: k, codigo, oscuro, escala: e });
                match estado {
                    2 => grafico = Some((k, w as f32, h as f32)),
                    3 => {
                        error = Some(err);
                        mostrar_codigo = true;
                    }
                    _ => {}
                }
            }
            if mostrar_codigo {
                let r = if crudo { ctx.crudo(texto, bl, b) } else if matches!(bl.tipo, Tipo::Codigo { .. }) { ctx.codigo_formateado(texto, bl, b, &lenguaje) } else {
                    let mut r = ctx.codigo_formateado(texto, bl, b, "");
                    let normal = ctx.attrs(b, 0, false);
                    r.spans = if r.disp.is_empty() { vec![] } else { vec![(0..r.disp.len(), normal)] };
                    r
                };
                let p = ctx.puesto(r, b, pad, pad, ancho - 2.0 * pad, None, true);
                y = pad + p.alto + pad;
                caja.textos.push(p);
            }
            if let Some(err) = &error {
                let que = if bl.tipo == Tipo::Matematica { "la fórmula" } else { "el diagrama" };
                let et = ctx.letras.etiqueta(&format!("No se pudo dibujar {que}: {}", primera_linea(err)), (12.5 * e).round(), 400, Fam::Sans, ancho - 2.0 * pad);
                caja.adornos.push(Adorno::Etiqueta { buf: et, x: pad, y, color: t.error });
                y += (20.0 * e).round() + pad / 2.0;
            }
            if bl.tipo == Tipo::Mermaid && error.is_none() {
                let dispo = ancho - 2.0 * pad;
                let (gw, gh) = match grafico {
                    Some((_, w, h)) => {
                        let k = (dispo / w).min(1.0);
                        (w * k, h * k)
                    }
                    None => (0.0, (64.0 * e).round()),
                };
                let gy = y + if mostrar_codigo { 0.0 } else { pad };
                match grafico {
                    Some((k, _, _)) => caja.adornos.push(Adorno::Grafico { clave: k, x: pad + (dispo - gw) / 2.0, y: gy, w: gw, h: gh, r: 0.0 }),
                    None => {
                        let et = ctx.etiqueta("Dibujando diagrama…", 12.5);
                        let w = letras::ancho(&et);
                        caja.adornos.push(Adorno::Etiqueta { buf: et, x: (ancho - w) / 2.0, y: gy + gh / 2.0 - 9.0 * e, color: t.tenue });
                    }
                }
                y = gy + gh + pad;
            }
            if let Some(f) = formula {
                let gy = y + if mostrar_codigo { 0.0 } else { pad };
                // Si es más ancha que la columna, se reduce para que quepa.
                let k = ((ancho - 2.0 * pad) / f.ancho()).min(1.0);
                let (fw, fh) = (f.ancho() * k, f.alto() * k);
                caja.adornos.push(Adorno::Formula { f, x: ((ancho - fw) / 2.0).round(), y: gy, w: fw, h: fh });
                y = gy + fh + pad;
            }
            caja.alto = y.max(2.0 * pad + m.lh);
            let es_formula = bl.tipo == Tipo::Matematica && error.is_none();
            if !(es_formula && !crudo) {
                caja.adornos.insert(0, Adorno::Rect { x: 0.0, y: 0.0, w: ancho, h: caja.alto, r: (8.0 * e).round(), color: t.codigo });
            }
            if !crudo && !lenguaje.is_empty() && !matches!(bl.tipo, Tipo::Mermaid | Tipo::Matematica) {
                let et = ctx.letras.etiqueta(&lenguaje, (11.0 * e).round(), 400, Fam::Sans, 0.0);
                let w = letras::ancho(&et);
                caja.adornos.push(Adorno::Etiqueta { buf: et, x: ancho - w - pad, y: (5.0 * e).round(), color: t.tenue });
            }
        }
        Tipo::Plano { lenguaje } => {
            // Igual con el cursor dentro o fuera: no hay signos que esconder.
            let b = ctx.base_mono();
            let r = ctx.codigo_formateado(texto, bl, b, lenguaje);
            let p = ctx.puesto(r, b, 0.0, 0.0, ancho, None, true);
            caja.alto = p.alto;
            caja.textos.push(p);
        }
        Tipo::Regla => {
            if crudo {
                let r = ctx.crudo(texto, bl, base);
                let p = ctx.puesto(r, base, 0.0, 0.0, ancho, None, true);
                caja.alto = p.alto;
                caja.textos.push(p);
            } else {
                caja.alto = m.lh;
                caja.adornos.push(Adorno::Rect { x: 0.0, y: (m.lh / 2.0).round(), w: ancho, h: e.round().max(1.0), r: 0.0, color: t.borde });
            }
        }
        Tipo::Tabla => {
            if crudo {
                let b = ctx.base_mono();
                let r = ctx.crudo(texto, bl, b);
                let p = ctx.puesto(r, b, 0.0, 0.0, ancho, None, true);
                caja.alto = p.alto;
                caja.textos.push(p);
            } else {
                tabla(ctx, texto, bl, &mut caja);
            }
        }
        Tipo::Imagen { ruta, alt } => {
            let mut y = 0.0;
            if crudo {
                let r = ctx.crudo(texto, bl, base);
                let p = ctx.puesto(r, base, 0.0, 0.0, ancho, None, true);
                y = p.alto + 6.0 * e;
                caja.textos.push(p);
            }
            match ruta_imagen(ctx.carpeta, ruta) {
                None => {
                    let et = ctx.letras.etiqueta(&format!("Imagen en internet (no se descarga): {ruta}"), (12.5 * e).round(), 400, Fam::Sans, ancho);
                    caja.adornos.push(Adorno::Etiqueta { buf: et, x: 0.0, y: y + 4.0 * e, color: t.tenue });
                    y += m.lh;
                }
                Some(camino) => {
                    let k = taller::clave(&camino);
                    let max = (ancho.max(400.0) as u32).min(2400);
                    let (estado, w, h, _) = ctx.recurso(k, || Pedido::Imagen { clave: k, ruta: camino, max });
                    match estado {
                        2 => {
                            let gw = (w as f32 * e).min(ancho);
                            let gh = gw * h as f32 / w.max(1) as f32;
                            caja.adornos.push(Adorno::Grafico { clave: k, x: 0.0, y, w: gw, h: gh, r: (8.0 * e).round() });
                            y += gh;
                        }
                        3 => {
                            let txt = if alt.is_empty() { format!("No se encontró la imagen «{ruta}»") } else { format!("No se encontró la imagen «{alt}» ({ruta})") };
                            let et = ctx.letras.etiqueta(&txt, (12.5 * e).round(), 400, Fam::Sans, ancho - 24.0 * e);
                            let hh = (44.0 * e).round();
                            caja.adornos.push(Adorno::Borde { x: 0.0, y, w: ancho, h: hh, r: (8.0 * e).round(), color: t.borde });
                            caja.adornos.push(Adorno::Etiqueta { buf: et, x: 12.0 * e, y: y + (hh - 18.0 * e) / 2.0, color: t.tenue });
                            y += hh;
                        }
                        _ => {
                            let hh = (120.0 * e).round();
                            caja.adornos.push(Adorno::Rect { x: 0.0, y, w: ancho.min(480.0 * e), h: hh, r: (8.0 * e).round(), color: t.superficie });
                            y += hh;
                        }
                    }
                }
            }
            caja.alto = y + 4.0 * e;
        }
    }
    caja
}

fn primera_linea(s: &str) -> &str {
    s.lines().find(|l| !l.trim().is_empty()).unwrap_or(s).trim()
}

fn tabla(ctx: &mut Ctx, texto: &str, bl: &Bloque, caja: &mut Caja) {
    let e = ctx.m.e;
    let t = ctx.tema.clone();
    let ancho = ctx.ancho;
    let pad_x = (10.0 * e).round();
    let pad_y = (6.0 * e).round();
    let filas: Vec<Range<usize>> = doc::lineas(&texto[bl.rango.clone()]).into_iter().map(|r| r.start + bl.rango.start..r.end + bl.rango.start).collect();
    let alin = filas.get(1).map(|f| doc::alineaciones(texto, f.clone())).unwrap_or_default();
    let base = ctx.base();
    // Celdas de cada fila (sin la de guiones).
    let mut celdas: Vec<Vec<Range<usize>>> = vec![];
    for (k, f) in filas.iter().enumerate() {
        if k != 1 {
            celdas.push(doc::celdas(texto, f.clone()));
        }
    }
    let cols = celdas.iter().map(Vec::len).max().unwrap_or(1).max(1);
    let hacer = |ctx: &mut Ctx, r: &Range<usize>, cabecera: bool, w: Option<f32>, al: u8| {
        let b = Base { peso: if cabecera { 600 } else { 400 }, ..base };
        let sub = Bloque { rango: r.clone(), tipo: Tipo::Parrafo };
        let mut rico = ctx.formateado(texto, &sub, b);
        for tr in &mut rico.mapa {
            tr.s += r.start - bl.rango.start;
        }
        let alinear = match al {
            1 => Some(Align::Center),
            2 => Some(Align::Right),
            _ => None,
        };
        ctx.puesto(rico, b, 0.0, 0.0, w.unwrap_or(0.0), if w.is_some() { alinear } else { None }, w.is_some())
    };
    // Ancho natural de cada columna.
    let mut natural = vec![(40.0 * e).round(); cols];
    for (k, fila) in celdas.iter().enumerate() {
        for (c, r) in fila.iter().enumerate() {
            let p = hacer(ctx, r, k == 0, None, 0);
            natural[c] = natural[c].max(letras::ancho(&p.buf).ceil() + 2.0 * pad_x);
        }
    }
    let total: f32 = natural.iter().sum();
    let anchos: Vec<f32> = if total <= ancho {
        natural.clone()
    } else {
        let minimo = (70.0 * e).round();
        let repartible = ancho - minimo * cols as f32;
        natural.iter().map(|n| minimo + (repartible.max(0.0) * (n - minimo).max(0.0) / (total - minimo * cols as f32).max(1.0)).floor()).collect()
    };
    let tabla_w: f32 = anchos.iter().sum::<f32>().min(ancho);
    let mut y = 0.0;
    let mut lineas_y = vec![];
    for (k, fila) in celdas.iter().enumerate() {
        let mut x = 0.0;
        let mut alto_fila: f32 = ctx.m.lh;
        let mut puestos = vec![];
        for c in 0..cols {
            let w = anchos[c];
            if let Some(r) = fila.get(c) {
                let mut p = hacer(ctx, r, k == 0, Some(w - 2.0 * pad_x), alin.get(c).copied().unwrap_or(0));
                p.x = x + pad_x;
                p.y = y + pad_y;
                alto_fila = alto_fila.max(p.alto);
                puestos.push(p);
            }
            x += w;
        }
        let h = alto_fila + 2.0 * pad_y;
        if k == 0 {
            caja.adornos.push(Adorno::Rect { x: 0.0, y, w: tabla_w, h, r: 0.0, color: t.superficie });
        }
        caja.textos.extend(puestos);
        y += h;
        lineas_y.push(y);
    }
    for ly in lineas_y.iter().take(lineas_y.len().saturating_sub(1)) {
        caja.adornos.push(Adorno::Rect { x: 0.0, y: *ly, w: tabla_w, h: e.max(1.0).round(), r: 0.0, color: t.borde });
    }
    let mut x = 0.0;
    for w in anchos.iter().take(cols - 1) {
        x += w;
        caja.adornos.push(Adorno::Rect { x, y: 0.0, w: e.max(1.0).round(), h: y, r: 0.0, color: t.borde });
    }
    caja.adornos.push(Adorno::Borde { x: 0.0, y: 0.0, w: tabla_w, h: y, r: (6.0 * e).round(), color: t.borde });
    caja.alto = y + 2.0 * e;
}

impl Puesto {
    pub fn cursor_de(&self, d: usize) -> Cursor {
        let k = self.lineas.partition_point(|&s| s <= d).max(1) - 1;
        Cursor::new(k, d - self.lineas[k])
    }

    pub fn d_de(&self, c: Cursor) -> usize {
        self.lineas.get(c.line).copied().unwrap_or(0) + c.index
    }

    pub fn fin_d(&self) -> usize {
        self.mapa.last().map(|t| t.d + t.dl).unwrap_or(0)
    }

    pub fn ini_s(&self) -> usize {
        self.mapa.first().map(|t| t.s).unwrap_or(0)
    }

    pub fn fin_s(&self) -> usize {
        self.mapa.last().map(|t| t.s + t.sl).unwrap_or(0)
    }

    /// Byte del bloque que corresponde a lo que se ve en `d`.
    pub fn s_de_d(&self, d: usize) -> usize {
        for t in &self.mapa {
            if d >= t.d && d < t.d + t.dl {
                return t.s + if t.dl == t.sl { d - t.d } else { 0 };
            }
        }
        for t in self.mapa.iter().rev() {
            if d >= t.d + t.dl {
                return t.s + t.sl;
            }
        }
        self.ini_s()
    }

    /// Lo que se ve en el byte `s` del bloque (si este texto lo muestra).
    pub fn d_de_s(&self, s: usize) -> Option<usize> {
        if s < self.ini_s() || s > self.fin_s() {
            return None;
        }
        for t in &self.mapa {
            if s < t.s {
                return Some(t.d);
            }
            if s <= t.s + t.sl {
                return Some(if t.dl == t.sl { t.d + (s - t.s) } else if s == t.s { t.d } else { t.d + t.dl });
            }
        }
        Some(self.fin_d())
    }

    /// Posición del cursor (x, arriba, alto) relativa al texto.
    pub fn caret(&self, d: usize) -> (f32, f32, f32) {
        let c = self.cursor_de(d);
        let runs: Vec<_> = self.buf.layout_runs().filter(|r| r.line_i == c.line).collect();
        let n = runs.len();
        for (k, run) in runs.iter().enumerate() {
            let fin = run.glyphs.iter().map(|g| g.end).max().unwrap_or(0);
            if c.index < fin || k + 1 == n {
                for g in run.glyphs.iter() {
                    if c.index <= g.start {
                        return (g.x, run.line_top, run.line_height);
                    }
                    if c.index < g.end {
                        let f = (c.index - g.start) as f32 / (g.end - g.start).max(1) as f32;
                        return (g.x + g.w * f, run.line_top, run.line_height);
                    }
                }
                let x = run.glyphs.last().map(|g| g.x + g.w).unwrap_or(0.0);
                return (x, run.line_top, run.line_height);
            }
        }
        (0.0, 0.0, self.buf.metrics().line_height)
    }

    pub fn tocar(&self, x: f32, y: f32) -> usize {
        let y = y.clamp(0.0, (self.alto - 1.0).max(0.0));
        match self.buf.hit(x, y) {
            Some(c) => self.d_de(c).min(self.fin_d()),
            None => 0,
        }
    }

    /// Rectángulos (x, y, w, h) que cubren lo que se ve entre `d0` y `d1`.
    pub fn rects(&self, d0: usize, d1: usize) -> Vec<(f32, f32, f32, f32)> {
        let (c0, c1) = (self.cursor_de(d0), self.cursor_de(d1));
        let mut v = vec![];
        for run in self.buf.layout_runs() {
            // `highlight` no mira si la línea está dentro del rango: lo filtramos aquí.
            if run.line_i < c0.line || run.line_i > c1.line {
                continue;
            }
            let mut algo = false;
            for (x, w) in run.highlight(c0, c1) {
                v.push((x, run.line_top, w, run.line_height));
                algo = true;
            }
            if !algo && run.glyphs.is_empty() && run.line_i > c0.line && run.line_i < c1.line {
                v.push((0.0, run.line_top, run.line_height * 0.3, run.line_height));
            }
        }
        v
    }
}

impl Caja {
    pub fn golpe(&self, x: f32, y: f32) -> Golpe {
        for a in &self.adornos {
            if let Adorno::Casilla { x: cx, y: cy, t, pos, .. } = a {
                let m = t * 0.4;
                if x >= cx - m && x <= cx + t + m && y >= cy - m && y <= cy + t + m {
                    return Golpe::Casilla(self.inicio + pos);
                }
            }
        }
        let dist = |p: &Puesto| {
            let dy = if y < p.y { p.y - y } else if y > p.y + p.alto { y - p.y - p.alto } else { 0.0 };
            let dx = if x < p.x { p.x - x } else if x > p.x + p.ancho { x - p.x - p.ancho } else { 0.0 };
            dy * 4.0 + dx
        };
        let Some(p) = self.textos.iter().min_by(|a, b| dist(a).total_cmp(&dist(b))) else {
            return Golpe::Texto { pos: self.inicio, enlace: None };
        };
        let d = p.tocar(x - p.x, y - p.y);
        let enlace = p.enlaces.iter().find(|(r, _)| d >= r.start && d < r.end).map(|(_, u)| u.clone());
        Golpe::Texto { pos: self.inicio + p.s_de_d(d), enlace }
    }

    /// Dónde va el cursor (x, y, alto) si está en `pos` (absoluto), relativo a la caja.
    pub fn caret(&self, pos: usize, m: &Medidas) -> Option<(f32, f32, f32)> {
        let s = pos.checked_sub(self.inicio)?;
        for p in &self.textos {
            if let Some(d) = p.d_de_s(s) {
                if s >= p.ini_s() && s <= p.fin_s() {
                    let (x, y, h) = p.caret(d);
                    return Some((p.x + x, p.y + y, h));
                }
            }
        }
        let h = m.tam * 1.25;
        Some((0.0, ((self.alto - h) / 2.0).max(0.0), h))
    }

    pub fn pintar(&self, lz: &mut Pixmap, le: &mut Letras, recursos: &HashMap<u64, Recurso>, ox: f32, oy: f32, rec: Recorte, t: &Tema, e: f32, sel: Option<Range<usize>>) {
        for a in &self.adornos {
            match a {
                Adorno::Rect { x, y, w, h, r, color } => pincel::rect(lz, ox + x, oy + y, *w, *h, *r, *color),
                Adorno::Borde { x, y, w, h, r, color } => pincel::borde(lz, ox + x, oy + y, *w, *h, *r, e.max(1.0).round(), *color),
                _ => {}
            }
        }
        for p in &self.textos {
            let (px, py) = (ox + p.x, oy + p.y);
            for (r, d) in &p.decos {
                match *d {
                    Deco::Codigo => {
                        let color = if t.oscuro { [255, 255, 255, 18] } else { [0, 0, 0, 14] };
                        for (x, y, w, h) in p.rects(r.start, r.end) {
                            let m = (h * 0.12).round();
                            pincel::rect(lz, px + x - 3.0 * e, py + y + m, w + 6.0 * e, h - 2.0 * m, 4.0 * e, color);
                        }
                    }
                    // Como un trazo de marcador: casi recto y un poco más ancho que el texto.
                    Deco::Resaltado(k) => {
                        let color = color_resaltado(k, t.oscuro);
                        for (x, y, w, h) in p.rects(r.start, r.end) {
                            let m = (h * 0.1).round();
                            pincel::rect(lz, px + x - 2.0 * e, py + y + m, w + 4.0 * e, h - 2.0 * m, 2.0 * e, color);
                        }
                    }
                    Deco::Nota(k) => {
                        let c = crate::resaltes::COLORES[(k as usize).min(4)].2;
                        if let Some((x, y, w, h)) = p.rects(r.start, r.end).first().copied() {
                            let (cx, cy) = (px + x + w / 2.0 + e, py + y + h * 0.28);
                            pincel::circulo(lz, cx, cy, 3.6 * e, t.fondo);
                            pincel::circulo(lz, cx, cy, 2.6 * e, [c[0], c[1], c[2], 255]);
                        }
                    }
                    Deco::Tachado => {}
                }
            }
            if let Some(s) = &sel {
                let a = s.start.saturating_sub(self.inicio).max(p.ini_s());
                let b = (s.end.saturating_sub(self.inicio)).min(p.fin_s());
                if s.end > self.inicio && a <= b && s.start <= self.inicio + p.fin_s() {
                    if let (Some(d0), Some(d1)) = (p.d_de_s(a), p.d_de_s(b)) {
                        for (x, y, w, h) in p.rects(d0, d1) {
                            pincel::rect(lz, px + x, py + y, w.max(2.0), h, 2.0 * e, t.seleccion);
                        }
                    }
                }
            }
            le.pintar(lz, &p.buf, px, py, p.color, rec);
            for (d, f) in &p.formulas {
                let c = p.cursor_de(*d);
                let lugar = p.buf.layout_runs().filter(|run| run.line_i == c.line).find_map(|run| {
                    run.glyphs.iter().find(|g| g.start == c.index).map(|g| (g.x, run.line_y))
                });
                if let Some((x, base)) = lugar {
                    pincel::imagen(lz, &f.pixmap, (px + x).round(), (py + base - f.sobre).round(), f.ancho(), f.alto(), 0.0);
                }
            }
            for (r, d) in &p.decos {
                if *d == Deco::Tachado {
                    for (x, y, w, h) in p.rects(r.start, r.end) {
                        let ly = (py + y + h * 0.55).round();
                        pincel::rect(lz, px + x, ly, w, e.max(1.0).round(), 0.0, con_alfa(t.tenue, 220));
                    }
                }
            }
        }
        for a in &self.adornos {
            match a {
                Adorno::Punto { x, y, r, color } => pincel::circulo(lz, ox + x, oy + y, *r, *color),
                Adorno::Casilla { x, y, t: tc, marcada, .. } => {
                    let (x, y) = (ox + x, oy + y);
                    if *marcada {
                        pincel::rect(lz, x, y, *tc, *tc, 4.0 * e, t.acento);
                        let k = *tc;
                        pincel::trazo(lz, &[(x + k * 0.26, y + k * 0.52), (x + k * 0.43, y + k * 0.69), (x + k * 0.75, y + k * 0.33)], 1.8 * e, [255, 255, 255, 255]);
                    } else {
                        pincel::borde(lz, x, y, *tc, *tc, 4.0 * e, (1.5 * e).round().max(1.0), t.tenue);
                    }
                }
                Adorno::Etiqueta { buf, x, y, color } => le.pintar(lz, buf, ox + x, oy + y, *color, rec),
                Adorno::Grafico { clave, x, y, w, h, r } => {
                    if let Some(img) = recursos.get(clave).and_then(|r| r.pixmap.as_ref()) {
                        pincel::imagen(lz, img, ox + x, oy + y, *w, *h, *r);
                    }
                }
                Adorno::Formula { f, x, y, w, h } => pincel::imagen(lz, &f.pixmap, (ox + x).round(), (oy + y).round(), *w, *h, 0.0),
                _ => {}
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Clase {
    Texto,
    Clave,
    Cadena,
    Numero,
    Comentario,
}

const CLAVES: &[&str] = &[
    "fn", "let", "mut", "pub", "use", "mod", "struct", "enum", "impl", "trait", "match", "if", "else", "for", "while", "loop",
    "return", "break", "continue", "in", "as", "where", "const", "static", "async", "await", "function", "var", "class", "def",
    "import", "from", "export", "default", "new", "this", "self", "Self", "true", "false", "null", "None", "True", "False", "nil",
    "try", "catch", "finally", "throw", "raise", "with", "lambda", "yield", "type", "interface", "package", "func", "go", "defer",
    "select", "case", "switch", "do", "public", "private", "protected", "void", "int", "string", "bool", "and", "or", "not", "is",
    "elif", "then", "fi", "done", "esac", "echo", "SELECT", "FROM", "WHERE", "INSERT", "INTO", "UPDATE", "DELETE", "CREATE",
    "TABLE", "JOIN", "ON", "GROUP", "BY", "ORDER", "LIMIT", "VALUES", "AND", "OR", "NOT", "NULL", "undefined", "extends",
    "implements", "unsafe", "dyn", "ref", "crate", "super", "local", "end",
];

/// Completa con texto normal lo que no tiene color.
fn con_huecos(s: &str, v: Vec<(Range<usize>, Clase)>) -> Vec<(Range<usize>, Clase)> {
    let mut todo = Vec::with_capacity(v.len() * 2 + 1);
    let mut fin = 0;
    for (r, c) in v {
        if r.start > fin {
            todo.push((fin..r.start, Clase::Texto));
        }
        fin = r.end;
        todo.push((r, c));
    }
    if fin < s.len() {
        todo.push((fin..s.len(), Clase::Texto));
    }
    todo
}

/// Dónde acaba la línea en la que está `p`.
fn fin_de_linea(s: &str, p: usize) -> usize {
    s[p..].find('\n').map_or(s.len(), |k| p + k)
}

/// `CLAVE=valor` por línea. Un `#` solo empieza un comentario al principio o después de un espacio, así no
/// se apaga media contraseña o la parte final de una dirección.
fn colores_env(s: &str) -> Vec<(Range<usize>, Clase)> {
    let blancos = |p: usize, f: usize| s[p..f].len() - s[p..f].trim_start().len();
    let comentario = |p: usize, f: usize| {
        let h = s[p..f].match_indices('#').find(|(k, _)| *k == 0 || s[p..p + k].ends_with([' ', '\t']));
        h.map(|(k, _)| p + k)
    };
    let mut v = vec![];
    let mut i = 0;
    while i < s.len() {
        let mut f = fin_de_linea(s, i);
        let mut k = i + blancos(i, f);
        i = f + 1;
        if s[k..f].starts_with('#') {
            v.push((k..f, Clase::Comentario));
            continue;
        }
        let Some(igual) = s[k..f].find('=').map(|x| k + x) else { continue };
        if s[k..igual].starts_with("export ") {
            v.push((k..k + 6, Clase::Comentario));
            k += 6 + blancos(k + 6, igual);
        }
        let clave = s[k..igual].trim_end().len();
        if clave > 0 {
            v.push((k..k + clave, Clase::Clave));
        }
        let ini = igual + 1 + blancos(igual + 1, f);
        let comilla = s[ini..f].chars().next().filter(|c| matches!(c, '"' | '\'' | '`'));
        if let Some(cierre) = comilla.and_then(|c| cierre(s, ini + 1, c)) {
            v.push((ini..cierre, Clase::Cadena));
            // Entre comillas puede ocupar varias líneas, como una clave privada.
            f = fin_de_linea(s, cierre);
            i = f + 1;
            if let Some(h) = comentario(cierre, f) {
                v.push((h..f, Clase::Comentario));
            }
            continue;
        }
        let h = comentario(ini, f);
        let valor = s[ini..h.unwrap_or(f)].trim_end();
        if !valor.is_empty() {
            let numero = valor.starts_with(|c: char| c.is_ascii_digit() || c == '-') && valor.parse::<f64>().is_ok();
            let si_no = valor.eq_ignore_ascii_case("true") || valor.eq_ignore_ascii_case("false");
            v.push((ini..ini + valor.len(), if numero || si_no { Clase::Numero } else { Clase::Cadena }));
        }
        if let Some(h) = h {
            v.push((h..f, Clase::Comentario));
        }
    }
    v
}

/// Justo después de la comilla que cierra, si la hay.
fn cierre(s: &str, desde: usize, comilla: char) -> Option<usize> {
    let mut saltar = false;
    for (k, c) in s[desde..].char_indices() {
        if saltar {
            saltar = false;
        } else if c == '\\' && comilla == '"' {
            saltar = true;
        } else if c == comilla {
            return Some(desde + k + 1);
        }
    }
    None
}

/// Un patrón por línea: comentarios, `!` que vuelve a incluir y comodines.
fn colores_ignore(s: &str) -> Vec<(Range<usize>, Clase)> {
    let mut v = vec![];
    let mut i = 0;
    while i < s.len() {
        let f = fin_de_linea(s, i);
        if s[i..f].starts_with('#') {
            v.push((i..f, Clase::Comentario));
            i = f;
        } else if s[i..f].starts_with('!') {
            v.push((i..i + 1, Clase::Clave));
            i += 1;
        }
        while i < f {
            let resto = &s[i..f];
            let largo = match resto.as_bytes()[0] {
                b'\\' => {
                    i += 1 + resto[1..].chars().next().map_or(0, char::len_utf8);
                    continue;
                }
                b'*' => resto.len() - resto.trim_start_matches('*').len(),
                b'?' => 1,
                b'[' => resto.find(']').map_or(0, |k| k + 1),
                _ => 0,
            };
            if largo > 0 {
                v.push((i..i + largo, Clase::Numero));
                i += largo;
            } else {
                i += resto.chars().next().map_or(1, char::len_utf8);
            }
        }
        i = f + 1;
    }
    v
}

/// Colores sencillos para código: palabras clave, cadenas, números y comentarios.
pub fn resaltado(s: &str, lenguaje: &str) -> Vec<(Range<usize>, Clase)> {
    match lenguaje {
        "env" | "dotenv" => return con_huecos(s, colores_env(s)),
        "gitignore" | "dockerignore" => return con_huecos(s, colores_ignore(s)),
        _ => {}
    }
    let almohadilla = matches!(lenguaje, "python" | "py" | "sh" | "bash" | "shell" | "zsh" | "powershell" | "ps1" | "yaml" | "yml" | "toml" | "ruby" | "rb" | "r" | "dockerfile" | "make" | "makefile" | "conf" | "ini");
    let guiones = matches!(lenguaje, "sql" | "lua" | "haskell" | "hs");
    let sin_colores = matches!(lenguaje, "" | "text" | "txt" | "plain" | "markdown" | "md");
    let b = s.as_bytes();
    let mut v: Vec<(Range<usize>, Clase)> = vec![];
    let mut i = 0;
    let mut texto_ini = 0;
    let empujar = |v: &mut Vec<(Range<usize>, Clase)>, texto_ini: &mut usize, r: Range<usize>, c: Clase| {
        if r.start > *texto_ini {
            v.push((*texto_ini..r.start, Clase::Texto));
        }
        *texto_ini = r.end;
        v.push((r, c));
    };
    while i < b.len() && !sin_colores {
        let c = b[i];
        let resto = &s[i..];
        if resto.starts_with("//") && !almohadilla || (c == b'#' && almohadilla) || (resto.starts_with("--") && guiones) {
            let f = s[i..].find('\n').map(|k| i + k).unwrap_or(s.len());
            empujar(&mut v, &mut texto_ini, i..f, Clase::Comentario);
            i = f;
            continue;
        }
        if resto.starts_with("/*") {
            let f = s[i + 2..].find("*/").map(|k| i + 2 + k + 2).unwrap_or(s.len());
            empujar(&mut v, &mut texto_ini, i..f, Clase::Comentario);
            i = f;
            continue;
        }
        if c == b'"' || c == b'\'' || c == b'`' {
            let mut j = i + 1;
            while j < b.len() && b[j] != c && b[j] != b'\n' {
                j += if b[j] == b'\\' { 2 } else { 1 };
            }
            let f = (j + 1).min(b.len());
            if c == b'\'' && f - i > 4 && lenguaje == "rust" && !s[i..f].contains('\\') {
                // Probablemente una vida ('a), no una cadena.
                i += 1;
                continue;
            }
            empujar(&mut v, &mut texto_ini, i..f, Clase::Cadena);
            i = f;
            continue;
        }
        if c.is_ascii_digit() && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_')) {
            let mut j = i;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'.' || b[j] == b'_') {
                j += 1;
            }
            empujar(&mut v, &mut texto_ini, i..j, Clase::Numero);
            i = j;
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let mut j = i;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
                j += 1;
            }
            if CLAVES.contains(&&s[i..j]) {
                empujar(&mut v, &mut texto_ini, i..j, Clase::Clave);
            }
            i = j;
            continue;
        }
        i += s[i..].chars().next().map(char::len_utf8).unwrap_or(1);
    }
    if texto_ini < s.len() {
        v.push((texto_ini..s.len(), Clase::Texto));
    }
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn ruta_con_porcentaje_y_tilde() {
        let c = std::path::Path::new("C:\notas");
        assert_eq!(super::ruta_imagen(c, "ventas%año.png").unwrap(), c.join("ventas%año.png"));
        assert_eq!(super::ruta_imagen(c, "precio%€.png").unwrap(), c.join("precio%€.png"));
        assert_eq!(super::ruta_imagen(c, "mi%20foto.png").unwrap(), c.join("mi foto.png"));
    }

    fn clases(s: &str, lenguaje: &str) -> Vec<(String, Clase)> {
        let v = resaltado(s, lenguaje);
        let mut fin = 0;
        for (r, _) in &v {
            assert_eq!(r.start, fin, "sin huecos en {s:?}");
            fin = r.end;
        }
        assert_eq!(fin, s.len(), "llega al final de {s:?}");
        v.into_iter().filter(|x| x.1 != Clase::Texto).map(|(r, c)| (s[r].to_string(), c)).collect()
    }
    fn iguales(s: &str, lenguaje: &str, esperado: &[(&str, Clase)]) {
        let e: Vec<(String, Clase)> = esperado.iter().map(|(t, c)| (t.to_string(), *c)).collect();
        assert_eq!(clases(s, lenguaje), e, "{s:?}");
    }

    #[test]
    fn colores_de_env() {
        use Clase::*;
        iguales("# nota = 1", "env", &[("# nota = 1", Comentario)]);
        iguales("PUERTO=8000", "env", &[("PUERTO", Clave), ("8000", Numero)]);
        iguales("  export DEBUG = true", "env", &[("export", Comentario), ("DEBUG", Clave), ("true", Numero)]);
        // Solo es comentario si lleva un espacio delante.
        iguales("URL=https://a.co/x#y  # nota", "env", &[("URL", Clave), ("https://a.co/x#y", Cadena), ("# nota", Comentario)]);
        iguales("A=\"x # y\" # z", "env", &[("A", Clave), ("\"x # y\"", Cadena), ("# z", Comentario)]);
        iguales("VACIA=\nB=ñandú", "dotenv", &[("VACIA", Clave), ("B", Clave), ("ñandú", Cadena)]);
        // Una clave privada entre comillas ocupa varias líneas.
        iguales("K=\"uno\n#dos\"\nB=2", "env", &[("K", Clave), ("\"uno\n#dos\"", Cadena), ("B", Clave), ("2", Numero)]);
        // Una comilla sin cerrar no se come el resto del archivo.
        iguales("K='mal\nB=2", "env", &[("K", Clave), ("'mal", Cadena), ("B", Clave), ("2", Numero)]);
        iguales("sin igual\n\n", "env", &[]);
    }

    #[test]
    fn colores_de_gitignore() {
        use Clase::*;
        iguales("# nota", "gitignore", &[("# nota", Comentario)]);
        iguales("target/\nC#\n\\#no\n", "gitignore", &[]);
        iguales("!src/**/*.rs", "gitignore", &[("!", Clave), ("**", Numero), ("*", Numero)]);
        iguales("log[0-9]?.txt", "gitignore", &[("[0-9]", Numero), ("?", Numero)]);
        iguales("a[b\nañ*", "gitignore", &[("*", Numero)]);
    }

    #[test]
    fn colores_de_codigo() {
        let s = "let x = \"hola\"; // nota\nfn y() { 42 }";
        let v = resaltado(s, "rust");
        let de = |c: Clase| v.iter().filter(|x| x.1 == c).map(|x| &s[x.0.clone()]).collect::<Vec<_>>();
        assert_eq!(de(Clase::Clave), vec!["let", "fn"]);
        assert_eq!(de(Clase::Cadena), vec!["\"hola\""]);
        assert_eq!(de(Clase::Comentario), vec!["// nota"]);
        assert_eq!(de(Clase::Numero), vec!["42"]);
        let total: usize = v.iter().map(|x| x.0.len()).sum();
        assert_eq!(total, s.len());
    }
}

/// El color de un resaltado sobre el fondo (transparente, para que el texto se lea).
pub fn color_resaltado(k: u8, oscuro: bool) -> [u8; 4] {
    let c = crate::resaltes::COLORES[(k as usize).min(4)].2;
    [c[0], c[1], c[2], if oscuro { 92 } else { 120 }]
}

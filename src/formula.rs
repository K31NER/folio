//! Fórmulas LaTeX (`$…$` y bloques `$$`) dibujadas con RaTeX: el mismo motor que KaTeX, escrito en Rust,
//! con las fuentes de KaTeX dentro del `.exe`. Una fórmula tarda ~2 ms, así que se dibuja al disponer
//! (sin hilo aparte) y se guarda en una caché.

use crate::letras::Rgba;
use std::collections::HashMap;
use std::rc::Rc;
use tiny_skia::Pixmap;

pub struct Formula {
    pub pixmap: Pixmap,
    /// Píxeles desde arriba de la imagen hasta la línea base (para alinearla con el texto).
    pub sobre: f32,
}

impl Formula {
    pub fn ancho(&self) -> f32 {
        self.pixmap.width() as f32
    }

    pub fn alto(&self) -> f32 {
        self.pixmap.height() as f32
    }
}

/// Margen alrededor de la fórmula, para que el suavizado de los bordes no se corte.
const MARGEN: f32 = 2.0;

#[derive(Default)]
pub struct Formulas {
    hechas: HashMap<u64, Result<Rc<Formula>, String>>,
}

impl Formulas {
    /// `tam`: tamaño del texto alrededor, en píxeles. `bloque`: estilo de exhibición (`$$`).
    pub fn dar(&mut self, latex: &str, tam: f32, color: Rgba, bloque: bool) -> Result<Rc<Formula>, String> {
        let clave = crate::taller::clave((latex, tam.to_bits(), color, bloque));
        if let Some(r) = self.hechas.get(&clave) {
            return r.clone();
        }
        if self.hechas.len() > 400 {
            self.hechas.clear();
        }
        // Un fallo dentro del motor no debe tumbar la app: queda como error de esa fórmula.
        let r = std::panic::catch_unwind(|| dibujar(latex, tam, color, bloque))
            .unwrap_or_else(|_| Err("el motor de fórmulas falló".into()))
            .map(Rc::new);
        self.hechas.insert(clave, r.clone());
        r
    }

    pub fn vaciar(&mut self) {
        self.hechas.clear();
    }
}

fn dibujar(latex: &str, tam: f32, color: Rgba, bloque: bool) -> Result<Formula, String> {
    use ratex_layout::{layout, to_display_list, LayoutOptions};
    use ratex_types::color::Color;
    use ratex_types::math_style::MathStyle;
    let latex = latex.trim();
    if latex.is_empty() {
        return Err("fórmula vacía".into());
    }
    let ast = ratex_parser::parser::parse(latex).map_err(|e| e.to_string())?;
    let c = Color::new(color[0] as f32 / 255.0, color[1] as f32 / 255.0, color[2] as f32 / 255.0, color[3] as f32 / 255.0);
    let estilo = if bloque { MathStyle::Display } else { MathStyle::Text };
    let opciones = LayoutOptions::default().with_style(estilo).with_color(c);
    let caja = layout(&ast, &opciones);
    ratex_layout::validate_layout(&caja)?;
    let lista = to_display_list(&caja);
    // KaTeX dibuja las fórmulas un 21 % más grandes que el texto.
    let em = (tam * 1.21).round();
    let render = ratex_render::RenderOptions {
        font_size: em,
        padding: MARGEN,
        background_color: Color::new(0.0, 0.0, 0.0, 0.0),
        font_dir: String::new(),
        device_pixel_ratio: 1.0,
    };
    let png = ratex_render::render_to_png(&lista, &render)?;
    let img = image::load_from_memory_with_format(&png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    let mut rgba = img.into_rgba8();
    for px in rgba.pixels_mut() {
        let a = px[3] as u32;
        if a < 255 {
            for k in 0..3 {
                px[k] = (px[k] as u32 * a / 255) as u8;
            }
        }
    }
    let (w, h) = rgba.dimensions();
    let pixmap = Pixmap::from_vec(rgba.into_raw(), tiny_skia::IntSize::from_wh(w, h).ok_or("fórmula vacía")?).ok_or("fórmula inválida")?;
    Ok(Formula { pixmap, sobre: MARGEN + lista.height as f32 * em })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn dibuja_y_guarda() {
        let mut f = Formulas::default();
        let a = f.dar(r"\frac{1}{3}", 15.0, [255, 255, 255, 255], false).unwrap();
        assert!(a.ancho() > 5.0 && a.alto() > 15.0);
        assert!(a.sobre > 0.0 && a.sobre < a.alto());
        let b = f.dar(r"\frac{1}{3}", 15.0, [255, 255, 255, 255], false).unwrap();
        assert!(Rc::ptr_eq(&a, &b));
        let d = f.dar(r"\int_0^1 x^2\,dx", 15.0, [0, 0, 0, 255], true).unwrap();
        assert!(d.alto() > a.alto());
        assert!(f.dar(r"\frac{1}{", 15.0, [0, 0, 0, 255], false).is_err());
    }
}

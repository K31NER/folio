//! Colores: oscuro como Vigía (negro, gris suave, naranja) o claro si Windows está en claro.

use crate::letras::Rgba;

#[derive(Clone)]
pub struct Tema {
    pub oscuro: bool,
    pub fondo: Rgba,
    pub lateral: Rgba,
    pub superficie: Rgba,
    pub superficie2: Rgba,
    pub borde: Rgba,
    pub texto: Rgba,
    pub suave: Rgba,
    pub tenue: Rgba,
    pub acento: Rgba,
    pub acento_suave: Rgba,
    pub seleccion: Rgba,
    pub error: Rgba,
    pub codigo: Rgba,
    pub cadena: Rgba,
    pub numero: Rgba,
    pub clave: Rgba,
    pub cerrar: Rgba,
}

const fn c(hex: u32) -> Rgba {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255]
}

const fn ca(hex: u32, a: u8) -> Rgba {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, a]
}

impl Tema {
    pub fn oscuro() -> Self {
        Tema {
            oscuro: true,
            fondo: c(0x161617),
            lateral: c(0x1d1d1f),
            superficie: c(0x242427),
            superficie2: c(0x2e2e32),
            borde: c(0x2b2b2e),
            texto: c(0xececed),
            suave: c(0xa1a1a7),
            tenue: c(0x6f6f76),
            acento: c(0xff6a2c),
            acento_suave: ca(0xff6a2c, 46),
            seleccion: ca(0xff6a2c, 70),
            error: c(0xff5a52),
            codigo: c(0x1e1e21),
            cadena: c(0x9fcf7a),
            numero: c(0xe5b567),
            clave: c(0xff8a57),
            cerrar: c(0xc42b1c),
        }
    }

    pub fn claro() -> Self {
        Tema {
            oscuro: false,
            fondo: c(0xfdfdfc),
            lateral: c(0xf3f3f1),
            superficie: c(0xebebe8),
            superficie2: c(0xe1e1dd),
            borde: c(0xe2e2de),
            texto: c(0x1d1d1f),
            suave: c(0x5f5f65),
            tenue: c(0x96969b),
            acento: c(0xe8571c),
            acento_suave: ca(0xe8571c, 36),
            seleccion: ca(0xe8571c, 56),
            error: c(0xd93a32),
            codigo: c(0xf4f4f2),
            cadena: c(0x3f7d20),
            numero: c(0xa35d00),
            clave: c(0xc4430f),
            cerrar: c(0xc42b1c),
        }
    }

    /// Lo que diga Windows (Ajustes → Personalización → Colores → modo de las apps).
    pub fn del_sistema() -> Self {
        // APUNTE_TEMA=claro|oscuro fuerza uno (sirve para probar sin cambiar Windows).
        let claro = match std::env::var("APUNTE_TEMA").as_deref() {
            Ok("claro") => true,
            Ok("oscuro") => false,
            _ => crate::sistema::apps_en_claro(),
        };
        if claro { Tema::claro() } else { Tema::oscuro() }
    }
}

pub fn con_alfa(c: Rgba, a: u8) -> Rgba {
    [c[0], c[1], c[2], (c[3] as u32 * a as u32 / 255) as u8]
}

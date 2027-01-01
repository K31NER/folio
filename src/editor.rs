//! El texto de la nota y lo que se le hace: escribir, borrar, mover el cursor, deshacer. Se edita el texto real
//! del archivo, así que lo que se guarda es exactamente lo que el usuario tocó.

use crate::doc;
use std::ops::Range;
use std::time::{Duration, Instant};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug)]
struct Cambio {
    pos: usize,
    quitado: String,
    puesto: String,
    antes: (usize, Option<usize>),
    despues: usize,
}

#[derive(Default)]
pub struct Editor {
    pub texto: String,
    pub cursor: usize,
    /// El otro extremo de la selección (si hay).
    pub ancla: Option<usize>,
    deshacer: Vec<Cambio>,
    rehacer: Vec<Cambio>,
    ultimo: Option<Instant>,
    /// Sube con cada cambio del texto (para saber si hay que redistribuir y guardar).
    pub version: u64,
    /// No es Markdown: sin listas, citas ni negritas al escribir.
    pub plano: bool,
}

const MAX_DESHACER: usize = 400;

impl Editor {
    pub fn nuevo(texto: String) -> Self {
        Editor { texto, ..Default::default() }
    }

    pub fn seleccion(&self) -> Option<Range<usize>> {
        let a = self.ancla?;
        (a != self.cursor).then(|| a.min(self.cursor)..a.max(self.cursor))
    }

    pub fn texto_seleccionado(&self) -> Option<&str> {
        self.seleccion().map(|r| &self.texto[r])
    }

    /// Pone el cursor (arrastrando la selección si `extender`).
    pub fn mover(&mut self, p: usize, extender: bool) {
        let p = self.ajustar(p);
        if extender {
            if self.ancla.is_none() {
                self.ancla = Some(self.cursor);
            }
        } else {
            self.ancla = None;
        }
        self.cursor = p;
        self.ultimo = None;
    }

    pub fn seleccionar(&mut self, r: Range<usize>) {
        self.ancla = Some(self.ajustar(r.start));
        self.cursor = self.ajustar(r.end);
        self.ultimo = None;
    }

    pub fn ajustar(&self, mut p: usize) -> usize {
        p = p.min(self.texto.len());
        while !self.texto.is_char_boundary(p) {
            p -= 1;
        }
        p
    }

    /// Cambia un rango por otro texto. `agrupar`: si sigue a la escritura anterior, se deshace de una vez.
    pub fn reemplazar(&mut self, r: Range<usize>, nuevo: &str, agrupar: bool) {
        let r = self.ajustar(r.start)..self.ajustar(r.end);
        let antes = (self.cursor, self.ancla);
        let quitado = self.texto[r.clone()].to_string();
        self.texto.replace_range(r.clone(), nuevo);
        self.cursor = r.start + nuevo.len();
        self.ancla = None;
        self.version += 1;
        self.rehacer.clear();
        let ahora = Instant::now();
        let junto = agrupar
            && quitado.is_empty()
            && !nuevo.contains('\n')
            && self.ultimo.is_some_and(|t| ahora - t < Duration::from_millis(1200))
            && self.deshacer.last().is_some_and(|c| c.quitado.is_empty() && c.pos + c.puesto.len() == r.start && !c.puesto.ends_with(' '));
        if junto {
            let c = self.deshacer.last_mut().unwrap();
            c.puesto.push_str(nuevo);
            c.despues = self.cursor;
        } else {
            self.deshacer.push(Cambio { pos: r.start, quitado, puesto: nuevo.to_string(), antes, despues: self.cursor });
            if self.deshacer.len() > MAX_DESHACER {
                self.deshacer.remove(0);
            }
        }
        self.ultimo = agrupar.then_some(ahora);
    }

    /// Escribe donde está el cursor (reemplazando la selección).
    pub fn escribir(&mut self, s: &str) {
        let r = self.seleccion().unwrap_or(self.cursor..self.cursor);
        let agrupar = r.is_empty() && s.chars().count() == 1;
        self.reemplazar(r, s, agrupar);
    }

    pub fn deshacer(&mut self) -> bool {
        let Some(c) = self.deshacer.pop() else { return false };
        self.texto.replace_range(c.pos..c.pos + c.puesto.len(), &c.quitado);
        self.cursor = c.antes.0.min(self.texto.len());
        self.ancla = c.antes.1.map(|a| a.min(self.texto.len()));
        self.version += 1;
        self.ultimo = None;
        self.rehacer.push(c);
        true
    }

    pub fn rehacer(&mut self) -> bool {
        let Some(c) = self.rehacer.pop() else { return false };
        self.texto.replace_range(c.pos..c.pos + c.quitado.len(), &c.puesto);
        self.cursor = c.despues.min(self.texto.len());
        self.ancla = None;
        self.version += 1;
        self.ultimo = None;
        self.deshacer.push(c);
        true
    }

    pub fn anterior(&self, p: usize) -> usize {
        self.texto[..p].grapheme_indices(true).next_back().map(|(i, _)| i).unwrap_or(0)
    }

    pub fn siguiente(&self, p: usize) -> usize {
        self.texto[p..].graphemes(true).next().map(|g| p + g.len()).unwrap_or(p)
    }

    pub fn palabra_anterior(&self, p: usize) -> usize {
        let mut ult = 0;
        for (i, w) in self.texto[..p].split_word_bound_indices() {
            if !w.trim().is_empty() {
                ult = i;
            }
        }
        ult
    }

    /// Ctrl+→ (como en Windows): salta la palabra y los espacios que la siguen.
    pub fn palabra_siguiente(&self, p: usize) -> usize {
        let mut it = self.texto[p..].split_word_bound_indices().peekable();
        let Some((_, w)) = it.next() else { return p };
        let mut pos = p + w.len();
        if w.contains('\n') {
            return pos;
        }
        while let Some(&(i, w)) = it.peek() {
            if !w.trim().is_empty() || w.contains('\n') {
                break;
            }
            pos = p + i + w.len();
            it.next();
        }
        pos
    }

    /// La palabra (o el espacio) donde cae `p`, para el doble clic.
    pub fn palabra_en(&self, p: usize) -> Range<usize> {
        for (i, w) in self.texto.split_word_bound_indices() {
            if p >= i && p < i + w.len() {
                return i..i + w.len();
            }
        }
        p..p
    }

    pub fn inicio_linea(&self, p: usize) -> usize {
        self.texto[..p].rfind('\n').map(|i| i + 1).unwrap_or(0)
    }

    pub fn fin_linea(&self, p: usize) -> usize {
        self.texto[p..].find('\n').map(|i| p + i).unwrap_or(self.texto.len())
    }

    pub fn borrar_atras(&mut self, palabra: bool) {
        if let Some(r) = self.seleccion() {
            return self.reemplazar(r, "", false);
        }
        if self.cursor == 0 {
            return;
        }
        // Al principio de un elemento de lista vacío, quitar la marca entera.
        let ini = self.inicio_linea(self.cursor);
        let linea = self.texto[ini..self.fin_linea(self.cursor)].to_string();
        if let Some((_, _, cont, _)) = doc::marca_lista(&linea).filter(|_| !self.plano) {
            if !palabra && ini + cont == self.cursor && cont > 0 {
                let sangria = &linea[..linea.len() - linea.trim_start().len()];
                return self.reemplazar(ini..self.cursor, sangria, false);
            }
        }
        let a = if palabra { self.palabra_anterior(self.cursor) } else { self.anterior(self.cursor) };
        let r = a..self.cursor;
        self.reemplazar(r, "", false);
    }

    pub fn borrar_adelante(&mut self, palabra: bool) {
        if let Some(r) = self.seleccion() {
            return self.reemplazar(r, "", false);
        }
        let b = if palabra { self.palabra_siguiente(self.cursor) } else { self.siguiente(self.cursor) };
        let r = self.cursor..b;
        if !r.is_empty() {
            self.reemplazar(r, "", false);
        }
    }

    /// Enter: en una lista sigue la lista (y si el elemento estaba vacío, la termina); en una cita, la cita.
    pub fn intro(&mut self) {
        if self.seleccion().is_some() {
            self.escribir("");
        }
        if self.plano {
            return self.escribir("\n");
        }
        let ini = self.inicio_linea(self.cursor);
        let linea = self.texto[ini..self.fin_linea(self.cursor)].to_string();
        if let Some((_, marca, cont, tarea)) = doc::marca_lista(&linea) {
            if self.cursor >= ini + cont.min(linea.len()) {
                if linea[cont.min(linea.len())..].trim().is_empty() {
                    // Elemento vacío: se quita la marca y se sale de la lista.
                    return self.reemplazar(ini..ini + linea.len(), "", false);
                }
                let sangria = &linea[..linea.len() - linea.trim_start().len()];
                let m = match marca {
                    doc::Marca::Vineta => linea.trim_start()[..1].to_string(),
                    doc::Marca::Numero(n) => {
                        let num: u64 = n[..n.len() - 1].parse().unwrap_or(0);
                        format!("{}{}", num + 1, &n[n.len() - 1..])
                    }
                };
                let caja = if tarea.is_some() { " [ ]" } else { "" };
                return self.escribir(&format!("\n{sangria}{m}{caja} "));
            }
        }
        let t = linea.trim_start();
        if t.starts_with('>') {
            if t.trim_start_matches('>').trim().is_empty() {
                return self.reemplazar(ini..ini + linea.len(), "", false);
            }
            let sangria = &linea[..linea.len() - t.len()];
            return self.escribir(&format!("\n{sangria}> "));
        }
        // Dentro de un bloque de código se conserva la sangría.
        let sangria: String = linea.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        let en_codigo = self.en_codigo(ini);
        self.escribir(&format!("\n{}", if en_codigo { sangria.as_str() } else { "" }));
    }

    fn en_codigo(&self, p: usize) -> bool {
        doc::bloques(&self.texto)
            .iter()
            .find(|b| b.contiene(p))
            .is_some_and(|b| matches!(b.tipo, doc::Tipo::Codigo { .. } | doc::Tipo::Mermaid))
    }

    /// Tab / Mayús+Tab: sangra o quita sangría a las líneas tocadas (en listas, una de nivel); fuera de
    /// listas, Tab escribe cuatro espacios.
    pub fn sangrar(&mut self, menos: bool) {
        let r = self.seleccion().unwrap_or(self.cursor..self.cursor);
        let ini = self.inicio_linea(r.start);
        let fin = self.fin_linea(r.end);
        let bloque = self.texto[ini..fin].to_string();
        let es_lista = !self.plano && doc::marca_lista(&bloque).is_some();
        if !menos && !es_lista && r.is_empty() {
            return self.escribir("    ");
        }
        let paso = if es_lista { "  " } else { "    " };
        let mut nuevo = String::with_capacity(bloque.len() + 16);
        let mut delta_primera: isize = 0;
        for (k, l) in bloque.split('\n').enumerate() {
            if k > 0 {
                nuevo.push('\n');
            }
            if menos {
                let quitar = l.chars().take(paso.len()).take_while(|c| *c == ' ').count().max(usize::from(l.starts_with('\t')));
                nuevo.push_str(&l[quitar..]);
                if k == 0 {
                    delta_primera = -(quitar as isize);
                }
            } else {
                nuevo.push_str(paso);
                nuevo.push_str(l);
                if k == 0 {
                    delta_primera = paso.len() as isize;
                }
            }
        }
        let (c, a) = (self.cursor, self.ancla);
        let total = nuevo.len() as isize - bloque.len() as isize;
        self.reemplazar(ini..fin, &nuevo, false);
        let mover = |p: usize, d: isize| (p as isize + d).max(ini as isize) as usize;
        if let Some(a) = a.filter(|&a| a != c) {
            let (pa, pc) = if a < c { (mover(a, delta_primera), mover(c, total)) } else { (mover(a, total), mover(c, delta_primera)) };
            self.ancla = Some(self.ajustar(pa));
            self.cursor = self.ajustar(pc);
        } else {
            self.cursor = self.ajustar(mover(c, delta_primera));
        }
    }

    /// Ctrl+B / Ctrl+I: pone o quita la marca alrededor de la selección (o de la palabra).
    pub fn envolver(&mut self, marca: &str) {
        if self.plano {
            return;
        }
        let r = match self.seleccion() {
            Some(r) => r,
            None => {
                let w = self.palabra_en(self.cursor);
                if self.texto[w.clone()].trim().is_empty() {
                    self.escribir(&format!("{marca}{marca}"));
                    self.cursor -= marca.len();
                    return;
                }
                w
            }
        };
        let n = marca.len();
        let t = &self.texto;
        let ya = r.start >= n && t[..r.start].ends_with(marca) && t[r.end..].starts_with(marca);
        if ya {
            let interior = t[r.clone()].to_string();
            self.reemplazar(r.start - n..r.end + n, &interior, false);
            self.seleccionar(r.start - n..r.end - n);
        } else {
            let nuevo = format!("{marca}{}{marca}", &t[r.clone()]);
            self.reemplazar(r.clone(), &nuevo, false);
            self.seleccionar(r.start + n..r.end + n);
        }
    }

    /// Marca o desmarca la casilla de tarea cuyo «[» está en `p`.
    pub fn alternar_tarea(&mut self, p: usize) {
        let Some(c) = self.texto.as_bytes().get(p + 1).copied() else { return };
        let nuevo = if c == b' ' { "x" } else { " " };
        let (cur, an) = (self.cursor, self.ancla);
        self.reemplazar(p + 1..p + 2, nuevo, false);
        self.cursor = cur;
        self.ancla = an;
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ed(t: &str) -> Editor {
        let mut e = Editor::nuevo(t.replace('|', ""));
        e.cursor = t.find('|').unwrap_or(t.len());
        e
    }

    #[test]
    fn en_texto_tal_cual_no_hay_listas() {
        let plano = |t: &str| Editor { plano: true, ..ed(t) };
        let mut e = plano("- uno|");
        e.intro();
        assert_eq!(e.texto, "- uno\n");
        let mut e = plano("> a|");
        e.intro();
        assert_eq!(e.texto, "> a\n");
        let mut e = plano("- |x");
        e.borrar_atras(false);
        assert_eq!(e.texto, "-x");
        let mut e = plano("- x|");
        e.sangrar(false);
        assert_eq!(e.texto, "- x    ");
        let mut e = plano("A=|");
        e.envolver("**");
        assert_eq!(e.texto, "A=");
    }

    #[test]
    fn escribir_y_deshacer_agrupado() {
        let mut e = ed("hola|");
        for c in [" ", "m", "u", "n", "d", "o"] {
            e.escribir(c);
        }
        assert_eq!(e.texto, "hola mundo");
        e.deshacer();
        assert_eq!(e.texto, "hola ");
        e.deshacer();
        assert_eq!(e.texto, "hola");
        e.rehacer();
        assert_eq!(e.texto, "hola ");
    }

    #[test]
    fn listas_inteligentes() {
        let mut e = ed("- uno|");
        e.intro();
        assert_eq!(e.texto, "- uno\n- ");
        e.intro();
        assert_eq!(e.texto, "- uno\n");
        let mut e = ed("3. tres|");
        e.intro();
        assert_eq!(e.texto, "3. tres\n4. ");
        let mut e = ed("- [x] hecho|");
        e.intro();
        assert_eq!(e.texto, "- [x] hecho\n- [ ] ");
        let mut e = ed("> cita|");
        e.intro();
        assert_eq!(e.texto, "> cita\n> ");
    }

    #[test]
    fn borrar_marca_de_lista() {
        let mut e = ed("- uno\n  - |");
        e.borrar_atras(false);
        assert_eq!(e.texto, "- uno\n  ");
    }

    #[test]
    fn sangria_de_lista() {
        let mut e = ed("- a\n- b|");
        e.sangrar(false);
        assert_eq!(e.texto, "- a\n  - b");
        assert_eq!(e.cursor, e.texto.len());
        e.sangrar(true);
        assert_eq!(e.texto, "- a\n- b");
    }

    #[test]
    fn negrita_alterna() {
        let mut e = ed("una pal|abra");
        e.envolver("**");
        assert_eq!(e.texto, "una **palabra**");
        e.envolver("**");
        assert_eq!(e.texto, "una palabra");
    }

    #[test]
    fn tarea() {
        let mut e = ed("- [ ] x|");
        e.alternar_tarea(2);
        assert_eq!(e.texto, "- [x] x");
        e.alternar_tarea(2);
        assert_eq!(e.texto, "- [ ] x");
    }

    #[test]
    fn emoji_se_borra_entero() {
        let mut e = ed("a👍🏽|");
        e.borrar_atras(false);
        assert_eq!(e.texto, "a");
    }
}

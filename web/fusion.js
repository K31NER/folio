// Respetar el Markdown del usuario. El editor rehace todo el texto a su manera al guardar ([X] en vez de [x],
// espacios de más…). Para no reescribir lo que no se tocó, se comparan tres versiones por líneas:
//   base   = lo que hay en el disco
//   canon  = cómo devolvía el editor esa misma base (sin cambios del usuario)
//   nuevo  = lo que devuelve ahora
// Las líneas de `nuevo` que siguen iguales a `canon` vuelven a ser las de `base`; solo las editadas se escriben
// como las da el editor (con sus manías corregidas).
'use strict';

(function (global) {
  // Pares de líneas iguales entre a y b (subsecuencia común más larga), recortando antes lo común del principio
  // y del final para que el trabajo sea solo con la parte cambiada.
  function alinear(a, b) {
    const n = a.length;
    const m = b.length;
    let ini = 0;
    while (ini < n && ini < m && a[ini] === b[ini]) ini++;
    let fa = n;
    let fb = m;
    while (fa > ini && fb > ini && a[fa - 1] === b[fb - 1]) {
      fa--;
      fb--;
    }
    const ops = [];
    for (let i = 0; i < ini; i++) ops.push(['=', i, i]);
    const x = a.slice(ini, fa);
    const y = b.slice(ini, fb);
    const h = x.length;
    const w = y.length;
    if (h * w > 4e6) {
      // Demasiado grande para comparar línea a línea: el medio se toma como cambiado.
      for (let i = 0; i < h; i++) ops.push(['-', ini + i, -1]);
      for (let j = 0; j < w; j++) ops.push(['+', -1, ini + j]);
    } else {
      const t = new Uint32Array((h + 1) * (w + 1));
      for (let i = h - 1; i >= 0; i--) {
        for (let j = w - 1; j >= 0; j--) {
          t[i * (w + 1) + j] = x[i] === y[j] ? t[(i + 1) * (w + 1) + j + 1] + 1 : Math.max(t[(i + 1) * (w + 1) + j], t[i * (w + 1) + j + 1]);
        }
      }
      let i = 0;
      let j = 0;
      while (i < h || j < w) {
        if (i < h && j < w && x[i] === y[j]) {
          ops.push(['=', ini + i, ini + j]);
          i++;
          j++;
        } else if (j < w && (i === h || t[i * (w + 1) + j + 1] >= t[(i + 1) * (w + 1) + j])) {
          ops.push(['+', -1, ini + j]);
          j++;
        } else {
          ops.push(['-', ini + i, -1]);
          i++;
        }
      }
    }
    for (let k = 0; k < n - fa; k++) ops.push(['=', fa + k, fb + k]);
    return ops;
  }

  // Para cada línea de b, la línea de a que le corresponde (o -1). Un bloque de líneas quitadas seguido de uno
  // del mismo tamaño de líneas puestas se empareja uno a uno: es la misma línea, reescrita.
  function correspondencia(a, b, emparejarCambios) {
    const ops = alinear(a, b);
    const r = new Int32Array(b.length).fill(-1);
    let k = 0;
    while (k < ops.length) {
      const [t, i, j] = ops[k];
      if (t === '=') {
        r[j] = i;
        k++;
        continue;
      }
      const quitadas = [];
      const puestas = [];
      while (k < ops.length && ops[k][0] !== '=') {
        if (ops[k][0] === '-') quitadas.push(ops[k][1]);
        else puestas.push(ops[k][2]);
        k++;
      }
      if (emparejarCambios && quitadas.length === puestas.length) {
        puestas.forEach((jj, n) => (r[jj] = quitadas[n]));
      }
    }
    return r;
  }

  // Las manías del editor en las líneas que sí se editaron.
  function arreglar(linea) {
    return linea.replace(/^(\s*(?:[-*+]|\d+[.)])\s+)\[([ xX])\] {2,}/, (_, a, m) => `${a}[${m === 'X' ? 'x' : m}] `).replace(/^(\s*(?:[-*+]|\d+[.)])\s+)\[X\]/, '$1[x]');
  }

  function fusionar(base, canon, nuevo) {
    if (nuevo === canon) return base;
    const A = base.split('\n');
    const C = canon.split('\n');
    const N = nuevo.split('\n');
    const deCaA = correspondencia(A, C, true);
    const deNaC = correspondencia(C, N, false);
    const out = N.map((linea, j) => {
      const c = deNaC[j];
      if (c >= 0 && deCaA[c] >= 0) return A[deCaA[c]];
      return arreglar(linea);
    });
    let texto = out.join('\n');
    // El final del archivo como estaba (con o sin salto de línea).
    if (base.endsWith('\n') && !texto.endsWith('\n')) texto += '\n';
    if (!base.endsWith('\n') && texto.endsWith('\n') && base.length) texto = texto.replace(/\n+$/, '');
    return texto;
  }

  global.Fusion = { fusionar, arreglar };
  if (typeof module !== 'undefined') module.exports = global.Fusion;
})(typeof window !== 'undefined' ? window : globalThis);

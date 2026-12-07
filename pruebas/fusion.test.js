// node pruebas/fusion.test.js
'use strict';
const assert = require('assert');
const { fusionar } = require('../web/fusion.js');

// El editor rehízo las tareas ([X], doble espacio) y el usuario solo cambió una línea.
const base = '# Lista\n\n- [x] Café\n- [ ] Pan\n* viñeta con asterisco\n';
const canon = '# Lista\n\n- [X]  Café\n- [ ]  Pan\n- viñeta con asterisco\n';
const nuevo = '# Lista\n\n- [X]  Café\n- [ ]  Pan integral\n- viñeta con asterisco\n';
assert.strictEqual(fusionar(base, canon, nuevo), '# Lista\n\n- [x] Café\n- [ ] Pan integral\n* viñeta con asterisco\n');

// Sin cambios del usuario: el archivo queda idéntico.
assert.strictEqual(fusionar(base, canon, canon), base);

// Línea nueva en medio y otra borrada.
const n2 = '# Lista\n\nIntro nueva\n- [X]  Café\n- viñeta con asterisco\n';
assert.strictEqual(fusionar(base, canon, n2), '# Lista\n\nIntro nueva\n- [x] Café\n* viñeta con asterisco\n');

// Una tabla que el editor realinea se queda como estaba si no se tocó.
const bt = '| a | b |\n|---|---|\n| 1 | 2 |\n\ntexto\n';
const ct = '| a | b |\n| - | - |\n| 1 | 2 |\n\ntexto\n';
assert.strictEqual(fusionar(bt, ct, ct.replace('texto', 'texto editado')), '| a | b |\n|---|---|\n| 1 | 2 |\n\ntexto editado\n');

console.log('fusion: ok');

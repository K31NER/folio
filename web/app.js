// Apunte: la página. Rust manda la nota llamando a Apunte.abrir(...) y esta le manda mensajes con window.ipc.
'use strict';

const ORIGEN = location.origin;
const $ = (id) => document.getElementById(id);
const enviar = (m) => window.ipc.postMessage(JSON.stringify(m));
const temaMQ = matchMedia('(prefers-color-scheme: dark)');
const oscuro = () => temaMQ.matches;

let editor = null;
let modo = 'ir'; // 'ir': se edita sobre el texto formateado; 'sv': el Markdown tal cual.
let esquema = false;
let actual = null; // { nombre, ruta }
let sucio = false;
let cargando = false;
let temporizador = null;
// Lo que hay en el disco y cómo lo devolvía el editor sin cambios (ver fusion.js).
let base = '';
let canon = null;
let idImagen = 0;
const imagenesPendientes = new Map();
let notas = { titulo: '', items: [], actual: '' };

window.addEventListener('error', (e) => enviar({ t: 'log', texto: `${e.message} @ ${e.filename}:${e.lineno}` }));

// La barra lateral se recuerda; en ventanas angostas empieza cerrada.
const lateralGuardado = localStorage.getItem('lateral');
document.body.classList.toggle('con-lateral', lateralGuardado ? lateralGuardado === '1' : innerWidth >= 700);
document.body.classList.add('enfocada', 'sin-nota');

function opciones(valor) {
  return {
    value: valor,
    mode: modo,
    cdn: ORIGEN,
    lang: 'es_ES',
    icon: 'ant',
    theme: oscuro() ? 'dark' : 'classic',
    height: '100%',
    toolbarConfig: { hide: true },
    toolbar: [],
    cache: { enable: false },
    counter: { enable: false },
    placeholder: 'Empieza a escribir…',
    undoDelay: 300,
    outline: { enable: esquema, position: 'right' },
    preview: {
      theme: { current: oscuro() ? 'dark' : 'light', path: ORIGEN + '/dist/css/content-theme' },
      hljs: { enable: true, style: oscuro() ? 'github-dark' : 'github', lineNumber: false },
      markdown: {
        linkBase: ORIGEN + '/nota/',
        sanitize: true,
        codeBlockPreview: true,
        mathBlockPreview: true,
        autoSpace: false,
        fixTermTypo: false,
        toc: true,
        mark: true,
        footnotes: true,
      },
      math: { engine: 'KaTeX', inlineDigit: true },
      actions: [],
    },
    upload: { accept: 'image/*', multiple: true, handler: subirImagenes },
    input: () => cambio(),
    after: () => {
      enviar({ t: 'log', texto: `editor listo en ${Math.round(performance.now() - inicioCarga)} ms` });
      canon = editor.getValue();
      cargando = false;
      document.querySelectorAll('#editor .vditor-reset').forEach((e) => (e.scrollTop = 0));
      document.body.classList.remove('desplazado');
      if (!canon.trim()) editor.focus();
    },
  };
}

let inicioCarga = 0;
function crearEditor(valor) {
  inicioCarga = performance.now();
  cargando = true;
  canon = null;
  if (editor) editor.destroy();
  $('editor').innerHTML = '';
  editor = new Vditor('editor', opciones(valor));
}

// ---- Llamadas desde Rust --------------------------------------------------------------------------------------

window.Apunte = {
  abrir({ nombre, ruta, texto }) {
    actual = { nombre, ruta };
    document.body.classList.remove('sin-nota');
    $('vacia').hidden = true;
    $('editor').hidden = false;
    $('nombre').textContent = nombre;
    $('renombrar').hidden = true;
    $('nombre').hidden = false;
    estado('');
    sucio = false;
    base = texto;
    crearEditor(texto);
  },

  vacia() {
    actual = null;
    sucio = false;
    if (editor) {
      editor.destroy();
      editor = null;
    }
    document.body.classList.add('sin-nota');
    $('editor').hidden = true;
    $('vacia').hidden = false;
    $('nombre').textContent = 'Apunte';
    estado('');
  },

  notas(datos) {
    notas = datos;
    pintarLista();
  },

  guardado({ ok, error }) {
    if (ok) {
      estado('Guardado', 1600);
    } else {
      sucio = true;
      estado('No se pudo guardar', 0, true);
      aviso('No se pudo guardar: ' + error, true);
    }
  },

  // Otro programa cambió el archivo (se revisa al volver a la ventana).
  cambioExterno(texto) {
    if (!actual || !editor) return;
    if (sucio) {
      aviso('El archivo cambió fuera de Apunte. Al guardar se queda tu versión.');
      return;
    }
    base = texto;
    cargando = true;
    editor.setValue(texto, true);
    canon = editor.getValue();
    cargando = false;
    aviso('Se actualizó con los cambios hechos fuera de Apunte.');
  },

  renombrada({ nombre, ruta }) {
    if (!actual) return;
    actual = { nombre, ruta };
    $('nombre').textContent = nombre;
  },

  // Nota recién creada: el nombre listo para escribirlo.
  nombrar() {
    setTimeout(empezarRenombrar, 60);
  },

  imagenLista({ id, ruta, error }) {
    const p = imagenesPendientes.get(id);
    imagenesPendientes.delete(id);
    if (p) p(ruta, error);
  },

  maximizada(si) {
    document.body.classList.toggle('maximizada', si);
    $('v-max').innerHTML = si ? '&#xE923;' : '&#xE922;';
    $('v-max').title = si ? 'Restaurar' : 'Maximizar';
  },

  enfoque(si) {
    document.body.classList.toggle('enfocada', si);
    if (!si) guardar();
  },

  aviso(msg) {
    aviso(msg);
  },

  error(msg) {
    aviso(msg, true);
  },

  // Antes de cerrar: guardar lo que falte y avisar.
  cerrar() {
    guardar();
    enviar({ t: 'cerrar' });
  },
};

// ---- Guardado automático ------------------------------------------------------------------------------------------

function cambio() {
  if (cargando || !actual) return;
  sucio = true;
  estado('Editado');
  clearTimeout(temporizador);
  temporizador = setTimeout(guardar, 700);
}

function guardar() {
  clearTimeout(temporizador);
  if (!actual || !sucio || !editor || canon === null) return;
  const nuevo = editor.getValue();
  sucio = false;
  const texto = Fusion.fusionar(base, canon, nuevo);
  canon = nuevo;
  if (texto === base) {
    estado('');
    return;
  }
  base = texto;
  estado('Guardando…');
  enviar({ t: 'guardar', texto });
  actualizarItem(texto);
}

// La nota abierta sube al principio de la lista con su resumen y la hora de ahora.
function actualizarItem(texto) {
  const it = notas.items.find((i) => i.ruta === actual?.ruta);
  if (!it) return;
  it.fecha = Date.now();
  it.resumen = resumenDe(texto);
  notas.items.sort((a, b) => b.fecha - a.fecha);
  pintarLista();
}

function resumenDe(texto) {
  let codigo = false;
  for (let l of texto.split('\n')) {
    l = l.trim();
    if (l.startsWith('```')) {
      codigo = !codigo;
      continue;
    }
    if (codigo || !l || /^(#|---|!\[|\|)/.test(l)) continue;
    return l.replace(/^[-*+>\s]+/, '').replace(/^\[[ xX]\]\s+/, '').replace(/[*`_=]/g, '').slice(0, 90);
  }
  return '';
}

// ---- Barra lateral ------------------------------------------------------------------------------------------------

const fmtHora = new Intl.DateTimeFormat('es', { hour: 'numeric', minute: '2-digit' });
const fmtDia = new Intl.DateTimeFormat('es', { weekday: 'long' });
const fmtFecha = new Intl.DateTimeFormat('es', { day: 'numeric', month: 'numeric', year: '2-digit' });

function fecha(ms) {
  if (!ms) return '';
  const d = new Date(ms);
  const hoy = new Date();
  const dias = Math.floor((new Date(hoy.toDateString()) - new Date(d.toDateString())) / 864e5);
  if (dias <= 0) return fmtHora.format(d);
  if (dias === 1) return 'Ayer';
  if (dias < 7) return fmtDia.format(d).replace(/^./, (c) => c.toUpperCase());
  return fmtFecha.format(d);
}

function pintarLista() {
  const filtro = $('buscar').value.trim().toLowerCase();
  const items = notas.items.filter((i) => !filtro || i.nombre.toLowerCase().includes(filtro) || i.resumen.toLowerCase().includes(filtro));
  $('lat-titulo').textContent = notas.titulo;
  $('lat-cuenta').textContent = notas.items.length ? String(notas.items.length) : '';
  const ul = $('notas');
  ul.innerHTML = '';
  for (const it of items) {
    const li = document.createElement('li');
    const b = document.createElement('button');
    b.className = it.ruta === (actual?.ruta || notas.actual) ? 'actual' : '';
    const n = document.createElement('span');
    n.className = 'n';
    n.textContent = it.nombre;
    const d = document.createElement('span');
    d.className = 'd';
    const f = document.createElement('b');
    f.textContent = fecha(it.fecha);
    const r = document.createElement('span');
    r.textContent = it.resumen || 'Sin texto';
    d.append(f, r);
    b.append(n, d);
    b.title = it.ruta;
    b.onclick = () => irA(it.ruta);
    b.oncontextmenu = (e) => abrirMenu(e, it);
    li.append(b);
    ul.append(li);
  }
  if (!items.length) {
    const li = document.createElement('li');
    li.className = 'nada';
    li.textContent = filtro ? 'Nada coincide con la búsqueda.' : 'Todavía no hay notas.';
    ul.append(li);
  }
}

function irA(ruta) {
  if (actual && ruta === actual.ruta) return;
  guardar();
  enviar({ t: 'ir', ruta });
}

$('buscar').addEventListener('input', pintarLista);
$('buscar').addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    $('buscar').value = '';
    pintarLista();
  }
});

function alternarLateral() {
  const si = !document.body.classList.contains('con-lateral');
  document.body.classList.toggle('con-lateral', si);
  localStorage.setItem('lateral', si ? '1' : '0');
}

// ---- Menú contextual de la lista --------------------------------------------------------------------------------

let itemMenu = null;
function abrirMenu(e, it) {
  e.preventDefault();
  itemMenu = it;
  const m = $('menu');
  m.querySelector('[data-a="renombrar"]').hidden = it.ruta !== actual?.ruta;
  m.hidden = false;
  const x = Math.min(e.clientX, innerWidth - m.offsetWidth - 8);
  const y = Math.min(e.clientY, innerHeight - m.offsetHeight - 8);
  m.style.left = x + 'px';
  m.style.top = y + 'px';
}
function cerrarMenu() {
  $('menu').hidden = true;
}
$('menu').addEventListener('click', (e) => {
  const a = e.target.closest('button')?.dataset.a;
  const it = itemMenu;
  cerrarMenu();
  if (!a || !it) return;
  if (a === 'renombrar') empezarRenombrar();
  if (a === 'mostrar') enviar({ t: 'mostrar', ruta: it.ruta });
  if (a === 'papelera') {
    if (it.ruta === actual?.ruta) {
      guardar();
      sucio = false;
    }
    enviar({ t: 'papelera', ruta: it.ruta });
  }
});
document.addEventListener('mousedown', (e) => {
  if (!$('menu').hidden && !e.target.closest('#menu')) cerrarMenu();
});
document.addEventListener('contextmenu', (e) => {
  // Fuera de la lista y del editor no hay menú del navegador.
  if (!e.target.closest('#editor')) e.preventDefault();
});

// ---- Cambiar el nombre (doble clic en el título) --------------------------------------------------------------

function empezarRenombrar() {
  if (!actual) return;
  const i = $('renombrar');
  i.value = actual.nombre;
  $('nombre').hidden = true;
  i.hidden = false;
  i.focus();
  i.select();
}
function terminarRenombrar(aceptar) {
  const i = $('renombrar');
  if (i.hidden) return;
  i.hidden = true;
  $('nombre').hidden = false;
  const nuevo = i.value.trim();
  if (aceptar && actual && nuevo && nuevo !== actual.nombre) {
    $('nombre').textContent = nuevo;
    enviar({ t: 'renombrar', nombre: nuevo });
  }
  // A escribir en la nota.
  if (editor) editor.focus();
}
$('nombre').addEventListener('dblclick', (e) => {
  e.stopPropagation();
  empezarRenombrar();
});
$('renombrar').addEventListener('keydown', (e) => {
  if (e.key === 'Enter') terminarRenombrar(true);
  if (e.key === 'Escape') terminarRenombrar(false);
  e.stopPropagation();
});
$('renombrar').addEventListener('blur', () => terminarRenombrar(true));

// ---- Imágenes pegadas o arrastradas: se guardan en «imagenes/» junto a la nota -----------------------------------

function subirImagenes(archivos) {
  if (!actual) return null;
  (async () => {
    for (const f of archivos) {
      if (!f.type.startsWith('image/')) continue;
      const datos = await new Promise((ok) => {
        const r = new FileReader();
        r.onload = () => ok(String(r.result).split(',')[1] || '');
        r.readAsDataURL(f);
      });
      const id = ++idImagen;
      const ruta = await new Promise((ok) => {
        imagenesPendientes.set(id, (ruta, error) => {
          if (error) aviso(error, true);
          ok(ruta);
        });
        enviar({ t: 'imagen', id, nombre: f.name || 'imagen.png', datos });
      });
      if (ruta) editor.insertValue(`![](${encodeURI(ruta)})\n`);
    }
  })();
  return null;
}

// ---- Barra de arriba, ventana y atajos --------------------------------------------------------------------------

let ocultarEstado = null;
function estado(texto, ms = 0, error = false) {
  const e = $('estado');
  clearTimeout(ocultarEstado);
  e.textContent = texto;
  e.classList.toggle('error', error);
  e.classList.remove('oculto');
  if (ms) ocultarEstado = setTimeout(() => e.classList.add('oculto'), ms);
}

let ocultarAviso = null;
function aviso(texto, error = false) {
  const a = $('aviso');
  a.textContent = texto;
  a.classList.toggle('error', error);
  a.hidden = false;
  clearTimeout(ocultarAviso);
  ocultarAviso = setTimeout(() => (a.hidden = true), error ? 6000 : 3500);
}

function alternarEsquema() {
  if (!editor) return;
  esquema = !esquema;
  $('b-esquema').classList.toggle('activo', esquema);
  try {
    editor.vditor.outline.toggle(editor.vditor, esquema, false);
  } catch {
    guardar();
    crearEditor(editor.getValue());
  }
}

function alternarFuente() {
  if (!editor) return;
  guardar();
  const v = editor.getValue();
  modo = modo === 'ir' ? 'sv' : 'ir';
  $('b-fuente').classList.toggle('activo', modo === 'sv');
  crearEditor(v);
}

const ventana = (accion) => enviar({ t: 'ventana', accion });
// Los botones de las barras no se quedan con el foco: el cursor sigue en la nota (como en macOS).
document.querySelectorAll('#barra button, #notas, #menu').forEach((b) => b.addEventListener('mousedown', (e) => e.target.closest('button') && e.preventDefault()));
document.querySelectorAll('#barra button').forEach((b) => (b.tabIndex = -1));
$('b-lateral').onclick = alternarLateral;
$('b-crear').onclick = () => {
  guardar();
  enviar({ t: 'crear' });
};
$('b-esquema').onclick = alternarEsquema;
$('b-fuente').onclick = alternarFuente;
$('b-abrir').onclick = () => enviar({ t: 'abrir' });
$('p-abrir').onclick = () => enviar({ t: 'abrir' });
$('p-crear').onclick = () => enviar({ t: 'crear' });
$('v-min').onclick = () => ventana('minimizar');
$('v-max').onclick = () => ventana('maximizar');
$('v-cerrar').onclick = () => ventana('cerrar');

// Arrastrar la ventana desde las zonas vacías de la barra; doble clic maximiza.
document.querySelectorAll('.arrastre').forEach((z) =>
  z.addEventListener('mousedown', (e) => {
    if (e.button !== 0 || e.target.closest('button, input, #nombre')) return;
    if (e.detail === 2) ventana('maximizar');
    else ventana('arrastrar');
  }),
);
document.querySelectorAll('#bordes i').forEach((b) =>
  b.addEventListener('mousedown', (e) => {
    if (e.button === 0) enviar({ t: 'redimensionar', borde: b.dataset.b });
  }),
);

document.addEventListener(
  'keydown',
  (e) => {
    if (e.key === 'F5' || (e.ctrlKey && ['r', 'p', 'j', 'u'].includes(e.key.toLowerCase()))) {
      e.preventDefault();
      return;
    }
    if (e.key === 'Escape' && !$('menu').hidden) cerrarMenu();
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    const k = e.key.toLowerCase();
    let hecho = true;
    if (k === 's') guardar();
    else if (k === 'o' && e.shiftKey) alternarEsquema();
    else if (k === 'o') enviar({ t: 'abrir' });
    else if (k === 'n') $('b-crear').click();
    else if (k === 'l') alternarLateral();
    else if (k === 'f' && e.shiftKey) {
      if (!document.body.classList.contains('con-lateral')) alternarLateral();
      $('buscar').focus();
    } else if (k === '/') alternarFuente();
    else if (k === 'w') ventana('cerrar');
    else hecho = false;
    if (hecho) {
      e.preventDefault();
      e.stopPropagation();
    }
  },
  true,
);

// Ctrl + clic en un enlace: web al navegador, otro .md en otra ventana.
document.addEventListener(
  'click',
  (e) => {
    if (!(e.ctrlKey || e.metaKey)) return;
    let url = null;
    const nodo = e.target.closest('[data-type="a"]');
    if (nodo) url = nodo.querySelector('.vditor-ir__marker--link')?.textContent;
    if (!url) url = e.target.closest('#editor a[href]')?.getAttribute('href');
    if (url) {
      e.preventDefault();
      e.stopPropagation();
      enviar({ t: 'enlace', url: url.startsWith(ORIGEN + '/nota/') ? url.slice(ORIGEN.length + 6) : url });
    }
  },
  true,
);

// Línea bajo la barra solo al desplazarse.
document.addEventListener(
  'scroll',
  (e) => {
    const t = e.target;
    if (t && t.closest && t.closest('#editor')) document.body.classList.toggle('desplazado', t.scrollTop > 4);
  },
  true,
);

// Seguir el tema de Windows.
temaMQ.addEventListener('change', () => {
  enviar({ t: 'tema', oscuro: oscuro() });
  if (editor) editor.setTheme(oscuro() ? 'dark' : 'classic', oscuro() ? 'dark' : 'light', oscuro() ? 'github-dark' : 'github');
});

enviar({ t: 'listo' });

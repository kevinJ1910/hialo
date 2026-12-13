'use strict';
// ---------- Puente con el backend Rust (con simulación para probar en navegador) ----------
const TAURI = window.__TAURI__;
const nativo = !!TAURI;
const invoke = nativo ? TAURI.core.invoke : mockInvoke;
const win = nativo ? TAURI.window.getCurrentWindow() : null;

function mockInvoke(cmd, a = {}) {
  const base = a.ruta || '/demo/Inicio';
  const f = (n, d, s = 0, m = Date.now() - Math.random() * 1e10) => ({ nombre: n, ruta: base + '/' + n, es_dir: d, tamano: s, modificado: m, extension: d ? '' : n.split('.').pop(), oculto: n.startsWith('.') });
  const demo = [f('Proyectos', 1), f('Fotos', 1), f('Música', 1), f('informe.pdf', 0, 2.4e6), f('atardecer.png', 0, 8.1e5), f('montaña.jpg', 0, 2.2e6), f('notas.txt', 0, 1200), f('video.mp4', 0, 4.4e8), f('.config', 1), f('app.zip', 0, 7.7e7)];
  const r = {
    listar_dir: demo, buscar: demo.filter(x => x.nombre.toLowerCase().includes((a.consulta || '').toLowerCase())),
    unidades: [{ nombre: 'Disco local (C:)', punto_montaje: 'C:\\', total: 5e11, libre: 2.1e11 }, { nombre: 'Datos (D:)', punto_montaje: 'D:\\', total: 1e12, libre: 9e11 }],
    accesos_rapidos: [['Inicio', 'home'], ['Escritorio', 'desktop'], ['Descargas', 'download'], ['Documentos', 'document'], ['Imágenes', 'image'], ['Música', 'music'], ['Vídeos', 'video']].map(([n, i]) => ({ nombre: n, ruta: '/demo/' + n, icono: i })),
    carpeta_padre: base.split('/').slice(0, -1).join('/') || null, aplicar_efecto: false,
    leer_texto: 'Notas de ejemplo\n- Comprar café\n- Terminar Hialo ✨',
  };
  return Promise.resolve(r[cmd] ?? null);
}
// Imagen de ejemplo para el modo navegador (sin acceso a disco).
function mockImg(ruta) {
  const c = document.createElement('canvas'); c.width = 320; c.height = 220; const g = c.getContext('2d');
  const h = [...ruta].reduce((s, ch) => s + ch.charCodeAt(0), 0) % 360;
  const gr = g.createLinearGradient(0, 0, 320, 220); gr.addColorStop(0, `hsl(${h},80%,60%)`); gr.addColorStop(1, `hsl(${(h + 80) % 360},70%,35%)`);
  g.fillStyle = gr; g.fillRect(0, 0, 320, 220); g.fillStyle = 'rgba(255,255,255,.35)'; g.beginPath(); g.arc(230, 70, 40, 0, 7); g.fill();
  return c.toDataURL('image/jpeg', .8);
}
const srcDe = ruta => nativo ? TAURI.core.convertFileSrc(ruta) : mockImg(ruta);

// ---------- Utilidades ----------
const $ = s => document.querySelector(s);
const $$ = s => [...document.querySelectorAll(s)];
const fmtTam = n => { if (!n) return ''; const u = ['B', 'KB', 'MB', 'GB', 'TB']; let i = 0; while (n >= 1024 && i < 4) { n /= 1024; i++; } return n.toFixed(i ? 1 : 0) + ' ' + u[i]; };
const fmtFecha = ms => ms ? new Date(ms).toLocaleString('es', { dateStyle: 'short', timeStyle: 'short' }) : '';
const sep = r => (r.includes('\\') ? '\\' : '/');
const nombreDe = r => r.split(/[\\/]/).filter(Boolean).pop() || r;
const padreDe = r => { const s = r.replace(/[\\/]+$/, ''); const i = Math.max(s.lastIndexOf('/'), s.lastIndexOf('\\')); return i < 0 ? '' : s.slice(0, i) || '/'; };
const mismaRuta = (a, b) => a.replace(/[\\/]+$/, '').toLowerCase() === b.replace(/[\\/]+$/, '').toLowerCase();
const escapar = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const ICONOS = { home: '🏠', desktop: '🖥️', download: '⬇️', document: '📄', image: '🖼️', music: '🎵', video: '🎬' };
const EXT_ICONO = { png: '🖼️', jpg: '🖼️', jpeg: '🖼️', gif: '🖼️', webp: '🖼️', svg: '🖼️', bmp: '🖼️', ico: '🖼️', mp3: '🎵', wav: '🎵', flac: '🎵', mp4: '🎬', mkv: '🎬', avi: '🎬', zip: '🗜️', rar: '🗜️', '7z': '🗜️', pdf: '📕', txt: '📝', md: '📝', doc: '📘', docx: '📘', xls: '📗', xlsx: '📗', exe: '⚙️', rs: '🦀', js: '📜', json: '📜' };
const EXT_IMG = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'bmp', 'ico', 'avif']);
const EXT_TEXTO = new Set(['txt', 'md', 'log', 'json', 'csv', 'xml', 'yml', 'yaml', 'toml', 'ini', 'cfg', 'rs', 'js', 'ts', 'tsx', 'jsx', 'py', 'java', 'c', 'h', 'cpp', 'cs', 'go', 'html', 'css', 'sh', 'ps1', 'bat', 'sql']);
const esImagen = e => !e.es_dir && EXT_IMG.has(e.extension);
const icono = e => e.es_dir ? '📁' : (EXT_ICONO[e.extension] || '📄');

function aviso(texto, error = false) {
  const a = $('#aviso'); a.textContent = texto; a.className = 'aviso' + (error ? ' error' : '');
  clearTimeout(aviso.t); aviso.t = setTimeout(() => a.classList.add('oculto'), 3200);
}

// ---------- Ajustes de apariencia ----------
const ACENTOS = ['#6c7bff', '#a855f7', '#ec4899', '#ef4444', '#f59e0b', '#10b981', '#06b6d4', '#3b82f6'];
const PRED = { tema: 'oscuro', acento: '#6c7bff', fondo: 'aurora', efecto: 'mica', blur: 28, opac: 38, radio: 16, densidad: 'normal', anim: true, burbujas: true, vista: 'lista', previa: false };
let ajustes = { ...PRED, ...JSON.parse(localStorage.getItem('ajustes') || '{}') };

function aplicarAjustes() {
  const r = document.documentElement, s = r.style;
  const tema = ajustes.tema === 'auto' ? (matchMedia('(prefers-color-scheme: light)').matches ? 'claro' : 'oscuro') : ajustes.tema;
  r.dataset.tema = tema; r.dataset.fondo = ajustes.fondo; r.dataset.densidad = ajustes.densidad;
  r.dataset.anim = ajustes.anim ? 'on' : 'off'; r.dataset.burbujas = ajustes.burbujas ? 'on' : 'off';
  r.classList.toggle('nativo', nativo && ajustes.efecto !== 'none' && navigator.userAgent.includes('Windows'));
  s.setProperty('--acento', ajustes.acento); s.setProperty('--blur', ajustes.blur + 'px');
  s.setProperty('--opac', ajustes.opac + '%'); s.setProperty('--radio', ajustes.radio + 'px');
  $('#o-blur').textContent = ajustes.blur + 'px'; $('#o-opac').textContent = ajustes.opac + '%'; $('#o-radio').textContent = ajustes.radio + 'px';
  $('#s-blur').value = ajustes.blur; $('#s-opac').value = ajustes.opac; $('#s-radio').value = ajustes.radio;
  $('#s-anim').checked = ajustes.anim; $('#s-burbujas').checked = ajustes.burbujas;
  $('#s-acento-custom').value = ajustes.acento;
  for (const [id, k] of [['s-tema', 'tema'], ['s-fondo', 'fondo'], ['s-efecto', 'efecto'], ['s-densidad', 'densidad']])
    $$('#' + id + ' button').forEach(b => b.classList.toggle('on', b.dataset.v === ajustes[k]));
  $$('#s-acento button').forEach(b => b.classList.toggle('on', b.dataset.c === ajustes.acento));
  $('#archivos').className = 'archivos ' + (ajustes.vista === 'lista' ? 'lista' : 'cuadricula');
  $('#btn-vista').textContent = ajustes.vista === 'lista' ? '▦' : '☰';
  $('#previa').classList.toggle('cerrado', !ajustes.previa);
  localStorage.setItem('ajustes', JSON.stringify(ajustes));
}
function cambiar(k, v) {
  ajustes[k] = v; aplicarAjustes();
  if (k === 'efecto') invoke('aplicar_efecto', { efecto: v }).catch(() => { });
  if (k === 'vista') render();
  if (k === 'previa') pintarPrevia();
}

function initAjustes() {
  $('#s-acento').innerHTML = ACENTOS.map(c => `<button data-c="${c}" style="background:${c};color:${c}"></button>`).join('');
  $('#s-acento').onclick = e => e.target.dataset.c && cambiar('acento', e.target.dataset.c);
  $('#s-acento-custom').oninput = e => cambiar('acento', e.target.value);
  for (const [id, k] of [['s-tema', 'tema'], ['s-fondo', 'fondo'], ['s-efecto', 'efecto'], ['s-densidad', 'densidad']])
    $('#' + id).onclick = e => e.target.dataset.v && cambiar(k, e.target.dataset.v);
  for (const [id, k] of [['s-blur', 'blur'], ['s-opac', 'opac'], ['s-radio', 'radio']]) $('#' + id).oninput = e => cambiar(k, +e.target.value);
  $('#s-anim').onchange = e => cambiar('anim', e.target.checked);
  $('#s-burbujas').onchange = e => cambiar('burbujas', e.target.checked);
  $('#s-reset').onclick = () => { ajustes = { ...PRED }; aplicarAjustes(); invoke('aplicar_efecto', { efecto: ajustes.efecto }).catch(() => { }); render(); pintarPrevia(); };
  $('#btn-ajustes').onclick = () => $('#ajustes').classList.toggle('cerrado');
  $('#btn-previa').onclick = () => cambiar('previa', !ajustes.previa);
  matchMedia('(prefers-color-scheme: light)').addEventListener('change', aplicarAjustes);
}

// ---------- Pestañas ----------
// Cada pestaña guarda su propio estado de navegación; `st` apunta a la activa.
const nuevaTab = ruta => ({ ruta, hist: [], idx: -1, entradas: [], sel: new Set(), ancla: null, orden: { k: 'nombre', asc: true }, buscando: false, scroll: 0 });
const tabs = [];
let activa = 0;
let st = nuevaTab('');
let portapapeles = null;
let inicio = '/';

function guardarTabs() { localStorage.setItem('pestanas', JSON.stringify({ rutas: tabs.map(t => t.ruta), activa })); }

function pintarPestanas() {
  $('#pestanas').innerHTML = tabs.map((t, i) => `
    <div class="pestana${i === activa ? ' activa' : ''}" data-i="${i}" title="${escapar(t.ruta)}">
      <span>📁</span><span class="tt">${escapar(nombreDe(t.ruta) || 'Nueva pestaña')}</span>
      ${tabs.length > 1 ? `<button class="x" data-cerrar="${i}" title="Cerrar (Ctrl+W)">✕</button>` : ''}
    </div>`).join('') + `<button class="nueva-pestana" id="btn-nueva-pestana" title="Nueva pestaña (Ctrl+T)">＋</button>`;
  guardarTabs();
}

async function abrirPestana(ruta, activar = true) {
  tabs.push(nuevaTab(ruta));
  if (activar) await activarPestana(tabs.length - 1, { recargar: true }); else pintarPestanas();
}
async function activarPestana(i, { recargar = true } = {}) {
  if (i < 0 || i >= tabs.length) return;
  st.scroll = $('#archivos').scrollTop;
  activa = i; st = tabs[i];
  $('#buscar').value = '';
  // Se recarga siempre: otra pestaña pudo cambiar el contenido (p. ej. al soltar archivos).
  if (recargar) await ir(st.ruta, { push: st.hist.length === 0 });
  // Si la carpeta de una pestaña restaurada ya no existe, volver al inicio.
  if (!st.hist.length) await ir(inicio);
  $('#archivos').scrollTop = st.scroll;
  pintarPestanas();
}
function cerrarPestana(i) {
  if (tabs.length === 1) return;
  tabs.splice(i, 1);
  if (activa > i || activa === tabs.length) activa--;
  st = tabs[activa];
  activarPestana(activa);
}

// ---------- Navegación ----------
async function ir(ruta, { push = true } = {}) {
  try {
    const datos = await invoke('listar_dir', { ruta });
    const cambio = !mismaRuta(st.ruta || '', ruta);
    st.ruta = ruta; st.entradas = datos; st.buscando = false; $('#buscar').value = '';
    if (cambio) { st.sel.clear(); st.ancla = null; } else st.sel = new Set([...st.sel].filter(r => datos.some(e => e.ruta === r)));
    if (push) { st.hist = st.hist.slice(0, st.idx + 1); st.hist.push(ruta); st.idx = st.hist.length - 1; }
    render(); pintarRuta(); actualizarNav(); pintarPestanas(); pintarPrevia();
  } catch (e) { aviso(String(e), true); }
}

function pintarRuta() {
  const s = sep(st.ruta), partes = st.ruta.split(/[\\/]/).filter(Boolean);
  const pref = st.ruta.startsWith('/') ? '/' : '';
  let acc = pref, html = '';
  if (pref) html += `<span class="mig" data-r="/">/</span>`;
  partes.forEach((p, i) => {
    if (i === 0 && !pref) acc = /^[A-Za-z]:$/.test(p) ? p + s : p;
    else acc = (acc.endsWith(s) ? acc : acc + s) + p;
    html += `${i || pref ? '<span class="sep">›</span>' : ''}<span class="mig" data-r="${escapar(acc)}">${escapar(p)}</span>`;
  });
  $('#ruta').innerHTML = html;
}
function actualizarNav() {
  $('#btn-atras').disabled = st.idx <= 0; $('#btn-adelante').disabled = st.idx >= st.hist.length - 1;
  $$('.item-nav,.unidad').forEach(n => n.classList.toggle('activo', n.dataset.r === st.ruta));
}

// ---------- Render de archivos ----------
function visibles() {
  const o = $('#ver-ocultos').checked, { k, asc } = st.orden;
  return st.entradas.filter(e => o || !e.oculto).sort((a, b) => {
    if (a.es_dir !== b.es_dir) return a.es_dir ? -1 : 1;
    const v = k === 'nombre' ? a.nombre.localeCompare(b.nombre, 'es', { sensitivity: 'base', numeric: true }) : (a[k] - b[k]);
    return asc ? v : -v;
  });
}
function miniatura(e) {
  return esImagen(e) ? `<img class="mini" loading="lazy" decoding="async" draggable="false" src="${escapar(srcDe(e.ruta))}" alt="">` : `<span class="ic">${icono(e)}</span>`;
}
function render() {
  const lista = visibles(); const cont = $('#archivos'); cont.className = 'archivos ' + (ajustes.vista === 'lista' ? 'lista' : 'cuadricula');
  cont.innerHTML = lista.length ? lista.map((e, i) => `
    <div class="fila${st.sel.has(e.ruta) ? ' sel' : ''}${portapapeles?.cortar && portapapeles.rutas.includes(e.ruta) ? ' cortado' : ''}" draggable="true" data-r="${escapar(e.ruta)}" style="animation-delay:${Math.min(i, 24) * 14}ms">
      <div class="nom">${miniatura(e)}<span class="t">${escapar(e.nombre)}</span></div>
      <div class="col-m">${fmtFecha(e.modificado)}</div><div class="col-t">${e.es_dir ? '' : fmtTam(e.tamano)}</div></div>`).join('')
    : `<div class="vacio">${st.buscando ? 'Sin resultados' : 'Esta carpeta está vacía'}</div>`;
  pintarEstado(lista.length);
}
function pintarEstado(n = visibles().length) {
  $('#estado-n').textContent = `${n} elemento${n === 1 ? '' : 's'}`;
  const tot = [...st.sel].map(porRuta).filter(e => e && !e.es_dir).reduce((s, e) => s + e.tamano, 0);
  $('#estado-sel').textContent = st.sel.size ? `${st.sel.size} seleccionado${st.sel.size === 1 ? '' : 's'}${tot ? ' · ' + fmtTam(tot) : ''}` : '';
}
// Actualiza solo las clases de selección, sin volver a pintar la lista (evita reanimar filas).
function pintarSeleccion() {
  $$('#archivos .fila').forEach(f => f.classList.toggle('sel', st.sel.has(f.dataset.r)));
  pintarEstado(); pintarPrevia();
}
const porRuta = r => st.entradas.find(e => e.ruta === r);

function seleccionar(ruta, ev) {
  const orden = visibles().map(e => e.ruta);
  if (ev.shiftKey && st.ancla) {
    const a = orden.indexOf(st.ancla), b = orden.indexOf(ruta);
    st.sel = new Set(orden.slice(Math.min(a, b), Math.max(a, b) + 1));
  } else if (ev.ctrlKey || ev.metaKey) { st.sel.has(ruta) ? st.sel.delete(ruta) : st.sel.add(ruta); st.ancla = ruta; }
  else { st.sel = new Set([ruta]); st.ancla = ruta; }
  pintarSeleccion();
}

function abrir(ruta) { const e = porRuta(ruta); if (!e) return; e.es_dir ? ir(ruta) : invoke('abrir', { ruta }).catch(x => aviso(String(x), true)); }

// ---------- Panel de vista previa ----------
let previaToken = 0;
async function pintarPrevia() {
  if (!ajustes.previa) return;
  const c = $('#previa-cont'), token = ++previaToken;
  if (st.sel.size !== 1) {
    c.innerHTML = `<div class="vacio-p">${st.sel.size ? `${st.sel.size} elementos seleccionados` : 'Selecciona un archivo para ver su vista previa'}</div>`;
    return;
  }
  const e = porRuta([...st.sel][0]); if (!e) return;
  const datos = `<h4>${escapar(e.nombre)}</h4><dl>
    <dt>Tipo</dt><dd>${e.es_dir ? 'Carpeta' : (e.extension ? e.extension.toUpperCase() : 'Archivo')}</dd>
    ${e.es_dir ? '' : `<dt>Tamaño</dt><dd>${fmtTam(e.tamano) || '0 B'}</dd>`}
    <dt>Modificado</dt><dd>${fmtFecha(e.modificado)}</dd><dd id="p-dim" style="grid-column:1/-1"></dd></dl>`;
  if (esImagen(e)) {
    c.innerHTML = `<img id="p-img" src="${escapar(srcDe(e.ruta))}" alt="" title="Vista rápida (Espacio)">${datos}`;
    const img = $('#p-img');
    img.onload = () => { const d = $('#p-dim'); if (d && img.naturalWidth) d.textContent = `${img.naturalWidth} × ${img.naturalHeight} px`; };
    img.onclick = () => vistaRapida(e.ruta);
  } else if (EXT_TEXTO.has(e.extension) && e.tamano > 0) {
    c.innerHTML = `<div class="grande">${icono(e)}</div>${datos}<pre>Cargando…</pre>`;
    try {
      const t = await invoke('leer_texto', { ruta: e.ruta });
      if (token === previaToken) c.querySelector('pre').textContent = t + (e.tamano > 65536 ? '\n…' : '');
    } catch (x) { if (token === previaToken) c.querySelector('pre').textContent = String(x); }
  } else c.innerHTML = `<div class="grande">${icono(e)}</div>${datos}`;
}

// ---------- Vista rápida (Espacio) ----------
let rapida = null;
function vistaRapida(ruta) {
  const imgs = visibles().filter(esImagen);
  const i = imgs.findIndex(e => e.ruta === ruta);
  if (i < 0) return;
  rapida = { imgs, i }; mostrarRapida(); $('#rapida').classList.remove('oculto');
}
function mostrarRapida() {
  const { imgs, i } = rapida, e = imgs[i], img = $('#rapida-img');
  img.style.animation = 'none'; void img.offsetWidth; img.style.animation = '';
  img.src = srcDe(e.ruta);
  $('#rapida-pie').textContent = `${e.nombre} · ${i + 1} de ${imgs.length}`;
  st.sel = new Set([e.ruta]); st.ancla = e.ruta; pintarSeleccion();
}
function moverRapida(d) { if (!rapida) return; rapida.i = (rapida.i + d + rapida.imgs.length) % rapida.imgs.length; mostrarRapida(); }
function cerrarRapida() { rapida = null; $('#rapida').classList.add('oculto'); }

// ---------- Operaciones ----------
const seleccion = () => [...st.sel];
async function recargar() { await ir(st.ruta, { push: false }); }
async function operar(fn, ok) { try { await fn(); if (ok) aviso(ok); await recargar(); } catch (e) { aviso(String(e), true); await recargar(); } }

function copiar(cortar) { if (!st.sel.size) return; portapapeles = { rutas: seleccion(), cortar }; render(); aviso(cortar ? 'Cortado' : 'Copiado'); }
function pegar() {
  const p = portapapeles; if (!p) return;
  operar(async () => { await invoke(p.cortar ? 'mover' : 'copiar', { origenes: p.rutas, destino: st.ruta }); if (p.cortar) portapapeles = null; }, 'Listo');
}
function eliminar() {
  if (!st.sel.size) return;
  operar(() => invoke('eliminar', { rutas: seleccion() }), 'Enviado a la papelera');
}
function nuevaCarpeta() {
  prompt_('Nombre de la carpeta', 'Nueva carpeta').then(n => n && operar(() => invoke('crear_carpeta', { dir: st.ruta, nombre: n }), 'Carpeta creada'));
}
function renombrar() {
  if (st.sel.size !== 1) return;
  const r = seleccion()[0], fila = $$('.fila').find(f => f.dataset.r === r); if (!fila) return;
  const e = porRuta(r), t = fila.querySelector('.t');
  fila.draggable = false;
  const inp = document.createElement('input'); inp.className = 'renombrar'; inp.value = e.nombre; t.replaceWith(inp); inp.focus();
  inp.setSelectionRange(0, e.es_dir || !e.nombre.includes('.') ? e.nombre.length : e.nombre.lastIndexOf('.'));
  let hecho = false;
  const fin = ok => { if (hecho) return; hecho = true; ok && inp.value && inp.value !== e.nombre ? operar(() => invoke('renombrar', { ruta: r, nuevo: inp.value })) : render(); };
  inp.onkeydown = ev => { ev.stopPropagation(); if (ev.key === 'Enter') fin(true); if (ev.key === 'Escape') fin(false); };
  inp.onblur = () => fin(true); inp.ondblclick = ev => ev.stopPropagation();
}
// window.prompt no existe en Tauri/WebView2; pequeño diálogo propio
function prompt_(titulo, valor) {
  return new Promise(res => {
    const m = $('#menu'); m.innerHTML = `<div style="cursor:default;color:var(--texto2)">${titulo}</div><input id="pi" class="glass-in" style="width:100%;padding:8px 12px;border-radius:10px;color:inherit;font:inherit;outline:none;user-select:text" value="${escapar(valor)}">`;
    m.style.left = '50%'; m.style.top = '30%'; m.style.transform = 'translateX(-50%)'; m.classList.remove('oculto');
    const i = $('#pi'); i.focus(); i.select();
    const cerrar = v => { m.classList.add('oculto'); m.style.transform = ''; res(v); };
    i.onkeydown = e => { e.stopPropagation(); if (e.key === 'Enter') cerrar(i.value.trim()); if (e.key === 'Escape') cerrar(null); };
    i.onblur = () => cerrar(null);
  });
}

// ---------- Arrastrar y soltar ----------
// Arrastrar = mover; con Ctrl = copiar. Destinos: carpetas, barra lateral, ruta, pestañas y la propia lista.
const MIME = 'application/x-hialo';
let arrastre = null; // { rutas }
let temporizadorTab = null;

function destinoDe(el) {
  const fila = el.closest('#archivos .fila');
  if (fila) { const e = porRuta(fila.dataset.r); return e?.es_dir ? { el: fila, ruta: e.ruta } : { el: $('#archivos'), ruta: st.ruta }; }
  const n = el.closest('.item-nav,.unidad,.mig'); if (n) return { el: n, ruta: n.dataset.r };
  const p = el.closest('.pestana'); if (p) return { el: p, ruta: tabs[+p.dataset.i].ruta, tab: +p.dataset.i };
  if (el.closest('#archivos')) return { el: $('#archivos'), ruta: st.ruta };
  return null;
}
function valido(d) {
  if (!arrastre || !d) return false;
  // No soltar una carpeta en sí misma ni en su interior, ni en la carpeta donde ya está.
  return !arrastre.rutas.some(r => mismaRuta(r, d.ruta) || d.ruta.toLowerCase().startsWith(r.toLowerCase() + sep(r)))
    && !arrastre.rutas.every(r => mismaRuta(padreDe(r), d.ruta));
}
function limpiarDestino() { $$('.destino').forEach(x => x.classList.remove('destino')); }

function initArrastre() {
  const ar = $('#archivos');
  ar.addEventListener('dragstart', e => {
    const f = e.target.closest('.fila'); if (!f) return;
    if (!st.sel.has(f.dataset.r)) { st.sel = new Set([f.dataset.r]); st.ancla = f.dataset.r; pintarSeleccion(); }
    arrastre = { rutas: seleccion() };
    e.dataTransfer.effectAllowed = 'copyMove';
    e.dataTransfer.setData(MIME, JSON.stringify(arrastre.rutas));
    e.dataTransfer.setData('text/plain', arrastre.rutas.join('\n'));
    const g = $('#fantasma'); const n = arrastre.rutas.length;
    g.textContent = n === 1 ? `${icono(porRuta(arrastre.rutas[0]) || {})} ${nombreDe(arrastre.rutas[0])}` : `📦 ${n} elementos`;
    e.dataTransfer.setDragImage(g, -12, -12);
    requestAnimationFrame(() => $$('#archivos .fila.sel').forEach(x => x.classList.add('arrastrando')));
  });
  document.addEventListener('dragover', e => {
    if (!arrastre) return;
    const d = destinoDe(e.target);
    limpiarDestino();
    if (!valido(d)) { e.dataTransfer.dropEffect = 'none'; return; }
    e.preventDefault();
    e.dataTransfer.dropEffect = e.ctrlKey ? 'copy' : 'move';
    d.el.classList.add('destino');
  });
  document.addEventListener('dragenter', e => {
    // Mantener el cursor sobre una pestaña la activa, como en el Explorador de Windows.
    const p = arrastre && e.target.closest?.('.pestana');
    clearTimeout(temporizadorTab);
    if (p && +p.dataset.i !== activa) temporizadorTab = setTimeout(() => activarPestana(+p.dataset.i), 650);
  });
  document.addEventListener('drop', async e => {
    if (!arrastre) return;
    e.preventDefault(); clearTimeout(temporizadorTab);
    const d = destinoDe(e.target), rutas = arrastre.rutas, copia = e.ctrlKey, ok = valido(d);
    terminarArrastre();
    if (!ok) return;
    await operar(() => invoke(copia ? 'copiar' : 'mover', { origenes: rutas, destino: d.ruta }),
      `${rutas.length} elemento${rutas.length === 1 ? '' : 's'} ${copia ? 'copiado' : 'movido'}${rutas.length === 1 ? '' : 's'} a ${nombreDe(d.ruta)}`);
  });
  // Si la fila de origen desaparece (p. ej. al cambiar de pestaña), 'dragend' no llega:
  // mousemove solo vuelve a dispararse cuando el arrastre ya terminó.
  document.addEventListener('dragend', terminarArrastre);
  document.addEventListener('mousemove', () => arrastre && terminarArrastre());
}
function terminarArrastre() {
  arrastre = null; clearTimeout(temporizadorTab); limpiarDestino();
  $$('.arrastrando').forEach(x => x.classList.remove('arrastrando'));
}

// ---------- Menú contextual ----------
function menu(x, y, items) {
  const m = $('#menu'); m.innerHTML = items.map(i => i === '-' ? '<hr>' : `<div data-a="${i[0]}">${i[1]}</div>`).join('');
  m.style.left = Math.min(x, innerWidth - 220) + 'px'; m.style.top = Math.min(y, innerHeight - items.length * 34) + 'px'; m.style.transform = '';
  m.classList.remove('oculto');
  m.onclick = e => { const a = e.target.dataset.a; m.classList.add('oculto'); if (a) acciones[a]?.(); };
}
const acciones = {
  abrir: () => abrir(seleccion()[0]), copiar: () => copiar(false), cortar: () => copiar(true), pegar, renombrar, eliminar, nueva: nuevaCarpeta, recargar,
  pestana: () => seleccion().filter(r => porRuta(r)?.es_dir).forEach(r => abrirPestana(r, false)),
  rapida: () => vistaRapida(seleccion()[0]),
};

// ---------- Búsqueda ----------
let tb;
function iniciarBusqueda() {
  $('#buscar').oninput = e => {
    clearTimeout(tb); const q = e.target.value.trim();
    if (!q) { st.buscando = false; return recargar(); }
    tb = setTimeout(async () => { const tab = st; const r = await invoke('buscar', { ruta: tab.ruta, consulta: q }); if (tab !== st) return; st.buscando = true; st.entradas = r; st.sel.clear(); render(); pintarPrevia(); }, 220);
  };
}

// ---------- Inicio ----------
async function sidebar() {
  const [acc, uni] = await Promise.all([invoke('accesos_rapidos'), invoke('unidades')]);
  $('#accesos').innerHTML = acc.map(a => `<div class="item-nav" data-r="${escapar(a.ruta)}"><span class="ic">${ICONOS[a.icono] || '📁'}</span>${escapar(a.nombre)}</div>`).join('');
  $('#unidades').innerHTML = uni.map(u => { const uso = u.total ? Math.round((1 - u.libre / u.total) * 100) : 0; return `<div class="unidad" data-r="${escapar(u.punto_montaje)}">💽 ${escapar(u.nombre)}<div class="barra-u"><b style="width:${uso}%"></b></div><small>${fmtTam(u.libre)} libres de ${fmtTam(u.total)}</small></div>`; }).join('');
  return acc;
}

function eventos() {
  const lateral = document.querySelector('.lateral');
  lateral.onclick = e => { const n = e.target.closest('[data-r]'); n && ir(n.dataset.r); };
  lateral.onauxclick = e => { const n = e.target.closest('[data-r]'); if (n && e.button === 1) abrirPestana(n.dataset.r, false); };
  $('#ruta').onclick = e => { const m = e.target.closest('.mig'); if (m) return ir(m.dataset.r); $('#ruta').classList.add('oculto'); const i = $('#ruta-input'); i.classList.remove('oculto'); i.value = st.ruta; i.focus(); i.select(); };
  const ri = $('#ruta-input'); const cerrarRuta = () => { ri.classList.add('oculto'); $('#ruta').classList.remove('oculto'); };
  ri.onkeydown = e => { if (e.key === 'Enter') { ir(ri.value.trim()); cerrarRuta(); } if (e.key === 'Escape') cerrarRuta(); }; ri.onblur = cerrarRuta;
  $('#btn-atras').onclick = () => { if (st.idx > 0) { st.idx--; ir(st.hist[st.idx], { push: false }); } };
  $('#btn-adelante').onclick = () => { if (st.idx < st.hist.length - 1) { st.idx++; ir(st.hist[st.idx], { push: false }); } };
  $('#btn-arriba').onclick = async () => { const p = await invoke('carpeta_padre', { ruta: st.ruta }); p && ir(p); };
  $('#btn-vista').onclick = () => cambiar('vista', ajustes.vista === 'lista' ? 'cuadricula' : 'lista');
  $('#ver-ocultos').onchange = render;
  $('#cabecera').onclick = e => { const k = e.target.dataset.k; if (!k) return; st.orden = { k, asc: st.orden.k === k ? !st.orden.asc : true }; render(); };
  for (const [id, a] of [['a-nueva', 'nueva'], ['a-copiar', 'copiar'], ['a-cortar', 'cortar'], ['a-pegar', 'pegar'], ['a-renombrar', 'renombrar'], ['a-eliminar', 'eliminar']]) $('#' + id).onclick = acciones[a];

  // Pestañas: clic para activar, botón central o ✕ para cerrar, ＋ para nueva.
  const pt = $('#pestanas');
  pt.onclick = e => {
    if (e.target.id === 'btn-nueva-pestana') return abrirPestana(st.ruta);
    const x = e.target.closest('[data-cerrar]'); if (x) return cerrarPestana(+x.dataset.cerrar);
    const p = e.target.closest('.pestana'); if (p && +p.dataset.i !== activa) activarPestana(+p.dataset.i);
  };
  pt.onauxclick = e => { const p = e.target.closest('.pestana'); if (p && e.button === 1) cerrarPestana(+p.dataset.i); };
  pt.onmousedown = e => { if (e.button === 1) e.preventDefault(); };

  const ar = $('#archivos');
  ar.onclick = e => { const f = e.target.closest('.fila'); if (f) seleccionar(f.dataset.r, e); else { st.sel.clear(); pintarSeleccion(); } };
  ar.ondblclick = e => { const f = e.target.closest('.fila'); f && abrir(f.dataset.r); };
  ar.onauxclick = e => { const f = e.target.closest('.fila'); if (f && e.button === 1 && porRuta(f.dataset.r)?.es_dir) abrirPestana(f.dataset.r, false); };
  ar.oncontextmenu = e => {
    e.preventDefault(); const f = e.target.closest('.fila');
    if (f) {
      if (!st.sel.has(f.dataset.r)) { st.sel = new Set([f.dataset.r]); pintarSeleccion(); }
      const ent = porRuta(f.dataset.r);
      menu(e.clientX, e.clientY, [['abrir', 'Abrir'], ...(ent?.es_dir ? [['pestana', 'Abrir en nueva pestaña']] : []), ...(ent && esImagen(ent) ? [['rapida', 'Vista rápida']] : []), '-', ['copiar', 'Copiar'], ['cortar', 'Cortar'], ['renombrar', 'Renombrar'], '-', ['eliminar', 'Eliminar']]);
    } else menu(e.clientX, e.clientY, [['nueva', 'Nueva carpeta'], ['pegar', 'Pegar'], ['recargar', 'Actualizar']]);
  };
  addEventListener('click', e => { if (!e.target.closest('#menu')) $('#menu').classList.add('oculto'); });

  $('#rapida').onclick = e => { if (e.target.id === 'rapida') cerrarRapida(); };
  $('#rapida-ant').onclick = () => moverRapida(-1); $('#rapida-sig').onclick = () => moverRapida(1);

  addEventListener('keydown', e => {
    const c = e.ctrlKey || e.metaKey;
    if (rapida) {
      e.preventDefault();
      if (e.key === 'Escape' || e.key === ' ') cerrarRapida();
      else if (e.key === 'ArrowLeft') moverRapida(-1); else if (e.key === 'ArrowRight') moverRapida(1);
      return;
    }
    // Atajos de pestañas: funcionan también con el foco en un campo de texto.
    if (c && e.key.toLowerCase() === 't') { e.preventDefault(); return abrirPestana(st.ruta); }
    if (c && e.key.toLowerCase() === 'w') { e.preventDefault(); return cerrarPestana(activa); }
    if (c && e.key === 'Tab') { e.preventDefault(); return activarPestana((activa + (e.shiftKey ? -1 : 1) + tabs.length) % tabs.length); }
    if (c && /^[1-9]$/.test(e.key)) { e.preventDefault(); return activarPestana(e.key === '9' ? tabs.length - 1 : +e.key - 1); }
    if (e.target.tagName === 'INPUT') return;
    if (e.key === 'F2') renombrar(); else if (e.key === 'Delete') eliminar();
    else if (c && e.key === 'c') copiar(false); else if (c && e.key === 'x') copiar(true); else if (c && e.key === 'v') pegar();
    else if (c && e.key === 'a') { e.preventDefault(); st.sel = new Set(visibles().map(x => x.ruta)); pintarSeleccion(); }
    else if (c && e.key === 'f') { e.preventDefault(); $('#buscar').focus(); }
    else if (c && e.key === 'l') { e.preventDefault(); $('#ruta').click(); }
    else if (e.altKey && e.key.toLowerCase() === 'p') { e.preventDefault(); cambiar('previa', !ajustes.previa); }
    else if (e.key === ' ' && st.sel.size === 1) { e.preventDefault(); vistaRapida(seleccion()[0]); }
    else if (e.key === 'Enter' && st.sel.size === 1) abrir(seleccion()[0]);
    else if (e.key === 'Backspace' || (e.altKey && e.key === 'ArrowUp')) $('#btn-arriba').click();
    else if (e.altKey && e.key === 'ArrowLeft') $('#btn-atras').click(); else if (e.altKey && e.key === 'ArrowRight') $('#btn-adelante').click();
  });
  if (win) {
    $('#btn-min').onclick = () => win.minimize(); $('#btn-max').onclick = () => win.toggleMaximize(); $('#btn-cerrar').onclick = () => win.close();
  } else $('.controles').classList.add('oculto');
}

(async () => {
  initAjustes(); aplicarAjustes(); eventos(); initArrastre(); iniciarBusqueda();
  if (nativo) invoke('aplicar_efecto', { efecto: ajustes.efecto }).catch(() => { });
  const acc = await sidebar();
  inicio = (acc[0] && acc[0].ruta) || '/';
  // Restaurar las pestañas de la sesión anterior.
  const guardadas = JSON.parse(localStorage.getItem('pestanas') || 'null');
  const rutas = guardadas?.rutas?.filter(Boolean).length ? guardadas.rutas.filter(Boolean) : [inicio];
  rutas.forEach(r => tabs.push(nuevaTab(r)));
  st = tabs[0];
  await activarPestana(Math.min(guardadas?.activa || 0, tabs.length - 1));
})();

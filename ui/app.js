'use strict';
// ---------- Puente con el backend Rust (con simulación para probar en navegador) ----------
const TAURI = window.__TAURI__;
const nativo = !!TAURI;
const invoke = nativo ? TAURI.core.invoke : mockInvoke;
const win = nativo ? TAURI.window.getCurrentWindow() : null;

function mockInvoke(cmd, a = {}) {
  const f = (n, d, s = 0, m = Date.now() - Math.random() * 1e10) => ({ nombre: n, ruta: '/demo/' + n, es_dir: d, tamano: s, modificado: m, extension: d ? '' : n.split('.').pop(), oculto: n.startsWith('.') });
  const demo = [f('Proyectos', 1), f('Fotos', 1), f('Música', 1), f('informe.pdf', 0, 2.4e6), f('foto.png', 0, 8.1e5), f('notas.txt', 0, 1200), f('video.mp4', 0, 4.4e8), f('.config', 1), f('app.zip', 0, 7.7e7)];
  const r = {
    listar_dir: demo, buscar: demo.filter(x => x.nombre.toLowerCase().includes((a.consulta || '').toLowerCase())),
    unidades: [{ nombre: 'Disco local (C:)', punto_montaje: 'C:\\', total: 5e11, libre: 2.1e11 }, { nombre: 'Datos (D:)', punto_montaje: 'D:\\', total: 1e12, libre: 9e11 }],
    accesos_rapidos: [['Inicio', 'home'], ['Escritorio', 'desktop'], ['Descargas', 'download'], ['Documentos', 'document'], ['Imágenes', 'image'], ['Música', 'music'], ['Vídeos', 'video']].map(([n, i]) => ({ nombre: n, ruta: '/demo/' + n, icono: i })),
    carpeta_padre: (a.ruta || '').split('/').slice(0, -1).join('/') || null, aplicar_efecto: false,
  };
  return Promise.resolve(r[cmd] ?? null);
}

// ---------- Utilidades ----------
const $ = s => document.querySelector(s);
const $$ = s => [...document.querySelectorAll(s)];
const fmtTam = n => { if (!n) return ''; const u = ['B', 'KB', 'MB', 'GB', 'TB']; let i = 0; while (n >= 1024 && i < 4) { n /= 1024; i++; } return n.toFixed(i ? 1 : 0) + ' ' + u[i]; };
const fmtFecha = ms => ms ? new Date(ms).toLocaleString('es', { dateStyle: 'short', timeStyle: 'short' }) : '';
const sep = r => (r.includes('\\') ? '\\' : '/');
const escapar = s => s.replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const ICONOS = { home: '🏠', desktop: '🖥️', download: '⬇️', document: '📄', image: '🖼️', music: '🎵', video: '🎬' };
const EXT_ICONO = { png: '🖼️', jpg: '🖼️', jpeg: '🖼️', gif: '🖼️', webp: '🖼️', svg: '🖼️', mp3: '🎵', wav: '🎵', flac: '🎵', mp4: '🎬', mkv: '🎬', avi: '🎬', zip: '🗜️', rar: '🗜️', '7z': '🗜️', pdf: '📕', txt: '📝', md: '📝', doc: '📘', docx: '📘', xls: '📗', xlsx: '📗', exe: '⚙️', rs: '🦀', js: '📜', json: '📜' };
const icono = e => e.es_dir ? '📁' : (EXT_ICONO[e.extension] || '📄');

function aviso(texto, error = false) {
  const a = $('#aviso'); a.textContent = texto; a.className = 'aviso' + (error ? ' error' : '');
  clearTimeout(aviso.t); aviso.t = setTimeout(() => a.classList.add('oculto'), 3200);
}

// ---------- Ajustes de apariencia ----------
const ACENTOS = ['#6c7bff', '#a855f7', '#ec4899', '#ef4444', '#f59e0b', '#10b981', '#06b6d4', '#3b82f6'];
const PRED = { tema: 'oscuro', acento: '#6c7bff', fondo: 'aurora', efecto: 'mica', blur: 28, opac: 38, radio: 16, densidad: 'normal', anim: true, burbujas: true, vista: 'lista' };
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
  localStorage.setItem('ajustes', JSON.stringify(ajustes));
}
function cambiar(k, v) { ajustes[k] = v; aplicarAjustes(); if (k === 'efecto') invoke('aplicar_efecto', { efecto: v }).catch(() => { }); if (k === 'vista') render(); }

function initAjustes() {
  $('#s-acento').innerHTML = ACENTOS.map(c => `<button data-c="${c}" style="background:${c};color:${c}"></button>`).join('');
  $('#s-acento').onclick = e => e.target.dataset.c && cambiar('acento', e.target.dataset.c);
  $('#s-acento-custom').oninput = e => cambiar('acento', e.target.value);
  for (const [id, k] of [['s-tema', 'tema'], ['s-fondo', 'fondo'], ['s-efecto', 'efecto'], ['s-densidad', 'densidad']])
    $('#' + id).onclick = e => e.target.dataset.v && cambiar(k, e.target.dataset.v);
  for (const [id, k] of [['s-blur', 'blur'], ['s-opac', 'opac'], ['s-radio', 'radio']]) $('#' + id).oninput = e => cambiar(k, +e.target.value);
  $('#s-anim').onchange = e => cambiar('anim', e.target.checked);
  $('#s-burbujas').onchange = e => cambiar('burbujas', e.target.checked);
  $('#s-reset').onclick = () => { ajustes = { ...PRED }; aplicarAjustes(); invoke('aplicar_efecto', { efecto: ajustes.efecto }).catch(() => { }); render(); };
  $('#btn-ajustes').onclick = () => $('#ajustes').classList.toggle('cerrado');
  matchMedia('(prefers-color-scheme: light)').addEventListener('change', aplicarAjustes);
}

// ---------- Estado de navegación ----------
const st = { ruta: '', hist: [], idx: -1, entradas: [], sel: new Set(), ancla: null, portapapeles: null, orden: { k: 'nombre', asc: true }, buscando: false };

async function ir(ruta, { push = true } = {}) {
  try {
    const datos = await invoke('listar_dir', { ruta });
    st.ruta = ruta; st.entradas = datos; st.sel.clear(); st.ancla = null; st.buscando = false; $('#buscar').value = '';
    if (push) { st.hist = st.hist.slice(0, st.idx + 1); st.hist.push(ruta); st.idx = st.hist.length - 1; }
    render(); pintarRuta(); actualizarNav();
  } catch (e) { aviso(String(e), true); }
}

function pintarRuta() {
  const s = sep(st.ruta), partes = st.ruta.split(/[\\/]/).filter(Boolean);
  const pref = st.ruta.startsWith('/') ? '/' : '';
  let acc = pref, html = '';
  if (pref) html += `<span class="mig" data-r="/">/</span>`;
  partes.forEach((p, i) => {
    acc = i === 0 && !pref ? p + (st.ruta.includes(':') && partes.length === 1 ? s : '') : (acc.endsWith(s) ? acc : acc + s) + p;
    if (i === 0 && !pref && /^[A-Za-z]:$/.test(p)) acc = p + s;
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
function render() {
  const lista = visibles(); const cont = $('#archivos'); cont.className = 'archivos ' + (ajustes.vista === 'lista' ? 'lista' : 'cuadricula');
  cont.innerHTML = lista.length ? lista.map((e, i) => `
    <div class="fila${st.sel.has(e.ruta) ? ' sel' : ''}${st.portapapeles?.cortar && st.portapapeles.rutas.includes(e.ruta) ? ' cortado' : ''}" data-r="${escapar(e.ruta)}" style="animation-delay:${Math.min(i, 24) * 14}ms">
      <div class="nom"><span class="ic">${icono(e)}</span><span class="t">${escapar(e.nombre)}</span></div>
      <div class="col-m">${fmtFecha(e.modificado)}</div><div class="col-t">${e.es_dir ? '' : fmtTam(e.tamano)}</div></div>`).join('')
    : `<div class="vacio">${st.buscando ? 'Sin resultados' : 'Esta carpeta está vacía'}</div>`;
  $('#estado-n').textContent = `${lista.length} elemento${lista.length === 1 ? '' : 's'}`;
  const tot = [...st.sel].map(r => st.entradas.find(e => e.ruta === r)).filter(e => e && !e.es_dir).reduce((s, e) => s + e.tamano, 0);
  $('#estado-sel').textContent = st.sel.size ? `${st.sel.size} seleccionado${st.sel.size === 1 ? '' : 's'}${tot ? ' · ' + fmtTam(tot) : ''}` : '';
}
const porRuta = r => st.entradas.find(e => e.ruta === r);

function seleccionar(ruta, ev) {
  const orden = visibles().map(e => e.ruta);
  if (ev.shiftKey && st.ancla) {
    const a = orden.indexOf(st.ancla), b = orden.indexOf(ruta);
    st.sel = new Set(orden.slice(Math.min(a, b), Math.max(a, b) + 1));
  } else if (ev.ctrlKey || ev.metaKey) { st.sel.has(ruta) ? st.sel.delete(ruta) : st.sel.add(ruta); st.ancla = ruta; }
  else { st.sel = new Set([ruta]); st.ancla = ruta; }
  render();
}

function abrir(ruta) { const e = porRuta(ruta); if (!e) return; e.es_dir ? ir(ruta) : invoke('abrir', { ruta }).catch(x => aviso(String(x), true)); }

// ---------- Operaciones ----------
const seleccion = () => [...st.sel];
async function recargar() { await ir(st.ruta, { push: false }); }
async function operar(fn, ok) { try { await fn(); if (ok) aviso(ok); await recargar(); } catch (e) { aviso(String(e), true); } }

function copiar(cortar) { if (!st.sel.size) return; st.portapapeles = { rutas: seleccion(), cortar }; render(); aviso(cortar ? 'Cortado' : 'Copiado'); }
function pegar() {
  const p = st.portapapeles; if (!p) return;
  operar(async () => { await invoke(p.cortar ? 'mover' : 'copiar', { origenes: p.rutas, destino: st.ruta }); if (p.cortar) st.portapapeles = null; }, 'Listo');
}
function eliminar() {
  if (!st.sel.size) return;
  operar(() => invoke('eliminar', { rutas: seleccion() }), 'Enviado a la papelera');
}
function nuevaCarpeta() {
  const nombre = prompt_('Nombre de la carpeta', 'Nueva carpeta');
  nombre.then(n => n && operar(() => invoke('crear_carpeta', { dir: st.ruta, nombre: n }), 'Carpeta creada'));
}
function renombrar() {
  if (st.sel.size !== 1) return;
  const r = seleccion()[0], fila = $$('.fila').find(f => f.dataset.r === r); if (!fila) return;
  const e = porRuta(r), t = fila.querySelector('.t');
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

// ---------- Menú contextual ----------
function menu(x, y, items) {
  const m = $('#menu'); m.innerHTML = items.map(i => i === '-' ? '<hr>' : `<div data-a="${i[0]}">${i[1]}</div>`).join('');
  m.style.left = Math.min(x, innerWidth - 200) + 'px'; m.style.top = Math.min(y, innerHeight - items.length * 34) + 'px'; m.style.transform = '';
  m.classList.remove('oculto');
  m.onclick = e => { const a = e.target.dataset.a; m.classList.add('oculto'); if (a) acciones[a]?.(); };
}
const acciones = { abrir: () => abrir(seleccion()[0]), copiar: () => copiar(false), cortar: () => copiar(true), pegar, renombrar, eliminar, nueva: nuevaCarpeta, recargar };

// ---------- Búsqueda ----------
let tb;
function iniciarBusqueda() {
  $('#buscar').oninput = e => {
    clearTimeout(tb); const q = e.target.value.trim();
    if (!q) { st.buscando = false; return recargar(); }
    tb = setTimeout(async () => { st.buscando = true; st.entradas = await invoke('buscar', { ruta: st.ruta, consulta: q }); st.sel.clear(); render(); }, 220);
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
  document.querySelector('.lateral').onclick = e => { const n = e.target.closest('[data-r]'); n && ir(n.dataset.r); };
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

  const ar = $('#archivos');
  ar.onclick = e => { const f = e.target.closest('.fila'); if (f) seleccionar(f.dataset.r, e); else { st.sel.clear(); render(); } };
  ar.ondblclick = e => { const f = e.target.closest('.fila'); f && abrir(f.dataset.r); };
  ar.oncontextmenu = e => {
    e.preventDefault(); const f = e.target.closest('.fila');
    if (f) { if (!st.sel.has(f.dataset.r)) { st.sel = new Set([f.dataset.r]); render(); } menu(e.clientX, e.clientY, [['abrir', 'Abrir'], '-', ['copiar', 'Copiar'], ['cortar', 'Cortar'], ['renombrar', 'Renombrar'], '-', ['eliminar', 'Eliminar']]); }
    else menu(e.clientX, e.clientY, [['nueva', 'Nueva carpeta'], ['pegar', 'Pegar'], ['recargar', 'Actualizar']]);
  };
  addEventListener('click', e => { if (!e.target.closest('#menu')) $('#menu').classList.add('oculto'); });
  addEventListener('keydown', e => {
    if (e.target.tagName === 'INPUT') return;
    const c = e.ctrlKey || e.metaKey;
    if (e.key === 'F2') renombrar(); else if (e.key === 'Delete') eliminar();
    else if (c && e.key === 'c') copiar(false); else if (c && e.key === 'x') copiar(true); else if (c && e.key === 'v') pegar();
    else if (c && e.key === 'a') { e.preventDefault(); st.sel = new Set(visibles().map(x => x.ruta)); render(); }
    else if (c && e.key === 'f') { e.preventDefault(); $('#buscar').focus(); }
    else if (c && e.key === 'l') { e.preventDefault(); $('#ruta').click(); }
    else if (e.key === 'Enter' && st.sel.size === 1) abrir(seleccion()[0]);
    else if (e.key === 'Backspace' || (e.altKey && e.key === 'ArrowUp')) $('#btn-arriba').click();
    else if (e.altKey && e.key === 'ArrowLeft') $('#btn-atras').click(); else if (e.altKey && e.key === 'ArrowRight') $('#btn-adelante').click();
  });
  if (win) {
    $('#btn-min').onclick = () => win.minimize(); $('#btn-max').onclick = () => win.toggleMaximize(); $('#btn-cerrar').onclick = () => win.close();
  } else $('.controles').classList.add('oculto');
}

(async () => {
  initAjustes(); aplicarAjustes(); eventos(); iniciarBusqueda();
  if (nativo) invoke('aplicar_efecto', { efecto: ajustes.efecto }).catch(() => { });
  const acc = await sidebar();
  await ir((acc[0] && acc[0].ruta) || '/');
})();

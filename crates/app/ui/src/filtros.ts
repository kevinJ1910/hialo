// Ventana emergente para filtrar (tipo, tamaño, fecha, nombre) y ordenar el contenido de un panel.
import { AGRUPACIONES, type Agrupar } from './grupos';
import type { Panel } from './panel';
import { filtroVacio, type Orden, type Tipo } from './tipos';
import { $, $$, el, ICONO_TIPO, NOMBRE_TIPO } from './util';

const MB = 1024 * 1024;
const DIA = 86_400_000;
const TAMANOS: [string, number | null, number | null][] = [
  ['Cualquiera', null, null], ['Vacío', 0, 0], ['< 1 MB', null, MB], ['1–100 MB', MB, 100 * MB], ['100 MB–1 GB', 100 * MB, 1024 * MB], ['> 1 GB', 1024 * MB, null],
];
const inicioHoy = () => new Date(new Date().toDateString()).getTime();
const FECHAS: [string, () => [number | null, number | null]][] = [
  ['Cualquier fecha', () => [null, null]],
  ['Hoy', () => [inicioHoy(), null]],
  ['Últimos 7 días', () => [inicioHoy() - 6 * DIA, null]],
  ['Últimos 30 días', () => [inicioHoy() - 29 * DIA, null]],
  ['Este año', () => [new Date(new Date().getFullYear(), 0, 1).getTime(), null]],
  ['Hace más de un año', () => [null, Date.now() - 365 * DIA]],
];
const TIPOS: Tipo[] = ['carpeta', 'imagen', 'video', 'audio', 'documento', 'comprimido', 'codigo', 'ejecutable', 'otro'];
const ORDENES: [Orden, string][] = [['nombre', 'Nombre'], ['modificado', 'Fecha'], ['tamano', 'Tamaño'], ['tipo', 'Tipo']];

const aFecha = (ms: number | null) => (ms == null ? '' : new Date(ms - new Date(ms).getTimezoneOffset() * 60000).toISOString().slice(0, 10));
const deFecha = (v: string, finDia = false) => (v ? new Date(`${v}T${finDia ? '23:59:59' : '00:00:00'}`).getTime() : null);
const aMB = (b: number | null) => (b == null ? '' : String(+(b / MB).toFixed(2)));
const deMB = (v: string) => (v === '' ? null : Math.round(parseFloat(v) * MB));

let abierto: HTMLElement | null = null;

export function cerrarFiltros(): void {
  abierto?.remove();
  abierto = null;
}

export function abrirFiltros(panel: Panel, ancla: HTMLElement): void {
  if (abierto) return cerrarFiltros();
  const p = el('div', 'popover');
  abierto = p;
  document.body.append(p);

  const pintar = () => {
    const t = panel.tab, f = t.filtro;
    p.innerHTML = `
      <h5>Ordenar por</h5>
      <div class="seg">${(t.busqueda ? [['relevancia', 'Relevancia'] as [Orden, string], ...ORDENES] : ORDENES).map(([k, n]) => `<button data-orden="${k}" class="${(t.busqueda ? (t.ordenBusqueda ?? 'relevancia') : t.orden) === k ? 'on' : ''}">${n}</button>`).join('')}
        <button data-dir title="Invertir orden">${t.asc ? '↑ Asc.' : '↓ Desc.'}</button></div>
      <h5>Agrupar por</h5>
      <div class="seg">${AGRUPACIONES.map(([k, n]) => `<button data-agrupar="${k}" class="${(t.agrupar ?? 'nada') === k ? 'on' : ''}">${n}</button>`).join('')}</div>
      <h5>Tipo</h5>
      <div class="chips-sel">${TIPOS.map((k) => `<button data-tipo="${k}" class="${f.tipos.includes(k) ? 'on' : ''}">${ICONO_TIPO[k]} ${NOMBRE_TIPO[k]}</button>`).join('')}</div>
      <h5>Tamaño</h5>
      <div class="chips-sel">${TAMANOS.map(([n, a, b], i) => `<button data-tam="${i}" class="${f.tam_min === a && f.tam_max === b ? 'on' : ''}">${n}</button>`).join('')}</div>
      <div class="rango"><input type="number" min="0" step="any" data-k="tam_min" placeholder="Mín. MB" value="${aMB(f.tam_min)}"><span>–</span><input type="number" min="0" step="any" data-k="tam_max" placeholder="Máx. MB" value="${aMB(f.tam_max)}"></div>
      <h5>Fecha de modificación</h5>
      <div class="chips-sel">${FECHAS.map(([n], i) => `<button data-fecha="${i}">${n}</button>`).join('')}</div>
      <div class="rango"><input type="date" data-k="desde" value="${aFecha(f.desde)}"><span>–</span><input type="date" data-k="hasta" value="${aFecha(f.hasta)}"></div>
      <h5>El nombre contiene</h5>
      <input type="text" data-k="texto" placeholder="Filtrar esta carpeta…" value="" spellcheck="false">
      <div class="rango"><input type="text" data-k="extensiones" placeholder="Extensiones: pdf, docx" spellcheck="false"><input type="text" data-k="carpeta" placeholder="En carpeta…" spellcheck="false"></div>
      <div class="pie"><button class="limpiar">Quitar filtros</button><button class="cerrar">Listo</button></div>`;
    $<HTMLInputElement>('[data-k=texto]', p).value = f.texto;
    $<HTMLInputElement>('[data-k=extensiones]', p).value = (f.extensiones ?? []).join(', ');
    $<HTMLInputElement>('[data-k=carpeta]', p).value = f.carpeta ?? '';
    // Marcar el periodo de fecha que coincide exactamente con el filtro actual.
    FECHAS.forEach(([, fn], i) => {
      const [a, b] = fn();
      const coincide = i === 0 ? f.desde == null && f.hasta == null : a === f.desde && (b == null ? f.hasta == null : f.hasta != null && Math.abs(b - f.hasta) < DIA);
      $(`[data-fecha="${i}"]`, p).classList.toggle('on', coincide);
    });
  };
  pintar();

  const r = ancla.getBoundingClientRect();
  p.style.top = `${r.bottom + 8}px`;
  p.style.left = `${Math.max(8, Math.min(r.right - p.offsetWidth, innerWidth - p.offsetWidth - 8))}px`;

  p.onclick = (e) => {
    const b = (e.target as HTMLElement).closest<HTMLElement>('button');
    if (!b) return;
    const f = panel.tab.filtro;
    if (b.dataset.orden) {
      const actual = panel.tab.busqueda ? (panel.tab.ordenBusqueda ?? 'relevancia') : panel.tab.orden;
      panel.ordenar(b.dataset.orden as Orden, actual === b.dataset.orden ? panel.tab.asc : undefined);
    }
    else if (b.dataset.agrupar) panel.agruparPor(b.dataset.agrupar as Agrupar);
    else if (b.hasAttribute('data-dir')) panel.ordenar(panel.tab.orden, !panel.tab.asc);
    else if (b.dataset.tipo) {
      const k = b.dataset.tipo as Tipo;
      panel.aplicarFiltro({ tipos: f.tipos.includes(k) ? f.tipos.filter((x) => x !== k) : [...f.tipos, k] });
    } else if (b.dataset.tam) {
      const [, a, c] = TAMANOS[Number(b.dataset.tam)];
      panel.aplicarFiltro({ tam_min: a, tam_max: c });
    } else if (b.dataset.fecha) {
      const [a, c] = FECHAS[Number(b.dataset.fecha)][1]();
      panel.aplicarFiltro({ desde: a, hasta: c });
    } else if (b.classList.contains('limpiar')) panel.aplicarFiltro(filtroVacio());
    else if (b.classList.contains('cerrar')) return cerrarFiltros();
    pintar();
  };
  p.oninput = (e) => {
    const i = e.target as HTMLInputElement, k = i.dataset.k;
    if (k === 'texto') panel.aplicarFiltro({ texto: i.value });
    else if (k === 'carpeta') panel.aplicarFiltro({ carpeta: i.value.trim() });
    else if (k === 'extensiones') panel.aplicarFiltro({ extensiones: i.value.split(/[\s,;]+/).map((x) => x.replace(/^\./, '').toLowerCase()).filter(Boolean) });
    else if (k === 'tam_min' || k === 'tam_max') panel.aplicarFiltro({ [k]: deMB(i.value) });
    else if (k === 'desde' || k === 'hasta') panel.aplicarFiltro({ [k]: deFecha(i.value, k === 'hasta') });
    $$('.chips-sel button.on', p).forEach((b) => {
      if (k !== 'texto' && k !== 'extensiones' && k !== 'carpeta' && (b.dataset.tam || b.dataset.fecha)) b.classList.remove('on');
    });
  };
  p.onkeydown = (e) => {
    e.stopPropagation();
    if (e.key === 'Escape') cerrarFiltros();
  };
  setTimeout(() => {
    const fuera = (e: PointerEvent) => {
      if (!abierto) return document.removeEventListener('pointerdown', fuera, true);
      if (!abierto.contains(e.target as Node) && !ancla.contains(e.target as Node)) {
        cerrarFiltros();
        document.removeEventListener('pointerdown', fuera, true);
      }
    };
    document.addEventListener('pointerdown', fuera, true);
  });
}

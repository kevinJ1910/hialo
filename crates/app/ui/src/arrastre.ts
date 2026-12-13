// Arrastrar y soltar con eventos de puntero (no HTML5): así el arrastre nativo de Tauri
// queda libre para recibir archivos desde otras aplicaciones.
//  - Archivos → carpetas, lateral, ruta, pestañas o la lista de otro panel. Mover; con Ctrl, copiar.
//  - Pestañas → otra tira de pestañas, un borde de un panel (vista dividida) o fuera de la ventana (ventana nueva).
import { api, nativo } from './api';
import { dividir, paneles, quitar, type Lado } from './disposicion';
import { estado, fijar, moverFijado } from './estado';
import { Panel } from './panel';
import { aviso } from './ui';
import { $, $$, dentroDe, el, icono, mismaRuta, nombreDe, padreDe, raizDe } from './util';

const UMBRAL = 6;
const fantasma = () => $('#fantasma');

function limpiar(): void {
  $$('.destino').forEach((x) => x.classList.remove('destino'));
  $('#zona').classList.add('oculto');
  $('#marcador').classList.add('oculto');
}

function mostrarFantasma(x: number, y: number, html: string): void {
  const f = fantasma();
  f.innerHTML = html;
  f.classList.remove('oculto');
  f.style.transform = `translate(${x + 14}px, ${y + 14}px)`;
}

/** Sigue el puntero desde `pointerdown` y avisa solo si de verdad empieza un arrastre. */
function seguir(e: PointerEvent, h: { inicio(): void; mover(x: number, y: number, ev: PointerEvent): void; soltar(x: number, y: number, ev: PointerEvent): void; cancelar(): void }): void {
  const x0 = e.clientX, y0 = e.clientY, origen = e.target as Element, id = e.pointerId;
  let activo = false;
  const mover = (ev: PointerEvent) => {
    if (!activo) {
      if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < UMBRAL) return;
      activo = true;
      // La captura mantiene los eventos aunque el puntero salga de la ventana.
      try { origen.setPointerCapture(id); } catch { /* el nodo pudo desaparecer */ }
      document.body.classList.add('arrastrando');
      h.inicio();
    }
    h.mover(ev.clientX, ev.clientY, ev);
  };
  const fin = (ev: PointerEvent, cancelado = false) => {
    window.removeEventListener('pointermove', mover);
    window.removeEventListener('pointerup', alSoltar);
    window.removeEventListener('keydown', tecla, true);
    if (!activo) return;
    document.body.classList.remove('arrastrando');
    fantasma().classList.add('oculto');
    limpiar();
    if (cancelado) h.cancelar();
    else h.soltar(ev.clientX, ev.clientY, ev);
  };
  const alSoltar = (ev: PointerEvent) => fin(ev);
  const tecla = (ev: KeyboardEvent) => {
    if (ev.key === 'Escape' && activo) {
      ev.stopPropagation();
      fin(new PointerEvent('pointerup'), true);
    }
  };
  window.addEventListener('pointermove', mover);
  window.addEventListener('pointerup', alSoltar);
  window.addEventListener('keydown', tecla, true);
}

const panelDe = (n: Element | null): Panel | undefined => {
  const s = n?.closest('.panel');
  return s ? paneles().find((p) => p.el === s) : undefined;
};

// ------------------------------------------------------------------ destinos de archivos
interface Destino {
  el: Element;
  ruta?: string;
  fijar?: boolean;
  indiceFijado?: number;
  panel?: Panel;
  pestana?: number;
}

function destinoEn(x: number, y: number): Destino | null {
  const n = document.elementFromPoint(x, y);
  if (!n) return null;
  const zonaFijados = n.closest('[data-zona=fijados]');
  if (zonaFijados) {
    const item = n.closest<HTMLElement>('.item-lateral[data-r]');
    return { el: item ?? zonaFijados, fijar: true, indiceFijado: item ? Number(item.dataset.i) : undefined, ruta: item?.dataset.r };
  }
  const lat = n.closest<HTMLElement>('.item-lateral[data-r],.mig[data-r]');
  if (lat) return { el: lat, ruta: lat.dataset.r };
  const pest = n.closest<HTMLElement>('.pestana');
  if (pest) {
    const p = panelDe(pest)!, i = Number(pest.dataset.i);
    return { el: pest, ruta: p.pestanas[i]?.busqueda ? undefined : p.pestanas[i]?.ruta, panel: p, pestana: i };
  }
  const p = panelDe(n);
  if (!p) return null;
  const fila = n.closest<HTMLElement>('.fila');
  const e = fila && p.porRuta(fila.dataset.r!);
  if (e?.es_dir) return { el: fila!, ruta: e.ruta, panel: p };
  if (n.closest('.archivos,.estado-panel,.cabecera,.chips')) return p.tab.busqueda ? null : { el: $('.archivos', p.el), ruta: p.ruta, panel: p };
  return null;
}

function valido(rutas: string[], d: Destino | null): boolean {
  if (!d) return false;
  if (d.fijar) return true;
  if (!d.ruta) return false;
  // Ni dentro de sí misma, ni en la carpeta donde ya está todo.
  return !rutas.some((r) => dentroDe(d.ruta!, r)) && !rutas.every((r) => mismaRuta(padreDe(r), d.ruta!));
}

let tPestana = 0;
let pestanaHover: Element | null = null;
function activarPestanaAlPasar(d: Destino | null): void {
  const p = d?.pestana !== undefined ? d.el : null;
  if (p === pestanaHover) return;
  pestanaHover = p;
  clearTimeout(tPestana);
  if (p && d!.panel && d!.pestana !== d!.panel.activa) {
    const { panel, pestana } = d!;
    tPestana = window.setTimeout(() => void panel!.activarPestana(pestana!), 600);
  }
}

export function iniciarArrastreArchivos(e: PointerEvent, panel: Panel, rutas: () => string[], alIniciar: () => void): void {
  let sel: string[] = [];
  seguir(e, {
    inicio() {
      sel = rutas();
      alIniciar();
      sel.forEach((r) => $(`.fila[data-r="${CSS.escape(r)}"]`, panel.el)?.classList.add('arrastrada'));
    },
    mover(x, y, ev) {
      limpiar();
      const d = destinoEn(x, y);
      activarPestanaAlPasar(d);
      const ok = valido(sel, d);
      const e0 = panel.porRuta(sel[0]);
      const que = sel.length === 1 ? `${e0 ? icono(e0) : '📄'} ${nombreDe(sel[0])}` : `📦 ${sel.length} elementos`;
      let accion = '';
      if (ok && d) {
        d.el.classList.add('destino');
        if (d.fijar) {
          const dirs = sel.filter((r) => panel.porRuta(r)?.es_dir ?? estado.fijados.includes(r));
          accion = dirs.length ? 'Fijar en el lateral' : '';
          if (!accion) d.el.classList.remove('destino');
        } else accion = `${ev.ctrlKey ? 'Copiar' : 'Mover'} a <b>${nombreDe(d.ruta!)}</b>`;
      }
      mostrarFantasma(x, y, `<span>${que}</span>${accion ? `<small>${accion}</small>` : ''}`);
    },
    soltar(x, y, ev) {
      clearTimeout(tPestana);
      pestanaHover = null;
      $$('.arrastrada').forEach((n) => n.classList.remove('arrastrada'));
      const d = destinoEn(x, y);
      if (!valido(sel, d) || !d) return;
      if (d.fijar) {
        const dirs = sel.filter((r) => panel.porRuta(r)?.es_dir);
        fijar(dirs);
        if (dirs.length) aviso(`${dirs.length === 1 ? nombreDe(dirs[0]) : dirs.length + ' carpetas'} fijada${dirs.length === 1 ? '' : 's'} en el lateral`);
        return;
      }
      void panel.soltar(sel, d.ruta!, ev.ctrlKey);
    },
    cancelar() {
      clearTimeout(tPestana);
      pestanaHover = null;
      $$('.arrastrada').forEach((n) => n.classList.remove('arrastrada'));
    },
  });
}

/** Reordenar carpetas fijadas arrastrándolas dentro del lateral. */
export function iniciarArrastreFijado(e: PointerEvent, ruta: string): void {
  seguir(e, {
    inicio() {},
    mover(x, y) {
      limpiar();
      const d = destinoEn(x, y);
      if (d?.fijar && d.ruta !== ruta) d.el.classList.add('destino');
      else if (d?.ruta && d.ruta !== ruta && !d.fijar) d.el.classList.add('destino');
      mostrarFantasma(x, y, `<span>📌 ${nombreDe(ruta)}</span>`);
    },
    soltar(x, y) {
      const d = destinoEn(x, y);
      if (d?.fijar && d.indiceFijado !== undefined) moverFijado(ruta, d.indiceFijado);
    },
    cancelar() {},
  });
}

// ------------------------------------------------------------------ pestañas
type DestinoPestana = { tipo: 'tira'; panel: Panel; indice: number } | { tipo: 'zona'; panel: Panel; lado: Lado | 'centro' } | { tipo: 'ventana' } | null;

function destinoPestana(x: number, y: number, origen: Panel): DestinoPestana {
  if (x < 0 || y < 0 || x > innerWidth || y > innerHeight) return { tipo: 'ventana' };
  const n = document.elementFromPoint(x, y);
  const p = panelDe(n);
  if (!p) return null;
  const tira = n?.closest('.tira');
  if (tira) {
    const ps = $$('.pestana', p.el);
    let indice = ps.length;
    for (const [i, t] of ps.entries()) {
      const r = t.getBoundingClientRect();
      if (x < r.left + r.width / 2) {
        indice = i;
        break;
      }
    }
    return { tipo: 'tira', panel: p, indice };
  }
  const r = p.el.getBoundingClientRect();
  const fx = (x - r.left) / r.width, fy = (y - r.top) / r.height;
  const bordes: [Lado, number][] = [['izquierda', fx], ['derecha', 1 - fx], ['arriba', fy], ['abajo', 1 - fy]];
  const [lado, dist] = bordes.sort((a, b) => a[1] - b[1])[0];
  if (dist < 0.28) return p === origen && p.pestanas.length === 1 ? null : { tipo: 'zona', panel: p, lado };
  return p === origen ? null : { tipo: 'zona', panel: p, lado: 'centro' };
}

function mostrarZona(d: DestinoPestana): void {
  if (!d) return;
  if (d.tipo === 'tira') {
    const ps = $$('.pestana', d.panel.el), m = $('#marcador');
    const ref = ps[d.indice] ?? ps[ps.length - 1];
    if (!ref) return;
    const r = ref.getBoundingClientRect();
    m.classList.remove('oculto');
    m.style.cssText = `left:${(ps[d.indice] ? r.left : r.right) - 2}px;top:${r.top}px;height:${r.height}px`;
  } else if (d.tipo === 'zona') {
    const r = d.panel.el.getBoundingClientRect(), z = $('#zona');
    const m = { izquierda: [0, 0, 0.5, 1], derecha: [0.5, 0, 0.5, 1], arriba: [0, 0, 1, 0.5], abajo: [0, 0.5, 1, 0.5], centro: [0, 0, 1, 1] }[d.lado];
    z.classList.remove('oculto');
    z.style.cssText = `left:${r.left + m[0] * r.width + 6}px;top:${r.top + m[1] * r.height + 6}px;width:${m[2] * r.width - 12}px;height:${m[3] * r.height - 12}px`;
  }
}

/** Saca la pestaña `i` del panel; si el panel queda vacío, lo quita de la disposición. */
function extraer(panel: Panel, i: number) {
  const t = panel.pestanas[i];
  if (panel.pestanas.length === 1) {
    panel.pestanas = [];
    quitar(panel);
    return t;
  }
  return panel.sacarPestana(i);
}

export async function pestanaAVentana(panel: Panel, i: number): Promise<void> {
  const t = panel.pestanas[i];
  if (!nativo) return aviso('Las ventanas nuevas solo están disponibles en la aplicación');
  await api.nuevaVentana(t.ruta);
  // No dejar la ventana vacía: si era la última pestaña del último panel, se queda.
  if (panel.pestanas.length > 1 || paneles().length > 1) extraer(panel, i);
}

export function iniciarArrastrePestana(e: PointerEvent, panel: Panel, i: number): void {
  const t = panel.pestanas[i];
  seguir(e, {
    inicio() {
      $(`.pestana[data-i="${i}"]`, panel.el)?.classList.add('arrastrada');
    },
    mover(x, y) {
      limpiar();
      const d = destinoPestana(x, y, panel);
      mostrarZona(d);
      const txt = !d ? '' : d.tipo === 'ventana' ? 'Abrir en ventana nueva' : d.tipo === 'tira' ? 'Mover aquí' : d.lado === 'centro' ? 'Mover a este panel' : `Dividir: ${d.lado}`;
      mostrarFantasma(Math.min(x, innerWidth - 220), Math.min(y, innerHeight - 60), `<span>📁 ${nombreDe(t.ruta)}</span>${txt ? `<small>${txt}</small>` : ''}`);
    },
    soltar(x, y) {
      $$('.pestana.arrastrada').forEach((n) => n.classList.remove('arrastrada'));
      const d = destinoPestana(x, y, panel);
      if (!d) return;
      if (d.tipo === 'ventana') return void pestanaAVentana(panel, panel.pestanas.indexOf(t));
      const idx = panel.pestanas.indexOf(t);
      if (d.tipo === 'tira') {
        if (d.panel === panel) {
          // Reordenar dentro del mismo panel.
          const dest = d.indice > idx ? d.indice - 1 : d.indice;
          if (dest === idx) return;
          panel.pestanas.splice(idx, 1);
          panel.pestanas.splice(dest, 0, t);
          panel.activa = dest;
          panel.pintarPestanas();
          return;
        }
        extraer(panel, idx);
        void d.panel.insertarPestana(t, Math.min(d.indice, d.panel.pestanas.length));
        return;
      }
      if (d.lado === 'centro') {
        extraer(panel, idx);
        void d.panel.insertarPestana(t);
        return;
      }
      extraer(panel, idx);
      const nuevo = new Panel([]);
      nuevo.pestanas = [t];
      dividir(d.panel, d.lado, nuevo);
      void nuevo.activarPestana(0, false);
    },
    cancelar() {
      $$('.pestana.arrastrada').forEach((n) => n.classList.remove('arrastrada'));
    },
  });
}

// ------------------------------------------------------------------ archivos desde otras apps
/** Recibe archivos soltados desde el Explorador u otras aplicaciones (evento nativo de Tauri). */
export async function iniciarArrastreExterno(): Promise<void> {
  if (!nativo) return;
  const { getCurrentWebview } = await import('@tauri-apps/api/webview');
  let rutas: string[] = [];
  const aLogico = (p: { x: number; y: number }) => ({ x: p.x / devicePixelRatio, y: p.y / devicePixelRatio });
  // Igual que el Explorador: en la misma unidad se mueve, entre unidades se copia.
  const copiar = (destino: string) => rutas.some((r) => raizDe(r) !== raizDe(destino));
  await getCurrentWebview().onDragDropEvent((ev) => {
    const p = ev.payload;
    if (p.type === 'enter') rutas = p.paths;
    if (p.type === 'leave') {
      limpiar();
      fantasma().classList.add('oculto');
      return;
    }
    if (p.type !== 'over' && p.type !== 'drop' && p.type !== 'enter') return;
    const { x, y } = aLogico(p.position);
    limpiar();
    const d = destinoEn(x, y);
    const ok = rutas.length > 0 && valido(rutas, d) && !d?.fijar;
    if (p.type === 'drop') {
      fantasma().classList.add('oculto');
      if (ok && d?.ruta) {
        const panel = d.panel ?? estado.activo ?? paneles()[0];
        void panel.soltar(rutas, d.ruta, copiar(d.ruta));
      } else if (d?.fijar) fijar(rutas);
      rutas = [];
      return;
    }
    if (ok && d) d.el.classList.add('destino');
    else if (d?.fijar) d.el.classList.add('destino');
    const accion = ok && d?.ruta ? `${copiar(d.ruta) ? 'Copiar' : 'Mover'} a <b>${nombreDe(d.ruta)}</b>` : d?.fijar ? 'Fijar en el lateral' : '';
    mostrarFantasma(x, y, `<span>📥 ${rutas.length === 1 ? nombreDe(rutas[0]) : rutas.length + ' elementos'}</span>${accion ? `<small>${accion}</small>` : ''}`);
  });
}

export const crearCapasArrastre = (): void => {
  document.body.append(Object.assign(el('div', 'fantasma oculto'), { id: 'fantasma' }), Object.assign(el('div', 'zona-soltar oculto'), { id: 'zona' }), Object.assign(el('div', 'marcador oculto'), { id: 'marcador' }));
};

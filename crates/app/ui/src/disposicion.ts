// Disposición de paneles en árbol: cada división reparte el espacio entre dos hijos,
// en fila (izquierda/derecha) o en columna (arriba/abajo), con separadores redimensionables.
import { activar, bus, estado } from './estado';
import { Panel } from './panel';
import { $, el } from './util';

export type Lado = 'izquierda' | 'derecha' | 'arriba' | 'abajo';
type Hoja = { tipo: 'panel'; panel: Panel };
type Division = { tipo: 'division'; dir: 'fila' | 'columna'; ratio: number; a: Nodo; b: Nodo };
type Nodo = Hoja | Division;

/** Forma serializable para guardar la disposición entre sesiones. */
type Guardado = { p: string[]; a: number } | { d: 'fila' | 'columna'; r: number; a: Guardado; b: Guardado };

let raiz: Nodo | null = null;

export function paneles(): Panel[] {
  const v: Panel[] = [];
  const rec = (n: Nodo | null) => {
    if (!n) return;
    if (n.tipo === 'panel') v.push(n.panel);
    else (rec(n.a), rec(n.b));
  };
  rec(raiz);
  return v;
}

function buscarHoja(p: Panel, n: Nodo | null = raiz, padre: Division | null = null): { hoja: Hoja; padre: Division | null } | null {
  if (!n) return null;
  if (n.tipo === 'panel') return n.panel === p ? { hoja: n, padre } : null;
  return buscarHoja(p, n.a, n) ?? buscarHoja(p, n.b, n);
}

export function iniciar(rutas: string[]): Panel {
  const p = new Panel(rutas);
  raiz = { tipo: 'panel', panel: p };
  pintar();
  return p;
}

/** Inserta `nuevo` al lado indicado de `objetivo`, partiendo su espacio por la mitad. */
export function dividir(objetivo: Panel, lado: Lado, nuevo: Panel): void {
  const r = buscarHoja(objetivo);
  if (!r) return;
  const hojaNueva: Hoja = { tipo: 'panel', panel: nuevo };
  const copia: Hoja = { tipo: 'panel', panel: objetivo };
  const antes = lado === 'izquierda' || lado === 'arriba';
  const div: Division = { tipo: 'division', dir: lado === 'izquierda' || lado === 'derecha' ? 'fila' : 'columna', ratio: 0.5, a: antes ? hojaNueva : copia, b: antes ? copia : hojaNueva };
  // La hoja se convierte en división en el mismo sitio del árbol.
  Object.assign(r.hoja, div);
  delete (r.hoja as Partial<Hoja>).panel;
  pintar();
  activar(nuevo);
}

/** Quita un panel; su hermano ocupa el lugar de la división. */
export function quitar(p: Panel): void {
  const r = buscarHoja(p);
  if (!r) return;
  if (!r.padre) return; // es el único panel
  const hermano = r.padre.a === r.hoja ? r.padre.b : r.padre.a;
  for (const k of Object.keys(r.padre)) delete (r.padre as Record<string, unknown>)[k];
  Object.assign(r.padre, hermano);
  p.destruir();
  pintar();
  if (estado.activo === p) activar(paneles()[0]);
}

export function pintar(): void {
  const cont = $('#paneles');
  const construir = (n: Nodo): HTMLElement => {
    if (n.tipo === 'panel') return n.panel.el;
    const d = el('div', `division ${n.dir === 'fila' ? 'horiz' : 'vert'}`);
    const a = el('div', 'hijo'), b = el('div', 'hijo'), s = el('div', 'separador');
    a.style.flex = `${n.ratio} 1 0`;
    b.style.flex = `${1 - n.ratio} 1 0`;
    a.append(construir(n.a));
    b.append(construir(n.b));
    d.append(a, s, b);
    separador(s, d, n, a, b);
    return d;
  };
  // Los paneles se mueven (no se recrean): conservan su estado, scroll y escuchas.
  const nuevo = raiz ? construir(raiz) : el('div');
  cont.replaceChildren(nuevo);
  const varios = paneles().length > 1;
  cont.classList.toggle('dividido', varios);
  paneles().forEach((p) => p.el.classList.toggle('enfocado', varios && p === estado.activo));
  bus.emit('disposicion', null);
}

function separador(s: HTMLElement, cont: HTMLElement, n: Division, a: HTMLElement, b: HTMLElement): void {
  s.onpointerdown = (e) => {
    e.preventDefault();
    s.setPointerCapture(e.pointerId);
    s.classList.add('activo');
    const r = cont.getBoundingClientRect();
    const mover = (ev: PointerEvent) => {
      const v = n.dir === 'fila' ? (ev.clientX - r.left) / r.width : (ev.clientY - r.top) / r.height;
      n.ratio = Math.min(0.85, Math.max(0.15, v));
      a.style.flex = `${n.ratio} 1 0`;
      b.style.flex = `${1 - n.ratio} 1 0`;
    };
    const fin = () => {
      s.classList.remove('activo');
      s.removeEventListener('pointermove', mover);
      bus.emit('disposicion', null);
    };
    s.addEventListener('pointermove', mover);
    s.addEventListener('pointerup', fin, { once: true });
    s.addEventListener('lostpointercapture', fin, { once: true });
  };
  s.ondblclick = () => {
    n.ratio = 0.5;
    a.style.flex = b.style.flex = '0.5 1 0';
    bus.emit('disposicion', null);
  };
}

/** Pestañas, paneles y proporciones actuales en JSON (también para los espacios de trabajo). */
export function serializar(): string {
  const ser = (n: Nodo): Guardado => (n.tipo === 'panel' ? { p: n.panel.pestanas.map((t) => t.ruta), a: n.panel.activa } : { d: n.dir, r: n.ratio, a: ser(n.a), b: ser(n.b) });
  return raiz ? JSON.stringify(ser(raiz)) : 'null';
}

export function guardar(): void {
  if (!estado.principal || !raiz) return;
  localStorage.setItem('disposicion', serializar());
}

/** Sustituye la disposición por la de `json`. Devuelve false si no es válida (y no cambia nada). */
export function cargar(json: string | null): boolean {
  let g: Guardado | null = null;
  try {
    g = JSON.parse(json ?? 'null');
  } catch {
    return false;
  }
  if (!g || typeof g !== 'object') return false;
  const des = (x: Guardado): Nodo | null => {
    if ('p' in x) return Array.isArray(x.p) && x.p.length ? { tipo: 'panel', panel: new Panel(x.p.map(String), Number(x.a) || 0) } : null;
    if (!x.a || !x.b) return null;
    const a = des(x.a), b = des(x.b);
    if (!a || !b) return a ?? b;
    return { tipo: 'division', dir: x.d === 'columna' ? 'columna' : 'fila', ratio: Math.min(0.85, Math.max(0.15, Number(x.r) || 0.5)), a, b };
  };
  const nuevo = des(g);
  if (!nuevo) return false;
  const anteriores = paneles();
  raiz = nuevo;
  pintar();
  anteriores.forEach((p) => p.destruir());
  return true;
}

/** Abre un espacio de trabajo guardado: carga la disposición y los paneles. */
export async function abrirDisposicion(json: string): Promise<boolean> {
  if (!cargar(json)) return false;
  for (const p of paneles()) await p.activarPestana(p.activa, false);
  activar(paneles()[0]);
  paneles()[0].enfocarLista();
  return true;
}

/** Restaura la disposición de la última sesión. Devuelve false si no había nada válido. */
export function restaurar(): boolean {
  return cargar(localStorage.getItem('disposicion'));
}

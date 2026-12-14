// Lista virtualizada: solo existen en el DOM las filas visibles (más un margen),
// así una carpeta con decenas de miles de archivos se desplaza con fluidez.
import type { Entrada, Vista } from './tipos';
import { el } from './util';

const MARGEN = 6;
const CELDA_MIN = 124;
const CELDA_ALTO = 148;
const GALERIA_MIN = 190;
const GALERIA_ALTO = 196;

/** Grupo de elementos consecutivos con un título (agrupar por tipo, fecha o tamaño). */
export interface Grupo {
  inicio: number;
  n: number;
  titulo: string;
}

export interface Plantilla {
  crear(e: Entrada, i: number): HTMLElement;
  actualizar(nodo: HTMLElement, e: Entrada): void;
}

export class ListaVirtual {
  readonly lienzo = el('div', 'lienzo');
  private items: Entrada[] = [];
  private vivos = new Map<string, HTMLElement>();
  /** Datos con los que se pintó cada fila viva, para rehacerla si cambian al recargar. */
  private pintadas = new Map<string, Entrada>();
  /** Sin agrupar hay un único grupo sin título. */
  private grupos: Grupo[] = [];
  private cabeceras = new Map<string, HTMLElement>();
  /** Fila (visual) donde empieza cada grupo, contando su cabecera. */
  private filaGrupo: number[] = [];
  private raf = 0;
  private animarHasta = 0;
  private altoFila = 34;
  vista: Vista = 'lista';
  cols = 1;

  constructor(readonly cont: HTMLElement, private plantilla: Plantilla) {
    cont.append(this.lienzo);
    cont.addEventListener('scroll', () => this.programar(), { passive: true });
    new ResizeObserver(() => this.programar()).observe(cont);
  }

  get longitud(): number {
    return this.items.length;
  }
  get(i: number): Entrada | undefined {
    return this.items[i];
  }

  fijar(items: Entrada[], { animar = false, vista = this.vista, grupos }: { animar?: boolean; vista?: Vista; grupos?: Grupo[] } = {}): void {
    this.items = items;
    this.grupos = grupos?.length ? grupos : [{ inicio: 0, n: items.length, titulo: '' }];
    if (vista !== this.vista || animar) {
      this.vista = vista;
      this.vivos.forEach((n) => n.remove());
      this.vivos.clear();
      this.pintadas.clear();
    }
    this.cabeceras.forEach((n) => n.remove());
    this.cabeceras.clear();
    this.cont.classList.toggle('cuadricula', vista !== 'lista');
    this.cont.classList.toggle('galeria', vista === 'galeria');
    this.cont.classList.toggle('lista', vista === 'lista');
    if (animar) this.animarHasta = performance.now() + 350;
    this.pintar();
  }

  /** Vuelve a pintar las filas visibles con los datos actuales (p. ej. tras cambiar la selección). */
  refrescar(): void {
    for (const [ruta, n] of this.vivos) {
      const e = this.items[Number(n.dataset.i)];
      if (e && e.ruta === ruta) this.plantilla.actualizar(n, e);
    }
  }

  nodo(ruta: string): HTMLElement | undefined {
    return this.vivos.get(ruta);
  }

  programar(): void {
    if (!this.raf) this.raf = requestAnimationFrame(() => this.pintar());
  }

  private medir(): { alto: number; ancho: number } {
    const ancho = this.cont.clientWidth - 8;
    if (this.vista === 'lista') {
      this.cols = 1;
      this.altoFila = parseFloat(getComputedStyle(this.cont).getPropertyValue('--fila')) || 34;
      return { alto: this.altoFila, ancho };
    }
    const [min, alto] = this.vista === 'galeria' ? [GALERIA_MIN, GALERIA_ALTO] : [CELDA_MIN, CELDA_ALTO];
    this.cols = Math.max(1, Math.floor(ancho / min));
    return { alto, ancho: ancho / this.cols };
  }

  /** Calcula en qué fila visual empieza cada grupo. Devuelve el total de filas. */
  private maquetar(): number {
    const con = this.conCabeceras;
    let fila = 0;
    this.filaGrupo = this.grupos.map((g) => {
      const f = fila;
      fila += (con ? 1 : 0) + Math.ceil(g.n / this.cols);
      return f;
    });
    return fila;
  }

  private get conCabeceras(): boolean {
    return this.grupos.length > 1 || this.grupos[0]?.titulo !== '';
  }

  /** Fila y columna visuales del elemento `i`. */
  private posicion(i: number): { fila: number; col: number } {
    let g = this.grupos.length - 1;
    while (g > 0 && this.grupos[g].inicio > i) g--;
    const j = i - this.grupos[g].inicio;
    return { fila: this.filaGrupo[g] + (this.conCabeceras ? 1 : 0) + Math.floor(j / this.cols), col: j % this.cols };
  }

  pintar(): void {
    this.raf = 0;
    const { alto, ancho } = this.medir();
    const filas = this.maquetar();
    this.lienzo.style.height = `${filas * alto}px`;
    const top = this.cont.scrollTop, h = this.cont.clientHeight;
    const filaDesde = Math.max(0, Math.floor(top / alto) - MARGEN), filaHasta = Math.ceil((top + h) / alto) + MARGEN;
    const visibles = new Set<string>();
    const cabVisibles = new Set<string>();
    const animar = performance.now() < this.animarHasta;
    const filaVisible = Math.floor(top / alto);
    const cab = this.conCabeceras ? 1 : 0;
    this.grupos.forEach((g, gi) => {
      const f0 = this.filaGrupo[gi];
      if (cab && f0 >= filaDesde && f0 < filaHasta) {
        const clave = `${gi}:${g.titulo}`;
        cabVisibles.add(clave);
        let c = this.cabeceras.get(clave);
        if (!c) {
          c = el('div', 'grupo');
          c.textContent = `${g.titulo} · ${g.n.toLocaleString('es')}`;
          this.cabeceras.set(clave, c);
          this.lienzo.append(c);
        }
        c.style.transform = `translate(0, ${f0 * alto}px)`;
        c.style.height = `${alto}px`;
      }
      // Elementos del grupo cuyas filas caen en la ventana visible.
      const primera = Math.max(0, filaDesde - f0 - cab), ultima = filaHasta - f0 - cab;
      const desde = g.inicio + primera * this.cols, hasta = Math.min(g.inicio + g.n, g.inicio + ultima * this.cols);
      for (let i = desde; i < hasta; i++) {
        const e = this.items[i];
        visibles.add(e.ruta);
        let n = this.vivos.get(e.ruta);
        const previa = this.pintadas.get(e.ruta);
        if (n && previa !== e && previa && cambiada(previa, e)) {
          n.remove();
          n = undefined;
        }
        const j = i - g.inicio, fila = f0 + cab + Math.floor(j / this.cols), col = j % this.cols;
        if (!n) {
          n = this.plantilla.crear(e, i);
          if (animar) {
            n.classList.add('entra');
            n.style.animationDelay = `${Math.min(Math.max(fila - filaVisible, 0) * this.cols + col, 30) * 12}ms`;
          }
          this.vivos.set(e.ruta, n);
          this.lienzo.append(n);
        }
        this.pintadas.set(e.ruta, e);
        n.dataset.i = String(i);
        n.style.transform = `translate(${col * ancho}px, ${fila * alto}px)`;
        if (this.vista !== 'lista') n.style.width = `${ancho}px`;
      }
    });
    for (const [ruta, n] of this.vivos) {
      if (!visibles.has(ruta)) {
        n.remove();
        this.vivos.delete(ruta);
        this.pintadas.delete(ruta);
      }
    }
    for (const [clave, c] of this.cabeceras) {
      if (!cabVisibles.has(clave)) {
        c.remove();
        this.cabeceras.delete(clave);
      }
    }
  }

  /**
   * Índices de los elementos cuya celda toca el rectángulo dado (coordenadas del lienzo).
   * Se calcula con la maqueta, no con el DOM, para incluir también las filas que no están pintadas.
   */
  enRectangulo(x0: number, y0: number, x1: number, y1: number): number[] {
    const { alto, ancho } = this.medir();
    this.maquetar();
    const cab = this.conCabeceras ? 1 : 0;
    const fA = Math.floor(Math.max(0, y0) / alto), fB = Math.floor(Math.max(0, y1) / alto);
    // En la lista cada fila ocupa todo el ancho: basta con tocarla en vertical.
    const cA = this.vista === 'lista' ? 0 : Math.floor(Math.max(0, x0) / ancho);
    const cB = this.vista === 'lista' ? 0 : Math.min(this.cols - 1, Math.floor(Math.max(0, x1) / ancho));
    const r: number[] = [];
    this.grupos.forEach((g, gi) => {
      const f0 = this.filaGrupo[gi] + cab, filas = Math.ceil(g.n / this.cols);
      for (let f = Math.max(fA, f0); f <= Math.min(fB, f0 + filas - 1); f++)
        for (let c = cA; c <= cB; c++) {
          const i = g.inicio + (f - f0) * this.cols + c;
          if (i < g.inicio + g.n) r.push(i);
        }
    });
    return r;
  }

  /** Desplaza lo justo para que el elemento `i` quede visible. */
  asegurarVisible(i: number): void {
    const { alto } = this.medir();
    this.maquetar();
    const y = this.posicion(i).fila * alto;
    if (y < this.cont.scrollTop) this.cont.scrollTop = y;
    else if (y + alto > this.cont.scrollTop + this.cont.clientHeight) this.cont.scrollTop = y + alto - this.cont.clientHeight;
  }
}

/** ¿Cambió algo visible de un elemento entre dos lecturas de la misma carpeta? */
function cambiada(a: Entrada, b: Entrada): boolean {
  return a.modificado !== b.modificado || a.tamano !== b.tamano || a.nombre !== b.nombre || a.tipo !== b.tipo;
}

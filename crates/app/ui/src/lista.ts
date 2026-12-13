// Lista virtualizada: solo existen en el DOM las filas visibles (más un margen),
// así una carpeta con decenas de miles de archivos se desplaza con fluidez.
import type { Entrada, Vista } from './tipos';
import { el } from './util';

const MARGEN = 6;
const CELDA_MIN = 124;
const CELDA_ALTO = 148;

export interface Plantilla {
  crear(e: Entrada, i: number): HTMLElement;
  actualizar(nodo: HTMLElement, e: Entrada): void;
}

export class ListaVirtual {
  readonly lienzo = el('div', 'lienzo');
  private items: Entrada[] = [];
  private vivos = new Map<string, HTMLElement>();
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

  fijar(items: Entrada[], { animar = false, vista = this.vista }: { animar?: boolean; vista?: Vista } = {}): void {
    this.items = items;
    if (vista !== this.vista || animar) {
      this.vista = vista;
      this.vivos.forEach((n) => n.remove());
      this.vivos.clear();
    }
    this.cont.classList.toggle('cuadricula', vista === 'cuadricula');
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
    this.cols = Math.max(1, Math.floor(ancho / CELDA_MIN));
    return { alto: CELDA_ALTO, ancho: ancho / this.cols };
  }

  pintar(): void {
    this.raf = 0;
    const { alto, ancho } = this.medir();
    const filas = Math.ceil(this.items.length / this.cols);
    this.lienzo.style.height = `${filas * alto}px`;
    const top = this.cont.scrollTop, h = this.cont.clientHeight;
    const desde = Math.max(0, Math.floor(top / alto) - MARGEN) * this.cols;
    const hasta = Math.min(this.items.length, (Math.ceil((top + h) / alto) + MARGEN) * this.cols);
    const visibles = new Set<string>();
    const animar = performance.now() < this.animarHasta;
    const primeraVisible = Math.floor(top / alto) * this.cols;
    for (let i = desde; i < hasta; i++) {
      const e = this.items[i];
      visibles.add(e.ruta);
      let n = this.vivos.get(e.ruta);
      if (!n) {
        n = this.plantilla.crear(e, i);
        if (animar) {
          n.classList.add('entra');
          n.style.animationDelay = `${Math.min(Math.max(i - primeraVisible, 0), 30) * 12}ms`;
        }
        this.vivos.set(e.ruta, n);
        this.lienzo.append(n);
      }
      n.dataset.i = String(i);
      const fila = Math.floor(i / this.cols), col = i % this.cols;
      n.style.transform = `translate(${col * ancho}px, ${fila * alto}px)`;
      if (this.vista === 'cuadricula') n.style.width = `${ancho}px`;
    }
    for (const [ruta, n] of this.vivos) {
      if (!visibles.has(ruta)) {
        n.remove();
        this.vivos.delete(ruta);
      }
    }
  }

  /** Desplaza lo justo para que el elemento `i` quede visible. */
  asegurarVisible(i: number): void {
    const { alto } = this.medir();
    const y = Math.floor(i / this.cols) * alto;
    if (y < this.cont.scrollTop) this.cont.scrollTop = y;
    else if (y + alto > this.cont.scrollTop + this.cont.clientHeight) this.cont.scrollTop = y + alto - this.cont.clientHeight;
  }
}

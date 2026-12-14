// Selección con el ratón: arrastrar desde un espacio libre dibuja un rectángulo y selecciona
// todo lo que toca, como en el Explorador de Windows.
//  - Sin teclas, reemplaza la selección. Con Shift, la amplía. Con Ctrl, invierte lo que toca.
//  - Si el puntero se acerca al borde de arriba o de abajo, la lista se desplaza sola.
//  - Esc cancela y deja la selección como estaba.
import { el } from './util';

const UMBRAL = 5;
const BORDE = 36;
const VELOCIDAD = 18;

export interface DestinoLazo {
  /** Contenedor con desplazamiento. */
  cont: HTMLElement;
  /** Lienzo donde están las filas (sus coordenadas son las del rectángulo). */
  lienzo: HTMLElement;
  enRectangulo(x0: number, y0: number, x1: number, y1: number): number[];
  rutaDe(i: number): string | undefined;
  seleccionActual(): Set<string>;
  seleccionar(rutas: string[], ancla?: string): void;
  /** Se llama solo si hubo arrastre, para que el clic que sigue no borre la selección. */
  alTerminar(): void;
}

export function iniciarLazo(e: PointerEvent, d: DestinoLazo): void {
  const modo = e.ctrlKey || e.metaKey ? 'invertir' : e.shiftKey ? 'sumar' : 'reemplazar';
  const base = new Set(d.seleccionActual());
  const enLienzo = (x: number, y: number) => {
    const r = d.lienzo.getBoundingClientRect();
    return { x: x - r.left, y: y - r.top };
  };
  const inicio = enLienzo(e.clientX, e.clientY);
  const x0 = e.clientX, y0 = e.clientY, id = e.pointerId;
  let px = e.clientX, py = e.clientY;
  let activo = false;
  let caja: HTMLElement | null = null;
  let raf = 0, giro = 0;
  let ultima = '';

  const actualizar = () => {
    raf = 0;
    const p = enLienzo(px, py);
    const x1 = Math.min(inicio.x, p.x), y1 = Math.min(inicio.y, p.y), x2 = Math.max(inicio.x, p.x), y2 = Math.max(inicio.y, p.y);
    if (caja) Object.assign(caja.style, { transform: `translate(${x1}px, ${y1}px)`, width: `${x2 - x1}px`, height: `${y2 - y1}px` });
    const tocados = d.enRectangulo(x1, y1, x2, y2).map((i) => d.rutaDe(i)).filter((r): r is string => !!r);
    let sel: Set<string>;
    if (modo === 'reemplazar') sel = new Set(tocados);
    else if (modo === 'sumar') sel = new Set([...base, ...tocados]);
    else {
      sel = new Set(base);
      for (const r of tocados) (base.has(r) ? sel.delete(r) : sel.add(r));
    }
    // Repintar solo si cambió algo: seleccionar() avisa a la vista previa y a la barra de estado.
    const clave = [...sel].join('\n');
    if (clave === ultima) return;
    ultima = clave;
    d.seleccionar([...sel], tocados.at(-1));
  };
  const programar = () => {
    if (!raf) raf = requestAnimationFrame(actualizar);
  };

  // Desplazamiento automático mientras el puntero está cerca de un borde (o fuera de la lista).
  const desplazar = () => {
    giro = 0;
    if (!activo) return;
    const r = d.cont.getBoundingClientRect();
    const dy = py < r.top + BORDE ? -(r.top + BORDE - py) : py > r.bottom - BORDE ? py - (r.bottom - BORDE) : 0;
    if (dy) {
      const antes = d.cont.scrollTop;
      d.cont.scrollTop += Math.sign(dy) * Math.min(VELOCIDAD * 3, Math.ceil(Math.abs(dy) / BORDE * VELOCIDAD));
      if (d.cont.scrollTop !== antes) programar();
    }
    giro = requestAnimationFrame(desplazar);
  };

  const mover = (ev: PointerEvent) => {
    px = ev.clientX;
    py = ev.clientY;
    if (!activo) {
      if (Math.hypot(px - x0, py - y0) < UMBRAL) return;
      activo = true;
      try { d.cont.setPointerCapture(id); } catch { /* el puntero pudo soltarse ya */ }
      caja = el('div', 'lazo');
      d.lienzo.append(caja);
      document.body.classList.add('con-lazo');
      giro = requestAnimationFrame(desplazar);
    }
    programar();
  };
  const fin = (cancelado: boolean) => {
    window.removeEventListener('pointermove', mover);
    window.removeEventListener('pointerup', alSoltar);
    window.removeEventListener('pointercancel', alCancelar);
    window.removeEventListener('keydown', tecla, true);
    if (!activo) return;
    cancelAnimationFrame(raf);
    cancelAnimationFrame(giro);
    if (cancelado) d.seleccionar([...base]);
    else actualizar();
    caja?.remove();
    document.body.classList.remove('con-lazo');
    d.alTerminar();
  };
  const alSoltar = () => fin(false);
  const alCancelar = () => fin(true);
  const tecla = (ev: KeyboardEvent) => {
    if (ev.key !== 'Escape' || !activo) return;
    ev.stopPropagation();
    ev.preventDefault();
    fin(true);
  };
  window.addEventListener('pointermove', mover);
  window.addEventListener('pointerup', alSoltar);
  window.addEventListener('pointercancel', alCancelar);
  window.addEventListener('keydown', tecla, true);
}

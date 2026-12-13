// Algoritmo «squarified» (Bruls, Huizing y van Wijk, 2000): reparte un rectángulo en rectángulos con
// área proporcional a cada valor y proporciones lo más cercanas posible a un cuadrado.

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Peor proporción (lado largo / lado corto) de una fila de áreas apoyada en un lado de longitud `lado`. */
function peor(fila: number[], lado: number): number {
  let suma = 0, max = 0, min = Infinity;
  for (const a of fila) {
    suma += a;
    if (a > max) max = a;
    if (a < min) min = a;
  }
  const l2 = lado * lado, s2 = suma * suma;
  return Math.max((l2 * max) / s2, s2 / (l2 * min));
}

/** `valores` debe venir ordenado de mayor a menor. Devuelve un rectángulo por valor, en el mismo orden. */
export function squarify(valores: number[], r: Rect): Rect[] {
  const total = valores.reduce((a, b) => a + Math.max(b, 0), 0);
  let { x, y, w, h } = r;
  if (!total || w <= 0 || h <= 0) return valores.map(() => ({ x, y, w: 0, h: 0 }));
  const areas = valores.map((v) => (Math.max(v, 0) * w * h) / total);
  const out: Rect[] = [];
  let i = 0;
  while (i < areas.length) {
    // Los valores 0 no ocupan sitio.
    if (areas[i] <= 0) {
      out.push({ x, y, w: 0, h: 0 });
      i++;
      continue;
    }
    const lado = Math.min(w, h);
    const fila = [areas[i]];
    let p = peor(fila, lado), j = i + 1;
    while (j < areas.length && areas[j] > 0) {
      fila.push(areas[j]);
      const q = peor(fila, lado);
      if (q > p) {
        fila.pop();
        break;
      }
      p = q;
      j++;
    }
    const suma = fila.reduce((a, b) => a + b, 0);
    const grosor = suma / lado;
    let desp = 0;
    for (const a of fila) {
      const largo = a / grosor;
      out.push(w >= h ? { x, y: y + desp, w: grosor, h: largo } : { x: x + desp, y, w: largo, h: grosor });
      desp += largo;
    }
    if (w >= h) {
      x += grosor;
      w -= grosor;
    } else {
      y += grosor;
      h -= grosor;
    }
    i = j;
  }
  return out;
}

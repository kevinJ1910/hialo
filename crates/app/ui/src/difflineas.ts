// Diff por líneas (LCS) para comparar una versión guardada con el archivo actual. Recorta lo común
// al principio y al final y, si lo que queda es enorme, lo muestra como reemplazo completo.
export type LineaDiff = { tipo: ' ' | '+' | '-'; texto: string };

const MAX_CELDAS = 4_000_000;

export function diffLineas(antes: string, despues: string): LineaDiff[] {
  const a = antes.split('\n'), b = despues.split('\n');
  let i = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++;
  let j = 0;
  while (j < a.length - i && j < b.length - i && a[a.length - 1 - j] === b[b.length - 1 - j]) j++;
  const inicio = a.slice(0, i).map((t) => ({ tipo: ' ' as const, texto: t }));
  const fin = a.slice(a.length - j).map((t) => ({ tipo: ' ' as const, texto: t }));
  const x = a.slice(i, a.length - j), y = b.slice(i, b.length - j);
  let medio: LineaDiff[];
  if (x.length * y.length > MAX_CELDAS) {
    medio = [...x.map((t) => ({ tipo: '-' as const, texto: t })), ...y.map((t) => ({ tipo: '+' as const, texto: t }))];
  } else {
    // Tabla LCS de abajo arriba; luego se recorre de arriba abajo.
    const n = x.length, m = y.length, w = m + 1;
    const t = new Uint32Array((n + 1) * w);
    for (let p = n - 1; p >= 0; p--) for (let q = m - 1; q >= 0; q--) t[p * w + q] = x[p] === y[q] ? t[(p + 1) * w + q + 1] + 1 : Math.max(t[(p + 1) * w + q], t[p * w + q + 1]);
    medio = [];
    let p = 0, q = 0;
    while (p < n && q < m) {
      if (x[p] === y[q]) (medio.push({ tipo: ' ', texto: x[p] }), p++, q++);
      else if (t[(p + 1) * w + q] >= t[p * w + q + 1]) medio.push({ tipo: '-', texto: x[p++] });
      else medio.push({ tipo: '+', texto: y[q++] });
    }
    while (p < n) medio.push({ tipo: '-', texto: x[p++] });
    while (q < m) medio.push({ tipo: '+', texto: y[q++] });
  }
  return [...inicio, ...medio, ...fin];
}

/** Deja solo los cambios con `contexto` líneas alrededor; los tramos iguales largos se resumen. */
export function conContexto(l: LineaDiff[], contexto = 3): (LineaDiff | { tipo: '…'; texto: string })[] {
  const cerca = new Uint8Array(l.length);
  l.forEach((x, k) => {
    if (x.tipo !== ' ') for (let d = Math.max(0, k - contexto); d <= Math.min(l.length - 1, k + contexto); d++) cerca[d] = 1;
  });
  const r: (LineaDiff | { tipo: '…'; texto: string })[] = [];
  let saltadas = 0;
  l.forEach((x, k) => {
    if (cerca[k]) {
      if (saltadas) r.push({ tipo: '…', texto: `${saltadas} líneas iguales` });
      saltadas = 0;
      r.push(x);
    } else saltadas++;
  });
  if (saltadas) r.push({ tipo: '…', texto: `${saltadas} líneas iguales` });
  return r;
}

// Agrupar el contenido de una carpeta por tipo, fecha o tamaño. Se hace sobre la lista ya ordenada
// por Rust con un orden estable, así dentro de cada grupo se respeta el orden elegido.
import type { Grupo } from './lista';
import type { Entrada } from './tipos';
import { NOMBRE_TIPO } from './util';

export type Agrupar = 'nada' | 'tipo' | 'fecha' | 'tamano';

export const AGRUPACIONES: [Agrupar, string][] = [['nada', 'Sin grupos'], ['tipo', 'Tipo'], ['fecha', 'Fecha'], ['tamano', 'Tamaño']];

const DIA = 86_400_000;
const MB = 1024 * 1024;

/** Devuelve [orden del grupo, título] de una entrada. */
function claveDe(modo: Agrupar, ahora: Date): (e: Entrada) => [number, string] {
  const hoy = new Date(ahora.toDateString()).getTime();
  const semana = hoy - ((ahora.getDay() + 6) % 7) * DIA; // lunes
  const mes = new Date(ahora.getFullYear(), ahora.getMonth(), 1).getTime();
  const anio = new Date(ahora.getFullYear(), 0, 1).getTime();
  switch (modo) {
    case 'tipo': {
      const orden = Object.keys(NOMBRE_TIPO);
      return (e) => (e.es_dir ? [-1, 'Carpetas'] : [orden.indexOf(e.tipo), NOMBRE_TIPO[e.tipo]]);
    }
    case 'fecha':
      return (e) => {
        const m = e.modificado;
        if (m >= hoy) return [0, 'Hoy'];
        if (m >= hoy - DIA) return [1, 'Ayer'];
        if (m >= semana) return [2, 'Esta semana'];
        if (m >= mes) return [3, 'Este mes'];
        if (m >= anio) return [4, 'Este año'];
        return [5, 'Hace más tiempo'];
      };
    case 'tamano':
      return (e) => {
        if (e.es_dir) return [-1, 'Carpetas'];
        const t = e.tamano ?? 0;
        if (t === 0) return [0, 'Vacíos'];
        if (t < 100 * 1024) return [1, 'Pequeños (< 100 KB)'];
        if (t < 10 * MB) return [2, 'Medianos (< 10 MB)'];
        if (t < 1024 * MB) return [3, 'Grandes (< 1 GB)'];
        return [4, 'Enormes (≥ 1 GB)'];
      };
    default:
      return () => [0, ''];
  }
}

export function agrupar(entradas: Entrada[], modo: Agrupar, ahora = new Date()): { entradas: Entrada[]; grupos: Grupo[] } {
  if (modo === 'nada' || !entradas.length) return { entradas, grupos: [] };
  const clave = claveDe(modo, ahora);
  const conClave = entradas.map((e, i) => ({ e, i, k: clave(e) }));
  conClave.sort((a, b) => a.k[0] - b.k[0] || a.i - b.i);
  const grupos: Grupo[] = [];
  conClave.forEach(({ k }, i) => {
    const ultimo = grupos[grupos.length - 1];
    if (ultimo && ultimo.titulo === k[1]) ultimo.n++;
    else grupos.push({ inicio: i, n: 1, titulo: k[1] });
  });
  return { entradas: conClave.map((x) => x.e), grupos };
}

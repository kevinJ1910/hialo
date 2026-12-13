// Temas: combinaciones guardadas de base clara u oscura, acento, superficie, redondeo y, si se
// quiere, colores propios. Se pueden exportar e importar como JSON; al importar solo se aceptan
// claves conocidas y colores hexadecimales, así un archivo de tema no puede inyectar CSS.
import { estado, guardarAjustes, type Superficie } from './estado';

export const VARIABLES = ['fondo', 'sup', 'sup2', 'sup3', 'borde', 'texto', 'texto2'] as const;
export type Variable = (typeof VARIABLES)[number];

export interface TemaHialo {
  nombre: string;
  base: 'oscuro' | 'claro';
  acento: string;
  superficie?: Superficie;
  radio?: number;
  colores?: Partial<Record<Variable, string>>;
}

export const TEMAS: TemaHialo[] = [
  { nombre: 'Hialo', base: 'oscuro', acento: '#6c7bff', superficie: 'grafito', radio: 12 },
  { nombre: 'Medianoche', base: 'oscuro', acento: '#3b82f6', superficie: 'medianoche', radio: 12 },
  { nombre: 'Bosque nocturno', base: 'oscuro', acento: '#10b981', superficie: 'bosque', radio: 14 },
  { nombre: 'Ciruela', base: 'oscuro', acento: '#ec4899', superficie: 'ciruela', radio: 16 },
  { nombre: 'Papel', base: 'claro', acento: '#b45309', superficie: 'arena', radio: 8 },
  { nombre: 'Glaciar', base: 'claro', acento: '#0891b2', superficie: 'medianoche', radio: 12 },
  {
    nombre: 'Alto contraste',
    base: 'oscuro',
    acento: '#ffd400',
    radio: 6,
    colores: { fondo: '#000000', sup: '#0b0b0b', sup2: '#171717', sup3: '#262626', borde: '#8a8a8a', texto: '#ffffff', texto2: '#d6d6d6' },
  },
  {
    nombre: 'Tinta',
    base: 'claro',
    acento: '#111827',
    radio: 4,
    colores: { fondo: '#f4f4f2', sup: '#ffffff', sup2: '#f7f7f5', sup3: '#ececea', borde: '#d4d4d0', texto: '#111111', texto2: '#55554f' },
  },
];

const HEX = /^#(?:[0-9a-f]{3}|[0-9a-f]{6})$/i;
const SUPERFICIES: Superficie[] = ['grafito', 'medianoche', 'ciruela', 'bosque', 'arena'];

/** Valida un tema escrito a mano o importado. Lanza un mensaje en español si algo no vale. */
export function validarTema(datos: unknown): TemaHialo {
  if (!datos || typeof datos !== 'object' || Array.isArray(datos)) throw 'El archivo no es un tema de Hialo';
  const d = datos as Record<string, unknown>;
  const nombre = typeof d.nombre === 'string' && d.nombre.trim() ? d.nombre.trim().slice(0, 60) : 'Tema importado';
  if (d.base !== 'oscuro' && d.base !== 'claro') throw '«base» debe ser "oscuro" o "claro"';
  if (typeof d.acento !== 'string' || !HEX.test(d.acento)) throw '«acento» debe ser un color como #6c7bff';
  const t: TemaHialo = { nombre, base: d.base, acento: d.acento };
  if (d.superficie !== undefined) {
    if (!SUPERFICIES.includes(d.superficie as Superficie)) throw `«superficie» debe ser una de: ${SUPERFICIES.join(', ')}`;
    t.superficie = d.superficie as Superficie;
  }
  if (d.radio !== undefined) {
    if (typeof d.radio !== 'number' || !Number.isFinite(d.radio) || d.radio < 0 || d.radio > 20) throw '«radio» debe ser un número de 0 a 20';
    t.radio = Math.round(d.radio);
  }
  if (d.colores !== undefined) {
    if (!d.colores || typeof d.colores !== 'object' || Array.isArray(d.colores)) throw '«colores» debe ser un objeto';
    const c: Partial<Record<Variable, string>> = {};
    for (const [k, v] of Object.entries(d.colores)) {
      if (!VARIABLES.includes(k as Variable)) throw `Color desconocido «${k}». Válidos: ${VARIABLES.join(', ')}`;
      if (typeof v !== 'string' || !HEX.test(v)) throw `«${k}» debe ser un color como #1b1c23`;
      c[k as Variable] = v;
    }
    t.colores = c;
  }
  return t;
}

export function aplicarTema(t: TemaHialo): void {
  const a = estado.ajustes;
  a.tema = t.base;
  a.acento = t.acento;
  if (t.superficie) a.superficie = t.superficie;
  if (t.radio !== undefined) a.radio = t.radio;
  a.colores = t.colores && Object.keys(t.colores).length ? { ...t.colores } : null;
  guardarAjustes();
}

/** El tema actual como JSON, listo para compartir. */
export function exportarTema(nombre = 'Mi tema'): string {
  const a = estado.ajustes;
  const oscuro = a.tema === 'auto' ? matchMedia('(prefers-color-scheme: dark)').matches : a.tema === 'oscuro';
  const t: TemaHialo = { nombre, base: oscuro ? 'oscuro' : 'claro', acento: a.acento, superficie: a.superficie, radio: a.radio };
  if (a.colores) t.colores = a.colores as TemaHialo['colores'];
  return JSON.stringify(t, null, 2);
}

/** Tema actual si coincide con uno predefinido (para marcarlo en los ajustes). */
export function temaActivo(): string | null {
  const a = estado.ajustes;
  const t = TEMAS.find(
    (t) =>
      t.base === a.tema &&
      t.acento === a.acento &&
      (t.superficie ?? a.superficie) === a.superficie &&
      (t.radio ?? a.radio) === a.radio &&
      JSON.stringify(t.colores ?? null) === JSON.stringify(a.colores),
  );
  return t?.nombre ?? null;
}

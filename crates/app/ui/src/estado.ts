// Estado global compartido: ajustes de apariencia, portapapeles, carpetas fijadas y bus de eventos.
import { Bus } from './util';
import type { Panel } from './panel';

export type Tema = 'oscuro' | 'claro' | 'auto';
export type Superficie = 'grafito' | 'medianoche' | 'ciruela' | 'bosque' | 'arena';
export type Densidad = 'compacta' | 'normal' | 'amplia';

export interface Ajustes {
  tema: Tema;
  acento: string;
  superficie: Superficie;
  radio: number;
  densidad: Densidad;
  anim: boolean;
  tamanosCarpetas: boolean;
  miniaturas: boolean;
  ocultos: boolean;
  previa: boolean;
  /** Modo Vim: j/k, gg, yy, dd… en la lista (ver atajos.ts). */
  vim: boolean;
  /** Colores propios de un tema importado (variables CSS validadas, ver temas.ts). */
  colores: Record<string, string> | null;
  /** Buscar una versión nueva de Hialo al arrancar. */
  buscarActualizaciones: boolean;
}

export const PREDETERMINADOS: Ajustes = {
  tema: 'oscuro', acento: '#6c7bff', superficie: 'grafito', radio: 12, densidad: 'normal', anim: true,
  tamanosCarpetas: true, miniaturas: true, ocultos: false, previa: false, vim: false, colores: null,
  buscarActualizaciones: true,
};

const leer = <T>(k: string, def: T): T => {
  try {
    const v = localStorage.getItem(k);
    return v ? (JSON.parse(v) as T) : def;
  } catch {
    return def;
  }
};

export const estado = {
  ajustes: { ...PREDETERMINADOS, ...leer<Partial<Ajustes>>('ajustes', {}) } as Ajustes,
  portapapeles: null as { rutas: string[]; cortar: boolean } | null,
  fijados: leer<string[]>('fijados', []),
  recientes: leer<string[]>('recientes', []),
  activo: null as Panel | null,
  /** true en la ventana principal; las ventanas secundarias no guardan la disposición. */
  principal: !new URLSearchParams(location.search).has('ruta'),
};

export const bus = new Bus<{
  ajustes: Ajustes;
  seleccion: Panel;
  activo: Panel;
  fijados: string[];
  recientes: string[];
  portapapeles: null;
  /** Una operación cambió estas carpetas: los paneles que las muestran deben recargarse. */
  cambios: string[];
  /** Cambió el historial de deshacer/rehacer. */
  historial: null;
  /** Cambiaron pestañas o paneles: guardar la disposición. */
  disposicion: null;
  cerrarPanel: Panel;
  dividir: { panel: Panel; ruta: string };
  aVentana: { panel: Panel; indice: number };
  /** Cambiaron las etiquetas o colecciones (o sus elementos). */
  marcas: null;
  espacios: null;
}>();

export function guardarAjustes(): void {
  localStorage.setItem('ajustes', JSON.stringify(estado.ajustes));
  bus.emit('ajustes', estado.ajustes);
}

export function fijar(rutas: string[]): void {
  const nuevos = rutas.filter((r) => !estado.fijados.includes(r));
  if (!nuevos.length) return;
  estado.fijados = [...estado.fijados, ...nuevos];
  localStorage.setItem('fijados', JSON.stringify(estado.fijados));
  bus.emit('fijados', estado.fijados);
}
export function desfijar(ruta: string): void {
  estado.fijados = estado.fijados.filter((r) => r !== ruta);
  localStorage.setItem('fijados', JSON.stringify(estado.fijados));
  bus.emit('fijados', estado.fijados);
}
export function moverFijado(ruta: string, indice: number): void {
  const v = estado.fijados.filter((r) => r !== ruta);
  v.splice(indice, 0, ruta);
  estado.fijados = v;
  localStorage.setItem('fijados', JSON.stringify(v));
  bus.emit('fijados', v);
}

const MAX_RECIENTES = 8;

/** Anota una carpeta visitada (la más reciente primero, sin duplicados). */
export function anotarReciente(ruta: string): void {
  const v = [ruta, ...estado.recientes.filter((r) => r.toLowerCase() !== ruta.toLowerCase())].slice(0, MAX_RECIENTES);
  if (v.join('|') === estado.recientes.join('|')) return;
  estado.recientes = v;
  localStorage.setItem('recientes', JSON.stringify(v));
  bus.emit('recientes', v);
}

// Otras ventanas de Hialo comparten localStorage: mantener fijados y ajustes sincronizados.
window.addEventListener('storage', (e) => {
  if (e.key === 'recientes') {
    estado.recientes = leer('recientes', []);
    bus.emit('recientes', estado.recientes);
  }
  if (e.key === 'fijados') {
    estado.fijados = leer('fijados', []);
    bus.emit('fijados', estado.fijados);
  } else if (e.key === 'ajustes') {
    estado.ajustes = { ...PREDETERMINADOS, ...leer<Partial<Ajustes>>('ajustes', {}) };
    bus.emit('ajustes', estado.ajustes);
  }
});

export function activar(p: Panel): void {
  if (estado.activo === p) return;
  estado.activo = p;
  bus.emit('activo', p);
}

// Estado compartido de la organización: etiquetas, colecciones y espacios de trabajo.
import { api } from './api';
import { bus } from './estado';
import type { Espacio, Marca } from './tipos';

export const org = {
  marcas: new Map<number, Marca>(),
  espacios: [] as Espacio[],
};

/** Colores sugeridos para etiquetas nuevas (contrastan en tema claro y oscuro). */
export const COLORES = ['#e5484d', '#f76b15', '#ffc53d', '#46a758', '#12a594', '#0090ff', '#3e63dd', '#8e4ec6', '#d6409f', '#8d8d8d'];

export async function refrescarMarcas(): Promise<void> {
  try {
    const v = await api.marcas();
    org.marcas = new Map(v.map((m) => [m.id, m]));
  } catch {
    org.marcas = new Map();
  }
  bus.emit('marcas', null);
}

export async function refrescarEspacios(): Promise<void> {
  try {
    org.espacios = await api.espacios();
  } catch {
    org.espacios = [];
  }
  bus.emit('espacios', null);
}

// Las colecciones y etiquetas se abren como carpetas virtuales con la ruta «marca:<id>».
const PREFIJO = 'marca:';
export const esVirtual = (ruta: string): boolean => ruta.startsWith(PREFIJO);
export const rutaMarca = (id: number): string => `${PREFIJO}${id}`;
export const idDeRuta = (ruta: string): number => Number(ruta.slice(PREFIJO.length));

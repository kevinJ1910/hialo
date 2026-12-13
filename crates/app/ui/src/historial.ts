// Deshacer y rehacer (Ctrl+Z / Ctrl+Y). El historial vive en Rust; aquí solo se pide y se avisa.
import { api } from './api';
import { bus } from './estado';
import type { Historial } from './tipos';
import { aviso } from './ui';

let actual: Historial = { deshacer: null, rehacer: null };

/** Último estado conocido (para los menús). */
export const historial = (): Historial => actual;

export async function refrescarHistorial(): Promise<void> {
  actual = await api.historial().catch(() => actual);
}

async function aplicar(accion: 'deshacer' | 'rehacer'): Promise<void> {
  try {
    const r = await (accion === 'deshacer' ? api.deshacer() : api.rehacer());
    aviso(`${accion === 'deshacer' ? 'Deshecho' : 'Rehecho'}: ${r.descripcion}`);
    bus.emit('cambios', r.carpetas);
  } catch (e) {
    aviso(String(e), true);
  }
  await refrescarHistorial();
}

export const deshacer = (): Promise<void> => aplicar('deshacer');
export const rehacer = (): Promise<void> => aplicar('rehacer');

bus.on('historial', () => void refrescarHistorial());

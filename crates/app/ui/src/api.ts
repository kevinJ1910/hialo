// Puente tipado con el núcleo en Rust. Fuera de Tauri (navegador) usa una simulación en memoria.
import type { Acceso, Consulta, Entrada, Listado, ProgresoBusqueda, TamanoCarpeta, Unidad } from './tipos';
import * as tauri from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { simulacion } from './mock';

export const nativo = '__TAURI_INTERNALS__' in window;

function llamar<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return nativo ? tauri.invoke<T>(cmd, args) : (simulacion.invocar(cmd, args ?? {}) as Promise<T>);
}

export const api = {
  consultar: (consulta: Consulta) => llamar<Listado>('consultar', { consulta }),
  calcularTamanos: (canal: string, rutas: string[]) => llamar<void>('calcular_tamanos', { canal, rutas }),
  cancelarTamanos: (canal: string) => llamar<void>('cancelar_tamanos', { canal }),
  buscar: (canal: string, ruta: string, texto: string) => llamar<void>('buscar', { canal, ruta, texto }),
  cancelarBusqueda: (canal: string) => llamar<void>('cancelar_busqueda', { canal }),
  unidades: () => llamar<Unidad[]>('unidades'),
  accesosRapidos: () => llamar<Acceso[]>('accesos_rapidos'),
  info: (ruta: string) => llamar<Entrada | null>('info', { ruta }),
  carpetaPadre: (ruta: string) => llamar<string | null>('carpeta_padre', { ruta }),
  abrir: (ruta: string) => llamar<void>('abrir', { ruta }),
  copiar: (origenes: string[], destino: string) => llamar<void>('copiar', { origenes, destino }),
  mover: (origenes: string[], destino: string) => llamar<void>('mover', { origenes, destino }),
  renombrar: (ruta: string, nuevo: string) => llamar<string>('renombrar', { ruta, nuevo }),
  crearCarpeta: (dir: string, nombre: string) => llamar<string>('crear_carpeta', { dir, nombre }),
  eliminar: (rutas: string[]) => llamar<void>('eliminar', { rutas }),
  leerTexto: (ruta: string) => llamar<string>('leer_texto', { ruta }),
  nuevaVentana: (ruta: string) => llamar<void>('nueva_ventana', { ruta }),
};

type Eventos = { 'tamano-carpeta': TamanoCarpeta; busqueda: ProgresoBusqueda };

export function escuchar<K extends keyof Eventos>(evento: K, fn: (d: Eventos[K]) => void): void {
  if (nativo) void listen<Eventos[K]>(evento, (e) => fn(e.payload));
  else simulacion.escuchar(evento, fn as (d: unknown) => void);
}

/** Miniatura generada por Rust (protocolo `miniatura://`); SVG se sirve tal cual. */
export function urlMiniatura(e: Entrada): string {
  if (!nativo) return simulacion.imagen(e.ruta);
  return e.extension === 'svg' ? tauri.convertFileSrc(e.ruta) : tauri.convertFileSrc(e.ruta, 'miniatura');
}
export const urlArchivo = (ruta: string): string => (nativo ? tauri.convertFileSrc(ruta) : simulacion.imagen(ruta));

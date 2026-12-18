import type { Entrada, Tipo } from './tipos';

export const $ = <T extends Element = HTMLElement>(s: string, raiz: ParentNode = document): T => raiz.querySelector(s) as T;
export const $$ = <T extends Element = HTMLElement>(s: string, raiz: ParentNode = document): T[] => [...raiz.querySelectorAll<T>(s)];

export function el<K extends keyof HTMLElementTagNameMap>(tag: K, clase = '', html = ''): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (clase) e.className = clase;
  if (html) e.innerHTML = html;
  return e;
}

export const escapar = (s: string): string =>
  s.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!);

export function fmtTam(n: number | null | undefined): string {
  if (n == null) return '';
  if (n === 0) return '0 B';
  const u = ['B', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  while (n >= 1024 && i < u.length - 1) {
    n /= 1024;
    i++;
  }
  return `${n.toFixed(i && n < 100 ? 1 : 0)} ${u[i]}`;
}

const formatoFecha = new Intl.DateTimeFormat('es', { dateStyle: 'short', timeStyle: 'short' });
export const fmtFecha = (ms: number): string => (ms ? formatoFecha.format(ms) : '');

export const sep = (r: string): string => (r.includes('\\') ? '\\' : '/');
/** `true` si la ruta es un archivo .zip (por extensión). */
export const esZip = (r: string): boolean => /\.zip$/i.test(r);
export const nombreDe = (r: string): string => r.split(/[\\/]/).filter(Boolean).pop() ?? r;
export function padreDe(r: string): string {
  const s = r.replace(/[\\/]+$/, '');
  const i = Math.max(s.lastIndexOf('/'), s.lastIndexOf('\\'));
  if (i < 0) return '';
  const p = s.slice(0, i);
  return p === '' ? '/' : /^[A-Za-z]:$/.test(p) ? p + '\\' : p;
}
const normal = (r: string) => r.replace(/[\\/]+$/, '').toLowerCase();
export const mismaRuta = (a: string, b: string): boolean => normal(a) === normal(b);
/** ¿`ruta` está dentro de `carpeta` (o es ella)? */
export const dentroDe = (ruta: string, carpeta: string): boolean => {
  const a = normal(ruta), b = normal(carpeta);
  return a === b || a.startsWith(b + '/') || a.startsWith(b + '\\');
};
/** Unidad o raíz de una ruta: "C:\" o "/". */
export const raizDe = (r: string): string => (/^[A-Za-z]:/.test(r) ? r.slice(0, 2).toUpperCase() : '/');

export const ICONO_TIPO: Record<Tipo, string> = {
  carpeta: '📁', imagen: '🖼️', video: '🎬', audio: '🎵', documento: '📄', comprimido: '🗜️', codigo: '📜', ejecutable: '⚙️', otro: '📄',
};
const ICONO_EXT: Record<string, string> = { pdf: '📕', txt: '📝', md: '📝', doc: '📘', docx: '📘', xls: '📗', xlsx: '📗', ppt: '📙', pptx: '📙', rs: '🦀', lnk: '🔗' };
export const icono = (e: Pick<Entrada, 'tipo' | 'extension'> & { nombre?: string }): string =>
  e.tipo === 'carpeta' && e.nombre?.toLowerCase().endsWith('.boveda') ? '🔐' : (ICONO_EXT[e.extension] ?? ICONO_TIPO[e.tipo]);

export const NOMBRE_TIPO: Record<Tipo, string> = {
  carpeta: 'Carpeta', imagen: 'Imagen', video: 'Vídeo', audio: 'Audio', documento: 'Documento', comprimido: 'Comprimido', codigo: 'Código', ejecutable: 'Programa', otro: 'Archivo',
};
export const tipoLegible = (e: Entrada): string => (e.es_dir ? 'Carpeta' : e.extension ? `${NOMBRE_TIPO[e.tipo]} ${e.extension.toUpperCase()}` : NOMBRE_TIPO[e.tipo]);

const IMG_MINIATURA = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'ico']);
export const tieneMiniatura = (e: Entrada): boolean => !e.es_dir && (IMG_MINIATURA.has(e.extension) || e.extension === 'svg');
export const EXT_TEXTO = new Set(['txt', 'md', 'log', 'json', 'csv', 'xml', 'yml', 'yaml', 'toml', 'ini', 'cfg', 'rs', 'js', 'ts', 'tsx', 'jsx', 'py', 'java', 'c', 'h', 'cpp', 'cs', 'go', 'html', 'css', 'sh', 'ps1', 'bat', 'sql', 'vue', 'kt']);

/** Documentos de Office que la vista previa sabe leer (ver crates/app/src/office.rs). */
export const EXT_OFFICE = new Set(['docx', 'xlsx', 'xlsm']);

export const EXT_AUDIO = new Set(['mp3', 'wav', 'ogg', 'oga', 'flac', 'm4a', 'aac', 'opus', 'weba']);
export const EXT_VIDEO = new Set(['mp4', 'm4v', 'webm', 'mov', 'ogv']);

export type ClasePrevia = 'imagen' | 'pdf' | 'audio' | 'video' | 'documento' | 'ninguna';
/** Qué vista previa admite un archivo. */
export function clasePrevia(e: Entrada): ClasePrevia {
  if (e.es_dir) return 'ninguna';
  if (tieneMiniatura(e)) return 'imagen';
  if (e.extension === 'pdf') return 'pdf';
  if (EXT_AUDIO.has(e.extension)) return 'audio';
  if (EXT_VIDEO.has(e.extension)) return 'video';
  if (EXT_TEXTO.has(e.extension) || EXT_OFFICE.has(e.extension) || e.extension === 'markdown') return 'documento';
  return 'ninguna';
}

let contador = 0;
export const nuevoId = (prefijo = 'p'): string => `${prefijo}${Date.now().toString(36)}${(contador++).toString(36)}`;

export function debounce<A extends unknown[]>(fn: (...a: A) => void, ms: number): (...a: A) => void {
  let t: number | undefined;
  return (...a: A) => {
    clearTimeout(t);
    t = window.setTimeout(() => fn(...a), ms);
  };
}

/** Emisor de eventos mínimo y tipado para comunicar módulos sin dependencias circulares. */
export class Bus<E extends Record<string, unknown>> {
  private oyentes = new Map<keyof E, Set<(d: never) => void>>();
  on<K extends keyof E>(k: K, fn: (d: E[K]) => void): void {
    if (!this.oyentes.has(k)) this.oyentes.set(k, new Set());
    this.oyentes.get(k)!.add(fn as (d: never) => void);
  }
  emit<K extends keyof E>(k: K, d: E[K]): void {
    this.oyentes.get(k)?.forEach((fn) => (fn as (d: E[K]) => void)(d));
  }
}

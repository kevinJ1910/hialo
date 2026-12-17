// Barra lateral: carpetas fijadas, accesos rápidos y unidades. Actúa sobre el panel activo.
import { api } from './api';
import { iniciarArrastreFijado } from './arrastre';
import { bus, desfijar, estado } from './estado';
import { menu } from './ui';
import { org, rutaMarca } from './org';
import { $, $$, escapar, fmtTam, mismaRuta, nombreDe } from './util';
import type { Acceso, Unidad } from './tipos';

const ICONOS: Record<string, string> = { home: '🏠', desktop: '🖥️', download: '⬇️', document: '📄', image: '🖼️', music: '🎵', video: '🎬' };
let accesos: Acceso[] = [];
let unidades: Unidad[] = [];

function pintarFijados(): void {
  const f = estado.fijados;
  $('#fijados').innerHTML = f.length
    ? f.map((r, i) => `<div class="item-lateral" data-r="${escapar(r)}" data-i="${i}" title="${escapar(r)}"><span class="ic">📌</span><span class="t">${escapar(nombreDe(r))}</span></div>`).join('')
    : `<div class="pista">Arrastra carpetas aquí para fijarlas</div>`;
  marcarActivo();
}

function pintarRecientes(): void {
  // Las que ya están en Acceso rápido o en Fijados no se repiten.
  const otras = new Set([...accesos.map((a) => a.ruta.toLowerCase()), ...estado.fijados.map((r) => r.toLowerCase())]);
  const v = estado.recientes.filter((r) => !otras.has(r.toLowerCase())).slice(0, 5);
  $('#t-recientes').classList.toggle('oculto', !v.length);
  $('#recientes').innerHTML = v
    .map((r) => `<div class="item-lateral" data-r="${escapar(r)}" title="${escapar(r)}"><span class="ic">🕘</span><span class="t">${escapar(nombreDe(r) || r)}</span></div>`)
    .join('');
  marcarActivo();
}

function pintar(): void {
  $('#accesos').innerHTML = accesos.map((a) => `<div class="item-lateral" data-r="${escapar(a.ruta)}"><span class="ic">${ICONOS[a.icono] ?? '📁'}</span><span class="t">${escapar(a.nombre)}</span></div>`).join('');
  $('#unidades').innerHTML = unidades
    .map((u) => {
      const uso = u.total ? Math.round((1 - u.libre / u.total) * 100) : 0;
      return `<div class="item-lateral unidad" data-r="${escapar(u.punto_montaje)}"><span class="ic">💽</span><div class="t"><span>${escapar(u.nombre)}</span>
        <div class="barra-uso${uso > 90 ? ' llena' : ''}"><b style="width:${uso}%"></b></div><small>${fmtTam(u.libre)} libres de ${fmtTam(u.total)}</small></div></div>`;
    })
    .join('');
  pintarFijados();
  pintarRecientes();
}

/** Lugares conocidos para la paleta de comandos. */
export const lugares = (): { nombre: string; ruta: string; icono: string }[] => [
  ...estado.fijados.map((r) => ({ nombre: nombreDe(r) || r, ruta: r, icono: '📌' })),
  ...accesos.map((a) => ({ nombre: a.nombre, ruta: a.ruta, icono: ICONOS[a.icono] ?? '📁' })),
  ...estado.recientes.map((r) => ({ nombre: nombreDe(r) || r, ruta: r, icono: '🕘' })),
  ...unidades.map((u) => ({ nombre: u.nombre, ruta: u.punto_montaje, icono: '💽' })),
  ...[...org.marcas.values()].map((m) => ({ nombre: m.nombre, ruta: rutaMarca(m.id), icono: m.clase === 'coleccion' ? '◆' : '🏷' })),
];

export function marcarActivo(): void {
  const r = estado.activo?.ruta ?? '';
  $$('.lateral .item-lateral[data-r]').forEach((n) => n.classList.toggle('activo', mismaRuta(n.dataset.r!, r)));
}

export async function iniciarLateral(): Promise<Acceso[]> {
  // Solo los accesos hacen falta para abrir la primera carpeta. Las unidades (que con un disco de
  // red o un USB lento pueden tardar) se pintan cuando lleguen, sin retrasar el arranque.
  const pedirUnidades = api.unidades().then((u) => {
    unidades = u;
    pintar();
  });
  accesos = await api.accesosRapidos();
  pintar();
  const lat = $('.lateral');
  lat.onclick = (e) => {
    const n = (e.target as HTMLElement).closest<HTMLElement>('.item-lateral[data-r]');
    if (n && estado.activo) void estado.activo.ir(n.dataset.r!);
  };
  lat.onauxclick = (e) => {
    const n = (e.target as HTMLElement).closest<HTMLElement>('.item-lateral[data-r]');
    if (n && e.button === 1) void estado.activo?.nuevaPestana(n.dataset.r!, false);
  };
  lat.oncontextmenu = (e) => {
    const n = (e.target as HTMLElement).closest<HTMLElement>('.item-lateral[data-r]');
    if (!n) return;
    e.preventDefault();
    const r = n.dataset.r!, fijado = !!n.closest('#fijados');
    menu(e.clientX, e.clientY, [
      { texto: 'Abrir', icono: '↗', accion: () => void estado.activo?.ir(r) },
      { texto: 'Abrir en nueva pestaña', icono: '⧉', accion: () => void estado.activo?.nuevaPestana(r) },
      { texto: 'Abrir en vista dividida', icono: '◫', accion: () => estado.activo && bus.emit('dividir', { panel: estado.activo, ruta: r }) },
      { texto: 'Abrir en ventana nueva', icono: '⧠', accion: () => void api.nuevaVentana(r) },
      ...(fijado ? (['-', { texto: 'Quitar de fijados', icono: '✕', accion: () => desfijar(r) }] as const) : []),
    ]);
  };
  $('#fijados').addEventListener('pointerdown', (e) => {
    const n = (e.target as HTMLElement).closest<HTMLElement>('.item-lateral[data-r]');
    if (n && e.button === 0) iniciarArrastreFijado(e, n.dataset.r!);
  });
  bus.on('fijados', () => {
    pintarFijados();
    pintarRecientes();
  });
  bus.on('recientes', pintarRecientes);
  bus.on('activo', marcarActivo);
  bus.on('marcas', marcarActivo);
  // Las unidades cambian al conectar un USB: refrescar de vez en cuando.
  void pedirUnidades.finally(() =>
    setInterval(async () => {
      unidades = await api.unidades();
      pintar();
    }, 30_000),
  );
  return accesos;
}

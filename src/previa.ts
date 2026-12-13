// Panel de vista previa (Alt+P) y vista rápida a pantalla completa (Espacio).
import { api, urlArchivo, urlMiniatura } from './api';
import { bus, estado } from './estado';
import type { Panel } from './panel';
import type { Entrada } from './tipos';
import { $, escapar, EXT_TEXTO, fmtFecha, fmtTam, icono, tieneMiniatura, tipoLegible } from './util';

let token = 0;

export async function pintarPrevia(p: Panel | null = estado.activo): Promise<void> {
  if (!estado.ajustes.previa || !p) return;
  const c = $('#previa-cont'), mio = ++token;
  const sel = p.seleccionadas();
  if (sel.length !== 1) {
    const tot = sel.reduce((s, e) => s + (e.tamano ?? 0), 0);
    c.innerHTML = `<div class="vacio-p">${sel.length ? `<div class="grande">📦</div>${sel.length} elementos<br><small>${fmtTam(tot)}</small>` : 'Selecciona un archivo para ver su vista previa'}</div>`;
    return;
  }
  const e = sel[0];
  const datos = `<h4>${escapar(e.nombre)}</h4><dl>
    <dt>Tipo</dt><dd>${escapar(tipoLegible(e))}</dd>
    <dt>Tamaño</dt><dd>${e.tamano == null ? 'Calculando…' : fmtTam(e.tamano)}</dd>
    <dt>Modificado</dt><dd>${fmtFecha(e.modificado)}</dd>
    <dt>Ubicación</dt><dd class="ubic">${escapar(e.ruta)}</dd><dd id="p-dim" class="dim"></dd></dl>`;
  if (tieneMiniatura(e)) {
    c.innerHTML = `<img id="p-img" alt="" title="Vista rápida (Espacio)">${datos}`;
    const img = $<HTMLImageElement>('#p-img');
    // Primero la miniatura (instantánea) y luego la imagen completa.
    img.src = urlMiniatura(e);
    const full = new Image();
    full.onload = () => {
      if (mio !== token) return;
      img.src = full.src;
      $('#p-dim').textContent = `${full.naturalWidth} × ${full.naturalHeight} px`;
    };
    full.src = urlArchivo(e.ruta);
    img.onclick = () => vistaRapida(p, e.ruta);
  } else if (EXT_TEXTO.has(e.extension) && (e.tamano ?? 0) > 0) {
    c.innerHTML = `<div class="grande">${icono(e)}</div>${datos}<pre>Cargando…</pre>`;
    try {
      const t = await api.leerTexto(e.ruta);
      if (mio === token) $('pre', c).textContent = t + ((e.tamano ?? 0) > 65536 ? '\n…' : '');
    } catch (x) {
      if (mio === token) $('pre', c).textContent = String(x);
    }
  } else c.innerHTML = `<div class="grande">${icono(e)}</div>${datos}`;
}

let rapida: { panel: Panel; imgs: Entrada[]; i: number } | null = null;
export const rapidaAbierta = (): boolean => !!rapida;

export function vistaRapida(panel: Panel, ruta: string): void {
  const imgs = panel.entradas.filter(tieneMiniatura);
  const i = imgs.findIndex((e) => e.ruta === ruta);
  if (i < 0) return;
  rapida = { panel, imgs, i };
  mostrar();
  $('#rapida').classList.remove('oculto');
}

function mostrar(): void {
  if (!rapida) return;
  const { imgs, i, panel } = rapida, e = imgs[i], img = $<HTMLImageElement>('#rapida-img');
  img.classList.remove('zoom');
  void img.offsetWidth;
  img.classList.add('zoom');
  img.src = urlMiniatura(e);
  const full = new Image();
  full.onload = () => rapida?.imgs[rapida.i] === e && (img.src = full.src);
  full.src = urlArchivo(e.ruta);
  $('#rapida-pie').textContent = `${e.nombre} · ${i + 1} de ${imgs.length}`;
  panel.seleccionar([e.ruta], e.ruta);
}

export function moverRapida(d: number): void {
  if (!rapida) return;
  rapida.i = (rapida.i + d + rapida.imgs.length) % rapida.imgs.length;
  mostrar();
}
export function cerrarRapida(): void {
  rapida = null;
  $('#rapida').classList.add('oculto');
}

export function iniciarPrevia(): void {
  bus.on('seleccion', (p) => p === estado.activo && void pintarPrevia(p));
  bus.on('activo', (p) => void pintarPrevia(p));
  $('#rapida').onclick = (e) => (e.target as HTMLElement).id === 'rapida' && cerrarRapida();
  $('#rapida-ant').onclick = () => moverRapida(-1);
  $('#rapida-sig').onclick = () => moverRapida(1);
}
